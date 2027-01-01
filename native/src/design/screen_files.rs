//! Which files of `design/` a screen consists of: its page, what the page uses, and what all
//! screens share. The one answer, for the status of a screen (`tools::tracking`) and for opening
//! some screens of an approved design (`dfw reopen --screens`).
//!
//! The page is read as the Studio shows it, so a master inside another master or a slot counts.
//! The rule: where it cannot be told whether a file is loaded, it counts; the page of another
//! screen counts only where it is shown in a frame. Names are looked up in the list of the
//! design's own files, so a link or a file outside `design/` never counts.

mod loads;
mod opening;
mod spelling;

pub use opening::Opening;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{file, in_design, percent_decoded, project_paths, rel, Project};
use crate::core::util::{design_files, read_json, sha256, to_json_compact};
use crate::design::compose::{
    compose_html, design_base_for, load_components, ComposeOptions, Library,
};
use crate::design::manifest::{key, Manifest, Screen};

use loads::Loads;
use spelling::{can_be_one, folded, is_sure};

/// How the Studio's address of a design file starts.
const FROM_TOP: &str = crate::core::paths::route::DESIGN;

/// The files of one screen, relative to `design/`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScreenFiles {
    /// Its page (the approved variant, else every one), what that uses, and the shared files.
    pub files: BTreeSet<String>,
    /// Places the page names where the design has no file, folded.
    absent: BTreeSet<String>,
}

impl ScreenFiles {
    /// Whether the screen would have the file at `path` (relative to `design/`) if it were there.
    pub fn misses(&self, path: &str) -> bool {
        let path_folded = folded(path);
        is_shared(path) || self.absent.iter().any(|a| can_be_one(a, &path_folded))
    }
}

/// Tokens, themes, styles and the head: every screen has them.
pub fn is_shared(path: &str) -> bool {
    path == in_design::HEAD
        || [file::TOKENS, file::STYLES]
            .iter()
            .any(|dir| rel::under(dir, path))
}

/// A design, read once for all its screens.
pub struct Design {
    project: Project,
    folder: PathBuf,
    manifest: Value,
    lib: Library,
    /// The design's files by their folded name: a page can spell a file in another way than the
    /// disk does.
    names: BTreeMap<String, Vec<String>>,
    /// The folded names that another spelling can stand for.
    unsure: Vec<String>,
    /// The pages of all screens.
    pages: BTreeSet<String>,
    shared: BTreeSet<String>,
}

impl Design {
    /// # Errors
    /// When the project has no `design/design.json`, or it has the wrong shape.
    pub fn read(root: &Project) -> Result<Design, DfwError> {
        let p = project_paths(root);
        let manifest = read_json(&p.manifest, Some(Value::Null))?;
        if manifest.is_null() {
            return Err(DfwError::new(format!(
                "No {} here, so there is no screen. Run \"dfw init\" first.",
                root.design(in_design::MANIFEST)
            )));
        }
        Manifest(&manifest).shape_checked(&root.places)?;
        let mut design = Design {
            project: root.clone(),
            lib: load_components(root)?,
            folder: p.design,
            manifest,
            names: BTreeMap::new(),
            unsure: Vec::new(),
            pages: BTreeSet::new(),
            shared: BTreeSet::new(),
        };
        for path in design_files(&design.folder)? {
            let same = design.names.entry(folded(&path)).or_default();
            same.push(path);
        }
        let unsure = design.names.keys().filter(|name| !is_sure(name));
        design.unsure = unsure.cloned().collect();
        let all = design.names.values().flatten();
        design.shared = all
            .filter(|path| is_shared(path) && !design.is_generated(path))
            .cloned()
            .collect();
        let all = Manifest(&design.manifest).screens();
        design.pages = all.flat_map(|screen| design.pages_of(screen)).collect();
        Ok(design)
    }

