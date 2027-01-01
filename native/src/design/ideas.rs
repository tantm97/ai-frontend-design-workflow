//! `dfw idea`: the ideas of a screen, in `design/design.json`.
//!
//! An idea is a variant that says how the screen works, for whom and at what cost
//! ([`key::IDEA`]); its look is a theme, which comes afterwards (`design::system`). The user
//! chooses between ideas; what was not chosen keeps its file and its place on the canvas, and is
//! in no check ([`Variant::is_set_aside`]). Nothing here approves anything.
//!
//! Read, checks and writes run under the project's edit lock, and the file is made before the
//! manifest names it, as in `design::screen_add`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::fixed_regex;
use crate::core::paths::{file, in_design, project_paths, resolve_inside, Project, SafeName};
use crate::core::state::refuse_locked_file;
use crate::core::util::{read_json, write_atomic_inside, write_json_inside};
use crate::design::compose::load_components;
use crate::design::edit::edit_lock;
use crate::design::html::{attr_value, Token, Tokenizer};
use crate::design::links::{screen_links, variant_files, Target};
use crate::design::manifest::{file_name_of, idea, key, Manifest, Screen, Variant};
use crate::design::screen_add::idea_skeleton;

/// The screen of the direction phase, made with its first idea.
pub const DIRECTIONS: &str = "_directions";
/// Its title.
const DIRECTIONS_TITLE: &str = "Directions";

/// The id of an idea: it names a file (`security-privacy.md` S3).
static IDEA_ID: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"^[a-z0-9][a-z0-9-]*$"));

/// The keys of what `dfw idea ... --json` prints beside those of the manifest.
pub mod out_key {
    /// The ideas, a list.
    pub const IDEAS: &str = "ideas";
    /// The screen an idea is for.
    pub const SCREEN: &str = "screen";
    pub const NAME: &str = "name";
    /// `true` when `dfw idea add` wrote a skeleton for the idea.
    pub const SKELETON: &str = "skeleton";
    /// `true` when the ideas were decided so before.
    pub const UNCHANGED: &str = "unchanged";
    /// The links that still lead to an idea set aside: a list of `{ from, to }`, two files.
    pub const LINKS_TO_ASIDE: &str = "linksToAside";
}

/// The status of an idea that has none yet, as the lists show it.
pub const OPEN: &str = "open";

/// What `dfw idea add` was given; for an idea that is there, only what changes.
#[derive(Debug, Clone, Default)]
pub struct NewIdea {
    pub id: String,
    pub screen: Option<String>,
    pub name: Option<String>,
    /// The texts of [`idea::TEXTS`] and [`idea::KIND`], by key.
    pub texts: Vec<(&'static str, String)>,
    pub recommended: bool,
}

/// An idea after a command.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub screen: String,
    pub id: String,
    /// Its file, project-relative.
    pub file: String,
    /// The file is new and has to be drawn.
    pub skeleton: bool,
}

/// What the user decided about ideas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// One is taken, the others of its screen are set aside.
    Choose,
    /// These are set aside.
    Drop,
    /// These are open again.
    Open,
}

/// The file name of an idea in the folder of its screen.
fn idea_file(id: &SafeName) -> String {
    format!("{id}.html")
}

/// The manifest of a project that has one, of the right shape.
fn manifest(root: &Project) -> Result<Value, DfwError> {
    let file = project_paths(root).manifest;
    if !file.is_file() {
        return Err(DfwError::new(format!(
            "{} is missing. Run \"dfw init\" first.",
            root.design(in_design::MANIFEST)
        )));
    }
    let m = read_json(&file, None)?;
    if !m.is_object() {
        return Err(super::malformed(
            &root.design(in_design::MANIFEST),
            "the file must hold a JSON object",
        ));
    }
    Manifest(&m).shape_checked(&root.places)?;
    Ok(m)
}

/// The id of a variant as text.
fn id_of(v: Variant) -> String {
    js::to_string(v.value().get(key::ID))
}

