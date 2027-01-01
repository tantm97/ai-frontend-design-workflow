//! The links between screens: the one reader of `data-dfw-goto` and `href` in a design file, for
//! the Studio's Flow page ([`crate::design::pages::screen_flows`]) and the lint's reachability and
//! unknown-target findings (`design::lint::flow`).
//!
//! Links are read from the page as the Studio shows it: every `<dfw-use>` is composed first, so a
//! `data-dfw-goto` written on an instance (copied to its root) and every link inside a master or a
//! slot count. The rules are the ones Present mode and the Interact tool follow on a click
//! (`prototypeClick` in `core/studio/overlay/events.js`):
//! - an element with `data-dfw-goto="screen[/variant]"` goes to that screen; an empty value goes
//!   nowhere (and its `href` is not followed);
//! - otherwise an `<a href>` to another design file goes to the screen with that file.
//!
//! Tags inside comments, quoted attributes and raw text do not count (the tokenizer, D1).

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{file, rel, resolve_inside, Project};
use crate::design::compose::{
    attr, attrs_of, compose_html, design_base_for, use_name, ComposeOptions, Library, USE_TAG,
};
use crate::design::html::{self, element_at, Tag, Token, Tokenizer};
use crate::design::manifest::{self, key, Variant};

// The pattern of this file, compiled once: the Studio reads the flows on every manifest request.
// One that did not compile would be a typo the tests catch; callers then take their "no match"
// path.
static EXTERNAL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)^[a-z]+:|^/").ok());

/// The longest label of a link, in UTF-16 units (what the Flow page prints on an arrow).
const LABEL_UNITS: usize = 40;

/// Where a link goes, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `data-dfw-goto`: the screen id (the part before `/`) and the value as written.
    Goto { screen: String, written: String },
    /// `href` of an `<a>` to a design file: the file relative to `design/` and the value as written.
    Href { file: String, written: String },
}

/// One link of a design file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub target: Target,
    /// The text of the control (or what names it), tags as spaces, at most [`LABEL_UNITS`] UTF-16 units.
    pub label: String,
    /// The byte offset in the file of the tag, or of the `<dfw-use>` the link comes from.
    pub at: usize,
    /// The master of that `<dfw-use>`, when the link comes from one.
    pub component: Option<String>,
}

/// A link of a screen's file and the screen it reaches.
#[derive(Debug, Clone)]
pub struct ScreenLink {
    /// The screen whose file holds the link.
    pub from: String,
    /// The file, relative to `design/`.
    pub file: String,
    pub link: Link,
    /// The screen of the manifest the link names (archived ones included); `None` when it names
    /// none.
    pub to: Option<String>,
    /// The screen of the arrow this link draws on the Flow page and counts for reachability:
    /// [`ScreenLink::to`] when it is another screen and neither end is archived or private (an
    /// id that starts with `_`, an exploration).
    pub arrow: Option<String>,
}

impl ScreenLink {
    /// The target as written, when the link should reach a screen and names none: a
    /// `data-dfw-goto`, or an `href` to a file under `screens/`. The lint reports these
    /// (`link-unknown-screen`) and the Flow page names them.
    pub fn unknown_target(&self) -> Option<&str> {
        if self.to.is_some() {
            return None;
        }
        match &self.link.target {
            Target::Goto { written, .. } => Some(written),
            Target::Href { file: f, written } => rel::under(file::SCREENS, f).then_some(written),
        }
    }
}

/// A screen kept for an exploration, outside the product's flow.
pub(crate) fn private(id: &str) -> bool {
    id.starts_with('_')
}

/// The screen id a `data-dfw-goto` value names (`screen[/variant]`).
pub fn goto_screen(goto: &str) -> &str {
    goto.split('/').next().unwrap_or_default()
}

/// The design file an `href` names: the value before `#` or `?`, up to its last `.html`.
fn href_file(href: &str) -> Option<&str> {
    let path = &href[..href.find(['#', '?']).unwrap_or(href.len())];
    path.rfind(".html")
        .filter(|at| *at > 0)
        .map(|at| &path[..at + ".html".len()])
}

/// The design file an `href` of a design file in the folder `dir` (its parts, relative to
/// `design/`) links to, relative to `design/`: `None` for an external or absolute link and for
/// a target that is no `.html` file.
pub fn linked_file(dir: &[&str], href: &str) -> Option<String> {
    let external = EXTERNAL.as_ref()?;
    let href = href_file(href).filter(|h| !external.is_match(h))?;
    let mut parts = dir.to_vec();
    for seg in href.split('/') {
        if seg == ".." {
            parts.pop();
        } else if seg != "." {
            parts.push(seg);
        }
    }
    Some(parts.join("/"))
}

