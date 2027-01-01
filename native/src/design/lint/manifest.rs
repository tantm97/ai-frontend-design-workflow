//! The rules for design/design.json.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{finding, malformed, rule};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::Level;
use crate::core::paths::{in_design, project_paths, resolve_inside, Places, Project};
use crate::core::util::read_json;
use crate::design::ideas::structure;
use crate::design::manifest::{
    blueprint as plan, idea, items_checked as list, key, not_null as item, Manifest, Screen,
    Variant,
};

/// `Set.prototype.has` for values read from JSON: text, numbers, booleans and null are equal
/// by value, an object or an array only to itself (so never to another entry).
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Object(_) | Value::Array(_), _) => false,
        _ => a == b,
    }
}

/// `path.join(dir, file)`: an absolute `file` is still joined below `dir`.
fn join_below(dir: &Path, file: &str) -> PathBuf {
    dir.join(file.trim_start_matches(['/', '\\']))
}

/// The findings on design/design.json.
struct Found<'a> {
    places: &'a Places,
    out: Vec<Value>,
}

impl Found<'_> {
    /// One more, at line 1.
    fn add(&mut self, level: Level, rule: &str, message: String) {
        let file = self.places.design(in_design::MANIFEST);
        self.out
            .push(finding(level.as_str(), rule, &file, 1, message));
    }
}

/// The id of a screen, page or variant as text.
fn id(v: &Value) -> String {
    js::to_string(v.get(key::ID))
}

/// design/design.json. A value of the wrong type ends the lint with an error that names the field.
pub fn lint_manifest(root: &Project) -> Result<Vec<Value>, DfwError> {
    let p = project_paths(root);
    let mut out = Found {
        places: &root.places,
        out: Vec::new(),
    };
    let manifest = match read_json(&p.manifest, Some(Value::Null)) {
        Ok(manifest) => manifest,
        Err(err) => {
            out.add(Level::Error, "manifest-json", err.message().to_string());
            return Ok(out.out);
        }
    };
    if !js::truthy(Some(&manifest)) {
        out.add(
            Level::Error,
            rule::MANIFEST_MISSING,
            format!("{} is missing.", root.design(in_design::MANIFEST)),
        );
        return Ok(out.out);
    }
    // A list or a text is not a manifest with no screens: the lint stops (`errors.md` E7).
    if !manifest.is_object() {
        return Err(malformed(&root.places, "the file must hold a JSON object"));
    }
    Manifest(&manifest).shape_checked(&root.places)?;
    let screens = list(&root.places, manifest.get(key::SCREENS), "\"screens\"")?;
    for screen in screens {
        item(&root.places, screen, "a screen")?;
    }
    if screens.is_empty() {
        out.add(
            Level::Warn,
            rule::MANIFEST_SCREENS,
            "Manifest has no screens yet (fine during the system phase).".into(),
        );
    }
    check_blueprints(screens, &mut out);
    check_page_screens(&manifest, screens, &mut out)?;
    check_screens(&p.design, screens, &mut out)?;
    for screen in screens {
        check_ideas(&p.design, Screen(screen), &mut out)?;
    }
    super::flow::check_flow(root, &manifest, &mut out.out)?;
    Ok(out.out)
}

/// Every public screen has a blueprint with its five parts filled in.
fn check_blueprints(screens: &[Value], out: &mut Found) {
    for screen in screens {
        if Screen(screen).is_private() {
            continue;
        }
        let Some(blueprint) = screen.get(key::BLUEPRINT).filter(|b| js::truthy(Some(b))) else {
            out.add(Level::Warn, "blueprint", format!("Screen \"{}\" has no blueprint (goal, layout, aboveFold, data, feedback). Agree it with the user before building: it is cheaper to fix a blueprint than a screen.", id(screen)));
            continue;
        };
        for key in ["goal", "layout", "aboveFold", "data", "feedback"] {
            let value = blueprint.get(key);
            if !js::truthy(value) || value.and_then(Value::as_array).is_some_and(Vec::is_empty) {
                out.add(
                    Level::Warn,
                    "blueprint",
                    format!("Screen \"{}\" blueprint is missing \"{key}\".", id(screen)),
                );
            }
        }
        if let Some(message) = blueprint_shape(blueprint) {
            out.add(
                Level::Warn,
                "blueprint",
                format!("Screen \"{}\" blueprint: {message}", id(screen)),
            );
        }
    }
}