/// The name of a variant: its label, else its id.
fn name_of(v: Variant) -> String {
    js::truthy_value(v.value().get(key::LABEL))
        .map_or_else(|| id_of(v), |label| js::to_string(Some(label)))
}

/// Where an idea stands.
fn status_of(v: Variant) -> &'static str {
    idea::STATUSES
        .into_iter()
        .find(|status| v.has_status(status))
        .unwrap_or(OPEN)
}

/// Every idea of the design, as `dfw idea list --json` prints it.
pub fn list_ideas(root: &Project) -> Result<Vec<Value>, DfwError> {
    let m = manifest(root)?;
    let mut out = Vec::new();
    for screen in Manifest(&m).screens() {
        for v in screen.variants() {
            let Some(about) = v.idea() else { continue };
            let mut one = Map::new();
            one.insert(out_key::SCREEN.into(), json!(screen.id_text()));
            one.insert(key::ID.into(), json!(id_of(v)));
            one.insert(out_key::NAME.into(), json!(name_of(v)));
            one.insert(idea::STATUS.into(), json!(status_of(v)));
            let recommended = js::truthy(v.value().get(key::RECOMMENDED));
            one.insert(key::RECOMMENDED.into(), json!(recommended));
            for text in [idea::KIND].into_iter().chain(idea::TEXTS) {
                let value = about.get(text).cloned().unwrap_or(Value::Null);
                one.insert(text.into(), value);
            }
            one.insert(
                key::FILE.into(),
                v.file().map_or(Value::Null, |f| json!(root.design(f))),
            );
            out.push(Value::Object(one));
        }
    }
    Ok(out)
}

/// The list of variants of the screen at `at`, made when there is none.
fn variants_mut(m: &mut Value, at: usize) -> &mut Vec<Value> {
    let screen = &mut m[key::SCREENS][at];
    if !screen.get(key::VARIANTS).is_some_and(Value::is_array) {
        screen[key::VARIANTS] = json!([]);
    }
    match &mut screen[key::VARIANTS] {
        Value::Array(list) => list,
        _ => unreachable!("made a list above"),
    }
}