    /// The folder of the design.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// `design/design.json` as it was read.
    pub fn manifest(&self) -> &Value {
        &self.manifest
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

    /// The folder of the files dfw writes the generated file `path` from; `None` for a file that
    /// is not generated.
    pub fn source_of(&self, path: &str) -> Option<String> {
        self.is_generated(path).then(|| match path {
            in_design::TOKENS_CSS => file::TOKENS.to_string(),
            _ => rel::join(file::SYSTEM, file::COMPONENTS),
        })
    }

    /// The hash of what the manifest asks of `screen`: its entry, and the breakpoints and themes
    /// all screens are shown in. The order of the keys and the place in the list do not matter.
    pub fn entry_hash(&self, screen: Screen) -> String {
        let of_all = |key: &str| self.manifest.get(key).cloned().unwrap_or_default();
        let asked = [
            screen.value().clone(),
            of_all(key::BREAKPOINTS),
            of_all(key::THEMES),
        ];
        sha256(to_json_compact(&sorted(&Value::from(asked.to_vec()))))
    }

    /// The design's files that `place` can stand for, as the disk spells them: the one of that
    /// spelling, else all that can be it.
    fn named(&self, place: &str) -> Vec<&String> {
        let wanted = folded(place);
        if let Some(same) = self.names.get(&wanted) {
            return match same.iter().find(|name| *name == place) {
                Some(exact) => vec![exact],
                None => same.iter().collect(),
            };
        }
        // Most names are sure, and then only the unsure ones can be it.
        let near: Vec<&String> = if is_sure(&wanted) {
            self.unsure.iter().collect()
        } else {
            self.names.keys().collect()
        };
        near.into_iter()
            .filter(|name| can_be_one(name, &wanted))
            .filter_map(|name| self.names.get(name))
            .flatten()
            .collect()
    }

    /// The pages of the variants of `screen`.
    fn pages_of(&self, screen: Screen) -> BTreeSet<String> {
        let written = screen.variants().filter_map(|v| place("", v.file()?));
        written
            .flat_map(|page| self.named(&page))
            .cloned()
            .collect()
    }

    /// The files of `screen`.
    pub fn files_of(&self, screen: Screen) -> Result<ScreenFiles, DfwError> {
        self.files_with(screen, false)
    }

    /// The files of `screen`; `all`: of every variant, also when one is approved.
    fn files_with(&self, screen: Screen, all: bool) -> Result<ScreenFiles, DfwError> {
        let mut reading = Reading {
            design: self,
            own: self.pages_of(screen),
            found: ScreenFiles {
                files: self.shared.clone(),
                absent: BTreeSet::new(),
            },
            open: Vec::new(),
            folders: BTreeSet::new(),
        };
        let approved = screen.value().get(key::APPROVED_VARIANT);
        let is_approved =
            |v: &Value| approved.is_some_and(|id| !id.is_null() && v.get(key::ID) == Some(id));
        let marked = screen.variants().any(|v| is_approved(v.value()));
        for variant in screen.variants() {
            let counts = if marked {
                is_approved(variant.value())
            } else {
                !variant.is_set_aside()
            };
            if !all && !counts {
                continue;
            }
            if let Some(page) = variant.file() {
                reading.add("", page, false);
            }
        }
        let mut read = BTreeSet::new();
        loop {
            while let Some(path) = reading.open.pop() {
                if read.insert(path.clone()) {
                    reading.read(&path)?;
                }
            }
            // What a script names starts from the page it runs in: again when there are more pages.
            let folders: BTreeSet<String> = read
                .iter()
                .filter(|path| is_page(path))
                .map(|path| folder_of(path).to_string())
                .collect();
            if folders == reading.folders {
                return Ok(reading.found);
            }
            reading.folders = folders;
            read.retain(|path| !is_script(path));
            let scripts = reading.found.files.iter().filter(|path| is_script(path));
            reading.open = scripts.cloned().collect();
        }
    }
}

/// The value with the keys of every object in order.
fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            let pairs = sorted
                .into_iter()
                .map(|(k, v)| (k.clone(), self::sorted(v)));
            Value::Object(pairs.collect())
        }
        Value::Array(items) => items.iter().map(sorted).collect(),
        other => other.clone(),
    }
}

/// Collects the files of one screen.
struct Reading<'a> {
    design: &'a Design,
    /// The pages of the screen itself.
    own: BTreeSet<String>,
    found: ScreenFiles,
    /// Files that may load others and were not read yet.
    open: Vec<String>,
    /// The folders of the pages read so far.
    folders: BTreeSet<String>,
}