/// What is wrong with the shape of a blueprint's `regions` and `aboveFold`, with the shape to
/// write: `regions` a list of `{ name, content, priority }`, `aboveFold` a list of texts.
fn blueprint_shape(blueprint: &Value) -> Option<String> {
    let regions = blueprint.get(plan::REGIONS).filter(|v| !v.is_null());
    let bad_region = |r: &Value| {
        r.get(plan::NAME).and_then(Value::as_str).is_none()
            || r.get(plan::CONTENT)
                .is_some_and(|c| !c.is_string() && !c.is_null())
            || r.get(plan::PRIORITY)
                .is_some_and(|p| !p.is_number() && !p.is_null())
    };
    let regions_wrong = match regions {
        None => false,
        Some(Value::Array(list)) => list.iter().any(bad_region),
        Some(_) => true,
    };
    if regions_wrong {
        return Some(format!("\"{}\" is a list of {{\"{}\", \"{}\", \"{}\"}} objects, a text name each, for example {}.", plan::REGIONS, plan::NAME, plan::CONTENT, plan::PRIORITY, plan::REGIONS_EXAMPLE));
    }
    let fold_wrong = match blueprint.get(plan::ABOVE_FOLD).filter(|v| !v.is_null()) {
        None => false,
        Some(Value::Array(list)) => list.iter().any(|v| !v.is_string()),
        Some(_) => true,
    };
    fold_wrong.then(|| {
        format!(
            "\"{}\" is a list of texts, for example {}.",
            plan::ABOVE_FOLD,
            plan::ABOVE_FOLD_EXAMPLE
        )
    })
}

/// Every screen a page lists is a screen of the manifest.
fn check_page_screens(
    manifest: &Value,
    screens: &[Value],
    out: &mut Found,
) -> Result<(), DfwError> {
    // `for (const pg of m.pages || [])`: a text is iterated letter by letter (no letter has
    // screens), any other value that is not a list is a TypeError.
    let pages = match manifest.get(key::PAGES) {
        Some(Value::String(_)) => &[],
        other => list(out.places, other, "\"pages\"")?,
    };
    for page in pages {
        // Of a text, each character is taken for a screen id.
        let letters: Vec<Value>;
        let listed = match item(out.places, page, "a page")?.get(key::SCREENS) {
            Some(Value::String(text)) => {
                letters = text.chars().map(|c| Value::String(c.into())).collect();
                letters.as_slice()
            }
            other => list(out.places, other, "\"screens\" of a page")?,
        };
        for sid in listed {
            let known = screens
                .iter()
                .any(|s| s.get(key::ID).is_some_and(|have| same_value(have, sid)));
            if !known {
                out.add(
                    Level::Error,
                    "manifest-page-screen",
                    format!(
                        "Page \"{}\" lists unknown screen \"{}\".",
                        id(page),
                        js::to_string(Some(sid))
                    ),
                );
            }
        }
    }
    Ok(())
}

/// Every screen has a unique id and variants, and every variant a file that exists.
fn check_screens(design: &Path, screens: &[Value], out: &mut Found) -> Result<(), DfwError> {
    let mut seen: Vec<Option<&Value>> = Vec::new();
    for screen in screens {
        let sid = screen.get(key::ID);
        if !js::truthy(sid) {
            out.add(
                Level::Error,
                "manifest-screen-id",
                "A screen has no id.".into(),
            );
        }
        let again = seen.iter().any(|have| match (have, sid) {
            (None, None) => true,
            (Some(a), Some(b)) => same_value(a, b),
            _ => false,
        });
        if again {
            out.add(
                Level::Error,
                "manifest-screen-dup",
                format!("Duplicate screen id \"{}\".", id(screen)),
            );
        }
        seen.push(sid);
        check_variants(design, screen, out)?;
    }
    Ok(())
}