/// Add an idea, make a variant that is there one, or change the texts of an idea.
/// Its id may name the screen, as everywhere else: `<screen>/<id>`.
pub fn add_idea(root: &Project, new: &NewIdea) -> Result<Added, DfwError> {
    let (screen, id) = match (&new.screen, new.id.rsplit_once('/')) {
        (Some(screen), _) => (screen.as_str(), new.id.as_str()),
        (None, Some((screen, id))) => (screen, id),
        (None, None) => (DIRECTIONS, new.id.as_str()),
    };
    file_name_of(&root.places, id)?;
    let Some(id) = SafeName::matching(&IDEA_ID, id) else {
        return Err(DfwError::new(format!(
            "The id {:?} of an idea is not valid: use lowercase letters, digits and dashes (for example shelf).",
            new.id
        )));
    };
    for (_, kind) in new.texts.iter().filter(|(k, _)| *k == idea::KIND) {
        if !idea::KINDS.contains(&kind.as_str()) {
            return Err(DfwError::new(format!(
                "--kind is one of {}.",
                idea::KINDS.join(", ")
            )));
        }
    }
    let p = project_paths(root);
    let _held = edit_lock(root)?;
    let mut m = manifest(root)?;
    let known = Manifest(&m).screens().position(|s| s.id_text() == screen);
    if known.is_none() && screen != DIRECTIONS {
        return Err(DfwError::new(format!(
            "No screen \"{screen}\" in {}. Add it first (\"dfw screen add\"), or name no screen for the direction phase.",
            root.design(in_design::MANIFEST)
        )));
    }
    let own = |v: &Variant| id_of(*v) == id.as_str();
    let before = Manifest(&m)
        .screens()
        .nth(known.unwrap_or(usize::MAX))
        .and_then(|s| s.variants().find(own).map(|v| v.value().clone()));
    let was_idea = before.as_ref().is_some_and(|v| Variant(v).idea().is_some());
    if !was_idea {
        let missing: Vec<String> = [out_key::NAME]
            .into_iter()
            .chain(idea::TEXTS)
            .filter(|text| {
                let named = *text == out_key::NAME && (new.name.is_some() || before.is_some());
                !named && !new.texts.iter().any(|(k, _)| k == text)
            })
            .map(|text| format!("--{text}"))
            .collect();
        if !missing.is_empty() {
            return Err(DfwError::new(format!(
                "An idea says what it is, what is special, what it costs and for whom it fits; \"{id}\" has no {} yet (\"dfw help idea\").",
                missing.join(", ")
            )));
        }
    }
    let of_before = before
        .as_ref()
        .and_then(|v| Variant(v).file())
        .filter(|f| !f.is_empty());
    let rel = of_before.map_or_else(
        || [file::SCREENS, screen, &idea_file(&id)].join("/"),
        str::to_string,
    );
    let shown = root.design(&rel);
    refuse_locked_file(root, &shown)?;
    let path = resolve_inside(&p.design, &rel)?;

    let mut entry = before.unwrap_or_else(|| json!({ (key::ID): id.as_str() }));
    if let Some(name) = &new.name {
        entry[key::LABEL] = json!(name);
    }
    entry[key::FILE] = json!(rel);
    if !was_idea {
        entry[key::IDEA] = json!({});
    }
    for (text, value) in &new.texts {
        entry[key::IDEA][*text] = json!(value);
    }
    let skeleton = !path.exists();
    if skeleton {
        let text = idea_skeleton(root, &m, screen, id.as_str(), &name_of(Variant(&entry)))?;
        write_atomic_inside(root, &path, text)?;
    }
    if !m.get(key::SCREENS).is_some_and(Value::is_array) {
        m[key::SCREENS] = json!([]);
    }
    let at = match (known, &mut m[key::SCREENS]) {
        (Some(at), _) => at,
        (None, Value::Array(screens)) => {
            screens.push(json!({ (key::ID): DIRECTIONS, (key::TITLE): DIRECTIONS_TITLE, (key::VARIANTS): [] }));
            screens.len() - 1
        }
        (None, _) => unreachable!("made a list above"),
    };
    let variants = variants_mut(&mut m, at);
    if new.recommended {
        // One recommendation per screen.
        for v in variants.iter_mut().filter_map(Value::as_object_mut) {
            v.remove(key::RECOMMENDED);
        }
        entry[key::RECOMMENDED] = json!(true);
    }
    let place = variants.iter().position(|v| own(&Variant(v)));
    match place {
        Some(i) => variants[i] = entry,
        None => variants.push(entry),
    }
    write_json_inside(root, &p.manifest, &m)?;
    Ok(Added {
        screen: screen.to_string(),
        id: id.to_string(),
        file: shown,
        skeleton,
    })
}

/// Where the idea `wanted` (`<id>` or `<screen>/<id>`) is: the indexes of its screen and variant.
fn find(root: &Project, m: &Value, wanted: &str) -> Result<(usize, usize), DfwError> {
    let mut found = Vec::new();
    let mut plain = None;
    for (i, screen) in Manifest(m).screens().enumerate() {
        for (j, v) in screen.variants().enumerate() {
            let id = id_of(v);
            if id != wanted && format!("{}/{id}", screen.id_text()) != wanted {
                continue;
            }
            if v.idea().is_some() {
                found.push((i, j, format!("{}/{id}", screen.id_text())));
            } else {
                plain = Some(format!("{}/{id}", screen.id_text()));
            }
        }
    }
    match (found.as_slice(), plain) {
        ([(i, j, _)], _) => Ok((*i, *j)),
        ([], Some(variant)) => Err(DfwError::new(format!(
            "\"{wanted}\" is a variant and no idea yet: say what it is with \"dfw idea add {variant} --sentence ... --special ... --cost ... --fits ...\" (its file stays)."
        ))),
        ([], None) => Err(DfwError::new(format!(
            "No idea \"{wanted}\" in {} (\"dfw idea list\").",
            root.design(in_design::MANIFEST)
        ))),
        (several, _) => {
            let names: Vec<&str> = several.iter().map(|(_, _, name)| name.as_str()).collect();
            Err(DfwError::new(format!(
                "More than one idea is called \"{wanted}\": {}.",
                names.join(", ")
            )))
        }
    }
}