/// The text of a link with tags turned into spaces, as [`shorten`] leaves it.
fn link_label(inner: &str) -> String {
    shorten(&html::decode_entities(&html::text_with_tags_as(inner, " ")))
}

/// A text with its spaces collapsed, at most [`LABEL_UNITS`] UTF-16 units.
fn shorten(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if js::is_space(c) {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    let mut units = 0;
    out.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= LABEL_UNITS
        })
        .collect()
}

/// The text of a control, else what names it: its `aria-label`, its `title`, the `alt` of the
/// image in it (a menu of icons). Play finds the name of a place in the same order.
fn control_label(src: &str, tag: &Tag, inner: &str) -> String {
    let named = |src: &str, tag: &Tag, name: &str| {
        let value = html::attr_value(src, tag.attr(src, name)?);
        Some(shorten(&value)).filter(|l| !l.is_empty())
    };
    let alt = || {
        Tokenizer::new(inner).find_map(|t| match t {
            Token::Open(img) if img.is(inner, "img") => named(inner, &img, "alt"),
            _ => None,
        })
    };
    Some(link_label(inner))
        .filter(|l| !l.is_empty())
        .or_else(|| named(src, tag, "aria-label"))
        .or_else(|| named(src, tag, "title"))
        .or_else(alt)
        .unwrap_or_default()
}

/// The link of one opening tag of `src` (already composed), if it is one.
fn link_of(src: &str, tag: &Tag, dir: &[&str]) -> Option<(Target, String)> {
    let target = match tag.attr(src, attr::GOTO) {
        Some(a) => {
            let written = html::attr_value(src, a);
            let screen = goto_screen(written.trim()).to_string();
            // Present stops at an empty data-dfw-goto too: it goes nowhere.
            if screen.is_empty() {
                return None;
            }
            Target::Goto { screen, written }
        }
        None if tag.is(src, "a") => {
            let written = html::attr_value(src, tag.attr(src, attr::HREF)?);
            let file = linked_file(dir, &written)?;
            Target::Href { file, written }
        }
        None => return None,
    };
    let inner = element_at(src, tag.range.start)
        .filter(|el| !el.unclosed)
        .map_or("", |el| &src[el.inner]);
    Some((target, control_label(src, tag, inner)))
}

/// The `<dfw-use>` a composed page part comes from.
struct Instance<'a> {
    /// Its offset in the file.
    at: usize,
    /// The master it names.
    name: &'a str,
    /// It carries its own `data-dfw-goto`, which compose copies to the root of the master.
    own_goto: bool,
}

/// The links of the `composed` HTML of `instance`, all at the instance's offset. The link of the
/// root carries the instance's own `data-dfw-goto` when it has one: it comes from the screen, not
/// from the master.
fn instance_links(composed: &str, dir: &[&str], instance: &Instance, out: &mut Vec<Link>) {
    let mut root = true;
    for token in Tokenizer::new(composed) {
        let Token::Open(tag) = token else { continue };
        let own = root && instance.own_goto;
        root = false;
        if let Some((target, label)) = link_of(composed, &tag, dir) {
            out.push(Link {
                target,
                label,
                at: instance.at,
                component: (!own).then(|| instance.name.to_string()),
            });
        }
    }
}

/// Every link of the design file `file` (relative to `design/`) with the HTML `src`, in the
/// order of the page: plain tags as written, each `<dfw-use>` composed with `lib` first.
pub fn links_of(
    root: &Project,
    lib: &Library,
    file: &str,
    src: &str,
) -> Result<Vec<Link>, DfwError> {
    let mut dir: Vec<&str> = file.split('/').collect();
    dir.pop();
    let base = design_base_for(&root.places, &root.design(file));
    let mut out = Vec::new();
    let mut tokens = Tokenizer::new(src);
    while let Some(token) = tokens.next() {
        let Token::Open(tag) = token else { continue };
        if !tag.is(src, USE_TAG) {
            if let Some((target, label)) = link_of(src, &tag, &dir) {
                out.push(Link {
                    target,
                    label,
                    at: tag.range.start,
                    component: None,
                });
            }
            continue;
        }
        // An instance without its end tag is left as written by compose: read on as plain tags.
        let Some(el) = element_at(src, tag.range.start).filter(|el| !el.unclosed) else {
            continue;
        };
        let composed = compose_html(
            root,
            &src[el.range.clone()],
            ComposeOptions {
                lib: Some(lib),
                design_base: Some(&base),
                prop_values: false,
            },
        )?;
        let attrs = attrs_of(src, &tag.attrs);
        let instance = Instance {
            at: tag.range.start,
            name: use_name(&attrs).unwrap_or_default(),
            own_goto: attrs.get(attr::GOTO).is_some(),
        };
        instance_links(&composed.html, &dir, &instance, &mut out);
        tokens.seek(el.range.end);
    }
    Ok(out)
}

