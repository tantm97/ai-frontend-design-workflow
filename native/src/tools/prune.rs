//! The design files the user did not choose: the other variants of a screen whose approved variant is
//! named, and the direction explorations. `dfw approve G2` lists them; with `--prune` it deletes
//! them before it locks the design, when the last commit holds every one of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::git::Git;
use crate::core::js;
use crate::core::level::{finding, result as check};
use crate::core::paths::{project_paths, rel, resolve_inside};
use crate::core::util::{read_json, write_json_inside};
use crate::design::compose::load_components;
use crate::design::links::{links_of, Target};
use crate::design::manifest::{items, key, Manifest};
use crate::review::comments::all_comments;
use crate::review::status::{self, field as comment};
use crate::workflow::committed::{commit_command, listed, not_in_last_commit};

/// The end of the name of a screen file, in small letters.
const PAGE: &str = ".html";

/// A variant of the manifest whose file is there.
struct Entry {
    /// Its place in the lists of the manifest.
    screen: usize,
    variant: usize,
    screen_id: String,
    id: String,
    /// Relative to `design/`.
    file: String,
    chosen: bool,
}

/// What the approval leaves out, or would leave out.
#[derive(Default)]
pub struct NotChosen {
    /// Relative to `design/`, each once.
    files: Vec<String>,
    /// The entries of these files: the index of the screen and of its variant.
    entries: BTreeSet<(usize, usize)>,
    /// A line per file that stays although it was not chosen.
    stay: Vec<String>,
    /// The screens with several variants of which none is marked as approved.
    open: Vec<String>,
}

/// The files of the design in `root` the user did not choose.
pub fn not_chosen(root: &Path) -> Result<NotChosen, DfwError> {
    let p = project_paths(root);
    let manifest = read_json(&p.manifest, Some(Value::Null))?;
    let mut found = NotChosen::default();
    let mut entries = entries(&p.design, &manifest, &mut found.open);
    let kept = Kept::read(root, &manifest, &entries)?;
    // A file that stays can link to another one, so until nothing changes.
    while let Some((i, why)) = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.chosen)
        .find_map(|(i, e)| Some((i, kept.reason(&entries, e)?)))
    {
        entries[i].chosen = true;
        let line = format!("{} stays: {why}.", rel::design(&entries[i].file));
        if !found.stay.contains(&line) {
            found.stay.push(line);
        }
    }
    for e in entries.into_iter().filter(|e| !e.chosen) {
        found.entries.insert((e.screen, e.variant));
        if !found.files.contains(&e.file) {
            found.files.push(e.file);
        }
    }
    Ok(found)
}

/// Every entry of the manifest with a file; `open` gets the screens where nothing is decided.
fn entries(design: &Path, manifest: &Value, open: &mut Vec<String>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (i, screen) in Manifest(manifest).screens().enumerate() {
        let id = |v: &Value| js::to_string(v.get(key::ID));
        let approved = screen.value().get(key::APPROVED_VARIANT);
        let marked = screen
            .variants()
            .any(|v| approved.is_some() && v.value().get(key::ID) == approved);
        let archived = js::truthy(screen.value().get(key::ARCHIVED));
        if !archived && !screen.is_private() && !marked && screen.variants().count() > 1 {
            open.push(screen.id_text());
        }
        for (j, variant) in screen.variants().enumerate() {
            let Some(file) = variant.file().filter(|f| is_page(design, f)) else {
                continue;
            };
            let loses = match screen.is_private() {
                true => true,
                false => marked && variant.value().get(key::ID) != approved,
            };
            out.push(Entry {
                screen: i,
                variant: j,
                screen_id: screen.id_text(),
                id: id(variant.value()),
                file: file.to_string(),
                chosen: archived || !loses,
            });
        }
    }
    out
}

/// Whether the manifest, which is the user's file, names a page of the design that is there.
fn is_page(design: &Path, file: &str) -> bool {
    let page = file.to_lowercase().ends_with(PAGE);
    page && resolve_inside(design, file)
        .and_then(|path| Ok(fs::symlink_metadata(path)?.is_file()))
        .unwrap_or(false)
}

/// What can keep a file that was not chosen.
struct Kept {
    /// The links of each file, by its path relative to `design/`.
    links: BTreeMap<String, Vec<Target>>,
    comments: Vec<Value>,
    /// The screens the flows of the manifest name.
    flows: BTreeSet<String>,
}