/// What [`decide_ideas`] did.
#[derive(Debug)]
pub struct Decided {
    /// It in words, for the record of decisions.
    pub said: String,
    /// False when the ideas were decided so before: nothing was written.
    pub changed: bool,
}

/// Record what the user decided about the ideas `ids`. Returns the sentence for the decisions.
pub fn decide_ideas(
    root: &Project,
    decision: Decision,
    ids: &[String],
) -> Result<Decided, DfwError> {
    let _held = edit_lock(root)?;
    let mut m = manifest(root)?;
    let before = m.clone();
    let mut named: Vec<(usize, usize)> = Vec::new();
    for id in ids {
        let at = find(root, &m, id)?;
        if !named.contains(&at) {
            named.push(at);
        }
    }
    let about = |m: &Value, (i, j): (usize, usize)| -> (String, String) {
        let v = Variant(&m[key::SCREENS][i][key::VARIANTS][j]);
        (
            js::to_string(m[key::SCREENS][i].get(key::ID)),
            format!("\"{}\" ({})", name_of(v), id_of(v)),
        )
    };
    let mut lines: Vec<String> = Vec::new();
    for at in named {
        let variant = &m[key::SCREENS][at.0][key::VARIANTS][at.1];
        if let Some(file) = Variant(variant).file() {
            refuse_locked_file(root, &root.design(file))?;
        }
        let (screen, name) = about(&m, at);
        let line = match decision {
            Decision::Choose => {
                let others: Vec<(usize, usize)> = Screen(&m[key::SCREENS][at.0])
                    .variants()
                    .enumerate()
                    .filter(|(j, v)| *j != at.1 && v.idea().is_some())
                    .map(|(j, _)| (at.0, j))
                    .collect();
                set_status(&mut m, at, Some(idea::CHOSEN));
                let mut line = format!("Idea chosen for {screen}: {name}.");
                if !others.is_empty() {
                    let names: Vec<String> = others.iter().map(|o| about(&m, *o).1).collect();
                    line.push_str(&format!(" Not chosen: {}.", names.join(", ")));
                }
                for other in others {
                    set_status(&mut m, other, Some(idea::SET_ASIDE));
                }
                line
            }
            Decision::Drop => {
                set_status(&mut m, at, Some(idea::SET_ASIDE));
                format!("Idea set aside for {screen}: {name}.")
            }
            Decision::Open => {
                set_status(&mut m, at, None);
                format!("Idea open again for {screen}: {name}.")
            }
        };
        mark_approved_variant(&mut m[key::SCREENS][at.0]);
        lines.push(line);
    }
    let changed = m != before;
    if changed {
        write_json_inside(root, &project_paths(root).manifest, &m)?;
    }
    Ok(Decided {
        said: lines.join(" "),
        changed,
    })
}

