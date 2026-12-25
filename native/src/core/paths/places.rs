//! Where a project keeps its design and its two root documents, as a value: the names below the
//! design folder are constants ([`in_design`], [`doc`]), and only [`Places`] makes a path of the
//! project from one. A value and not a global: one hook call decides for several projects, and
//! the gate and the search in git compare two places of one project.
//!
//! What dfw records (`design.open` in the state, `.dfw/written.json`, a comment) names a file as
//! the default places do, whatever the project's are: that is [`Recorded`], a type of its own,
//! because its text can also be the path of another file of the project.

use std::ops::Deref;
use std::path::{Path, PathBuf};

use super::allowed;
use super::layout::{doc, file, in_design, is_content, rel};
use crate::core::error::DfwError;

/// The places of the design and the root documents, relative to the project with `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The design folder (`design`).
    design: String,
    /// The folder of the root documents; empty for the project itself.
    docs: String,
}

impl Default for Places {
    fn default() -> Self {
        Places {
            design: file::DESIGN.to_string(),
            docs: String::new(),
        }
    }
}

impl Places {
    /// The places two values of `paths` name, or which key cannot be used and why.
    pub fn named(design: &str, docs: &str) -> Result<Self, (allowed::Key, String)> {
        allowed::check(design, docs).map(|()| Places::new(design, docs))
    }

    /// The places of two values that keep the rules.
    fn new(design: &str, docs: &str) -> Self {
        Places {
            design: design.to_string(),
            docs: if docs == allowed::ROOT {
                String::new()
            } else {
                docs.to_string()
            },
        }
    }

    /// The places with the design in another folder.
    #[cfg(test)]
    pub fn in_folder(design: &str) -> Self {
        Places::new(design, allowed::ROOT)
    }

    /// The design folder.
    pub fn folder(&self) -> &str {
        &self.design
    }

    /// The path of a file or folder of the design, named below the design folder
    /// (`screens/a.html`, as the manifest writes it; [`in_design`]).
    pub fn design(&self, below: &str) -> String {
        rel::join(&self.design, below)
    }

    /// The folder of the root documents, as `paths.docs` names it.
    pub fn docs_folder(&self) -> &str {
        if self.docs.is_empty() {
            allowed::ROOT
        } else {
            &self.docs
        }
    }

    /// The path of the root document `name` ([`doc`]).
    pub fn doc(&self, name: &str) -> String {
        if self.docs.is_empty() {
            name.to_string()
        } else {
            rel::join(&self.docs, name)
        }
    }

    /// The paths of the root documents.
    pub fn docs(&self) -> [String; 2] {
        doc::ALL.map(|name| self.doc(name))
    }

    /// The name below the design folder of the file at `path`; `None` when it is not in there.
    pub fn below<'a>(&self, path: &'a str) -> Option<&'a str> {
        rel::inside(&self.design, path)
    }

    /// The master file `name` (`button.html`).
    pub fn component(&self, name: &str) -> String {
        self.design(&in_design::component(name))
    }

    /// The master of the component `name` (`button`).
    pub fn master(&self, name: &str) -> String {
        self.component(&file::master(name))
    }

    /// A file or folder of the screens (`home/a.html`).
    pub fn screen(&self, rest: &str) -> String {
        self.design(&in_design::screen(rest))
    }

    /// A file or folder of the frozen snapshots (`v1`, `v1/design.json`).
    pub fn approved(&self, rest: &str) -> String {
        self.design(&in_design::approved(rest))
    }

    /// `path` is inside the folder `below` of the design.
    pub fn under(&self, below: &str, path: &str) -> bool {
        self.below(path).is_some_and(|name| rel::under(below, name))
    }

    /// `path` is inside the design folder.
    pub fn under_folder(&self, path: &str) -> bool {
        self.below(path).is_some()
    }

    /// `path` is the file or folder `below` of the design.
    pub fn is(&self, below: &str, path: &str) -> bool {
        self.below(path) == Some(below)
    }

    /// [`is_content`] for a path of the project: `false` only for a file of the design folder
    /// that is no content of it.
    pub fn is_content_or_elsewhere(&self, path: &str) -> bool {
        self.below(path).is_none_or(is_content)
    }

    /// The recorded name of the file at `path`; `None` when it is neither in the design folder
    /// nor a root document.
    pub fn recorded(&self, path: &str) -> Option<Recorded> {
        if let Some(below) = self.below(path) {
            return Some(Recorded::design(below));
        }
        let name = doc::ALL.into_iter().find(|name| self.doc(name) == path)?;
        Some(Recorded::doc(name))
    }

    /// The path of the file recorded as `name`. A name that is no design file and no document,
    /// from a record that was changed by hand, is taken as a path.
    pub fn path_of(&self, name: &Recorded) -> String {
        match name.below() {
            Some(below) => self.design(below),
            None if doc::ALL.contains(&name.as_str()) => self.doc(name.as_str()),
            None => name.0.clone(),
        }
    }
}

/// The places a gate protects in one project: the design's own, whose names the open part of the
/// state means and a message shows, and any other that must stay closed too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Protected {
    pub own: Places,
    pub also: Vec<Places>,
}

impl Protected {
    pub fn each(&self) -> impl Iterator<Item = &Places> {
        std::iter::once(&self.own).chain(&self.also)
    }
}

