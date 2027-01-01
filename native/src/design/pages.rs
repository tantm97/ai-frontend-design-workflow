//! Groups manifest screens into canvas pages (Figma-style) and turns the links between screens
//! (`design::links`) into the flows of the Flow page.
//! - "Design System" (id "system") always comes first.
//! - Declared `manifest.pages` `[{id,title,description,notes,sections,screens}]` plus `screen.page`.
//! - Unassigned screens go to "Screens"; ids starting with "_" go to "Explorations".

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, Places, Project};
use crate::design::compose::Library;
use crate::design::links;
use crate::design::manifest::{self, key, Manifest};
use std::collections::HashMap;

use serde_json::{json, Map, Value};

/// The ids of the pages the Studio makes itself.
pub(crate) mod page {
    /// The Design System page, always first; a declared page with this id only adds its
    /// description and notes.
    pub const SYSTEM: &str = "system";
    /// The page of the links between screens.
    pub const FLOW: &str = "flow";
    /// The page of the screens on no other page.
    pub const SCREENS: &str = "screens";
    /// The page of the screens whose id starts with `_`.
    pub const EXPLORATIONS: &str = "explorations";
}

/// The query parameter of a Studio address that opens a page (`?page=system`); the Studio reads
/// the same name (`core/studio/shared/enums.js` `PAGE_QUERY`).
pub const PAGE_QUERY: &str = "page";

/// The address of the Studio that opens its Design System page, for `studio_url` (which ends
/// with `/`).
pub fn system_link(studio_url: &str) -> String {
    format!("{studio_url}?{PAGE_QUERY}={}", page::SYSTEM)
}

/// The keys of a canvas page and of a link between screens that `design.json` does not have
/// (the others are [`key`]).
pub(crate) mod field {
    /// `true` on the Design System page.
    pub const SYSTEM: &str = "system";
    /// `true` on the Flow page.
    pub const FLOW: &str = "flow";
    /// The text of the control a link between screens starts from.
    pub const LABEL: &str = "label";
    /// Every different text of the links between two screens, when there is more than one.
    pub const LABELS: &str = "labels";
    /// The links that name no screen (on the manifest, beside `flows`).
    pub const BROKEN_LINKS: &str = "brokenLinks";
}

fn screens_of(manifest: &Value) -> Vec<&Value> {
    manifest
        .get(key::SCREENS)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|s| !js::truthy(s.get(key::ARCHIVED)))
                .collect()
        })
        .unwrap_or_default()
}

fn id_of(screen: &Value) -> Value {
    screen.get(key::ID).cloned().unwrap_or(Value::Null)
}

/// What the Flow page shows of the links in the files of the screens.
pub struct ScreenFlows {
    /// `[{ from, to, label, labels? }]` (screen ids), each pair once: `label` is the text of its
    /// first link that has one, `labels` every different text when there is more than one.
    pub flows: Vec<Value>,
    /// `[{ from, to, label }]`: the links that name no screen, `to` as written, each once per
    /// screen ([`links::ScreenLink::unknown_target`], what the lint reports).
    pub broken: Vec<Value>,
}

/// The links between screens and the broken ones ([`links::screen_links`]: the rules Present
/// follows, components composed). `files` maps a design-relative file to its HTML.
pub fn screen_flows(
    root: &Project,
    lib: &Library,
    manifest: &Value,
    files: &HashMap<String, String>,
) -> Result<ScreenFlows, DfwError> {
    let mut edges: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut broken: Vec<(String, String, String)> = Vec::new();
    for l in links::screen_links(root, lib, manifest, files)? {
        if let Some(to) = l.unknown_target().filter(|_| !links::private(&l.from)) {
            if !broken.iter().any(|(f, t, _)| *f == l.from && t == to) {
                broken.push((l.from.clone(), to.to_string(), l.link.label.clone()));
            }
        }
        let Some(to) = l.arrow else {
            continue;
        };
        let at = edges
            .iter()
            .position(|(f, t, _)| *f == l.from && *t == to)
            .unwrap_or_else(|| {
                edges.push((l.from, to, Vec::new()));
                edges.len() - 1
            });
        let labels = &mut edges[at].2;
        if !l.link.label.is_empty() && !labels.contains(&l.link.label) {
            labels.push(l.link.label);
        }
    }
    let flow = |(from, to, labels): (String, String, Vec<String>)| {
        let first = labels.first().cloned().unwrap_or_default();
        let mut e = json!({ (key::FROM): from, (key::TO): to, (field::LABEL): first });
        if labels.len() > 1 {
            e[field::LABELS] = json!(labels);
        }
        e
    };
    Ok(ScreenFlows {
        flows: edges.into_iter().map(flow).collect(),
        broken: broken
            .into_iter()
            .map(|(from, to, label)| json!({ (key::FROM): from, (key::TO): to, (field::LABEL): label }))
            .collect(),
    })
}

