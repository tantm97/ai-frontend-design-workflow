//! Which files of `design/` a screen consists of: its page, what the page uses, and what all
//! screens share. The one answer, for the status of a screen (`tools::tracking`) and for opening
//! some screens of an approved design (`dfw reopen --screens`).
//!
//! The page is read as the Studio shows it, so a master inside another master or a slot counts.
//! A file counts when the page, a master or a stylesheet loads it; a link to another screen
//! loads nothing. Names are looked up in the list of the design's own files, so a link or a file
//! outside `design/` never counts. What a script loads is not seen.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::fixed_regex;
use crate::core::paths::{file, in_design, percent_decoded, project_paths, rel};
use crate::core::state::OpenPart;
use crate::core::util::{design_files, read_json, sha256, to_json_compact};
use crate::design::compose::{
    attr, compose_html, design_base_for, load_components, ComposeOptions, Library,
};
use crate::design::html::{attr_value, Token, Tokenizer};
use crate::design::manifest::{key, Manifest, Screen};

/// A file a stylesheet names: in `url()` without quotes, or a quoted text (`url("…")`, `@import`,
/// `image-set()`). A text that names no file of the design is dropped later.
static CSS_NAME: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"url\(\s*([^"'()\s]+)\s*\)|"([^"\n]+)"|'([^'\n]+)'"#));

/// Attributes that lead to another page, like `href` on [`LINKS`]: nothing is loaded.
const GOES: [&str; 3] = [attr::GOTO, "action", "formaction"];
/// The elements whose `href` leads to another page.
const LINKS: [&str; 2] = ["a", "area"];
const STYLE_TAG: &str = "style";
const SRCSET: &str = "srcset";
/// The name of the icon an `<svg>` of a composed page was made from.
const ICON: &str = "data-dfw-icon";
const CSS: &str = ".css";
/// How the Studio's address of a design file starts.
const FROM_TOP: &str = "/design/";

/// The files of one screen, relative to `design/`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScreenFiles {
    /// Its page (the approved variant, else every one), what that uses, and the shared files.
    pub files: BTreeSet<String>,
    /// Places the page names where the design has no file.
    absent: BTreeSet<String>,
}

impl ScreenFiles {
    /// Whether the screen would have the file at `path` (relative to `design/`) if it were there.
    pub fn misses(&self, path: &str) -> bool {
        self.absent.contains(path) || is_shared(path)
    }
}

/// Tokens, themes, styles and the head: every screen has them.
fn is_shared(path: &str) -> bool {
    path == in_design::HEAD
        || [file::TOKENS, file::STYLES]
            .iter()
            .any(|dir| rel::under(dir, path))
}

/// A design, read once for all its screens.
pub struct Design {
    root: PathBuf,
    folder: PathBuf,
    manifest: Value,
    lib: Library,
    /// The design's files by their name in small letters: a page can name a file in another
    /// letter case where the disk does not mind.
    names: BTreeMap<String, Vec<String>>,
    shared: BTreeSet<String>,
}

impl Design {
    /// # Errors
    /// When the project has no `design/design.json`, or it has the wrong shape.
    pub fn read(root: &Path) -> Result<Design, DfwError> {
        let p = project_paths(root);
        let manifest = read_json(&p.manifest, Some(Value::Null))?;
        if manifest.is_null() {
            return Err(DfwError::new(format!(
                "No {} here, so there is no screen. Run \"dfw init\" first.",
                rel::MANIFEST
            )));
        }
        Manifest(&manifest).shape_checked()?;
        let mut design = Design {
            root: root.to_path_buf(),
            lib: load_components(root)?,
            folder: p.design,
            manifest,
            names: BTreeMap::new(),
            shared: BTreeSet::new(),
        };
        for path in design_files(&design.folder)? {
            let same = design.names.entry(path.to_lowercase()).or_default();
            same.push(path);
        }
        let all = design.names.values().flatten();
        design.shared = all
            .filter(|path| is_shared(path) && !design.is_generated(path))
            .cloned()
            .collect();
        Ok(design)
    }

    /// The folder of the design.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The screens of the manifest that have an id.
    pub fn screens(&self) -> impl Iterator<Item = (&str, Screen<'_>)> {
        Manifest(&self.manifest)
            .screens()
            .filter_map(|screen| Some((screen.value().get(key::ID)?.as_str()?, screen)))
    }

    /// dfw writes it from files that count themselves: with it, a change of any master would be
    /// a change of every screen.
    fn is_generated(&self, path: &str) -> bool {
        match path {
            in_design::TOKENS_CSS => self.names.contains_key(in_design::TOKENS_JSON),
            in_design::COMPONENTS_CSS => !self.lib.is_empty(),
            _ => false,
        }
    }

    /// The design's file at `path`, as the disk spells it.
    fn named(&self, path: &str) -> Option<&String> {
        let same = self.names.get(&path.to_lowercase())?;
        same.iter().find(|name| *name == path).or(same.first())
    }

    /// The files of `screen`.
    pub fn files_of(&self, screen: Screen) -> Result<ScreenFiles, DfwError> {
        self.files_with(screen, false)
    }

    /// The files of `screen`; `all`: of every variant, also when one is approved.
    fn files_with(&self, screen: Screen, all: bool) -> Result<ScreenFiles, DfwError> {
        let mut reading = Reading {
            design: self,
            found: ScreenFiles {
                files: self.shared.clone(),
                absent: BTreeSet::new(),
            },
        };
        let approved = screen.value().get(key::APPROVED_VARIANT);
        let is_approved =
            |v: &Value| approved.is_some_and(|id| !id.is_null() && v.get(key::ID) == Some(id));
        let marked = screen.variants().any(|v| is_approved(v.value()));
        for variant in screen.variants() {
            if marked && !all && !is_approved(variant.value()) {
                continue;
            }
            if let Some(page) = variant.file().and_then(|file| reading.add("", file)) {
                reading.page(&page)?;
            }
        }
        Ok(reading.found)
    }
}

/// What a reopening for some screens opens.
pub struct Opening {
    pub part: OpenPart,
    /// The masters these screens use, each with the other screens that use it.
    pub masters: Vec<(String, Vec<String>)>,
}

/// Where the files lie that the screens share.
const SHARED_FOLDERS: [&str; 4] = [file::TOKENS, file::STYLES, file::SYSTEM, file::ASSETS];

impl Design {
    /// What to open for the screens `ids`: the files of all their variants, their folder, and what
    /// only they load. `shared`: also what all screens share.
    pub fn opening(&self, ids: &[String], shared: bool) -> Result<Opening, DfwError> {
        let names: Vec<&str> = self.screens().map(|(id, _)| id).collect();
        if let Some(id) = ids.iter().find(|id| !names.contains(&id.as_str())) {
            return Err(DfwError::new(format!(
                "No screen \"{id}\" in {}. Screens: {}.",
                rel::MANIFEST,
                names.join(", ")
            )));
        }
        let is_opened = |id: &str| ids.iter().any(|opened| opened == id);
        let mut own = BTreeSet::new();
        let mut folders = BTreeSet::new();
        let mut others = BTreeMap::new();
        for (id, screen) in self.screens() {
            let found = self.files_with(screen, true)?.files;
            if !is_opened(id) {
                others.insert(id.to_string(), found);
                continue;
            }
            let pages = screen.variants();
            let pages = pages.filter_map(|v| place("", v.file()?));
            folders.extend(pages.map(|page| folder_of(&page).to_string()));
            own.extend(found);
        }
        let in_shared = |path: &str| is_shared(path) || rel::under(file::SYSTEM, path);
        let masters = own
            .iter()
            .map(|path| (rel::design(path), path))
            .filter(|(place, _)| rel::under(rel::COMPONENTS, place))
            .map(|(place, path)| {
                let users = others.iter().filter(|(_, files)| files.contains(path));
                (place, users.map(|(id, _)| id.clone()).collect())
            })
            .collect();
        // A folder with a page of another screen, or the folder of all screens, is not theirs.
        folders.retain(|dir| {
            rel::under(file::SCREENS, dir)
                && !others.values().flatten().any(|path| rel::under(dir, path))
        });
        own.retain(|path| !in_shared(path) && !others.values().any(|files| files.contains(path)));
        let mut files: Vec<String> = own.iter().map(|path| rel::design(path)).collect();
        files.push(rel::MANIFEST.to_string());
        let mut folders: Vec<String> = folders.iter().map(|dir| rel::design(dir)).collect();
        if shared {
            files.extend([rel::PRODUCT_DOC, rel::DESIGN_DOC].map(String::from));
            folders.extend(SHARED_FOLDERS.map(rel::design));
        }
        Ok(Opening {
            part: OpenPart {
                screens: ids.to_vec(),
                shared,
                files,
                folders,
                manifest: self.manifest_without(ids),
            },
            masters,
        })
    }

    /// The hash of the manifest without the entries of the screens `ids`.
    pub fn manifest_without(&self, ids: &[String]) -> String {
        let mut rest = self.manifest.clone();
        if let Some(Value::Array(screens)) = rest.get_mut(key::SCREENS) {
            screens.retain(|screen| {
                let id = screen.get(key::ID).and_then(Value::as_str);
                !id.is_some_and(|id| ids.iter().any(|opened| opened == id))
            });
        }
        sha256(to_json_compact(&rest).as_bytes())
    }
}

/// Collects the files of one screen.
struct Reading<'a> {
    design: &'a Design,
    found: ScreenFiles,
}