impl Reading<'_> {
    /// Take the file `written` in a file of the folder `dir`; `framed`: it is shown as a page.
    fn add(&mut self, dir: &str, written: &str, framed: bool) {
        let Some(place) = place(dir, written) else {
            return;
        };
        let paths = self.design.named(&place);
        if paths.is_empty() {
            self.found.absent.insert(folded(&place));
        }
        for path in paths {
            let other = self.design.pages.contains(path) && !self.own.contains(path);
            if (other && !framed) || self.design.is_generated(path) {
                continue;
            }
            if self.found.files.insert(path.clone()) || self.design.shared.contains(path) {
                self.open.push(path.clone());
            }
        }
    }

    /// Take what the file `path` loads.
    fn read(&mut self, path: &str) -> Result<(), DfwError> {
        if is_page(path) {
            return self.page(path);
        }
        if has_ending(path, &["svg"]) {
            let loads = Loads::of_page(&self.text(path)?);
            self.take(folder_of(path), &loads);
        } else if has_ending(path, &["css"]) {
            let loads = Loads::of_text(&self.text(path)?);
            self.take(folder_of(path), &loads);
        } else if is_script(path) {
            let loads = Loads::of_text(&self.text(path)?);
            self.take(folder_of(path), &loads);
            for folder in self.folders.clone() {
                self.take(&folder, &loads);
            }
        }
        Ok(())
    }

    fn text(&self, path: &str) -> Result<String, DfwError> {
        let bytes = fs::read(self.design.folder.join(path))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Take what a page loads, and every master and icon in it.
    fn page(&mut self, page: &str) -> Result<(), DfwError> {
        let design = self.design;
        let html = js::read_text(&design.folder.join(page))?;
        let base = design_base_for(&design.project.places, &design.project.design(page));
        let options = ComposeOptions {
            lib: Some(&design.lib),
            design_base: Some(&base),
            prop_values: false,
        };
        let composed = compose_html(&design.project, &html, options)?;
        let used = composed.instances.iter().map(|i| i.component.as_deref());
        for name in used.flatten().collect::<BTreeSet<_>>() {
            let Some(master) = design.lib.get(Some(name)) else {
                continue;
            };
            let place = design
                .project
                .places
                .below(&master.file)
                .unwrap_or_default();
            if place.is_empty() {
                continue;
            }
            self.found.files.insert(place.to_string());
            // Its styles are read as part of `design/system/components.css`; its scripts are in no
            // composed page, so what they name can start from the page or from the master.
            self.take(file::SYSTEM, &Loads::of_text(&master.styles));
            let source = self.text(place)?.replace("{{base}}", FROM_TOP);
            let scripts = Loads::of_scripts(&source);
            self.take(folder_of(place), &scripts);
            self.take(folder_of(page), &scripts);
        }
        self.take(folder_of(page), &Loads::of_page(&composed.html));
        Ok(())
    }

    /// Take the files `loads` stands for, in a file of the folder `dir`.
    fn take(&mut self, dir: &str, loads: &Loads) {
        let mut dirs = vec![dir.to_string()];
        for base in &loads.bases {
            let folder = base.rfind('/').map_or("", |end| &base[..=end]);
            dirs.extend(place(dir, &format!("{folder}.")));
        }
        for (name, framed) in &loads.names {
            for dir in &dirs {
                self.add(dir, name, *framed);
            }
        }
    }
}

fn has_ending(path: &str, endings: &[&str]) -> bool {
    let ending = path.rsplit_once('.').map(|(_, ending)| ending);
    ending.is_some_and(|ending| endings.iter().any(|e| ending.eq_ignore_ascii_case(e)))
}

fn is_page(path: &str) -> bool {
    has_ending(path, &["html", "htm"])
}

/// A script, or the data one reads.
fn is_script(path: &str) -> bool {
    has_ending(path, &["js", "mjs", "json"])
}