/// The name a record of dfw gives a file: `design/...`, or a root document's own name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Recorded(String);

impl Recorded {
    /// A file or folder of the design, named below the design folder.
    pub fn design(below: &str) -> Self {
        Recorded(rel::join(file::DESIGN, below))
    }

    /// A root document ([`doc`]).
    pub fn doc(name: &str) -> Self {
        Recorded(name.to_string())
    }

    /// The name as a record holds it.
    pub fn read(text: &str) -> Self {
        Recorded(text.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name below the design folder.
    pub fn below(&self) -> Option<&str> {
        rel::inside(file::DESIGN, &self.0)
    }

    /// `other` is inside the folder of this name.
    pub fn holds(&self, other: &Recorded) -> bool {
        rel::under(&self.0, &other.0)
    }
}

/// A project: its root folder and its places. It is the root's path to whoever needs no more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    root: PathBuf,
    pub places: Places,
}

impl Project {
    /// The project at `root`, for a command: an error when its places cannot be used.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "reading the places from the project's config can fail"
    )]
    pub fn at(root: impl Into<PathBuf>) -> Result<Project, DfwError> {
        Ok(Project::with(root, Places::default()))
    }

    /// The project at `root` with places that are known.
    pub fn with(root: impl Into<PathBuf>, places: Places) -> Project {
        Project {
            root: root.into(),
            places,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// [`Places::design`].
    pub fn design(&self, below: &str) -> String {
        self.places.design(below)
    }

    /// Where the file or folder `below` of the design is on disk.
    pub fn design_path(&self, below: &str) -> PathBuf {
        self.root.join(self.places.design(below))
    }

    /// Where the root document `name` is on disk.
    pub fn doc_path(&self, name: &str) -> PathBuf {
        self.root.join(self.places.doc(name))
    }
}

impl Deref for Project {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.root
    }
}

impl AsRef<Path> for Project {
    fn as_ref(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::{self, rel as default};

    const ELSEWHERE: &str = "ui/design";

    fn moved() -> Places {
        Places::in_folder(ELSEWHERE)
    }

    #[test]
    fn the_default_places_are_the_ones_of_every_project_so_far() {
        let places = Places::default();
        assert_eq!(places.folder(), default::DESIGN);
        assert_eq!(places.design(in_design::MANIFEST), default::MANIFEST);
        assert_eq!(
            places.docs(),
            [default::PRODUCT_DOC, default::DESIGN_DOC].map(str::to_string)
        );
    }

    #[test]
    fn a_name_below_the_design_is_found_only_in_the_projects_own_folder() {
        let page = in_design::screen(fixture::SCREEN_PAGE);
        let places = moved();
        let path = places.design(&page);
        assert_eq!(path, rel::join(ELSEWHERE, &page));
        assert_eq!(places.below(&path), Some(page.as_str()));
        assert!(places.under(in_design::SCREENS, &path) && places.under_folder(&path));
        assert!(!places.under(in_design::TOKENS, &path));
        assert!(places.is(in_design::MANIFEST, &places.design(in_design::MANIFEST)));
        for other in [
            Places::default().design(&page),
            format!("{ELSEWHERE}-old/{page}"),
            ELSEWHERE.to_string(),
        ] {
            assert_eq!(places.below(&other), None, "{other}");
        }
    }

    #[test]
    fn a_record_names_a_file_the_same_wherever_the_design_is() {
        let page = in_design::screen(fixture::SCREEN_PAGE);
        for places in [Places::default(), moved(), Places::new(ELSEWHERE, "docs")] {
            let name = places.recorded(&places.design(&page)).unwrap();
            assert_eq!(name.as_str(), rel::join(default::DESIGN, &page));
            assert_eq!(places.path_of(&name), places.design(&page));
            for doc in doc::ALL {
                let name = places.recorded(&places.doc(doc)).unwrap();
                assert_eq!(
                    (name.as_str(), places.path_of(&name)),
                    (doc, places.doc(doc))
                );
            }
            assert_eq!(places.recorded(fixture::APP_FILE), None);
        }
        // The text of a name is the path of another file here: the two are never mixed up.
        assert_eq!(moved().recorded(&Places::default().design(&page)), None);
    }

    #[test]
    fn a_recorded_folder_holds_what_is_inside_it() {
        let screens = Recorded::design(in_design::SCREENS);
        assert!(screens.holds(&Recorded::design(&in_design::screen(fixture::SCREEN_PAGE))));
        assert!(!screens.holds(&screens));
        assert!(!screens.holds(&Recorded::design(in_design::MANIFEST)));
    }

    #[test]
    fn a_project_is_its_root_with_its_places() {
        const ROOT: &str = "/work/shop";
        let project = Project::with(ROOT, moved());
        assert_eq!(project.root(), Path::new(ROOT));
        let manifest = Path::new(ROOT).join(ELSEWHERE).join(in_design::MANIFEST);
        assert_eq!(project.design_path(in_design::MANIFEST), manifest);
        assert_eq!(Project::at(ROOT).unwrap().places, Places::default());
    }

    #[test]
    fn a_gate_protects_its_own_places_first() {
        let both = Protected {
            own: moved(),
            also: vec![Places::default()],
        };
        assert_eq!(
            both.each().collect::<Vec<_>>(),
            [&moved(), &Places::default()]
        );
    }
}
