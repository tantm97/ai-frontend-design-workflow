//! Ports `changedScreens` and `markChecked` of `core/lib/layout.mjs`: which screens changed
//! since the last layout check. The check itself (a browser measures the page) is
//! `browser/layout_check`.
//!
//! The key covers every input of a check (`performance.md` PF5): the masters, the tokens, the
//! shared files, each screen file, every other file under `design/` a page can link (themes,
//! stylesheets, images), the breakpoints (the manifest's, else the config's) and the states.
//!
//! An entry stands for the check the Stop hook makes: every breakpoint and state, long lists
//! and enlarged text. [`record_checked`] writes only what a run covered at that coverage.
// Over 800 lines with its tests, which are more than half: what is recorded and what reads as
// changed are two sides of one key list and are tested together.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::tokens::dir_names;
use crate::core::config::{key as config_key, load_config_quietly};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::lock;
use crate::core::paths::{file, in_design, project_paths, rel, resolve, ProjectPaths};
use crate::core::util::{get_path, list_files, read_json, sha256, write_json_inside};
use crate::design::manifest::{key as manifest_key, Manifest};

/// The keys of `.dfw/layout-cache.json`: one constant, or a prefix and a name.
mod key {
    /// The hash of `design/tokens/tokens.json`.
    pub const TOKENS: &str = "t:tokens";
    /// The hash of what every render of every screen depends on: the breakpoints and the
    /// manifest's states, with [`super::FORMAT`].
    pub const LAYOUT: &str = "l:layout";
    /// `c:<master file>`.
    pub const MASTER: &str = "c:";
    /// `f:<shared file>`, a [`super::SHARED`] file.
    pub const SHARED: &str = "f:";
    /// `s:<screen file>`, as the manifest names it.
    pub const SCREEN: &str = "s:";
    /// `m:<screen id>`: the hash of the screen's own states and of the files it names (a file
    /// another screen recorded was not rendered in this screen's states).
    pub const STATES: &str = "m:";
    /// `d:<file>`: any other file under `design/` (a theme, a stylesheet, an image).
    pub const OTHER: &str = "d:";
    /// `false` while the Design System page is still to be checked after a shared input
    /// changed; not there otherwise.
    pub const SYSTEM_PAGE: &str = "p:system";
}

/// What an entry stands for, part of [`key::LAYOUT`]: a new number makes every project check its
/// whole design once. 2: an entry is what a run covered. Before, dfw recorded the whole design
/// after any run without a MUST finding.
const FORMAT: u32 = 2;

/// Files every screen loads besides the tokens.
const SHARED: [&str; 2] = [in_design::BASE_CSS, in_design::HEAD];

/// The folders of `design/` that are not a layout input: the frozen snapshots and the handoff
/// (no screen loads them). Hidden files (`.DS_Store`) are not one either.
pub(crate) const NOT_LAYOUT_INPUT: [&str; 2] = [file::APPROVED, file::HANDOFF];

/// A content hash, not a modification time: a checkout or touch that does not change a file
/// does not invalidate its check, and an edit always does. `None` when the file cannot be read.
fn hash_of(file: &Path) -> Option<String> {
    fs::read(file).ok().map(hash_bytes)
}

fn hash_bytes(bytes: impl AsRef<[u8]>) -> String {
    sha256(bytes)[..16].to_string()
}

/// `hash !== cached` of the Node code: an unreadable file is `null`, a key the cache does not
/// have is `undefined`, and those two are different.
fn differs(hash: &Option<String>, cached: Option<&Value>) -> bool {
    match (hash, cached) {
        (Some(hash), Some(Value::String(cached))) => hash != cached,
        (None, Some(Value::Null)) => false,
        _ => true,
    }
}

fn cache_file(p: &ProjectPaths) -> PathBuf {
    p.layout_cache.clone()
}

/// `path.join(design, file)`: the name is relative even when it starts with `/`.
fn design_file(p: &ProjectPaths, file: &str) -> PathBuf {
    resolve(p.design.join(file.trim_start_matches('/')))
}

/// One screen of the manifest as the cache sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ScreenInputs {
    id: String,
    /// The hash of the screen's own states and the names of its files.
    states: String,
    /// `(file as the manifest names it, it exists, its hash)` of every variant.
    files: Vec<(String, bool, Option<String>)>,
}

/// The hashes of every input of a layout check, read once.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Inputs {
    /// `(file name, hash)` of every entry of the masters' folder.
    masters: Vec<(String, Option<String>)>,
    tokens: Option<String>,
    shared: Vec<(&'static str, Option<String>)>,
    layout: String,
    screens: Vec<ScreenInputs>,
    /// `(path in design/, hash)` of every other file under `design/`.
    others: Vec<(String, Option<String>)>,
}

impl ScreenInputs {
    /// Whether there is a file to render.
    fn has_file(&self) -> bool {
        self.files.iter().any(|(_, exists, _)| *exists)
    }
}