impl Kept {
    fn read(root: &Path, manifest: &Value, entries: &[Entry]) -> Result<Kept, DfwError> {
        let mut kept = Kept {
            links: BTreeMap::new(),
            comments: Vec::new(),
            flows: BTreeSet::new(),
        };
        if entries.iter().all(|e| e.chosen) {
            return Ok(kept);
        }
        let lib = load_components(root)?;
        for e in entries {
            if !kept.links.contains_key(&e.file) {
                let text = js::read_text(&project_paths(root).design.join(&e.file))?;
                let links = links_of(root, &lib, &e.file, &text)?;
                let targets = links.into_iter().map(|link| link.target).collect();
                kept.links.insert(e.file.clone(), targets);
            }
        }
        kept.comments = all_comments(root)?;
        kept.comments.retain(|c| !status::is_closed(c));
        for flow in items(manifest.get(key::FLOWS)) {
            let ends = [key::FROM, key::TO].into_iter().filter_map(|k| flow.get(k));
            kept.flows.extend(ends.map(|id| js::to_string(Some(id))));
        }
        Ok(kept)
    }

    /// Why `e`, which was not chosen, stays; `None` when nothing needs it.
    fn reason(&self, entries: &[Entry], e: &Entry) -> Option<String> {
        let mut chosen = entries.iter().filter(|other| other.chosen);
        if chosen.clone().any(|other| other.file == e.file) {
            return Some("a variant that stays has the same file".into());
        }
        let place = rel::design(&e.file);
        let is =
            |c: &Value, key: &str, value: &str| c.get(key).and_then(Value::as_str) == Some(value);
        let on_it = |c: &Value| {
            is(c, comment::FILE, &place)
                || (is(c, comment::SCREEN, &e.screen_id) && is(c, comment::VARIANT, &e.id))
        };
        if let Some(c) = self.comments.iter().find(|c| on_it(c)) {
            let id = js::to_string(c.get(comment::ID));
            return Some(format!("comment {id} on it is not closed"));
        }
        if e.is_exploration() && self.flows.contains(&e.screen_id) {
            return Some(format!("a flow in {} names its screen", rel::MANIFEST));
        }
        let from = chosen.find(|other| self.links[&other.file].iter().any(|t| e.is_target(t)))?;
        Some(format!("{} links to it", rel::design(&from.file)))
    }
}

impl Entry {
    fn is_exploration(&self) -> bool {
        self.screen_id.starts_with('_')
    }

    fn is_target(&self, target: &Target) -> bool {
        match target {
            Target::Href { file, .. } => *file == self.file,
            Target::Goto { screen, written } => {
                let variant = written.split('/').nth(1);
                // A link to the screen alone goes to the variant that is left.
                *screen == self.screen_id
                    && variant.map_or(self.is_exploration(), |id| id == self.id)
            }
        }
    }
}

impl NotChosen {
    /// Refuse to delete what the last commit does not hold as it is on disk.
    pub fn require_committed(&self, root: &Path) -> Result<(), DfwError> {
        let missing = not_in_last_commit(root, &self.places())?;
        if missing.is_empty() {
            return Ok(());
        }
        Err(DfwError::new(format!(
            "Nothing was deleted or approved: --prune deletes only files the last commit holds as they are, and it does not hold these:\n{}\nCommit them, then run the command again: {}.",
            listed(&missing),
            commit_command(root, Git::open(root).ok().as_ref())
        )))
    }

    /// Relative to the project.
    fn places(&self) -> Vec<String> {
        self.files.iter().map(|f| rel::design(f)).collect()
    }

    /// Take the findings of these files out of the results of the checks.
    pub fn leave_out(&self, results: &mut [Value]) {
        let places = self.places();
        for result in results {
            if let Some(Value::Array(findings)) = result.get_mut(check::FINDINGS) {
                findings.retain(|f| {
                    let file = f.get(finding::FILE).and_then(Value::as_str);
                    !places.iter().any(|place| Some(place.as_str()) == file)
                });
            }
        }
    }