struct Page {
    map: Map<String, Value>,
    screens: Vec<Value>,
}

/// The pages being built, in the order they are shown, and the screens already placed.
struct Pages<'a> {
    /// The ids of the screens of the manifest: only these are placed.
    by_id: &'a [Value],
    pages: Vec<Page>,
    assigned: Vec<Value>,
}

impl Pages<'_> {
    /// The index of the page `id`, made (with `title`, else the id) when there is none yet.
    fn ensure(&mut self, id: &Value, title: Option<&Value>) -> usize {
        if let Some(i) = self
            .pages
            .iter()
            .position(|p| p.map.get(key::ID) == Some(id))
        {
            return i;
        }
        let title = title
            .filter(|t| js::truthy(Some(t)))
            .cloned()
            .unwrap_or_else(|| id.clone());
        let mut map = Map::new();
        map.insert(key::ID.into(), id.clone());
        map.insert(key::TITLE.into(), title);
        map.insert(key::SCREENS.into(), Value::Null);
        self.pages.push(Page {
            map,
            screens: Vec::new(),
        });
        self.pages.len() - 1
    }

    /// Places a known screen on a page, once per page.
    fn add(&mut self, page: usize, sid: &Value) {
        if !self.by_id.contains(sid) || self.pages[page].screens.contains(sid) {
            return;
        }
        self.pages[page].screens.push(sid.clone());
        self.assigned.push(sid.clone());
    }
}

/// The screens on the pages the manifest declares (`pages` with their sections, then a screen's
/// own `page`), page by page in canvas order: what the Studio places before its fallback
/// "Screens" and "Explorations" pages.
pub fn declared_pages(manifest: &Value) -> Vec<Vec<Value>> {
    let pages = placed_pages(manifest).into_iter();
    pages.map(|p| p.screens).collect()
}

/// [`declared_pages`] with what each page is.
fn placed_pages(manifest: &Value) -> Vec<Page> {
    let screens = screens_of(manifest);
    let by_id: Vec<Value> = screens.iter().map(|s| id_of(s)).collect();
    let mut pages = Pages {
        by_id: &by_id,
        pages: Vec::new(),
        assigned: Vec::new(),
    };
    place_declared_pages(manifest, &mut pages);
    place_by_screen_page(&screens, &mut pages);
    pages.pages
}

/// The apps the pages are labelled with ([`key::APP`]), each with the ids of its screens: placed as
/// on the canvas, in the order of the manifest, without the screens nobody builds.
pub struct Apps {
    /// The manifest as the user finds it, for the messages.
    manifest: String,
    /// In the order of the pages.
    apps: Vec<(String, Vec<String>)>,
    /// The screens on no page with a label.
    pub without: Vec<String>,
}