/// The HTML of every variant file of `manifest`'s screens that exists inside `design`, by its
/// path relative to `design/`.
pub fn variant_files(design: &Path, manifest: &Value) -> Result<HashMap<String, String>, DfwError> {
    let mut files = HashMap::new();
    for s in manifest::items(manifest.get(key::SCREENS)).iter() {
        for v in manifest::items(s.get(key::VARIANTS)).iter() {
            let Some(file) = v
                .get(key::FILE)
                .and_then(Value::as_str)
                .filter(|f| !f.is_empty())
            else {
                continue;
            };
            if files.contains_key(file) {
                continue;
            }
            // design.json is user input: a file outside design/ is not read (rule 5).
            let Ok(abs) = resolve_inside(design, file) else {
                continue;
            };
            if abs.is_file() {
                files.insert(file.to_string(), js::read_text(&abs)?);
            }
        }
    }
    Ok(files)
}

/// Every link in the files of the screens of `manifest` that are not archived, with the screen
/// each reaches (any screen of the manifest, archived ones included). `files` maps a file
/// relative to `design/` to its HTML ([`variant_files`]).
pub fn screen_links(
    root: &Project,
    lib: &Library,
    manifest: &Value,
    files: &HashMap<String, String>,
) -> Result<Vec<ScreenLink>, DfwError> {
    let screens = manifest::items(manifest.get(key::SCREENS));
    let id_of = |s: &Value| js::to_string(s.get(key::ID));
    let mut by_file: Vec<(&str, String)> = Vec::new();
    for s in screens.iter() {
        for v in manifest::items(s.get(key::VARIANTS)).iter() {
            if let Some(file) = v.get(key::FILE).and_then(Value::as_str) {
                by_file.push((file, id_of(s)));
            }
        }
    }
    let find = |id: &str| {
        screens
            .iter()
            .find(|s| s.get(key::ID).and_then(Value::as_str) == Some(id))
    };
    let known = |id: &str| find(id).is_some();
    let listed = |id: &str| find(id).is_some_and(|s| !js::truthy(s.get(key::ARCHIVED)));
    let mut out = Vec::new();
    for s in screens.iter() {
        if !js::truthy(s.get(key::ID)) || js::truthy(s.get(key::ARCHIVED)) {
            continue;
        }
        let from = id_of(s);
        let mut read: Vec<&str> = Vec::new();
        for v in manifest::items(s.get(key::VARIANTS)).iter() {
            let Some(file) = v.get(key::FILE).and_then(Value::as_str) else {
                continue;
            };
            // An idea that was set aside leads nowhere: nobody builds it.
            if Variant(v).is_set_aside() {
                continue;
            }
            // Two variants of one file are one page.
            if read.contains(&file) {
                continue;
            }
            read.push(file);
            let Some(src) = files.get(file).filter(|h| !h.is_empty()) else {
                continue;
            };
            for link in links_of(root, lib, file, src)? {
                let to = match &link.target {
                    Target::Goto { screen, .. } => known(screen).then(|| screen.clone()),
                    Target::Href { file, .. } => by_file
                        .iter()
                        .find(|(f, _)| f == file)
                        .map(|(_, id)| id.clone()),
                };
                let arrow = to
                    .clone()
                    .filter(|to| *to != from && !private(&from) && !private(to) && listed(to));
                out.push(ScreenLink {
                    from: from.clone(),
                    file: file.to_string(),
                    link,
                    to,
                    arrow,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::HTML_FILE;
    use crate::core::paths::file;
    use crate::core::util::test_dir;
    use crate::design::compose::load_components;
    use std::fs;

    /// The screen the links go to.
    const TO: &str = "to";
    /// A master whose root goes to [`TO`], and one that nests it.
    const CARD: &str = "<dfw-component name=\"card\" props=\"name\"><template><a class=\"card\" href=\"#\" data-dfw-goto=\"to\"><b>{{name}}</b> <dfw-slot></dfw-slot></a></template></dfw-component>";
    const GRID: &str = "<dfw-component name=\"grid\"><template><div class=\"grid\"><dfw-use c=\"card\" name=\"Inner\"></dfw-use><dfw-slot></dfw-slot></div></template></dfw-component>";
    const BUTTON: &str = "<dfw-component name=\"button\"><template><button class=\"btn\" type=\"button\"><dfw-slot></dfw-slot></button></template></dfw-component>";

    /// A project with the masters `card`, `grid` and `button`.
    fn project() -> (crate::core::test_dir::TestDir, Library) {
        let root = test_dir("links");
        let dir = root.join(rel::COMPONENTS);
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in [("card", CARD), ("grid", GRID), ("button", BUTTON)] {
            fs::write(dir.join(format!("{name}.html")), text).unwrap();
        }
        let lib = load_components(&root).unwrap();
        (root, lib)
    }

    /// The file of a screen, relative to `design/`.
    fn page_file(id: &str) -> String {
        [file::SCREENS, id, HTML_FILE].join("/")
    }

    /// The links of `src` as `(target as written, label, the master the link comes from)`.
    fn read(src: &str) -> Vec<(String, String, Option<String>)> {
        let (root, lib) = project();
        links_of(&root, &lib, &page_file("from"), src)
            .unwrap()
            .into_iter()
            .map(|l| {
                let written = match l.target {
                    Target::Goto { written, .. } | Target::Href { written, .. } => written,
                };
                (written, l.label, l.component)
            })
            .collect()
    }

    fn plain(target: &str, label: &str) -> (String, String, Option<String>) {
        (target.to_string(), label.to_string(), None)
    }

    fn via(target: &str, label: &str, c: &str) -> (String, String, Option<String>) {
        (target.to_string(), label.to_string(), Some(c.to_string()))
    }

    #[test]
    fn plain_links_and_buttons_are_read() {
        let html = format!("<a href=\"../{TO}/{HTML_FILE}\">Open <b>drill</b></a><button data-dfw-goto=\"{TO}/b\">Next</button><div data-dfw-goto=\"{TO}\">Tile</div><a href=\"https://example.com/x.html\">ext</a><button href=\"../{TO}/{HTML_FILE}\">not a link</button>");
        assert_eq!(
            read(&html),
            [
                plain(&format!("../{TO}/{HTML_FILE}"), "Open drill"),
                plain(&format!("{TO}/b"), "Next"),
                plain(TO, "Tile"),
            ]
        );
    }

    #[test]
    fn an_idea_that_was_set_aside_leads_nowhere() {
        const FROM: &str = "from";
        const ASIDE: &str = "screens/from/aside.html";
        let (root, lib) = project();
        let link = format!("<a data-dfw-goto=\"{TO}\">Go</a>");
        let files = HashMap::from([(ASIDE.to_string(), link)]);
        let arrows = |status: &str| {
            let manifest = serde_json::json!({ (key::SCREENS): [
                { (key::ID): FROM, (key::VARIANTS): [{ (key::ID): "x", (key::FILE): ASIDE, (key::IDEA): { (manifest::idea::STATUS): status } }] },
                { (key::ID): TO, (key::VARIANTS): [] }] });
            screen_links(&root, &lib, &manifest, &files).unwrap().len()
        };
        assert_eq!(arrows(manifest::idea::CHOSEN), 1);
        assert_eq!(arrows(manifest::idea::SET_ASIDE), 0);
    }

    #[test]
    fn a_goto_on_an_instance_counts_at_the_instance() {
        let html = format!(
            "<p>x</p>\n<dfw-use c=\"button\" data-dfw-goto=\"{TO}\">Go <!-- y --></dfw-use>"
        );
        let (root, lib) = project();
        let found = links_of(&root, &lib, &page_file("from"), &html).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].at, html.find("<dfw-use").unwrap());
        assert_eq!(found[0].label, "Go");
        assert_eq!(
            read(&html),
            [plain(TO, "Go")],
            "the goto is the screen's own"
        );
    }

    #[test]
    fn a_goto_inside_a_master_counts_with_the_slot_content() {
        let html = "<dfw-use c=\"card\" name=\"Oolong\">from 12</dfw-use>";
        assert_eq!(read(html), [via(TO, "Oolong from 12", "card")]);
        // Links in a slot count too.
        let html =
            format!("<dfw-use c=\"button\"><a href=\"../{TO}/{HTML_FILE}\">In slot</a></dfw-use>");
        assert_eq!(
            read(&html),
            [via(&format!("../{TO}/{HTML_FILE}"), "In slot", "button")]
        );
    }

    #[test]
    fn nested_masters_are_composed_all_the_way() {
        /// The master that nests a card in its template.
        const OUTER: &str = "grid";
        assert_eq!(
            read(&format!(
                "<dfw-use c=\"{OUTER}\"><dfw-use c=\"card\" name=\"Slot\"></dfw-use></dfw-use>"
            )),
            [via(TO, "Inner", OUTER), via(TO, "Slot", OUTER)]
        );
    }

    #[test]
    fn a_goto_in_a_comment_or_an_unknown_master_is_handled_like_the_page() {
        assert!(read(&format!(
            "<!-- <a data-dfw-goto=\"{TO}\">old</a> <dfw-use c=\"card\"></dfw-use> -->"
        ))
        .is_empty());
        // An unknown master keeps its content, which still links.
        assert_eq!(
            read(&format!(
                "<dfw-use c=\"ghost\"><a data-dfw-goto=\"{TO}\">Kept</a></dfw-use>"
            )),
            [via(TO, "Kept", "ghost")]
        );
        // An empty goto goes nowhere, and its href is not followed (Present does the same).
        assert!(read(&format!(
            "<a data-dfw-goto=\"\" href=\"../{TO}/{HTML_FILE}\">x</a>"
        ))
        .is_empty());
        // An end tag inside a comment does not close the link; a link without one has no label.
        assert_eq!(
            read(&format!("<a data-dfw-goto=\"{TO}\">A <!-- </a> --> B</a>")),
            [plain(TO, "A B")]
        );
        assert_eq!(
            read(&format!("<button data-dfw-goto=\"{TO}\">open")),
            [plain(TO, "")]
        );
    }

    #[test]
    fn single_quotes_line_breaks_and_fragments_are_read() {
        assert_eq!(
            read(&format!("<button data-dfw-goto='{TO}/b'>Next</button>")),
            [plain(&format!("{TO}/b"), "Next")]
        );
        let html = format!("<a\r\n  href=\"../{TO}/{HTML_FILE}?q=1\">CRLF</a>");
        assert_eq!(
            read(&html),
            [plain(&format!("../{TO}/{HTML_FILE}?q=1"), "CRLF")]
        );
        // The quote of the first tag never closes: it is text, and the link after it is read.
        let html = format!("<a title=\"open>x<button data-dfw-goto=\"{TO}\">Real</button>");
        assert_eq!(read(&html), [plain(TO, "Real")]);
    }

    #[test]
    fn a_control_without_text_is_named_by_its_attributes() {
        let html = format!("<a data-dfw-goto=\"{TO}\" aria-label=\"My  orders\" title=\"x\"><svg></svg></a><a data-dfw-goto=\"{TO}\" title=\"Cart\"><i></i></a><a data-dfw-goto=\"{TO}\"><span><img src=\"h.svg\" alt=\"Home\"></span></a><a data-dfw-goto=\"{TO}\" aria-label=\"Read\">Text</a>");
        assert_eq!(
            read(&html),
            [
                plain(TO, "My orders"),
                plain(TO, "Cart"),
                plain(TO, "Home"),
                plain(TO, "Text"),
            ]
        );
    }

    #[test]
    fn labels_collapse_spaces_and_stop_at_forty_units() {
        assert_eq!(link_label("  a <b>b</b>\n\n c  "), "a b c");
        assert_eq!(link_label("Leaf &amp; Kettle"), "Leaf & Kettle");
        assert_eq!(link_label(&"x".repeat(50)).len(), LABEL_UNITS);
    }

    #[test]
    fn href_file_reads_up_to_the_last_html() {
        /// A design file a link names.
        const PAGE: &str = "a.html";
        assert_eq!(href_file("a.html#x"), Some(PAGE));
        assert_eq!(href_file("a.html.bak?x=1.html"), Some(PAGE));
        assert_eq!(href_file(".html"), None);
        assert_eq!(href_file("a.htm"), None);
    }
}