    /// Delete the files and their entries in the manifest, and a screen that has none left. Gives
    /// the paths, relative to `design/`.
    pub fn delete(&self, root: &Path) -> Result<Vec<String>, DfwError> {
        if self.files.is_empty() {
            return Ok(Vec::new());
        }
        let p = project_paths(root);
        let mut manifest = read_json(&p.manifest, Some(Value::Null))?;
        for file in &self.files {
            let path = resolve_inside(&p.design, file)?;
            fs::remove_file(&path)?;
            // The folder of the screen, when it has nothing else.
            if let Some(dir) = path.parent().filter(|dir| *dir != p.design) {
                let _ = fs::remove_dir(dir);
            }
        }
        self.drop_entries(&mut manifest);
        write_json_inside(root, &p.manifest, &manifest)?;
        Ok(self.files.clone())
    }

    fn drop_entries(&self, manifest: &mut Value) {
        let mut gone = Vec::new();
        if let Some(Value::Array(screens)) = manifest.get_mut(key::SCREENS) {
            let mut index = 0..;
            screens.retain_mut(|screen| {
                let i = index.next().unwrap_or_default();
                let id = screen.get(key::ID).cloned();
                let Some(Value::Array(variants)) = screen.get_mut(key::VARIANTS) else {
                    return true;
                };
                let before = variants.len();
                let mut at = 0..;
                variants.retain(|_| !self.entries.contains(&(i, at.next().unwrap_or_default())));
                let stays = before == variants.len() || !variants.is_empty();
                if !stays {
                    gone.extend(id);
                }
                stays
            });
        }
        if gone.is_empty() {
            return;
        }
        let leave = |holder: &mut Value| {
            if let Some(Value::Array(ids)) = holder.get_mut(key::SCREENS) {
                ids.retain(|id| !gone.contains(id));
            }
        };
        let Some(Value::Array(pages)) = manifest.get_mut(key::PAGES) else {
            return;
        };
        for page in pages {
            leave(page);
            if let Some(Value::Array(sections)) = page.get_mut(key::SECTIONS) {
                sections.iter_mut().for_each(leave);
            }
        }
    }

    /// What the approval says about these files; `deleted`: it was made with `--prune`.
    pub fn lines(&self, deleted: bool) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.files.is_empty() {
            let files = listed(&self.places());
            lines.push(match deleted {
                true => format!("Deleted, because they were not chosen:\n{files}"),
                false => format!("Not chosen, and part of this version:\n{files}\nWith --prune, \"dfw approve G2\" deletes such files before it locks the design."),
            });
        }
        lines.extend(self.stay.iter().cloned());
        if !self.open.is_empty() {
            lines.push(format!(
                "Several variants and none marked as approved (\"{}\" in {}): {}.",
                key::APPROVED_VARIANT,
                rel::MANIFEST,
                self.open.join(", ")
            ));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{test_dir, write_json};
    use serde_json::json;

    const HOME: &str = "screens/home/a.html";
    const CHOSEN: &str = "screens/list/a.html";
    const OTHER: &str = "screens/list/b.html";
    const THIRD: &str = "screens/list/c.html";
    const TRIAL: &str = "screens/_dir/a.html";

    fn variant(file: &str) -> Value {
        let name = file.rsplit('/').next().unwrap_or_default();
        json!({ (key::ID): name.trim_end_matches(PAGE), (key::FILE): file })
    }

    /// `home`, `list` with three variants and an exploration, each file with `text(file)`.
    fn project(label: &str, approved: Option<&str>, text: impl Fn(&str) -> String) -> TestDir {
        let root = test_dir(label);
        let list = [CHOSEN, OTHER, THIRD].map(variant);
        let mut m = json!({
            (key::PAGES): [{ (key::ID): "p", (key::SCREENS): ["home", "list", "_dir"], (key::SECTIONS): [{ (key::SCREENS): ["_dir"] }] }],
            (key::SCREENS): [
                { (key::ID): "home", (key::VARIANTS): [variant(HOME)] },
                { (key::ID): "list", (key::VARIANTS): list },
                { (key::ID): "_dir", (key::VARIANTS): [variant(TRIAL)] },
            ],
        });
        if let Some(id) = approved {
            m[key::SCREENS][1][key::APPROVED_VARIANT] = id.into();
        }
        let p = project_paths(&root);
        write_json(&p.manifest, &m).unwrap();
        for file in [HOME, CHOSEN, OTHER, THIRD, TRIAL] {
            let path = p.design.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text(file)).unwrap();
        }
        root
    }

    fn plain(_: &str) -> String {
        "<p>x</p>".into()
    }