impl Reading<'_> {
    /// Take the file `written` in a file of the folder `dir`; its path, whether it is new or not.
    fn add(&mut self, dir: &str, written: &str) -> Option<String> {
        let place = place(dir, written)?;
        let Some(path) = self.design.named(&place) else {
            self.found.absent.insert(place);
            return None;
        };
        if self.design.is_generated(path) {
            return None;
        }
        self.found.files.insert(path.clone());
        Some(path.clone())
    }

    /// Take what a page loads, and every master and icon in it.
    fn page(&mut self, page: &str) -> Result<(), DfwError> {
        let design = self.design;
        let html = js::read_text(&design.folder.join(page))?;
        let base = design_base_for(&rel::design(page));
        let options = ComposeOptions {
            lib: Some(&design.lib),
            design_base: Some(&base),
            prop_values: false,
        };
        let composed = compose_html(&design.root, &html, options)?;
        let mut styles = BTreeSet::new();
        let used = composed.instances.iter().map(|i| i.component.as_deref());
        for name in used.flatten().collect::<BTreeSet<_>>() {
            if let Some(master) = design.lib.get(Some(name)) {
                self.add(
                    "",
                    rel::inside(rel::DESIGN, &master.file).unwrap_or_default(),
                );
                styles.insert(master.styles.as_str());
            }
        }
        // They are read as part of `design/system/components.css`.
        for css in styles {
            self.names(file::SYSTEM, css_names(css))?;
        }
        self.names(folder_of(page), page_names(&composed.html))
    }

    /// Take the files `names` stand for, and what the stylesheets among them load.
    fn names(&mut self, dir: &str, names: Vec<String>) -> Result<(), DfwError> {
        let mut open: Vec<(String, String)> =
            names.into_iter().map(|n| (dir.to_string(), n)).collect();
        let mut read = BTreeSet::new();
        while let Some((dir, name)) = open.pop() {
            let sheet = self
                .add(&dir, &name)
                .filter(|path| path.to_lowercase().ends_with(CSS));
            let Some(sheet) = sheet.filter(|sheet| read.insert(sheet.clone())) else {
                continue;
            };
            let css = fs::read(self.design.folder.join(&sheet))?;
            let names = css_names(&String::from_utf8_lossy(&css));
            let dir = folder_of(&sheet);
            open.extend(names.into_iter().map(|n| (dir.to_string(), n)));
        }
        Ok(())
    }
}