/// The links that still lead to an idea that was set aside: the file with the link and the file it
/// leads to, project-relative, each pair once. An idea set aside may link to others of its kind.
pub fn links_to_aside(root: &Project) -> Result<Vec<(String, String)>, DfwError> {
    let m = manifest(root)?;
    let mut aside: Vec<(String, String, &str)> = Vec::new();
    let mut stays: Vec<&str> = Vec::new();
    for screen in Manifest(&m).screens() {
        for v in screen.variants() {
            match v.file() {
                Some(file) if v.is_set_aside() => aside.push((screen.id_text(), id_of(v), file)),
                Some(file) => stays.push(file),
                None => {}
            }
        }
    }
    aside.retain(|(_, _, file)| !stays.contains(file));
    if aside.is_empty() {
        return Ok(Vec::new());
    }
    let files = variant_files(&project_paths(root).design, &m)?;
    let mut out = Vec::new();
    for l in screen_links(root, &load_components(root)?, &m, &files)? {
        let to = aside.iter().find(|(on, id, at)| match &l.link.target {
            Target::Href { file, .. } => file == at,
            Target::Goto { screen, written } => {
                screen == on && written.split('/').nth(1) == Some(id.as_str())
            }
        });
        let Some((_, _, to)) = to else { continue };
        let pair = (root.design(&l.file), root.design(to));
        if !out.contains(&pair) {
            out.push(pair);
        }
    }
    Ok(out)
}

fn set_status(m: &mut Value, (i, j): (usize, usize), status: Option<&str>) {
    let Some(idea) = m[key::SCREENS][i][key::VARIANTS][j][key::IDEA].as_object_mut() else {
        return;
    };
    match status {
        Some(status) => idea.insert(idea::STATUS.into(), json!(status)),
        None => idea.shift_remove(idea::STATUS),
    };
}

/// The chosen idea of a screen people build is the variant G2 asks the user to approve, so the
/// approval leaves the others out. A direction exploration is never approved.
fn mark_approved_variant(screen: &mut Value) {
    if Screen(screen).is_private() {
        return;
    }
    let chosen = Screen(screen)
        .variants()
        .find(|v| v.has_status(idea::CHOSEN))
        .map(id_of);
    let marked = screen.get(key::APPROVED_VARIANT).cloned();
    let of_open_idea = Screen(screen)
        .variants()
        .any(|v| v.idea().is_some() && v.value().get(key::ID) == marked.as_ref());
    if let Some(chosen) = chosen {
        screen[key::APPROVED_VARIANT] = json!(chosen);
    } else if let (true, Some(screen)) = (of_open_idea, screen.as_object_mut()) {
        screen.shift_remove(key::APPROVED_VARIANT);
    }
}

/// A line per screen people build whose ideas wait for the user: `home: 3 ideas, none chosen yet`.
pub fn undecided(manifest: &Value) -> Vec<String> {
    Manifest(manifest)
        .screens()
        .filter(|s| !s.is_private() && !js::truthy(s.value().get(key::ARCHIVED)))
        .filter(|s| js::truthy_value(s.value().get(key::APPROVED_VARIANT)).is_none())
        .filter_map(|s| {
            let open = s
                .variants()
                .filter(|v| v.idea().is_some() && !v.is_set_aside());
            let (all, chosen) = open.fold((0, false), |(n, chosen), v| {
                (n + 1, chosen || v.has_status(idea::CHOSEN))
            });
            (all > 1 && !chosen).then(|| format!("{}: {all} ideas, none chosen yet", s.id_text()))
        })
        .collect()
}

