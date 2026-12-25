//! The flow of the screens: whether each one is on a page and can be reached, and whether every
//! link between screens names a screen. A screen added midway that lands on no page, a link with
//! a typo in its target and a screen nothing leads to are silent in the Studio (a fallback page,
//! a missing arrow); these findings say so.
//!
//! - `manifest-unpaged-screen`: pages are declared and a public screen is on none of them.
//! - `link-unknown-screen`: a `data-dfw-goto`, or an `href` of an `<a>` into `screens/`, names
//!   no screen (links are read by `design::links`, components composed, as Present follows them).
//! - `screen-unreachable`: the design has links, and a public screen on a page is not the first
//!   of its page, not marked `entry`, and no other screen links to it.

use serde_json::Value;

use super::{finding, rule};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::Level;
use crate::core::paths::{file, in_design, project_paths, rel, Places, Project};
use crate::design::compose::load_components;
use crate::design::html::line_of;
use crate::design::links::{screen_links, variant_files, Target};
use crate::design::manifest::{self, key, Screen};
use crate::design::pages::declared_pages;

/// A link from one screen to another, by screen id.
struct Link {
    from: String,
    to: String,
}

/// The findings about pages, links and reachability of the screens of `manifest` (already
/// shape-checked) of the project `root`. Screen files are read only inside `design/`.
pub fn check_flow(root: &Project, manifest: &Value, out: &mut Vec<Value>) -> Result<(), DfwError> {
    let screens: Vec<Screen> = manifest::Manifest(manifest)
        .screens()
        // A screen without an id has its own finding (`manifest-screen-id`).
        .filter(|s| js::truthy(s.value().get(key::ID)) && !js::truthy(s.value().get(key::ARCHIVED)))
        .collect();
    let pages = declared_pages(manifest);
    let placed = |id: &str| pages.iter().flatten().any(|s| s.as_str() == Some(id));
    let declares_pages = manifest::items(manifest.get(key::PAGES))
        .iter()
        .any(|p| js::truthy(p.get(key::ID)));
    if declares_pages {
        for s in screens.iter().filter(|s| !s.is_private()) {
            let id = s.id_text();
            if !placed(&id) {
                out.push(on_manifest(&root.places, rule::MANIFEST_UNPAGED_SCREEN, format!("Screen \"{id}\" is on no page of \"pages\"; the Studio shows it on a fallback \"Screens\" page, away from its module. Add its id to the \"screens\" of the page it belongs to, next to the screens it follows.")));
            }
        }
    }
    let links = read_links(root, manifest, out)?;
    if links.is_empty() {
        return Ok(());
    }
    let first_of_page = |id: &str| {
        pages
            .iter()
            .any(|p| p.first().and_then(Value::as_str) == Some(id))
    };
    for s in screens.iter().filter(|s| !s.is_private()) {
        let id = s.id_text();
        let entry = s.value().get(key::ENTRY) == Some(&Value::Bool(true));
        if !placed(&id) || entry || first_of_page(&id) {
            continue;
        }
        if !links.iter().any(|l| l.to == id && l.from != id) {
            out.push(on_manifest(&root.places, rule::SCREEN_UNREACHABLE, format!("Screen \"{id}\" is reached from no other screen (no data-dfw-goto or link to it) and is not the first screen of its page. Link it from the screens that lead to it, or mark it \"entry\": true when users reach it from outside the design.")));
        }
    }
    Ok(())
}

/// A finding on `design/design.json`, at line 1.
fn on_manifest(places: &Places, rule: &str, message: String) -> Value {
    finding(
        Level::Warn.as_str(),
        rule,
        &places.design(in_design::MANIFEST),
        1,
        message,
    )
}