impl Apps {
    /// A label that is no text, or blank, is an error: its screens would be missing without a word.
    pub fn read(places: &Places, manifest: &Value) -> Result<Apps, DfwError> {
        let mut labels: Vec<(&Value, String)> = Vec::new();
        for (i, p) in manifest::items(manifest.get(key::PAGES)).iter().enumerate() {
            let (Some(id), Some(app)) = (p.get(key::ID), p.get(key::APP)) else {
                continue;
            };
            let name = app.as_str().map(str::trim).unwrap_or_default();
            if name.is_empty() {
                return Err(manifest::malformed(
                    places,
                    &format!(
                        "\"{}.{i}.{}\" must be the name of an app",
                        key::PAGES,
                        key::APP
                    ),
                ));
            }
            labels.push((id, name.to_string()));
        }
        let placed = placed_pages(manifest);
        let built: Vec<Value> = Manifest(manifest)
            .screens()
            .filter(|s| !s.is_left_out())
            .map(|s| id_of(s.value()))
            .collect();
        let on = |screen: &Value, wanted: &dyn Fn(&str) -> bool| {
            labels.iter().any(|(page, app)| {
                let holds = |p: &Page| p.map.get(key::ID) == Some(*page);
                wanted(app)
                    && placed
                        .iter()
                        .any(|p| holds(p) && p.screens.contains(screen))
            })
        };
        let of = |wanted: &dyn Fn(&str) -> bool| -> Vec<String> {
            let ids = built.iter().filter(|screen| on(screen, wanted));
            ids.map(|id| js::to_string(Some(id))).collect()
        };
        let mut apps: Vec<(String, Vec<String>)> = Vec::new();
        for (_, name) in &labels {
            if !apps.iter().any(|(known, _)| known == name) {
                apps.push((name.clone(), of(&|app| app == name)));
            }
        }
        let labelled = of(&|_| true);
        let all = built.iter().map(|id| js::to_string(Some(id)));
        Ok(Apps {
            manifest: places.design(in_design::MANIFEST),
            apps,
            without: all.filter(|id| !labelled.contains(id)).collect(),
        })
    }

    /// The screens of the app `name`; an error when no page names it, or none of its screens is built.
    pub fn screens_of(&self, name: &str) -> Result<&[String], DfwError> {
        let name = name.trim();
        if let Some((_, screens)) = self.apps.iter().find(|(app, _)| app == name) {
            if screens.is_empty() {
                return Err(DfwError::new(format!(
                    "The app {name:?} has no screen: its pages in {} hold none that is built.",
                    self.manifest
                )));
            }
            return Ok(screens);
        }
        let known: Vec<String> = self
            .apps
            .iter()
            .map(|(app, _)| format!("{app:?}"))
            .collect();
        let known = if known.is_empty() {
            format!(
                "No page names an app; a page in {} gets one with \"{}\": \"<name>\"",
                self.manifest,
                key::APP
            )
        } else {
            format!("Apps: {}", known.join(", "))
        };
        Err(DfwError::new(format!(
            "No app {name:?} in the design. {known}."
        )))
    }
}

/// The canvas pages, Design System first.
pub fn studio_pages(manifest: &Value) -> Vec<Value> {
    let screens = screens_of(manifest);
    let by_id: Vec<Value> = screens.iter().map(|s| id_of(s)).collect();
    let mut pages = Pages {
        by_id: &by_id,
        pages: Vec::new(),
        assigned: Vec::new(),
    };
    let system_extra = place_declared_pages(manifest, &mut pages);
    place_by_screen_page(&screens, &mut pages);
    place_unassigned(&screens, &mut pages);
    let flow_screens = flow_screens(manifest, &by_id);
    page_list(system_extra, flow_screens, pages.pages)
}