/// A screen has variants, and each variant names a file that exists under design/.
fn check_variants(design: &Path, screen: &Value, out: &mut Found) -> Result<(), DfwError> {
    let variants = screen
        .get(key::VARIANTS)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    if variants.is_empty() {
        out.add(
            Level::Error,
            "manifest-variants",
            format!("Screen \"{}\" has no variants.", id(screen)),
        );
        return Ok(());
    }
    for variant in variants {
        let file = item(out.places, variant, "a variant")?.get(key::FILE);
        let Some(file) = file.filter(|f| js::truthy(Some(f))) else {
            out.add(
                Level::Error,
                "manifest-variant-file",
                format!("Variant \"{}/{}\" has no file.", id(screen), id(variant)),
            );
            continue;
        };
        let Some(file) = file.as_str() else {
            return Err(malformed(out.places, "\"file\" of a variant must be text"));
        };
        if !join_below(design, file).exists() {
            out.add(
                Level::Error,
                "manifest-file-missing",
                format!(
                    "Variant \"{}/{}\" points to missing file {}.",
                    id(screen),
                    id(variant),
                    out.places.design(file)
                ),
            );
        }
    }
    Ok(())
}

/// The ideas of a screen say what the user needs to choose, and open ones differ in more than
/// their look.
fn check_ideas(design: &Path, screen: Screen, out: &mut Found) -> Result<(), DfwError> {
    let sid = screen.id_text();
    let ideas: Vec<(Variant, &Value)> = screen
        .variants()
        .filter_map(|v| Some((v, v.idea()?)))
        .collect();
    let text = |about: &Value, key: &str| {
        let text = about.get(key).and_then(Value::as_str);
        text.map(js::trim).unwrap_or_default().to_string()
    };
    for (v, about) in &ideas {
        let status = text(about, idea::STATUS);
        if !status.is_empty() && !idea::STATUSES.contains(&status.as_str()) {
            out.add(Level::Error, "idea-status", format!("Idea \"{sid}/{}\" has the status \"{status}\": leave it out while the idea is open, else {}. \"dfw idea choose\" and \"dfw idea drop\" write it.", id(v.value()), idea::STATUSES.join(" or ")));
        }
        if v.is_set_aside() {
            continue;
        }
        let missing: Vec<&str> = idea::TEXTS
            .into_iter()
            .filter(|key| text(about, key).is_empty())
            .collect();
        if !missing.is_empty() {
            out.add(Level::Warn, "idea-incomplete", format!("Idea \"{sid}/{}\" does not say its {}. The user chooses by it: \"dfw idea add {sid}/{} --{} <text>\".", id(v.value()), missing.join(", "), id(v.value()), missing[0]));
        }
        let kind = text(about, idea::KIND);
        if !kind.is_empty() && !idea::KINDS.contains(&kind.as_str()) {
            out.add(
                Level::Warn,
                "idea-kind",
                format!(
                    "Idea \"{sid}/{}\" is of the kind \"{kind}\"; known: {}.",
                    id(v.value()),
                    idea::KINDS.join(", ")
                ),
            );
        }
    }
    let chosen = ideas.iter().filter(|(v, _)| v.has_status(idea::CHOSEN));
    if chosen.count() > 1 {
        out.add(Level::Error, "idea-chosen", format!("Screen \"{sid}\" has more than one chosen idea. Ask the user, then \"dfw idea choose {sid}/<id>\"."));
    }
    let open: Vec<Variant> = ideas
        .iter()
        .map(|(v, _)| *v)
        .filter(|v| !v.is_set_aside() && !v.has_status(idea::CHOSEN))
        .collect();
    let recommended = open
        .iter()
        .filter(|v| js::truthy(v.value().get(key::RECOMMENDED)));
    if open.len() > 1 && recommended.count() != 1 {
        out.add(Level::Warn, "idea-recommended", format!("Screen \"{sid}\" has {} open ideas: recommend exactly one (\"dfw idea add {sid}/<id> --recommended\").", open.len()));
    }
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for v in open {
        // Outside design/ or missing: another finding of this lint.
        let path = v.file().and_then(|f| resolve_inside(design, f).ok());
        let Some(path) = path.filter(|p| p.is_file()) else {
            continue;
        };
        let parts = structure(&js::read_text(&path)?);
        if parts.is_empty() {
            continue;
        }
        if let Some((other, _)) = seen.iter().find(|(_, have)| *have == parts) {
            out.add(Level::Warn, "ideas-alike", format!("Ideas \"{other}\" and \"{}\" of \"{sid}\" are built of the same parts in the same order. Ideas differ in structure and main interaction; colours and type are themes (\"dfw system options\").", id(v.value())));
        }
        seen.push((id(v.value()), parts));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The blueprint findings of one screen with `blueprint`.
    fn shape(blueprint: Value) -> Vec<String> {
        let places = Places::default();
        let mut out = Found {
            places: &places,
            out: Vec::new(),
        };
        check_blueprints(&[json!({ "id": "s", "blueprint": blueprint })], &mut out);
        out.out
            .iter()
            .map(|f| js::to_string(f.get("message")))
            .filter(|m| !m.contains("is missing"))
            .collect()
    }

    #[test]
    fn a_blueprint_of_the_wrong_shape_says_the_shape_to_write() {
        const QUERY: &str = "query";
        const RESULTS: &str = "results";
        let good = json!({ "regions": [{ "name": QUERY, "priority": 1 }, { "name": RESULTS, "content": "items", "priority": 2 }], "aboveFold": [QUERY] });
        assert!(shape(good).is_empty());
        assert!(shape(json!({ "goal": "g" })).is_empty(), "no regions yet");
        for regions in [
            json!([QUERY, RESULTS]),
            json!(QUERY),
            json!([{ "content": "no name" }]),
            json!([{ "name": "q", "content": ["a"] }]),
            json!([{ "name": "q", "priority": "1" }]),
        ] {
            let found = shape(json!({ "regions": regions }));
            assert_eq!(found.len(), 1, "{regions}: {found:?}");
            assert!(found[0].contains(plan::REGIONS_EXAMPLE), "{}", found[0]);
        }
        for fold in [json!([{ "name": QUERY }]), json!(QUERY)] {
            let found = shape(json!({ "aboveFold": fold }));
            assert_eq!(found.len(), 1, "{fold}: {found:?}");
            assert!(found[0].contains(plan::ABOVE_FOLD_EXAMPLE), "{}", found[0]);
        }
    }

    #[test]
    fn ideas_say_what_they_are_and_differ_in_structure() {
        const SCREEN: &str = "_directions";
        const LIST: &str = "<body><main><ul><li>a</li></ul></main></body>";
        const TABLE: &str = "<body><main><table></table><p>a</p></main></body>";
        let dir = crate::core::util::test_dir("lint-ideas");
        for (file, html) in [("a.html", LIST), ("b.html", LIST), ("c.html", TABLE)] {
            std::fs::write(dir.join(file), html).unwrap();
        }
        let of = |id: &str, more: Value| {
            let mut about = json!({ "sentence": "s", "special": "s", "cost": "c", "fits": "f", "kind": "bold" });
            for (k, v) in more.as_object().unwrap() {
                about[k] = v.clone();
            }
            json!({ "id": id, "file": format!("{id}.html"), "idea": about, "recommended": id == "a" })
        };
        let rules = |variants: Value| -> Vec<String> {
            let places = Places::default();
            let mut out = Found {
                places: &places,
                out: Vec::new(),
            };
            let screen = json!({ "id": SCREEN, "variants": variants });
            check_ideas(&dir, Screen(&screen), &mut out).unwrap();
            let found = out.out.iter();
            found.map(|f| js::to_string(f.get("rule"))).collect()
        };
        let none = json!({});
        assert!(rules(json!([of("a", none.clone()), of("c", none.clone())])).is_empty());
        assert!(
            rules(json!([{ "id": "a", "label": "A" }, { "id": "b" }])).is_empty(),
            "variants of an older design are no ideas"
        );
        let both = |more: Value| rules(json!([of("a", json!({})), of("b", more)]));
        assert_eq!(both(none.clone()), ["ideas-alike"]);
        assert!(both(json!({ "status": "set-aside", "cost": "" })).is_empty());
        let bc = rules(json!([of("b", none.clone()), of("c", none)]));
        assert_eq!(bc, ["idea-recommended"]);
        let bad = json!({ "cost": " ", "kind": "wild", "status": "maybe" });
        assert_eq!(
            rules(json!([of("a", bad)])),
            ["idea-status", "idea-incomplete", "idea-kind"]
        );
        let chosen = json!({ "status": "chosen" });
        assert_eq!(
            rules(json!([of("a", chosen.clone()), of("c", chosen)])),
            ["idea-chosen"]
        );
    }
}