/// The links between screens found in their files ([`screen_links`]: what Present follows, with
/// every component composed), reporting each link to a screen that does not exist: a
/// `data-dfw-goto` on any element, an `href` of an `<a>` into `screens/`.
fn read_links(
    root: &Project,
    manifest: &Value,
    out: &mut Vec<Value>,
) -> Result<Vec<Link>, DfwError> {
    let design = project_paths(root).design;
    let files = variant_files(&design, manifest)?;
    let lib = load_components(root)?;
    let mut links = Vec::new();
    for l in screen_links(root, &lib, manifest, &files)? {
        if l.to.is_some() {
            if let Some(to) = l.arrow {
                links.push(Link { from: l.from, to });
            }
            continue;
        }
        let shown = root.design(&l.file);
        let line = files.get(&l.file).map_or(1, |src| line_of(src, l.link.at));
        let from_master = l
            .link
            .component
            .as_deref()
            .map(|c| {
                format!(
                    " (it comes from the master of \"{c}\", {}/)",
                    root.design(in_design::COMPONENTS)
                )
            })
            .unwrap_or_default();
        match &l.link.target {
            Target::Goto { written, .. } => {
                out.push(finding(Level::Warn.as_str(), rule::LINK_UNKNOWN_SCREEN, &shown, line, format!("data-dfw-goto=\"{written}\"{from_master} names no screen of {}. Correct the id, or add the screen first (dfw screen add).", root.design(in_design::MANIFEST))));
            }
            Target::Href {
                file: target,
                written,
            } if rel::under(file::SCREENS, target) => {
                out.push(finding(Level::Warn.as_str(), rule::LINK_UNKNOWN_SCREEN, &shown, line, format!("href=\"{written}\"{from_master} links to {}, which is the file of no screen of {}. Correct the link, or add the screen first (dfw screen add).", root.design(target), root.design(in_design::MANIFEST))));
            }
            Target::Href { .. } => {}
        }
    }
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::HTML_FILE;
    use crate::core::project;
    use crate::core::util::test_dir;
    use serde_json::json;
    use std::fs;
    use std::path::Path;

    const LIST: &str = "order-list";
    const DETAIL: &str = "order-detail";
    const REVIEW: &str = "order-review";
    const PAGE: &str = "orders";
    const EMPTY_PAGE: &str = "<p></p>";

    /// The design folder of a new project with `files` (relative to `design/`) written.
    /// The guard is the first item: the project is removed when it is dropped.
    fn design_with(files: &[(&str, &str)]) -> (crate::core::test_dir::TestDir, std::path::PathBuf) {
        let root = test_dir("flow");
        let design = root.join(file::DESIGN);
        for (name, text) in files {
            let f = design.join(name);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        }
        (root, design)
    }

    fn screen(id: &str) -> Value {
        json!({ "id": id, "variants": [{ "id": "a", "file": page_file(id) }] })
    }

    /// The first variant file of the screen `id`, relative to `design/`.
    fn page_file(id: &str) -> String {
        [file::SCREENS, id, HTML_FILE].join("/")
    }

    fn message(f: &Value) -> &str {
        f["message"].as_str().unwrap()
    }

    /// The project the design folder `design` is in.
    fn project_of(design: &Path) -> Project {
        project::at(design.parent().unwrap()).unwrap()
    }

    fn lint(design: &Path, m: &Value) -> Vec<(String, String)> {
        let mut out = Vec::new();
        check_flow(&project_of(design), m, &mut out).unwrap();
        out.iter()
            .map(|f| {
                assert_eq!(f["level"], "warn");
                (
                    f["rule"].as_str().unwrap().to_string(),
                    message(f).to_string(),
                )
            })
            .collect()
    }

    fn rules(found: &[(String, String)]) -> Vec<&str> {
        found.iter().map(|(r, _)| r.as_str()).collect()
    }

    #[test]
    fn a_public_screen_on_no_declared_page_is_reported() {
        let (_root, design) = design_with(&[]);
        let m = json!({
            "pages": [{ "id": PAGE, "screens": [LIST] }],
            "screens": [screen(LIST), screen(REVIEW), screen("_dir"), screen("own"), { "id": "gone", "archived": true }]
        });
        let mut m2 = m.clone();
        m2["screens"][3]["page"] = json!("settings");
        let found = lint(&design, &m2);
        assert_eq!(rules(&found), [rule::MANIFEST_UNPAGED_SCREEN], "{found:?}");
        assert!(found[0].1.contains(&format!("\"{REVIEW}\"")));
        // A screen listed only in a section is on the page.
        let m3 = json!({
            "pages": [{ "id": PAGE, "screens": [LIST], "sections": [{ "screens": [format!("{REVIEW}/b")] }] }],
            "screens": [screen(LIST), screen(REVIEW)]
        });
        assert!(lint(&design, &m3).is_empty());
        // No pages declared: the default "Screens" page is the design's choice.
        let m4 = json!({ "screens": [screen(LIST), screen(REVIEW)] });
        assert!(lint(&design, &m4).is_empty());
    }

    #[test]
    fn a_link_to_an_unknown_screen_is_reported_with_its_file_and_line() {
        let list = "<main>\n<!-- <a data-dfw-goto=\"old-screen\">x</a> -->\n<button data-dfw-goto='order-reveiw'>Review</button>\n<div data-dfw-goto=\"order-detail/b\"></div>\n<a href=\"../missing/a.html#top\">x</a>\n<a href=\"https://example.com/x.html\">x</a>\n<a href=\"../../system/index.html\">DS</a>\n</main>";
        let (_root, design) =
            design_with(&[(&page_file(LIST), list), (&page_file(DETAIL), EMPTY_PAGE)]);
        let m = json!({ "screens": [screen(LIST), screen(DETAIL)] });
        let mut out = Vec::new();
        check_flow(&project_of(&design), &m, &mut out).unwrap();
        let found: Vec<(&str, u64, &str)> = out
            .iter()
            .map(|f| {
                (
                    f["rule"].as_str().unwrap(),
                    f["line"].as_u64().unwrap(),
                    f["file"].as_str().unwrap(),
                )
            })
            .collect();
        let file = rel::design(&page_file(LIST));
        assert_eq!(
            found,
            [
                (rule::LINK_UNKNOWN_SCREEN, 3, file.as_str()),
                (rule::LINK_UNKNOWN_SCREEN, 5, file.as_str())
            ]
        );
        assert!(message(&out[0]).contains("order-reveiw"));
        assert!(message(&out[1]).contains(&rel::design(&page_file("missing"))));
        assert!(!out.iter().any(|f| message(f).contains("old-screen")));
    }

    #[test]
    fn a_screen_no_other_screen_links_to_is_unreachable_unless_it_is_an_entry() {
        let (_root, design) = design_with(&[
            (&page_file(LIST), "<a href=\"../order-detail/a.html\">Open</a><a data-dfw-goto=\"order-list\">Self</a>"),
            (&page_file(DETAIL), EMPTY_PAGE),
            (&page_file(REVIEW), "<button data-dfw-goto=\"order-review\">Self</button>"),
        ]);
        let mut m = json!({
            "pages": [{ "id": PAGE, "screens": [LIST, DETAIL, REVIEW] }],
            "screens": [screen(LIST), screen(DETAIL), screen(REVIEW)]
        });
        let found = lint(&design, &m);
        assert_eq!(rules(&found), [rule::SCREEN_UNREACHABLE], "{found:?}");
        assert!(
            found[0].1.contains(&format!("\"{REVIEW}\"")),
            "a link to itself does not count"
        );
        m["screens"][2]["entry"] = json!(true);
        assert!(lint(&design, &m).is_empty(), "an entry");
    }

    #[test]
    fn links_on_instances_and_inside_masters_reach_their_screens() {
        /// A master whose root goes to the detail screen, and one whose root names no screen.
        const CARD: &str = "<dfw-component name=\"card\"><template><a href=\"#\" data-dfw-goto=\"order-detail\"><dfw-slot></dfw-slot></a></template></dfw-component>";
        const BROKEN: &str = "<dfw-component name=\"broken\"><template><a data-dfw-goto=\"order-reveiw\">x</a></template></dfw-component>";
        let list = "<main>\n<dfw-use c=\"card\">Order 1</dfw-use>\n<dfw-use c=\"broken\"></dfw-use>\n</main>";
        let detail = "<dfw-use c=\"card\" data-dfw-goto=\"order-review\">Review</dfw-use>";
        let (_root, design) = design_with(&[
            ("system/components/card.html", CARD),
            ("system/components/broken.html", BROKEN),
            (&page_file(LIST), list),
            (&page_file(DETAIL), detail),
            (&page_file(REVIEW), EMPTY_PAGE),
        ]);
        let m = json!({
            "pages": [{ "id": PAGE, "screens": [LIST, DETAIL, REVIEW] }],
            "screens": [screen(LIST), screen(DETAIL), screen(REVIEW)]
        });
        let mut out = Vec::new();
        check_flow(&project_of(&design), &m, &mut out).unwrap();
        // DETAIL is reached through the card master, REVIEW through the goto on the instance
        // (it wins over the master's own on the same root): no screen is unreachable.
        let found: Vec<(&str, u64)> = out
            .iter()
            .map(|f| (f["rule"].as_str().unwrap(), f["line"].as_u64().unwrap()))
            .collect();
        assert_eq!(found, [(rule::LINK_UNKNOWN_SCREEN, 3)], "{out:?}");
        assert!(
            message(&out[0]).contains("order-reveiw") && message(&out[0]).contains("\"broken\"")
        );
    }

    #[test]
    fn an_unwired_design_gets_no_unreachable_finding() {
        let (_root, design) = design_with(&[
            (&page_file(LIST), EMPTY_PAGE),
            (&page_file(DETAIL), EMPTY_PAGE),
        ]);
        let m = json!({
            "pages": [{ "id": PAGE, "screens": [LIST, DETAIL] }],
            "screens": [screen(LIST), screen(DETAIL)]
        });
        assert!(lint(&design, &m).is_empty());
    }

    #[test]
    fn a_variant_file_outside_design_is_not_read() {
        let (_root, design) = design_with(&[(&page_file(LIST), EMPTY_PAGE)]);
        let outside = design.parent().unwrap().join("outside.html");
        fs::write(&outside, "<a data-dfw-goto=\"nowhere\">x</a>").unwrap();
        let m = json!({ "screens": [screen(LIST), { "id": "x", "variants": [{ "file": "../outside.html" }] }] });
        assert!(lint(&design, &m).is_empty());
    }
}