/// The pages of `manifest.pages` with their screens (listed or referenced from sections), in
/// their order. Returns the description and notes declared for the Design System page.
fn place_declared_pages(manifest: &Value, pages: &mut Pages<'_>) -> Map<String, Value> {
    let mut system_extra = Map::new();
    let declared = manifest
        .get(key::PAGES)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for p in &declared {
        if !js::truthy(Some(p)) || !js::truthy(p.get(key::ID)) {
            continue;
        }
        let pid = p.get(key::ID).cloned().unwrap_or(Value::Null);
        if pid == json!(page::SYSTEM) {
            for key in [key::DESCRIPTION, key::NOTES] {
                if let Some(v) = p.get(key) {
                    system_extra.insert(key.into(), v.clone());
                }
            }
            continue;
        }
        let page = pages.ensure(&pid, p.get(key::TITLE));
        for key in [key::DESCRIPTION, key::NOTES, key::SECTIONS] {
            if let Some(v) = p.get(key).filter(|v| js::truthy(Some(v))) {
                pages.pages[page].map.insert(key.into(), v.clone());
            }
        }
        for sid in manifest::items(p.get(key::SCREENS)).iter() {
            pages.add(page, sid);
        }
        // Screens referenced only from sections ("id" or "id/variant") belong to the page too.
        for sec in manifest::items(p.get(key::SECTIONS)).iter() {
            for r in manifest::items(sec.get(key::SCREENS)).iter() {
                let text = js::to_string(Some(r));
                let id = json!(text.split('/').next().unwrap_or_default());
                pages.add(page, &id);
            }
        }
    }
    system_extra
}

/// Screens that name their page with `screen.page` (never the Design System page).
fn place_by_screen_page(screens: &[&Value], pages: &mut Pages<'_>) {
    for s in screens {
        if let Some(page_id) = s
            .get(key::PAGE)
            .filter(|p| js::truthy(Some(p)) && **p != json!(page::SYSTEM))
        {
            let page = pages.ensure(page_id, Some(page_id));
            pages.add(page, &id_of(s));
        }
    }
}

/// The screens on no page yet: to "Screens", ids starting with "_" to "Explorations". An
/// empty "Screens" page when there would be no page at all.
fn place_unassigned(screens: &[&Value], pages: &mut Pages<'_>) {
    let starts_with_underscore = |s: &Value| {
        s.get(key::ID)
            .and_then(Value::as_str)
            .is_some_and(|id| id.starts_with('_'))
    };
    let rest: Vec<&Value> = screens
        .iter()
        .copied()
        .filter(|s| !pages.assigned.contains(&id_of(s)))
        .collect();
    let main: Vec<&Value> = rest
        .iter()
        .copied()
        .filter(|s| !starts_with_underscore(s))
        .collect();
    let explore: Vec<&Value> = rest
        .iter()
        .copied()
        .filter(|s| starts_with_underscore(s))
        .collect();
    if !main.is_empty() || pages.pages.is_empty() {
        for s in &main {
            let page = pages.ensure(&json!(page::SCREENS), Some(&json!("Screens")));
            pages.add(page, &id_of(s));
        }
    }
    if pages.pages.is_empty() && main.is_empty() && explore.is_empty() {
        pages.ensure(&json!(page::SCREENS), Some(&json!("Screens")));
    }
    for s in &explore {
        let page = pages.ensure(&json!(page::EXPLORATIONS), Some(&json!("Explorations")));
        pages.add(page, &id_of(s));
    }
}

/// The screens of the Flow page: the known ones named by `manifest.flows` (`from`, then `to`),
/// each once, then the public screens without a link. None when the design has no link at all.
fn flow_screens(manifest: &Value, by_id: &[Value]) -> Vec<Value> {
    let flows = manifest::items(manifest.get(key::FLOWS));
    let broken = manifest::items(manifest.get(field::BROKEN_LINKS));
    let mut flow_screens: Vec<Value> = Vec::new();
    for e in flows.iter() {
        for key in [key::FROM, key::TO] {
            let id = e.get(key).cloned().unwrap_or(Value::Null);
            if !flow_screens.contains(&id) {
                flow_screens.push(id);
            }
        }
    }
    flow_screens.retain(|id| by_id.contains(id));
    if flow_screens.is_empty() && broken.is_empty() {
        return flow_screens;
    }
    for id in by_id {
        let public = id.as_str().is_some_and(|id| !links::private(id));
        if public && !flow_screens.contains(id) {
            flow_screens.push(id.clone());
        }
    }
    flow_screens
}