/// The elements of a page in order, each component with its master and variant: two ideas with the
/// same list differ in words and colours only. Empty for a page too small to tell.
pub fn structure(html: &str) -> Vec<String> {
    const BODY: &str = "body";
    /// Fewer elements than this say nothing.
    const MIN: usize = 3;
    let mut out = Vec::new();
    let mut in_body = false;
    for token in Tokenizer::new(html) {
        let Token::Open(tag) = token else { continue };
        if !in_body {
            in_body = tag.is(html, BODY);
            continue;
        }
        let parts = ["c", "component", "variant"].map(|name| {
            tag.attr(html, name)
                .map_or_else(String::new, |attr| attr_value(html, attr))
        });
        out.push(format!(
            "{} {}",
            tag.name(html).to_lowercase(),
            parts.join(" ")
        ));
    }
    if out.len() < MIN {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::util::test_dir;
    use std::fs;
    use std::path::Path;

    const SHELF: &str = "shelf";
    const DIARY: &str = "diary";
    const LETTER: &str = "letter";
    const HOME: &str = "home";

    fn project(manifest: &Value) -> crate::core::test_dir::TestDir {
        let root = test_dir("ideas");
        fs::create_dir_all(root.join(rel::MANIFEST).parent().unwrap()).unwrap();
        fs::write(root.join(rel::MANIFEST), manifest.to_string()).unwrap();
        root
    }

    fn read(root: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(root.join(rel::MANIFEST)).unwrap()).unwrap()
    }

    fn new(id: &str) -> NewIdea {
        NewIdea {
            id: id.into(),
            name: Some(id.to_uppercase()),
            texts: idea::TEXTS.map(|t| (t, format!("{id} {t}"))).to_vec(),
            ..NewIdea::default()
        }
    }

    fn statuses(root: &Project) -> Vec<(String, String)> {
        let text = |v: &Value, k: &str| v[k].as_str().unwrap().to_string();
        list_ideas(root)
            .unwrap()
            .iter()
            .map(|i| (text(i, key::ID), text(i, idea::STATUS)))
            .collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn ideas_are_added_chosen_dropped_and_opened_again() {
        let root = project(&json!({ "schema": 1, "screens": [] }));
        let mut first = new(SHELF);
        first.recommended = true;
        let added = add_idea(&root, &first).unwrap();
        assert!(added.skeleton && root.join(&added.file).is_file());
        add_idea(&root, &new(DIARY)).unwrap();
        let mut third = new(LETTER);
        third.recommended = true;
        add_idea(&root, &third).unwrap();
        let m = read(&root);
        assert_eq!(m[key::SCREENS][0][key::ID], DIRECTIONS);
        let variants = m[key::SCREENS][0][key::VARIANTS].as_array().unwrap();
        let recommended: Vec<bool> = variants
            .iter()
            .map(|v| js::truthy(v.get(key::RECOMMENDED)))
            .collect();
        assert_eq!(recommended, [false, false, true], "one recommendation");

        let text = decide_ideas(&root, Decision::Drop, &ids(&[LETTER]))
            .unwrap()
            .said;
        assert!(text.contains("set aside") && text.contains("\"LETTER\" (letter)"));
        let two = [(SHELF, OPEN), (DIARY, OPEN), (LETTER, idea::SET_ASIDE)];
        assert_eq!(statuses(&root), pairs(&two));
        let chosen = decide_ideas(&root, Decision::Choose, &ids(&[DIARY])).unwrap();
        assert!(chosen.changed);
        let text = chosen.said;
        assert!(text.contains("chosen for _directions: \"DIARY\" (diary). Not chosen: \"SHELF\""));
        let one = [
            (SHELF, idea::SET_ASIDE),
            (DIARY, idea::CHOSEN),
            (LETTER, idea::SET_ASIDE),
        ];
        assert_eq!(statuses(&root), pairs(&one));
        let again = decide_ideas(&root, Decision::Choose, &ids(&[DIARY])).unwrap();
        assert!(!again.changed, "the same choice twice is one");
        // The user thinks again: another choice replaces the first.
        decide_ideas(&root, Decision::Choose, &ids(&["_directions/shelf"])).unwrap();
        assert_eq!(statuses(&root)[1].1, idea::SET_ASIDE);
        decide_ideas(&root, Decision::Open, &ids(&[SHELF, DIARY, LETTER])).unwrap();
        assert!(statuses(&root).iter().all(|(_, status)| status == OPEN));
        assert!(read(&root)[key::SCREENS][0]
            .get(key::APPROVED_VARIANT)
            .is_none());
    }

    #[test]
    fn an_idea_needs_its_texts_and_an_old_variant_becomes_one() {
        const LABEL: &str = "The shelf";
        const MODE: &str = "layout";
        const COST: &str = "more";
        let old = json!({ "schema": 1, "screens": [{ "id": DIRECTIONS, "variants": [
            { "id": SHELF, "label": LABEL, "file": "screens/_directions/old.html", "mode": MODE }] }] });
        let root = project(&old);
        let refused = |new: &NewIdea| add_idea(&root, new).unwrap_err().message().to_string();
        let err = decide_ideas(&root, Decision::Choose, &ids(&[SHELF])).unwrap_err();
        assert!(err.message().contains("no idea yet"));
        let bare = NewIdea {
            id: SHELF.into(),
            ..NewIdea::default()
        };
        assert!(refused(&bare).contains("--sentence, --special, --cost, --fits"));
        assert!(!refused(&bare).contains("--name"), "its label is its name");
        let long = "a".repeat(300);
        for id in ["", "Shelf", "../x", "a b", "con", "aux", &long] {
            let mut bad = new(SHELF);
            bad.id = id.into();
            let said = refused(&bad);
            assert!(
                said.contains("not valid")
                    || said.contains("No screen")
                    || said.contains("cannot be the name"),
                "{id}: {said}"
            );
        }
        let mut kind = new(SHELF);
        kind.texts.push((idea::KIND, "wild".into()));
        assert!(refused(&kind).contains("familiar, different, bold"));
        let mut nowhere = new(SHELF);
        nowhere.screen = Some(HOME.into());
        assert!(refused(&nowhere).contains("No screen \"home\""));
        assert_eq!(read(&root), old, "nothing was written");

        let mut full = new(SHELF);
        full.name = None;
        let added = add_idea(&root, &full).unwrap();
        assert!(added.file.ends_with("old.html"), "its file stays");
        let changed = NewIdea {
            id: SHELF.into(),
            texts: vec![(idea::COST, COST.into())],
            ..NewIdea::default()
        };
        assert!(!add_idea(&root, &changed).unwrap().skeleton);
        let v = read(&root)[key::SCREENS][0][key::VARIANTS][0].clone();
        assert_eq!((&v[key::LABEL], &v["mode"]), (&json!(LABEL), &json!(MODE)));
        assert_eq!(v[key::IDEA][idea::COST], COST);
        assert_eq!(v[key::IDEA][idea::FITS], "shelf fits");
    }

    /// On a screen people build, the choice names the variant of the approval.
    #[test]
    fn the_choice_on_a_screen_marks_its_approved_variant() {
        let root = project(&json!({ "schema": 1, "screens": [{ "id": HOME, "variants": [] }] }));
        for id in [SHELF, DIARY] {
            let mut idea = new(id);
            idea.screen = Some(HOME.into());
            add_idea(&root, &idea).unwrap();
        }
        let approved = || {
            read(&root)[key::SCREENS][0]
                .get(key::APPROVED_VARIANT)
                .cloned()
        };
        decide_ideas(&root, Decision::Choose, &ids(&[DIARY])).unwrap();
        assert_eq!(approved(), Some(json!(DIARY)));
        add_idea(&root, &new(DIARY)).unwrap();
        let err = decide_ideas(&root, Decision::Open, &ids(&[DIARY])).unwrap_err();
        assert!(err.message().contains("home/diary, _directions/diary"));
        decide_ideas(&root, Decision::Open, &ids(&["home/diary"])).unwrap();
        assert_eq!(approved(), None);
    }

    #[test]
    fn the_structure_of_a_page_leaves_words_and_ids_out() {
        const TEXT: &str = "One";
        const MASTER: &str = "card";
        let page = |id: &str, text: &str, card: &str| {
            format!("<html><head><title>{text}</title></head><body><main id=\"{id}\"><dfw-use c=\"{card}\">{text}</dfw-use><p>{text}</p></main></body></html>")
        };
        assert_eq!(
            structure(&page("a", TEXT, MASTER)),
            structure(&page("b", "Two", MASTER))
        );
        assert_ne!(
            structure(&page("a", TEXT, MASTER)),
            structure(&page("a", TEXT, "tile"))
        );
        assert!(structure("<body><p></p></body>").is_empty());
    }
}