impl Inputs {
    fn read(root: &Path, p: &ProjectPaths) -> Result<Inputs, DfwError> {
        let manifest = read_json(&p.manifest, Some(Value::Object(Map::new())))?;
        let config = load_config_quietly(root)?;
        let masters = dir_names(&p.components)?
            .into_iter()
            .filter(|f| !f.starts_with('.'))
            .map(|f| {
                let hash = hash_of(&p.components.join(&f));
                (f, hash)
            })
            .collect();
        let shared = SHARED
            .iter()
            .map(|f| (*f, hash_of(&p.design.join(f))))
            .collect();
        let breakpoints = manifest
            .get(manifest_key::BREAKPOINTS)
            .filter(|b| js::truthy(b))
            .or_else(|| get_path(&config, config_key::STUDIO_BREAKPOINTS));
        let layout = hash_bytes(
            json!([breakpoints, manifest.get(manifest_key::STATES), FORMAT]).to_string(),
        );
        let mut screens = Vec::new();
        for screen in Manifest(&manifest).screens() {
            let files: Vec<(String, bool, Option<String>)> = screen
                .variants()
                .filter_map(|v| v.file())
                .map(|f| {
                    let abs = design_file(p, f);
                    (f.to_string(), abs.exists(), hash_of(&abs))
                })
                .collect();
            let names: Vec<&String> = files.iter().map(|(f, _, _)| f).collect();
            let states = json!([screen.value().get(manifest_key::STATES), names]).to_string();
            screens.push(ScreenInputs {
                id: screen.id_text(),
                states,
                files,
            });
        }
        // Screens with the same id (a mistake `dfw lint` reports) share one entry.
        let of_id = |id: &str| -> String {
            let same = screens.iter().filter(|s: &&ScreenInputs| s.id == id);
            same.map(|s| s.states.as_str()).collect()
        };
        let states: Vec<String> = screens.iter().map(|s| hash_bytes(of_id(&s.id))).collect();
        for (screen, hash) in screens.iter_mut().zip(states) {
            screen.states = hash;
        }
        let keyed = |f: &str| {
            let master = f
                .strip_prefix(&format!("{}/{}/", file::SYSTEM, file::COMPONENTS))
                .is_some_and(|name| !name.contains('/'));
            f == file::MANIFEST
                || f == in_design::TOKENS_JSON
                || SHARED.contains(&f)
                || master
                || screens
                    .iter()
                    .flat_map(|s| &s.files)
                    .any(|(v, _, _)| v.trim_start_matches('/') == f)
        };
        let others = list_files(&p.design, &NOT_LAYOUT_INPUT)?
            .into_iter()
            .filter(|f| !f.split('/').any(|part| part.starts_with('.')) && !keyed(f))
            .map(|f| {
                let hash = hash_of(&p.design.join(&f));
                (f, hash)
            })
            .collect();
        Ok(Inputs {
            masters,
            tokens: hash_of(&p.tokens_json),
            shared,
            layout,
            screens,
            others,
        })
    }
}

/// The inputs of a check as they were when it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot(Inputs);

impl Snapshot {
    pub fn take(root: &Path) -> Result<Snapshot, DfwError> {
        Ok(Snapshot(Inputs::read(root, &project_paths(root))?))
    }

    /// The inputs after `rebuild` wrote components.css (an input too), and whether the masters
    /// are still those from before it: else the styles may be older than the masters.
    pub fn after(
        root: &Path,
        rebuild: impl FnOnce() -> Result<(), DfwError>,
    ) -> Result<(Snapshot, bool), DfwError> {
        let before = Snapshot::take(root)?;
        rebuild()?;
        let after = Snapshot::take(root)?;
        let masters_kept = after.0.masters == before.0.masters;
        Ok((after, masters_kept))
    }

    /// Whether the screen file `rel` (relative to the project root) was there.
    pub fn has_screen_file(&self, rel: &str) -> bool {
        let mut files = self.0.screens.iter().flat_map(|s| &s.files);
        files.any(|(f, exists, _)| *exists && rel::design(f) == rel)
    }
}

/// The Design System page in one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemPage {
    /// The design has no component, so the check renders no such page.
    None,
    Rendered,
    /// Left out, or its render failed.
    Missed,
}

/// What one run of the layout check covered, tied to the content it measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Covered {
    pub snapshot: Snapshot,
    /// Ids of the screens rendered at the full coverage.
    pub screens: Vec<String>,
    pub page: SystemPage,
}

/// What [`changed_screens`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changed {
    /// Ids of the screens to check again, in manifest order (an id that is not a string is
    /// listed as its text).
    pub screens: Vec<String>,
    /// Names of the masters whose file changed or is gone.
    pub changed_comps: Vec<String>,
    /// The tokens, a file every screen can load (base styles, shared head, a theme, another
    /// stylesheet or image under `design/`) or the breakpoints and states changed.
    pub tokens_changed: bool,
    /// The Design System page was left out since a shared input changed.
    pub page_pending: bool,
}

impl Changed {
    /// Nothing to check again.
    pub fn is_empty(&self) -> bool {
        self.screens.is_empty() && !self.system_page()
    }

    /// Whether the Design System page is to be checked again: it shows every shared input.
    pub fn system_page(&self) -> bool {
        !self.changed_comps.is_empty() || self.tokens_changed || self.page_pending
    }
}

/// The recorded hashes. A file that cannot be read as JSON is no record: everything is to be
/// checked, and the next record replaces it.
fn read_cache(p: &ProjectPaths) -> Value {
    read_json(&cache_file(p), None).unwrap_or(Value::Null)
}