/// The folder of a file, relative to `design/`.
pub(crate) fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The place `written` in a file of the folder `dir` stands for, relative to `design/`; `None`
/// when it is outside.
pub(crate) fn place(dir: &str, written: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{
        screen_page, variant_page, BUTTON_MASTER, DARK_THEME, HTML_FILE_B, LOGO_MASTER,
        OTHER_HTML_FILE, SCREEN,
    };
    use crate::core::paths::Places;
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

    fn files(root: &Project, id: &str) -> ScreenFiles {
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

    /// The ways to name a picture that a page can have and that were missed once.
    #[test]
    fn a_picture_counts_however_it_is_named() {
        for html in [
            "<style>/* don't */ p { background: url('../../assets/c.png') }</style>",
            "<style>p { background: URL(../../assets/c.png) }</style>",
            r#"<style>p { background: url(../../assets/\63\2e png) }</style>"#,
            r#"<link rel="preload" imagesrcset="../../assets/c.png 2x">"#,
            r#"<svg><path fill="url(../../assets/c.png#g)"/></svg>"#,
            r#"<iframe srcdoc="<img src='../../assets/c.png'>"></iframe>"#,
            r#"<base href="../../assets/"><img src="c.png">"#,
            r#"<base href="../../assets/x.html"><img src="c.png">"#,
            r#"<script>show("../../assets/c.png") // don't</script>"#,
            r#"<script>e.innerHTML='<img src="../../assets/c.png">'</script>"#,
            r#"<script>e.innerHTML="<img src=\"../../assets/c.png\">"</script>"#,
            r#"<script>e.innerHTML=`<img src=../../assets/c.png>`</script>"#,
            "<script>// all of icons/*.svg\ni.src=\"../../assets/c.png\"</script>",
            r#"<script>s=s.replace(/"/g,"");i.src="../../assets/c.png"</script>"#,
            r#"<div data-images='["..\/..\/assets\/c.png"]'></div>"#,
            r#"<button onclick="i.src='../../assets/c.png'">x</button>"#,
        ] {
            assert_eq!(used(html), [PICTURE], "{html}");
        }
        let deep = format!("{}>", "<iframe/srcdoc=".repeat(20_000));
        assert_eq!(used(&deep), [""; 0]);
    }

    /// Sound and film belong to the screen that plays them, with the poster and the captions.
    #[test]
    fn what_a_screen_plays_is_a_file_of_it() {
        const TONE: &str = "assets/tone.mp3";
        for html in [
            r#"<audio src="../../assets/tone.mp3"></audio>"#,
            r#"<video><source src="../../assets/tone.mp3"></video>"#,
            r#"<video poster="../../assets/tone.mp3"></video>"#,
            r#"<video><track src="../../assets/tone.mp3"></video>"#,
            r#"<button data-sound="../../assets/tone.mp3">x</button>"#,
            r#"<script>new Audio("../../assets/tone.mp3").play()</script>"#,
            r#"<script>const a = new Audio(); a.src = '../../assets/tone.mp3';</script>"#,
        ] {
            let root = project(html);
            assert!(files(&root, SCREEN).misses(TONE), "{html}");
            write(&root, TONE, "x");
            assert!(files(&root, SCREEN).files.contains(TONE), "{html}");
        }
    }

    /// A frame, an SVG file and a script load files of their own; a master's script does too.
    #[test]
    fn a_file_counts_with_the_files_it_loads() {
        let root = project("<p>x</p>");
        let place = |name: &str| rel::join(file::ASSETS, name);
        let (frame, drawing, script) = (place("f.html"), place("f.svg"), place("f.js"));
        write(&root, &frame, r#"<img src="c.png">"#);
        write(&root, &drawing, r#"<svg><image href="c.png"/></svg>"#);
        write(&root, &script, r#"import "./c.png";"#);
        for (html, by) in [
            (r#"<iframe src="../../assets/f.html"></iframe>"#, &frame),
            (r#"<img src="../../assets/f.svg">"#, &drawing),
            (r#"<script src="../../assets/f.js"></script>"#, &script),
        ] {
            write(&root, &page(SCREEN), html);
            let found = files(&root, SCREEN).files;
            assert!(found.contains(by) && found.contains(PICTURE), "{html}");
        }
        // From a folder of its own a script names what lies there from the page it runs in, and so
        // does the data it reads.
        let data = place("f.json");
        write(&root, &data, r#"{ "images": ["../../assets/c.png"] }"#);
        write(&root, &script, r#"fetch("../../assets/f.json")"#);
        write(
            &root,
            &page(SCREEN),
            &format!(r#"<script src="../../{script}"></script>"#),
        );
        let found = files(&root, SCREEN).files;
        assert!(found.contains(&data) && found.contains(PICTURE));
        let master = format!("{BUTTON}<script src=\"{{{{base}}}}assets/f.js\"></script>");
        write(&root, BUTTON_FILE, &master);
        write(&root, &page(SCREEN), r#"<dfw-use c="button"></dfw-use>"#);
        assert!(files(&root, SCREEN).files.contains(&script));
    }

    /// The page of another screen is one of its files, however it is named; shown in a frame it
    /// is a part of this one.
    #[test]
    fn the_page_of_another_screen_counts_in_a_frame_only() {
        for html in [
            r#"<svg><a xlink:href="../cart/a.html"></a></svg>"#,
            r#"<link rel="next" href="../cart/a.html">"#,
            r#"<div data-href="../cart/a.html"></div>"#,
            r#"<script>open("../cart/a.html")</script>"#,
        ] {
            let found = files(&project(html), SCREEN).files;
            assert!(!found.contains(&page(CART)), "{html}");
        }
        let framed = project(r#"<iframe src="../cart/a.html"></iframe>"#);
        assert!(files(&framed, SCREEN).files.contains(&page(CART)));
    }

    /// A name with an accent, as one character or two: the same file, on every system.
    #[test]
    fn an_accent_can_be_written_in_two_ways() {
        let (one, apart) = ("m\u{1eab}u.png", "ma\u{302}\u{303}u.png");
        for (on_disk, in_page) in [(one, apart), (apart, one)] {
            let root = project(&format!("<img src=\"../../assets/{in_page}\">"));
            for name in [on_disk, "m\u{1ea7}u.png"] {
                write(&root, &rel::join(file::ASSETS, name), "x");
            }
            let found = files(&root, SCREEN).files;
            let shown: Vec<_> = found.iter().filter(|f| !f.is_ascii()).collect();
            assert_eq!(shown.len(), 1, "{shown:?}");
            fs::remove_file(root.join(rel::design(shown[0]))).unwrap();
            assert!(files(&root, SCREEN).misses(shown[0]));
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
        assert!(
            part.lets(&Places::default(), &rel::design(&page(SCREEN)))
                && part.lets(&Places::default(), &rel::design(PICTURE))
        );
        assert!(part.lets(&Places::default(), rel::MANIFEST));
        for path in [
            OTHER_PICTURE,
            CARD_FILE,
            in_design::TOKENS_JSON,
            &page(CART),
        ] {
            assert!(!part.lets(&Places::default(), &rel::design(path)), "{path}");
        }
        let users = |file: &str| {
            let place = rel::design(file);
            let found = masters.iter().find(|(name, _)| *name == place);
            found.map(|(_, users)| users.clone())
        };
        assert_eq!(users(CARD_FILE), Some(Vec::new()));
        assert_eq!(users(BUTTON_FILE), Some(vec![CART.to_string()]));
        // A page of the other screen in the same folder: only the own files are open.
        let place = page(SCREEN);
        let (folder, _) = place.rsplit_once('/').unwrap();
        let beside = rel::join(folder, HTML_FILE_B);
        let new = rel::join(folder, OTHER_HTML_FILE);
        assert!(part.lets(&Places::default(), &rel::design(&new)));
        write(&root, &beside, r#"<img src="../../assets/d.png">"#);
        let place = root.join(rel::MANIFEST);
        let mut manifest = read_json(&place, None).unwrap();
        for screen in manifest[key::SCREENS].as_array_mut().unwrap() {
            if screen[key::ID] == CART {
                screen[key::VARIANTS] = json!([{ "id": "b", "file": beside }]);
            }
        }
        write_json(&place, &manifest).unwrap();
        let part = open(false).part;
        assert!(
            part.lets(&Places::default(), &rel::design(&page(SCREEN))) && part.folders.is_empty()
        );
        assert!(
            !part.lets(&Places::default(), &rel::design(&beside))
                && !part.lets(&Places::default(), &rel::design(&new))
        );
        let shared = open(true).part;
        assert!(
            !shared.lets(&Places::default(), &rel::design(OTHER_PICTURE)),
            "a picture the other screen may show"
        );
        assert!(
            shared.lets(&Places::default(), &rel::design(CARD_FILE))
                && shared.lets(&Places::default(), rel::DESIGN_DOC)
        );
        assert!(!shared.lets(&Places::default(), &rel::design(&page(CART))));
    }

    /// Its page, its folder, a master, the master inside it and the tokens; nothing of another
    /// screen, not the manifest and not what dfw generates from all masters.
    #[test]
    fn a_screen_shows_its_own_files_and_what_they_load() {
        let root = project(r#"<dfw-use c="card"></dfw-use>"#);
        let ids = [SCREEN.to_string(), "gone".to_string()];
        let looks = Design::read(&root).unwrap().looks(&ids).unwrap();
        assert_eq!(looks.len(), 1, "a screen that is gone shows nothing");
        let shows = |path: &str| looks[0].lets(&Places::default(), &rel::design(path));
        for path in [
            &page(SCREEN),
            CARD_FILE,
            BUTTON_FILE,
            in_design::TOKENS_JSON,
        ] {
            assert!(shows(path), "{path}");
        }
        for path in [&page(CART), OTHER_PICTURE, in_design::COMPONENTS_CSS] {
            assert!(!shows(path), "{path}");
        }
        assert!(!looks[0].lets(&Places::default(), rel::MANIFEST));
        let place = page(SCREEN);
        let (folder, _) = place.rsplit_once('/').unwrap();
        assert!(shows(&rel::join(folder, OTHER_HTML_FILE)), "a new variant");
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