/// The folder of a file, relative to `design/`.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The place `written` in a file of the folder `dir` stands for, relative to `design/`; `None`
/// when it is outside.
fn place(dir: &str, written: &str) -> Option<String> {
    let written = written.trim();
    let path = percent_decoded(&written[..written.find(['#', '?']).unwrap_or(written.len())]);
    let (dir, path) = match path.strip_prefix(FROM_TOP) {
        Some(path) => ("", path),
        None if path.starts_with('/') => return None,
        None => (dir, path.as_str()),
    };
    if path.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// What a stylesheet may name.
fn css_names(css: &str) -> Vec<String> {
    CSS_NAME
        .captures_iter(css)
        .filter_map(|found| found.iter().skip(1).flatten().next())
        .map(|name| name.as_str().to_string())
        .collect()
}

/// What a composed page may load: the value of every attribute that does not lead elsewhere, and
/// its styles. An icon is part of the page itself, under its name.
fn page_names(html: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_style = false;
    for token in Tokenizer::new(html) {
        let tag = match token {
            Token::Open(tag) => tag,
            Token::RawText(text) if in_style => {
                names.extend(css_names(&html[text]));
                continue;
            }
            _ => continue,
        };
        in_style = tag.is(html, STYLE_TAG);
        let is_link = LINKS.iter().any(|name| tag.is(html, name));
        for a in &tag.attrs {
            let name = html[a.name.clone()].to_ascii_lowercase();
            let value = attr_value(html, a);
            match name.as_str() {
                name if GOES.contains(&name) || (is_link && name == attr::HREF) => {}
                attr::STYLE => names.extend(css_names(&value)),
                ICON | attr::MISSING_ICON => {
                    let icon = file::icon(&value);
                    names.push(format!("{FROM_TOP}{}/{}/{icon}", file::SYSTEM, file::ICONS));
                }
                // A master that is gone: its file has its name, as `dfw build` expects it.
                attr::MISSING_COMPONENT => {
                    let master = rel::master(&value);
                    let master = rel::inside(rel::DESIGN, &master).unwrap_or_default();
                    names.push(format!("{FROM_TOP}{master}"));
                }
                SRCSET => {
                    let parts = value.split([',', ' ', '\n', '\t']);
                    names.extend(parts.map(str::to_string));
                }
                _ => names.push(value),
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::{
        screen_page, variant_page, BUTTON_MASTER, DARK_THEME, LOGO_MASTER, SCREEN,
    };
    use crate::core::test_dir::TestDir;
    use crate::core::util::{test_dir, write_json};
    use serde_json::json;

    /// The screen [`SCREEN`] links to, and one that uses nothing.
    const CART: &str = "cart";
    /// A stylesheet another one loads.
    const FACES: &str = "faces.css";
    const BUTTON: &str = r#"<dfw-component name="button"><style>.b { background: url(../assets/b.png) }</style><template><button><dfw-icon name="search"></dfw-icon></button></template></dfw-component>"#;
    const CARD: &str = r#"<dfw-component name="card"><template><div><dfw-use c="button"></dfw-use><dfw-slot></dfw-slot></div></template></dfw-component>"#;
    const LOGO: &str = r#"<dfw-component name="logo"><template><img src="{{base}}assets/logo.png"></template></dfw-component>"#;
    /// The places of the masters, the icon and two pictures, relative to `design/`.
    const BUTTON_FILE: &str = "system/components/button.html";
    const CARD_FILE: &str = "system/components/card.html";
    const SEARCH: &str = "system/icons/search.svg";
    const PICTURE: &str = "assets/c.png";
    const OTHER_PICTURE: &str = "assets/d.png";

    fn page(id: &str) -> String {
        rel::join(file::SCREENS, &screen_page(id))
    }

    fn write(root: &Path, path: &str, text: &str) {
        let file = root.join(rel::design(path));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// A design whose screen [`SCREEN`] has the page `html`, with every file the tests name.
    fn project(html: &str) -> TestDir {
        let root = test_dir("screen-files");
        let screens = json!([
            { "id": SCREEN, "variants": [{ "id": "a", "file": page(SCREEN) }] },
            { "id": CART, "variants": [{ "id": "a", "file": page(CART) }] },
        ]);
        write_json(
            &root.join(rel::MANIFEST),
            &json!({ (key::SCREENS): screens }),
        )
        .unwrap();
        let in_system = |name: &str| [file::SYSTEM, file::COMPONENTS, name].join("/");
        for (path, text) in [
            (page(SCREEN), html),
            (page(CART), "<p>cart</p>"),
            (in_system(BUTTON_MASTER), BUTTON),
            (CARD_FILE.into(), CARD),
            (in_system(LOGO_MASTER), LOGO),
            (in_design::HEAD.into(), "<meta name=\"x\">"),
            (in_design::TOKENS_JSON.into(), "{}"),
            (in_design::TOKENS_CSS.into(), ":root{}"),
            (in_design::COMPONENTS_CSS.into(), ".b{}"),
            (
                in_design::BASE_CSS.into(),
                "@import \"faces.css\"; p { background: url( ../assets/base.png ) }",
            ),
            (
                [file::STYLES, FACES].join("/"),
                "@font-face { src: url('../assets/f%20nt.woff2?v=1') }",
            ),
            ([file::TOKENS, file::THEMES, DARK_THEME].join("/"), "{}"),
            (SEARCH.into(), "<svg></svg>"),
            (PICTURE.into(), "c"),
            (OTHER_PICTURE.into(), "d"),
        ] {
            write(&root, &path, text);
        }
        for asset in ["b.png", "logo.png", "base.png", "f nt.woff2"] {
            write(&root, &rel::join(file::ASSETS, asset), asset);
        }
        root
    }

    fn files(root: &Path, id: &str) -> ScreenFiles {
        let design = Design::read(root).unwrap();
        let screen = design.screens().find(|(known, _)| *known == id).unwrap().1;
        design.files_of(screen).unwrap()
    }

    /// The files of the page `html` beside its own and the ones every screen has.
    fn used(html: &str) -> Vec<String> {
        let root = project(html);
        let plain = files(&root, CART).files;
        let own = page(SCREEN);
        let all = files(&root, SCREEN).files;
        assert!(all.contains(&own));
        all.into_iter()
            .filter(|f| !plain.contains(f) && *f != own)
            .collect()
    }

    #[test]
    fn every_screen_has_its_page_and_the_shared_files_but_no_generated_one() {
        let root = project("<p>x</p>");
        let found: Vec<String> = files(&root, CART).files.into_iter().collect();
        let expected = [
            page(CART).as_str(),
            "styles/base.css",
            "styles/faces.css",
            "system/head.html",
            "tokens/themes/dark.json",
            "tokens/tokens.json",
        ]
        .map(String::from);
        assert_eq!(found, expected);
    }

    #[test]
    fn a_master_counts_with_the_masters_the_icons_and_the_pictures_in_it() {
        let nested = ["assets/b.png", BUTTON_FILE, CARD_FILE, SEARCH];
        assert_eq!(used(r#"<dfw-use c="card"></dfw-use>"#), nested);
        let slot = used(r#"<dfw-use component="card"><dfw-use c="logo"></dfw-use></dfw-use>"#);
        assert_eq!(slot.len(), nested.len() + 2, "{slot:?}");
        assert!(slot.contains(&"assets/logo.png".to_string()));
    }

    #[test]
    fn what_a_page_loads_counts_and_where_it_leads_does_not() {
        for html in [
            r#"<img src="../../assets/c.png#x">"#,
            r#"<img srcset="../../assets/c.png 2x, x.png 1x">"#,
            r#"<video poster="/design/assets/C.png"></video>"#,
            r#"<div style="background: url(&quot;../../assets/c.png&quot;)"></div>"#,
            "<style>p { background: url(../../assets/c.png) }</style>",
        ] {
            assert_eq!(used(html), [PICTURE], "{html}");
        }
        let head = used("<dfw-head></dfw-head>");
        assert_eq!(head, ["assets/base.png", "assets/f nt.woff2"]);
        for html in [
            r#"<a href="../cart/a.html">x</a><button data-dfw-goto="cart">y</button>"#,
            r#"<form action="../cart/a.html"></form>"#,
            r#"<img src="../../../outside.html"><img src="https://x.test/assets/c.png">"#,
            r#"<!-- <img src="../../assets/c.png"> -->"#,
        ] {
            assert_eq!(used(html), [""; 0], "{html}");
        }
    }

    #[test]
    fn the_approved_variant_counts_alone_and_every_one_without_it() {
        let root = project("<p>x</p>");
        let other = rel::join(file::SCREENS, &variant_page(SCREEN, "b"));
        write(&root, &other, r#"<img src="../../assets/d.png">"#);
        let variants = json!([{ "id": "a", "file": page(SCREEN) }, { "id": "b", "file": format!("./{other}") }]);
        for (approved, both) in [
            (json!("a"), false),
            (json!("gone"), true),
            (Value::Null, true),
        ] {
            let screen = json!({ "id": SCREEN, "approvedVariant": approved, "variants": variants });
            let manifest = json!({ (key::SCREENS): [screen] });
            write_json(&root.join(rel::MANIFEST), &manifest).unwrap();
            let found = files(&root, SCREEN).files;
            assert_eq!(found.contains(&other), both);
            assert_eq!(found.contains(OTHER_PICTURE), both);
        }
    }

    #[test]
    fn a_file_that_is_gone_is_missed_by_the_screens_that_name_it() {
        let root = project(r#"<dfw-use c="card"></dfw-use><img src="../../assets/c.png">"#);
        let remove = |path: &str| fs::remove_file(root.join(rel::design(path))).unwrap();
        remove(PICTURE);
        remove(SEARCH);
        let found = files(&root, SCREEN);
        assert!(found.misses(PICTURE) && found.misses(SEARCH));
        assert!(found.misses(in_design::TOKENS_JSON), "every screen has it");
        remove(BUTTON_FILE);
        assert!(files(&root, SCREEN).misses(BUTTON_FILE));
        assert!(!files(&root, CART).misses(BUTTON_FILE));
    }

    /// Opened: the page, its folder and a picture nobody else shows; not the masters, not a
    /// picture of two screens, and no folder another screen has a page in.
    #[test]
    fn an_opening_has_what_belongs_to_its_screens_alone() {
        let root = project(
            r#"<dfw-use c="card"></dfw-use><img src="../../assets/c.png"><img src="../../assets/d.png">"#,
        );
        write(
            &root,
            &page(CART),
            r#"<dfw-use c="button"></dfw-use><img src="../../assets/d.png">"#,
        );
        let ids = [SCREEN.to_string()];
        let open = |shared| Design::read(&root).unwrap().opening(&ids, shared).unwrap();
        let Opening { part, masters } = open(false);
        assert!(part.holds(&rel::design(&page(SCREEN))) && part.holds(&rel::design(PICTURE)));
        assert!(part.holds(rel::MANIFEST));
        for path in [
            OTHER_PICTURE,
            CARD_FILE,
            in_design::TOKENS_JSON,
            &page(CART),
        ] {
            assert!(!part.holds(&rel::design(path)), "{path}");
        }
        let users = |file: &str| {
            let place = rel::design(file);
            let found = masters.iter().find(|(name, _)| *name == place);
            found.map(|(_, users)| users.clone())
        };
        assert_eq!(users(CARD_FILE), Some(Vec::new()));
        assert_eq!(users(BUTTON_FILE), Some(vec![CART.to_string()]));
        let shared = open(true).part;
        assert!(shared.holds(&rel::design(CARD_FILE)) && shared.holds(rel::DESIGN_DOC));
        assert!(!shared.holds(&rel::design(&page(CART))));
    }

    #[test]
    fn the_rest_of_the_manifest_has_its_own_hash() {
        let root = project("<p>x</p>");
        let ids = [SCREEN.to_string()];
        let hash = || Design::read(&root).unwrap().manifest_without(&ids);
        let before = hash();
        let change = |id: &str| {
            let place = root.join(rel::MANIFEST);
            let mut manifest = read_json(&place, None).unwrap();
            for screen in manifest[key::SCREENS].as_array_mut().unwrap() {
                if screen[key::ID] == id {
                    screen["route"] = "/x".into();
                }
            }
            write_json(&place, &manifest).unwrap();
        };
        change(SCREEN);
        assert_eq!(hash(), before);
        change(CART);
        assert_ne!(hash(), before);
    }
}