/// The shared inputs (what every screen and the Design System page depend on) that are not as
/// recorded: the names of the masters, and whether any other one changed.
fn shared_changes(now: &Inputs, cache: &Value) -> (Vec<String>, bool) {
    let cached = |prefix: &str, name: &str| cache.get(format!("{prefix}{name}"));
    // Recorded files of one kind that are gone now.
    let gone = |prefix: &str, files: &[(String, Option<String>)]| -> Vec<String> {
        let recorded = cache.as_object().into_iter().flat_map(Map::keys);
        recorded
            .filter_map(|k| k.strip_prefix(prefix))
            .filter(|f| !files.iter().any(|(there, _)| there == f))
            .map(str::to_string)
            .collect()
    };
    let changed = now
        .masters
        .iter()
        .filter(|(f, hash)| differs(hash, cached(key::MASTER, f)))
        .map(|(f, _)| f.clone());
    let mut changed_comps: Vec<String> = Vec::new();
    for f in changed.chain(gone(key::MASTER, &now.masters)) {
        let name = f.replacen(".html", "", 1);
        if !changed_comps.contains(&name) {
            changed_comps.push(name);
        }
    }
    let tokens_changed = differs(&now.tokens, cache.get(key::TOKENS))
        || now.shared.iter().any(|(f, hash)| {
            let cached = js::present(cached(key::SHARED, f)).unwrap_or(&Value::Null);
            differs(hash, Some(cached))
        })
        || differs(&Some(now.layout.clone()), cache.get(key::LAYOUT))
        || now
            .others
            .iter()
            .any(|(f, hash)| differs(hash, cached(key::OTHER, f)))
        || !gone(key::OTHER, &now.others).is_empty();
    (changed_comps, tokens_changed)
}

fn is_page_pending(cache: &Value) -> bool {
    cache.get(key::SYSTEM_PAGE) == Some(&Value::Bool(false))
}

/// `changedScreens`: screens whose files (or the masters and shared files they use) changed
/// since a check covered them ([`record_checked`]).
pub fn changed_screens(root: &Path) -> Result<Changed, DfwError> {
    let p = project_paths(root);
    let cache = read_cache(&p);
    let now = Inputs::read(root, &p)?;
    let cached = |prefix: &str, name: &str| cache.get(format!("{prefix}{name}"));
    let (changed_comps, tokens_changed) = shared_changes(&now, &cache);
    let mut screens: Vec<String> = Vec::new();
    for screen in &now.screens {
        let states_changed = differs(
            &Some(screen.states.clone()),
            cached(key::STATES, &screen.id),
        );
        for (file, exists, hash) in &screen.files {
            if !exists {
                continue;
            }
            // A changed master reaches a screen through other masters too (card -> button), so
            // any changed master re-checks every screen.
            let changed = tokens_changed
                || !changed_comps.is_empty()
                || states_changed
                || differs(hash, cached(key::SCREEN, file));
            if changed && !screens.contains(&screen.id) {
                screens.push(screen.id.clone());
            }
        }
    }
    Ok(Changed {
        screens,
        changed_comps,
        tokens_changed,
        page_pending: is_page_pending(&cache),
    })
}

/// How long a check waits for the cache's lock. Giving up records nothing, so the screens are
/// checked again (`process-and-io.md` P8).
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// `markChecked`: record what a run covered in `.dfw/layout-cache.json` (the receipt of a check
/// is tied to the exact content that was measured). The other screens keep their entries, unless
/// a shared input changed: then they have none and are to be checked.
pub fn record_checked(root: &Path, run: &Covered) -> Result<(), DfwError> {
    let now = &run.snapshot.0;
    let nothing_to_render =
        run.page == SystemPage::None && !now.screens.iter().any(ScreenInputs::has_file);
    if run.screens.is_empty() && run.page != SystemPage::Rendered && !nothing_to_render {
        return Ok(());
    }
    let p = project_paths(root);
    let lock = cache_file(&p).with_file_name(file::LAYOUT_CACHE_LOCK);
    let Some(_lock) = lock::acquire_within(&lock, &lock::STANDARD, Some(LOCK_WAIT))? else {
        return Ok(());
    };
    let old = read_cache(&p);
    let (changed_comps, tokens_changed) = shared_changes(now, &old);
    let shared_changed = !changed_comps.is_empty() || tokens_changed;
    write_json_inside(
        root,
        &cache_file(&p),
        &Value::Object(next_cache(run, &old, shared_changed)),
    )
}

/// The cache after `run`, in the order `markChecked` wrote it.
fn next_cache(run: &Covered, old: &Value, shared_changed: bool) -> Map<String, Value> {
    let now = &run.snapshot.0;
    let value = |hash: &Option<String>| hash.clone().map_or(Value::Null, Value::String);
    let covered = |s: &ScreenInputs| run.screens.contains(&s.id);
    let mut cache = Map::new();
    // A covered entry gets its hash. Another one stays only while it still holds: an entry of
    // an older content would hold again when the edit is undone, next to entries recorded
    // meanwhile that it was never rendered with.
    let mut entry = |key: String, covered: bool, hash: Value| {
        if covered || (!shared_changed && old.get(&key) == Some(&hash)) {
            cache.insert(key, hash);
        }
    };
    for (f, hash) in &now.masters {
        entry(format!("{}{f}", key::MASTER), true, value(hash));
    }
    entry(key::TOKENS.into(), true, value(&now.tokens));
    for (f, hash) in &now.shared {
        entry(format!("{}{f}", key::SHARED), true, value(hash));
    }
    for screen in &now.screens {
        for (file, _, hash) in &screen.files {
            // One entry per file: every screen that uses it has to be covered.
            let mut users = now
                .screens
                .iter()
                .filter(|s| s.files.iter().any(|(f, _, _)| f == file));
            let all = users.all(covered);
            entry(format!("{}{file}", key::SCREEN), all, value(hash));
        }
    }
    entry(key::LAYOUT.into(), true, Value::String(now.layout.clone()));
    for screen in &now.screens {
        let states = Value::String(screen.states.clone());
        let key = format!("{}{}", key::STATES, screen.id);
        entry(key, covered(screen), states);
    }
    for (f, hash) in &now.others {
        entry(format!("{}{f}", key::OTHER), true, value(hash));
    }
    if run.page == SystemPage::Missed && (shared_changed || is_page_pending(old)) {
        cache.insert(key::SYSTEM_PAGE.into(), Value::Bool(false));
    }
    cache
}