/// The pages in the order shown: Design System, Flow (when screens have links), the others.
fn page_list(
    system_extra: Map<String, Value>,
    flow_screens: Vec<Value>,
    pages: Vec<Page>,
) -> Vec<Value> {
    let mut system = Map::new();
    system.insert(key::ID.into(), json!(page::SYSTEM));
    system.insert(key::TITLE.into(), json!("Design System"));
    system.insert(field::SYSTEM.into(), json!(true));
    system.insert(key::SCREENS.into(), json!([]));
    for (k, v) in system_extra {
        system.insert(k, v);
    }
    let mut out = vec![Value::Object(system)];
    if !flow_screens.is_empty() {
        out.push(json!({
            (key::ID): page::FLOW,
            (key::TITLE): "Flow",
            (field::FLOW): true,
            (key::DESCRIPTION): "How the screens lead to each other, from left to right. A line is a link (data-dfw-goto on any element, in a screen or in a component master, or a link to another design file) and carries the text of its control.",
            (key::SCREENS): flow_screens,
        }));
    }
    for Page { mut map, screens } in pages {
        map.insert(key::SCREENS.into(), Value::Array(screens));
        out.push(Value::Object(map));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{screen_page, HTML_FILE};
    use crate::core::paths::file;
    use crate::core::util::test_dir;
    use crate::design::compose::load_components;

    /// A screen of the manifest kept for a direction exploration.
    const EXPLORATION: &str = "_dir";

    fn ids(pages: &[Value]) -> Vec<&str> {
        pages.iter().map(|p| p[key::ID].as_str().unwrap()).collect()
    }

    /// The screens of an app are those the Studio places on its pages.
    #[test]
    fn the_screens_of_an_app() {
        const LOGIN: &str = "login";
        const USERS: &str = "users";
        const USER: &str = "users/one";
        const ADMIN: &str = "admin";
        const PHONE: &str = "Phone app";
        const ABOUT: &str = "about";
        const OWN: &str = "own";
        const OLD: &str = "old";
        let mut manifest = json!({
            "screens": [
                { "id": USER, "page": OWN }, { "id": LOGIN }, { "id": USERS }, { "id": ABOUT },
                { "id": OLD, "archived": true }, { "id": EXPLORATION },
            ],
            "pages": [
                { "id": OWN, "app": format!(" {ADMIN} "), "screens": [USERS, OLD, EXPLORATION] },
                { "id": "p", "app": PHONE, "sections": [{ "screens": [format!("{LOGIN}/b")] }] },
                { "id": "start", "app": ADMIN, "screens": [LOGIN, "gone"] },
                { "id": "info", "screens": [ABOUT] },
                { "id": "later", "app": "tv" },
            ],
        });
        let apps = Apps::read(&Places::default(), &manifest).unwrap();
        assert_eq!(apps.screens_of(ADMIN).unwrap(), [USER, LOGIN, USERS]);
        assert_eq!(apps.screens_of(&format!("{PHONE} ")).unwrap(), [LOGIN]);
        assert_eq!(apps.without, [ABOUT]);
        let refused = |name: &str| apps.screens_of(name).unwrap_err().message().to_string();
        assert!(refused("tv").contains("no screen"));
        assert!(refused("Admin").ends_with(r#"Apps: "admin", "Phone app", "tv"."#));
        for bad in [json!(1), json!(null), json!("  "), json!([ADMIN])] {
            manifest[key::PAGES][3][key::APP] = bad;
            let err = Apps::read(&Places::default(), &manifest).err().unwrap();
            assert!(
                err.message().contains(r#""pages.3.app""#),
                "{}",
                err.message()
            );
        }
        let none =
            Apps::read(&Places::default(), &json!({ "screens": [{ "id": ABOUT }] })).unwrap();
        assert_eq!(none.without, [ABOUT]);
        assert!(none
            .screens_of(ADMIN)
            .unwrap_err()
            .message()
            .contains("No page names an app"));
    }

    /// studio pages: system first, declared pages, Screens + Explorations fallback
    #[test]
    fn studio_pages_system_first_declared_pages_and_fallbacks() {
        let screens = json!([{ "id": "a", "variants": [] }, { "id": "b", "page": page::FLOW, "variants": [] }, { "id": EXPLORATION, "variants": [] }, { "id": "c", "variants": [] }]);
        let p1 = studio_pages(&json!({ "screens": screens }));
        let pairs: Vec<(Value, Value)> = p1
            .iter()
            .map(|p| (p[key::ID].clone(), p[key::SCREENS].clone()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (json!(page::SYSTEM), json!([])),
                (json!(page::FLOW), json!(["b"])),
                (json!(page::SCREENS), json!(["a", "c"])),
                (json!(page::EXPLORATIONS), json!([EXPLORATION]))
            ]
        );
        /// A page the manifest declares, and its title.
        const MAIN: &str = "main";
        const MAIN_TITLE: &str = "Main";
        let p2 = studio_pages(
            &json!({ "screens": screens, "pages": [{ "id": MAIN, "title": MAIN_TITLE, "screens": ["c", "a"] }] }),
        );
        let triples: Vec<Value> = p2
            .iter()
            .map(|p| json!([p[key::ID], p[key::TITLE], p[key::SCREENS]]))
            .collect();
        assert_eq!(
            triples,
            vec![
                json!([page::SYSTEM, "Design System", []]),
                json!([MAIN, MAIN_TITLE, ["c", "a"]]),
                json!([page::FLOW, page::FLOW, ["b"]]),
                json!([page::EXPLORATIONS, "Explorations", [EXPLORATION]])
            ]
        );
        assert_eq!(
            ids(&studio_pages(&json!({ "screens": [] }))),
            [page::SYSTEM, page::SCREENS]
        );
        // Page metadata and section-only screen refs ("id/variant") pass through.
        let notes = json!([{ "title": "Frame", "items": ["Rail 72"] }]);
        let sections = json!([{ "kind": "states", "screens": ["c/x"], "states": ["empty"] }]);
        /// The description of a declared page.
        const DESCRIPTION: &str = "Desc";
        let p3 = studio_pages(
            &json!({ "screens": screens, "pages": [{ "id": page::SYSTEM, "notes": notes }, { "id": "m", "title": "M", "description": DESCRIPTION, "notes": notes, "sections": sections }] }),
        );
        assert_eq!(p3[0][key::NOTES], notes, "system page notes");
        assert_eq!(p3[1][key::DESCRIPTION], DESCRIPTION);
        assert_eq!(p3[1][key::SECTIONS], sections);
        assert_eq!(
            p3[1][key::SCREENS],
            json!(["c"]),
            "screen referenced only from a section belongs to the page"
        );
        // The key order of a page.
        let keys: Vec<&String> = p3[1].as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                key::ID,
                key::TITLE,
                key::SCREENS,
                key::DESCRIPTION,
                key::NOTES,
                key::SECTIONS
            ]
        );
    }

    /// studio: screen flows from data-dfw-goto and links; Flow page only when there are links
    #[test]
    fn screen_flows_from_goto_and_links() {
        /// A list screen that links to a detail screen, which goes back to it.
        const LIST: &str = "list";
        const DETAIL: &str = "detail";
        let page_file = |id: &str| rel::join(file::SCREENS, &screen_page(id));
        let (list, detail) = (page_file(LIST), page_file(DETAIL));
        let mut m = json!({ "screens": [{ "id": LIST, "variants": [{ "id": "a", "file": list }] }, { "id": DETAIL, "variants": [{ "id": "a", "file": detail }] }, { "id": "old", "archived": true, "variants": [] }, { "id": EXPLORATION, "variants": [{ "id": "a", "file": page_file(EXPLORATION) }] }] });
        let files: HashMap<String, String> = [
            (list, format!(r#"<a href="../{DETAIL}/{HTML_FILE}">Open <b>drill</b></a><a href="https://example.com/x.html">ext</a><a href="../{DETAIL}/{HTML_FILE}">Again</a><a data-dfw-goto="{LIST}">Self</a>"#)),
            (detail, format!(r#"<button data-dfw-goto="{LIST}">Back to list</button><button data-dfw-goto="nope">x</button><a data-dfw-goto="old">Archived</a><a data-dfw-goto="{EXPLORATION}">Exploration</a>"#)),
            (page_file(EXPLORATION), format!(r#"<a data-dfw-goto="{LIST}">From an exploration</a>"#)),
        ]
        .into_iter()
        .collect();
        let root = test_dir("pages-flows");
        let lib = load_components(&root).unwrap();
        let ScreenFlows { flows, broken } = screen_flows(&root, &lib, &m, &files).unwrap();
        let first = "Open drill";
        assert_eq!(
            Value::Array(flows.clone()),
            json!([{ "from": LIST, "to": DETAIL, "label": first, "labels": [first, "Again"] }, { "from": DETAIL, "to": LIST, "label": "Back to list" }])
        );
        // The link to an archived screen or to an exploration is not broken: the screen exists.
        assert_eq!(
            Value::Array(broken.clone()),
            json!([{ "from": DETAIL, "to": "nope", "label": "x" }])
        );
        m[key::FLOWS] = Value::Array(flows);
        assert_eq!(
            ids(&studio_pages(&m)),
            [page::SYSTEM, page::FLOW, page::SCREENS, page::EXPLORATIONS]
        );
        let shown = |m: &Value| {
            let pages = studio_pages(m);
            let flow = pages.iter().find(|p| p.get(field::FLOW).is_some());
            flow.map(|p| p[key::SCREENS].clone())
        };
        assert_eq!(shown(&m), Some(json!([LIST, DETAIL])));
        // A public screen without a link comes last; a broken link alone makes the page too.
        let screens = m[key::SCREENS].as_array_mut().unwrap();
        let alone = "alone";
        screens.insert(0, json!({ "id": alone, "variants": [] }));
        assert_eq!(shown(&m), Some(json!([LIST, DETAIL, alone])));
        m[key::FLOWS] = json!([]);
        assert_eq!(shown(&m), None);
        m[field::BROKEN_LINKS] = Value::Array(broken);
        assert_eq!(shown(&m), Some(json!([alone, LIST, DETAIL])));
    }

    /// A design built as the docs ask: every link on an instance or inside a master.
    #[test]
    fn flows_follow_links_on_instances_and_inside_masters() {
        const SHOP: &str = "shop";
        const ITEM: &str = "item";
        const CART: &str = "cart";
        let root = test_dir("pages-flows-masters");
        let dir = root.join(rel::COMPONENTS);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("card.html"), format!("<dfw-component name=\"card\" props=\"name\"><template><a href=\"#\" data-dfw-goto=\"{ITEM}\">{{{{name}}}}</a></template></dfw-component>")).unwrap();
        std::fs::write(dir.join("button.html"), "<dfw-component name=\"button\"><template><button type=\"button\"><dfw-slot></dfw-slot></button></template></dfw-component>").unwrap();
        let lib = load_components(&root).unwrap();
        let page_file = |id: &str| rel::join(file::SCREENS, &screen_page(id));
        let screens: Vec<Value> = [SHOP, ITEM, CART]
            .iter()
            .map(|id| json!({ "id": id, "variants": [{ "id": "a", "file": page_file(id) }] }))
            .collect();
        let m = json!({ "screens": screens });
        let files: HashMap<String, String> = [
            (
                page_file(SHOP),
                "<dfw-use c=\"card\" name=\"Oolong\"></dfw-use>".to_string(),
            ),
            (
                page_file(ITEM),
                format!("<dfw-use c=\"button\" data-dfw-goto=\"{CART}\">Add to cart</dfw-use>"),
            ),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            Value::Array(screen_flows(&root, &lib, &m, &files).unwrap().flows),
            json!([{ "from": SHOP, "to": ITEM, "label": "Oolong" }, { "from": ITEM, "to": CART, "label": "Add to cart" }])
        );
    }
}