    #[test]
    fn the_other_variants_and_the_explorations_are_not_chosen() {
        let root = project("prune-plan", Some("a"), plain);
        let found = not_chosen(&root).unwrap();
        assert_eq!(found.files, [OTHER, THIRD, TRIAL]);
        assert!(found.stay.is_empty() && found.open.is_empty());

        assert_eq!(found.delete(&root).unwrap(), found.files);
        let p = project_paths(&root);
        let m = read_json(&p.manifest, Some(Value::Null)).unwrap();
        assert_eq!(m[key::SCREENS].as_array().unwrap().len(), 2);
        assert_eq!(m[key::SCREENS][1][key::VARIANTS], json!([variant(CHOSEN)]));
        assert_eq!(m[key::PAGES][0][key::SCREENS], json!(["home", "list"]));
        assert_eq!(m[key::PAGES][0][key::SECTIONS][0][key::SCREENS], json!([]));
        assert!(p.design.join(CHOSEN).exists() && !p.design.join(OTHER).exists());
        assert!(!p.design.join(TRIAL).parent().unwrap().exists());
        assert!(not_chosen(&root).unwrap().files.is_empty());
    }

    /// No mark, or one that names no variant: the screen is named and keeps everything.
    #[test]
    fn a_screen_without_an_approved_variant_loses_nothing() {
        for approved in [None, Some("z")] {
            let root = project("prune-open", approved, plain);
            let found = not_chosen(&root).unwrap();
            assert_eq!(found.files, [TRIAL]);
            assert_eq!(found.open, ["list"]);
        }
    }

    /// Only what a file that stays links to: `c` stays through `b`, and nothing through `_dir`.
    #[test]
    fn a_file_that_is_linked_to_stays_and_so_does_what_it_links_to() {
        let root = project("prune-links", Some("a"), |file| match file {
            HOME => {
                r#"<button data-dfw-goto="list/b">x</button><a data-dfw-goto="list">y</a>"#.into()
            }
            OTHER => r#"<a href="c.html">x</a>"#.into(),
            _ => plain(file),
        });
        let found = not_chosen(&root).unwrap();
        assert_eq!(found.files, [TRIAL]);
        assert_eq!(found.stay.len(), 2, "{:?}", found.stay);
        assert!(found.stay[0].ends_with(&format!("{} links to it.", rel::design(HOME))));

        let from_a_trial = |file: &str| match file {
            TRIAL => r#"<a data-dfw-goto="list/b">x</a>"#.into(),
            _ => plain(file),
        };
        let root = project("prune-trial-links", Some("a"), from_a_trial);
        assert_eq!(not_chosen(&root).unwrap().files, [OTHER, THIRD, TRIAL]);
    }

    /// The manifest is the user's file: a path that leaves the design, a link and another kind of
    /// file are never deleted; a file a kept entry has, too, and an archived screen stay.
    #[test]
    fn what_is_no_page_of_its_own_is_never_deleted() {
        let root = project("prune-odd", Some("a"), plain);
        let p = project_paths(&root);
        const OUT: &str = "out.html";
        const LINK: &str = "link.html";
        const DATA: &str = "x.json";
        let tokens = p.design.join(DATA);
        fs::write(&tokens, "{}").unwrap();
        fs::write(root.join(OUT), "").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join(OUT), p.design.join(LINK)).unwrap();
        let mut m = read_json(&p.manifest, Some(Value::Null)).unwrap();
        let odd = [DATA, &format!("../{OUT}"), LINK, "gone.html", HOME];
        m[key::SCREENS][2][key::VARIANTS] = Value::Array(odd.map(variant).to_vec());
        m[key::SCREENS][1][key::ARCHIVED] = true.into();
        write_json(&p.manifest, &m).unwrap();
        let found = not_chosen(&root).unwrap();
        assert!(found.files.is_empty(), "{:?}", found.files);
        assert_eq!(found.stay.len(), 1);
        assert_eq!(found.delete(&root).unwrap(), found.files);
        assert!(tokens.exists() && root.join(OUT).exists());
    }

    #[test]
    fn a_flow_keeps_the_exploration_it_names() {
        let root = project("prune-flow", Some("a"), plain);
        let p = project_paths(&root);
        let mut m = read_json(&p.manifest, Some(Value::Null)).unwrap();
        m[key::FLOWS] = json!([{ (key::FROM): "home", (key::TO): "_dir" }]);
        write_json(&p.manifest, &m).unwrap();
        assert_eq!(not_chosen(&root).unwrap().files, [OTHER, THIRD]);
    }
}