/// Record the whole design as checked without checking it: the golden tests' starting point
/// (`__debug mark-checked`). A real check calls [`record_checked`].
pub fn mark_checked(root: &Path) -> Result<(), DfwError> {
    let snapshot = Snapshot::take(root)?;
    let screens = snapshot.0.screens.iter().map(|s| s.id.clone()).collect();
    record_checked(
        root,
        &Covered {
            snapshot,
            screens,
            page: SystemPage::Rendered,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::{BUTTON_MASTER, HTML_FILE_B, SCREEN, SCREEN_INDEX, SCREEN_PAGE};
    use crate::core::paths::{file, rel};
    use crate::core::util::test_dir;

    /// The component of [`BUTTON_MASTER`].
    const BUTTON: &str = "button";

    fn write(root: &Path, rel: &str, text: &str) {
        let file = root.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// 4: a master used through another master, or the shared base.css, marks its screens as changed
    #[test]
    fn master_through_master_and_base_css() {
        let button = |pad: u32| {
            format!("<dfw-component name=\"button\"><style>.btn{{padding:{pad}px}}</style><template><button class=\"btn\"><dfw-slot></dfw-slot></button></template></dfw-component>")
        };
        let root = test_dir("layout-cache");
        write(
            &root,
            rel::MANIFEST,
            r#"{"screens":[{"id":"home","variants":[{"id":"a","file":"screens/home/index.html"}]}]}"#,
        );
        write(&root, rel::TOKENS_JSON, "{}");
        write(
            &root,
            &rel::master("card"),
            r#"<dfw-component name="card"><template><div class="card"><dfw-use c="button">Go</dfw-use></div></template></dfw-component>"#,
        );
        write(&root, &rel::component(BUTTON_MASTER), &button(4));
        write(&root, rel::BASE_CSS, "body{margin:0}");
        write(
            &root,
            &rel::screen(SCREEN_INDEX),
            r#"<html><body><dfw-use c="card"></dfw-use></body></html>"#,
        );
        let screens = || changed_screens(&root).unwrap().screens;
        let none: Vec<String> = Vec::new();
        mark_checked(&root).unwrap();
        assert_eq!(screens(), none);
        write(&root, &rel::component(BUTTON_MASTER), &button(400));
        assert_eq!(screens(), [SCREEN], "home uses button through card");
        mark_checked(&root).unwrap();
        assert_eq!(screens(), none);
        write(&root, rel::BASE_CSS, "body{margin:0;width:3000px}");
        assert_eq!(screens(), [SCREEN], "base.css is loaded by every screen");
    }

    /// The cache file: one hash per master, the tokens, the shared files and each screen file;
    /// a file that cannot be read is `null`.
    #[test]
    fn cache_file() {
        let root = test_dir("layout-cache");
        write(
            &root,
            rel::MANIFEST,
            r#"{"breakpoints":[{"id":"d","width":1,"height":1}],"screens":[{"id":"home","variants":[{"id":"a","file":"screens/home/index.html"},{"id":"b","file":"screens/home/missing.html"}]}]}"#,
        );
        /// The content of both files: its sha256 starts with ba7816bf8f01cfea.
        const CONTENT: &str = "abc";
        write(&root, &rel::screen(SCREEN_INDEX), CONTENT);
        write(&root, &rel::component(HTML_FILE_B), CONTENT);
        let first = changed_screens(&root).unwrap();
        assert_eq!(first.changed_comps, ["b"]);
        assert!(first.tokens_changed);
        mark_checked(&root).unwrap();
        let text = fs::read_to_string(root.join(rel::join(rel::DFW, file::LAYOUT_CACHE))).unwrap();
        assert_eq!(
            text,
            "{\n  \"c:b.html\": \"ba7816bf8f01cfea\",\n  \"t:tokens\": null,\n  \"f:styles/base.css\": null,\n  \"f:system/head.html\": null,\n  \"s:screens/home/index.html\": \"ba7816bf8f01cfea\",\n  \"s:screens/home/missing.html\": null,\n  \"l:layout\": \"af4571d383fd01d0\",\n  \"m:home\": \"6817b5c9c304ee87\"\n}\n"
        );
        let after = changed_screens(&root).unwrap();
        assert!(after.is_empty());
    }

    #[rustfmt::skip]
    /// A check is tied to the content it measured (the browser group's test of its stand-in).
    #[test]
    fn changed_screens_follow_content_hashes() {
        let root = test_dir("layout-cache");
        let write = |rel: &str, text: &str| {
            let file = root.join(rel);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        write(rel::MANIFEST, r#"{"screens":[{"id":"home","variants":[{"id":"a","file":"screens/home/a.html"},{"id":"gone","file":"screens/home/gone.html"}]}]}"#);
        write(&rel::screen(SCREEN_PAGE), "<p>a</p>");
        write(&rel::component(BUTTON_MASTER), "<b></b>");
        write(rel::TOKENS_JSON, "{}");
        let first = changed_screens(&root).unwrap();
        assert_eq!(first, Changed { screens: vec![SCREEN.into()], changed_comps: vec![BUTTON.into()], tokens_changed: true, page_pending: false });
        mark_checked(&root).unwrap();
        assert!(changed_screens(&root).unwrap().is_empty());
        let cache = fs::read_to_string(root.join(rel::join(rel::DFW, file::LAYOUT_CACHE))).unwrap();
        let keys: Vec<String> = serde_json::from_str::<Value>(&cache).unwrap().as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["c:button.html", "t:tokens", "f:styles/base.css", "f:system/head.html", "s:screens/home/a.html", "s:screens/home/gone.html", "l:layout", "m:home"]);
        assert!(cache.contains("\"f:styles/base.css\": null") && cache.ends_with("}\n"));
        write(rel::BASE_CSS, "body{}");
        assert_eq!(changed_screens(&root).unwrap(), Changed { screens: vec![SCREEN.into()], changed_comps: vec![], tokens_changed: true, page_pending: false });
        mark_checked(&root).unwrap();
        write(&rel::component(BUTTON_MASTER), "<i></i>");
        assert_eq!(changed_screens(&root).unwrap(), Changed { screens: vec![SCREEN.into()], changed_comps: vec![BUTTON.into()], tokens_changed: false, page_pending: false });
    }

    /// The key covers every input of a layout check (`performance.md` PF5): a change to any file
    /// under `design/` but the declared [`NOT_LAYOUT_INPUT`], to the breakpoints of the manifest
    /// or the config, or to the states, re-checks screens.
    #[test]
    fn every_layout_input_is_in_the_key() {
        use crate::core::fixture::{CSS_FILE, DARK_THEME, HANDOFF_NOTE, OTHER_CSS_FILE};
        /// The states the manifest and the screen declare, before and after a change.
        const EMPTY: &str = "empty";
        const FULL: &str = "full";
        const BUSY: &str = "busy";
        const IDLE: &str = "idle";
        let root = test_dir("layout-cache-inputs");
        let page = rel::join(file::SCREENS, SCREEN_PAGE);
        let manifest = |breakpoints: Value, states: &str, own: &str| {
            json!({ manifest_key::BREAKPOINTS: breakpoints, manifest_key::STATES: [states], manifest_key::SCREENS: [{ manifest_key::ID: SCREEN, manifest_key::STATES: [own], manifest_key::VARIANTS: [{ manifest_key::ID: "a", manifest_key::FILE: page }] }] }).to_string()
        };
        let bp = |width: u32| json!([{ "id": "d", "width": width, "height": 800 }]);
        let screen_css = rel::screen(&rel::join(SCREEN, CSS_FILE));
        let image = rel::join(rel::ASSETS, &file::icon("logo"));
        let new_css = rel::join(rel::STYLES, OTHER_CSS_FILE);
        write(&root, rel::MANIFEST, &manifest(bp(1000), EMPTY, BUSY));
        write(&root, rel::TOKENS_JSON, "{}");
        write(&root, &rel::join(rel::TOKENS, file::TOKENS_CSS), ":root{}");
        write(&root, &rel::join(rel::THEMES, DARK_THEME), "{}");
        write(&root, rel::HEAD, "<link rel=\"stylesheet\" href=\"x.css\">");
        write(&root, rel::COMPONENTS_CSS, ".btn{}");
        write(&root, &rel::component(BUTTON_MASTER), "<b></b>");
        write(&root, rel::BASE_CSS, "body{}");
        write(
            &root,
            &rel::screen(SCREEN_PAGE),
            &format!(
                "<link rel=\"stylesheet\" href=\"{CSS_FILE}\"><img src=\"../../assets/logo.svg\">"
            ),
        );
        write(&root, &screen_css, ".hero{}");
        write(&root, &image, "<svg></svg>");
        write(&root, &rel::approved(file::MANIFEST), "{}");
        write(&root, &rel::join(rel::HANDOFF, HANDOFF_NOTE), "x");
        write(&root, &rel::screen(file::GITIGNORE), "x");
        mark_checked(&root).unwrap();
        assert!(changed_screens(&root).unwrap().is_empty());
        let screens = || changed_screens(&root).unwrap().screens;
        let not_input = |f: &str| {
            NOT_LAYOUT_INPUT.iter().any(|d| rel::under(d, f))
                || f.split('/').any(|part| part.starts_with('.'))
        };
        let design = root.join(rel::DESIGN);
        for f in list_files(&design, &[]).unwrap() {
            if f == file::MANIFEST {
                continue; // its layout fields are changed one by one below
            }
            let path = design.join(&f);
            let mut bytes = fs::read(&path).unwrap();
            bytes.push(b' ');
            fs::write(&path, bytes).unwrap();
            if not_input(&f) {
                assert!(screens().is_empty(), "{f} is declared not a layout input");
            } else {
                assert_eq!(screens(), [SCREEN], "a change to {f} re-checks");
            }
            mark_checked(&root).unwrap();
        }
        write(&root, &new_css, ".new{}");
        assert_eq!(screens(), [SCREEN], "a new stylesheet re-checks");
        mark_checked(&root).unwrap();
        fs::remove_file(root.join(&new_css)).unwrap();
        assert_eq!(screens(), [SCREEN], "a removed stylesheet re-checks");
        mark_checked(&root).unwrap();
        for (what, text) in [
            ("a manifest breakpoint", manifest(bp(1200), EMPTY, BUSY)),
            ("the manifest states", manifest(bp(1200), FULL, BUSY)),
            ("a screen's states", manifest(bp(1200), FULL, IDLE)),
            ("no manifest breakpoints", manifest(Value::Null, FULL, IDLE)),
        ] {
            write(&root, rel::MANIFEST, &text);
            assert_eq!(screens(), [SCREEN], "{what} re-checks");
            mark_checked(&root).unwrap();
        }
        let config = |width: u32| json!({ "studio": { "breakpoints": bp(width) } }).to_string();
        write(&root, rel::CONFIG, &config(500));
        assert_eq!(
            screens(),
            [SCREEN],
            "the config breakpoints are used without manifest ones"
        );
        mark_checked(&root).unwrap();
        write(&root, rel::CONFIG, &config(600));
        assert_eq!(screens(), [SCREEN], "a config breakpoint re-checks");
    }

    /// Two screens and a master, as the recorder's tests use them.
    const ONE: &str = "one";
    const TWO: &str = "two";
    const NONE: [&str; 0] = [];

    /// A design whose screens each name one file: `(screen id, file in design/)`.
    fn two_screens(label: &str, files: [(&str, String); 2]) -> crate::core::test_dir::TestDir {
        let root = test_dir(label);
        let screens = files.map(|(id, f)| json!({ manifest_key::ID: id, manifest_key::VARIANTS: [{ manifest_key::ID: "a", manifest_key::FILE: f }] }));
        write(
            &root,
            rel::MANIFEST,
            &json!({ manifest_key::SCREENS: screens }).to_string(),
        );
        write(&root, rel::TOKENS_JSON, "{}");
        write(&root, &rel::component(BUTTON_MASTER), "<b></b>");
        root
    }

    fn page_of(id: &str) -> String {
        rel::join(file::SCREENS, &crate::core::fixture::variant_page(id, "a"))
    }

    /// `one` and `two`, each with its own file.
    fn checked_project(label: &str) -> crate::core::test_dir::TestDir {
        let root = two_screens(label, [ONE, TWO].map(|id| (id, page_of(id))));
        for id in [ONE, TWO] {
            write(&root, &rel::design(&page_of(id)), id);
        }
        mark_checked(&root).unwrap();
        assert!(changed_screens(&root).unwrap().is_empty());
        root
    }

    /// Record a run that covered `screens`.
    fn record(root: &Path, screens: &[&str], page: SystemPage) {
        let run = covered(root, screens, page);
        record_checked(root, &run).unwrap();
    }

    fn covered(root: &Path, screens: &[&str], page: SystemPage) -> Covered {
        Covered {
            snapshot: Snapshot::take(root).unwrap(),
            screens: screens.iter().map(|s| s.to_string()).collect(),
            page,
        }
    }

    fn changed(root: &Path) -> Vec<String> {
        changed_screens(root).unwrap().screens
    }

    /// A run over one screen leaves the other to be checked, from an empty record and after a
    /// full check.
    #[test]
    fn a_run_over_one_screen_keeps_the_other_to_be_checked() {
        let root = checked_project("layout-record-one");
        fs::remove_file(project_paths(&root).layout_cache).unwrap();
        record(&root, &[ONE], SystemPage::Rendered);
        assert_eq!(changed(&root), [TWO], "nothing was checked before");
        record(&root, &[TWO], SystemPage::Missed);
        assert!(changed_screens(&root).unwrap().is_empty());
        for id in [ONE, TWO] {
            write(&root, &rel::design(&page_of(id)), "edited");
        }
        record(&root, &[ONE], SystemPage::Missed);
        assert_eq!(changed(&root), [TWO], "both were edited");
    }

    /// A run that covered nothing (no screen matched, a narrowed or failed render) changes
    /// nothing; a design with nothing to render is recorded, so it is not checked at every stop.
    #[test]
    fn a_run_that_covered_nothing_records_nothing() {
        let root = checked_project("layout-record-nothing");
        let cache = project_paths(&root).layout_cache;
        fs::remove_file(&cache).unwrap();
        for page in [SystemPage::Missed, SystemPage::None] {
            record(&root, &NONE, page);
            assert!(!cache.exists(), "{page:?}");
        }
        let empty = test_dir("layout-record-empty");
        write(&empty, rel::TOKENS_JSON, "{}");
        record(&empty, &NONE, SystemPage::None);
        assert!(changed_screens(&empty).unwrap().is_empty());
    }

    /// After a shared input changed only what was covered since then is checked, and the Design
    /// System page stays to be checked until a run rendered it.
    #[test]
    fn a_shared_change_keeps_only_what_was_covered_since() {
        let root = checked_project("layout-record-shared");
        write(&root, rel::TOKENS_JSON, "{ }");
        assert!(changed_screens(&root).unwrap().system_page());
        record(&root, &[ONE], SystemPage::Missed);
        let after = changed_screens(&root).unwrap();
        assert_eq!(after.screens, [TWO]);
        assert!(after.page_pending && after.system_page());
        record(&root, &[TWO], SystemPage::Missed);
        let after = changed_screens(&root).unwrap();
        assert_eq!(after.screens, NONE);
        assert!(!after.is_empty(), "the page is still to be checked");
        record(&root, &NONE, SystemPage::Rendered);
        assert!(changed_screens(&root).unwrap().is_empty());
        // A screen taken out of the design has no entry left when it comes back.
        let (manifest, file) = (
            root.join(rel::MANIFEST),
            root.join(rel::design(&page_of(TWO))),
        );
        let saved = fs::read_to_string(&manifest).unwrap();
        fs::remove_file(&file).unwrap();
        fs::write(&manifest, saved.replace(TWO, "three")).unwrap();
        write(&root, rel::TOKENS_JSON, "{  }");
        record(&root, &[ONE], SystemPage::Rendered);
        fs::write(&manifest, saved).unwrap();
        fs::write(&file, TWO).unwrap();
        assert_eq!(changed(&root), [TWO]);
    }

    /// What is recorded is what was rendered, not an edit made while the check ran.
    #[test]
    fn an_edit_during_the_check_is_still_to_be_checked() {
        let root = checked_project("layout-record-edit");
        let run = covered(&root, &[ONE, TWO], SystemPage::Rendered);
        write(&root, &rel::design(&page_of(ONE)), "edited meanwhile");
        record_checked(&root, &run).unwrap();
        assert_eq!(changed(&root), [ONE]);
        let masters_kept = |rebuild: &dyn Fn()| {
            Snapshot::after(&root, || {
                rebuild();
                Ok(())
            })
            .unwrap()
            .1
        };
        assert!(masters_kept(&|| write(
            &root,
            rel::COMPONENTS_CSS,
            ".btn{}"
        )));
        assert!(!masters_kept(&|| write(
            &root,
            &rel::component(BUTTON_MASTER),
            "<i></i>"
        )));
    }

    /// A file has one entry: it is checked when every screen that uses it was covered.
    #[test]
    fn a_shared_screen_file_needs_every_screen_covered() {
        let shared = page_of("shared");
        let root = two_screens(
            "layout-record-file",
            [(ONE, shared.clone()), (TWO, shared.clone())],
        );
        write(&root, &rel::design(&shared), "x");
        mark_checked(&root).unwrap();
        write(&root, &rel::design(&shared), "y");
        record(&root, &[ONE], SystemPage::Missed);
        assert!(changed(&root).contains(&TWO.to_string()));
        record(&root, &[ONE, TWO], SystemPage::Missed);
        assert_eq!(changed(&root), NONE);
    }

    /// A file another screen had recorded, added to a screen as a variant, was never rendered
    /// in that screen's states.
    #[test]
    fn a_variant_moved_from_another_screen_is_to_be_checked() {
        let root = checked_project("layout-record-moved");
        let manifest = json!({ manifest_key::SCREENS: [{ manifest_key::ID: ONE, manifest_key::VARIANTS: [
            { manifest_key::ID: "a", manifest_key::FILE: page_of(ONE) },
            { manifest_key::ID: "b", manifest_key::FILE: page_of(TWO) },
        ] }] });
        write(&root, rel::MANIFEST, &manifest.to_string());
        assert_eq!(changed(&root), [ONE]);
    }

    /// A file that moves to another screen, is checked there and moves back was not rendered in
    /// the first screen's states.
    #[test]
    fn a_file_checked_in_another_screen_is_to_be_checked_when_it_moves_back() {
        let root = checked_project("layout-record-back");
        let extra = rel::join(file::SCREENS, SCREEN_PAGE);
        let manifest = |one: &[&String], two: &[&String]| {
            let screen = |id: &str, files: &[&String]| {
                let variants: Vec<Value> = files
                    .iter()
                    .map(|f| json!({ manifest_key::FILE: f }))
                    .collect();
                json!({ manifest_key::ID: id, manifest_key::VARIANTS: variants })
            };
            let text = json!({ manifest_key::SCREENS: [screen(ONE, one), screen(TWO, two)] });
            write(&root, rel::MANIFEST, &text.to_string());
        };
        let (one, two) = (&page_of(ONE), &page_of(TWO));
        write(&root, &rel::design(&extra), "x");
        manifest(&[one], &[two, &extra]);
        mark_checked(&root).unwrap();
        manifest(&[one, &extra], &[two]);
        write(&root, &rel::design(&extra), "y");
        record(&root, &[ONE], SystemPage::Missed);
        assert_eq!(changed(&root), [TWO], "its list of files changed");
        manifest(&[one], &[two, &extra]);
        assert_eq!(changed(&root), [ONE, TWO]);
    }

    /// Random edits and partial checks against what was really rendered: no screen or page reads
    /// as checked with a content, state and shared input it was not rendered in, and a check of
    /// all that changed leaves nothing to check.
    #[test]
    fn random_edits_and_partial_checks_never_hide_a_screen() {
        use std::collections::HashSet;
        const IDS: [&str; 2] = [ONE, TWO];
        for seed in 0..12u64 {
            let root = test_dir("layout-record-model");
            let mut random = seed * 7919 + 1;
            let mut pick = |n: usize| {
                random = random
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (random >> 33) as usize % n
            };
            let files = [ONE, TWO, SCREEN].map(page_of);
            // Per screen: its files (by number, as bits) and its states; then file contents.
            let (mut uses, mut states) = ([1usize, 2], [0usize, 0]);
            let (mut contents, mut tokens) = ([0usize; 3], 0usize);
            let mut rendered = HashSet::new();
            let mut pages = HashSet::new();
            for step in 0..40 {
                // Several edits between two checks: an edit of a file that also changes screen.
                for _ in 0..1 + pick(3) {
                    match pick(16) {
                        0..=3 => uses[pick(2)] = 1 + pick(7),
                        4..=6 => states[pick(2)] = pick(2),
                        7 => tokens = pick(2),
                        _ => contents[pick(3)] = pick(2),
                    }
                }
                let used = |s: usize| (0..3).filter(move |f| uses[s] & (1 << f) != 0);
                let screens = [0, 1].map(|s| {
                    let variants: Vec<Value> = used(s).map(|f| json!({ manifest_key::FILE: files[f] })).collect();
                    json!({ manifest_key::ID: IDS[s], manifest_key::STATES: [states[s]], manifest_key::VARIANTS: variants })
                });
                write(
                    &root,
                    rel::MANIFEST,
                    &json!({ manifest_key::SCREENS: screens }).to_string(),
                );
                write(&root, rel::TOKENS_JSON, &tokens.to_string());
                for (f, content) in files.iter().zip(contents) {
                    write(&root, &rel::design(f), &content.to_string());
                }
                let seen = |s: usize| used(s).map(move |f| (s, f, contents[f], states[s], tokens));
                // A run over no, one or both screens, with or without the page; or over all that
                // changed, as the Stop hook does.
                let (run, page) = match pick(5) {
                    4 => {
                        let due = changed_screens(&root).unwrap();
                        (
                            IDS.map(|id| due.screens.iter().any(|s| s == id)),
                            due.system_page(),
                        )
                    }
                    n => ([n & 1 != 0, n & 2 != 0], pick(2) == 0),
                };
                let all = changed_screens(&root).unwrap();
                let covers_all = all.screens.iter().all(|id| run[usize::from(id == TWO)])
                    && (page || !all.system_page());
                let ids: Vec<&str> = (0..2).filter(|s| run[*s]).map(|s| IDS[s]).collect();
                record(
                    &root,
                    &ids,
                    if page {
                        SystemPage::Rendered
                    } else {
                        SystemPage::Missed
                    },
                );
                rendered.extend((0..2).filter(|s| run[*s]).flat_map(seen));
                if page {
                    pages.insert(tokens);
                }
                let after = changed_screens(&root).unwrap();
                for (s, name) in IDS.iter().enumerate() {
                    let due = after.screens.iter().any(|id| id == name);
                    assert!(
                        due || seen(s).all(|r| rendered.contains(&r)),
                        "seed {seed}, step {step}: {} is hidden",
                        name
                    );
                }
                assert!(
                    after.system_page() || pages.contains(&tokens),
                    "seed {seed}, step {step}: the page is hidden"
                );
                assert!(
                    !covers_all || after.is_empty(),
                    "seed {seed}, step {step}: {after:?} comes back"
                );
            }
        }
    }

    /// An edit checked through one screen and undone is still to be checked there.
    #[test]
    fn an_undone_edit_is_to_be_checked_in_a_screen_that_never_rendered_it() {
        let root = checked_project("layout-record-undo");
        let (one, two) = (page_of(ONE), page_of(TWO));
        let manifest = json!({ manifest_key::SCREENS: [
            { manifest_key::ID: ONE, manifest_key::VARIANTS: [{ manifest_key::FILE: one }, { manifest_key::FILE: two }] },
            { manifest_key::ID: TWO, manifest_key::VARIANTS: [{ manifest_key::ID: "a", manifest_key::FILE: two }] },
        ] });
        write(&root, rel::MANIFEST, &manifest.to_string());
        write(&root, &rel::design(&two), "edited");
        record(&root, &[ONE], SystemPage::Missed);
        write(&root, &rel::design(&two), TWO);
        assert!(changed(&root).contains(&ONE.to_string()));
    }

    /// Two screens with one id share an entry: checked together, they are not changed.
    #[test]
    fn screens_with_the_same_id_are_recorded_together() {
        let root = two_screens(
            "layout-record-same",
            [(ONE, page_of(ONE)), (ONE, page_of(TWO))],
        );
        for id in [ONE, TWO] {
            write(&root, &rel::design(&page_of(id)), id);
        }
        record(&root, &NONE, SystemPage::Rendered);
        assert_eq!(changed(&root), [ONE]);
        record(&root, &[ONE], SystemPage::Missed);
        assert_eq!(changed(&root), NONE);
    }

    /// A cache of dfw 0.6.11 or earlier does not say what was covered: the whole design and the
    /// Design System page are checked once.
    #[test]
    fn a_cache_of_an_older_dfw_is_checked_once() {
        let root = checked_project("layout-record-old");
        let path = project_paths(&root).layout_cache;
        let mut cache = read_json(&path, None).unwrap();
        // What that dfw hashed: the breakpoints (here the config's) and the manifest's states.
        let config = load_config_quietly(&root).unwrap();
        let breakpoints = get_path(&config, config_key::STUDIO_BREAKPOINTS);
        cache[key::LAYOUT] = json!(hash_bytes(json!([breakpoints, null]).to_string()));
        fs::write(&path, cache.to_string()).unwrap();
        let after = changed_screens(&root).unwrap();
        assert_eq!(after.screens, [ONE, TWO]);
        assert!(after.system_page());
        record(&root, &[ONE, TWO], SystemPage::Rendered);
        assert!(changed_screens(&root).unwrap().is_empty());
    }

    /// A deleted master changes every screen that used it, also when it had no styles. A hidden
    /// file in the masters' folder is none.
    #[test]
    fn a_deleted_master_is_a_change() {
        let root = checked_project("layout-record-master");
        write(&root, &rel::component(file::GITIGNORE), "x");
        assert!(changed_screens(&root).unwrap().is_empty());
        fs::remove_file(root.join(rel::component(BUTTON_MASTER))).unwrap();
        let after = changed_screens(&root).unwrap();
        assert_eq!(after.screens, [ONE, TWO]);
        assert_eq!(after.changed_comps, [BUTTON]);
        mark_checked(&root).unwrap();
        assert!(changed_screens(&root).unwrap().is_empty());
    }

    /// A cache that is not JSON, or not an object, is no record, and the next record replaces it.
    #[test]
    fn a_broken_cache_counts_as_empty() {
        let root = checked_project("layout-record-broken");
        let cache = project_paths(&root).layout_cache;
        for text in ["<<<<<<< HEAD\n{}", "[]", "null", "\"x\""] {
            fs::write(&cache, text).unwrap();
            assert_eq!(changed(&root), [ONE, TWO], "{text}");
            mark_checked(&root).unwrap();
            assert!(changed_screens(&root).unwrap().is_empty(), "{text}");
        }
    }

    /// Another check holds the lock: nothing is recorded and the check still ends.
    #[test]
    fn a_busy_lock_records_nothing() {
        let root = checked_project("layout-record-lock");
        write(&root, &rel::design(&page_of(ONE)), "edited");
        let path = project_paths(&root)
            .layout_cache
            .with_file_name(file::LAYOUT_CACHE_LOCK);
        let held = lock::acquire(&path, &lock::STANDARD).unwrap();
        record(&root, &[ONE], SystemPage::Missed);
        assert_eq!(changed(&root), [ONE]);
        drop(held);
        record(&root, &[ONE], SystemPage::Missed);
        assert_eq!(changed(&root), NONE);
    }
}
