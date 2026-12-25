//! What `dfw reopen --screens` opens of an approved design.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{folder_of, is_shared, place, Design};
use crate::core::error::DfwError;
use crate::core::paths::{doc, file, in_design, rel, Recorded};
use crate::core::state::OpenPart;
use crate::core::util::{sha256, to_json_compact};
use crate::design::manifest::key;

/// What a reopening for some screens opens.
pub struct Opening {
    pub part: OpenPart,
    /// The masters these screens use, each with the other screens that use it.
    pub masters: Vec<(String, Vec<String>)>,
}

/// Where the files lie that `--shared` opens. Not the pictures in `design/assets/`: another screen
/// can show one, and nobody was asked about that screen.
const SHARED_FOLDERS: [&str; 3] = [file::TOKENS, file::STYLES, file::SYSTEM];

impl Design {
    /// What to open for the screens `ids`: the files of all their variants, their folder, and what
    /// only they load. `shared`: also what all screens share.
    pub fn opening(&self, ids: &[String], shared: bool) -> Result<Opening, DfwError> {
        let places = &self.project.places;
        let names: Vec<&str> = self.screens().map(|(id, _)| id).collect();
        if let Some(id) = ids.iter().find(|id| !names.contains(&id.as_str())) {
            return Err(DfwError::new(format!(
                "No screen \"{id}\" in {}. Screens: {}.",
                places.design(in_design::MANIFEST),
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
            // As the disk spells them, and a page that is not there yet as the manifest does.
            let written = screen.variants().filter_map(|v| place("", v.file()?));
            let written = written.filter(|page| self.named(page).is_empty());
            let pages = self.pages_of(screen).into_iter().chain(written);
            folders.extend(pages.map(|page| folder_of(&page).to_string()));
            own.extend(found);
        }
        let in_shared = |path: &str| is_shared(path) || rel::under(file::SYSTEM, path);
        let masters = own
            .iter()
            .filter(|path| rel::under(in_design::COMPONENTS, path))
            .map(|path| {
                let users = others.iter().filter(|(_, files)| files.contains(path));
                (
                    places.design(path),
                    users.map(|(id, _)| id.clone()).collect(),
                )
            })
            .collect();
        // A folder with a page of another screen, or the folder of all screens, is not theirs.
        folders.retain(|dir| {
            rel::under(file::SCREENS, dir)
                && !others.values().flatten().any(|path| rel::under(dir, path))
        });
        own.retain(|path| !in_shared(path) && !others.values().any(|files| files.contains(path)));
        let mut files: Vec<Recorded> = own.iter().map(|path| Recorded::design(path)).collect();
        files.push(Recorded::design(in_design::MANIFEST));
        let mut folders: Vec<Recorded> = folders.iter().map(|dir| Recorded::design(dir)).collect();
        if shared {
            files.extend(doc::ALL.map(Recorded::doc));
            folders.extend(SHARED_FOLDERS.map(Recorded::design));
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

    /// For each of the screens `ids` the design has, all it shows: its files, its folders and what
    /// its pages load, shared or not. Not the manifest: it has every screen.
    pub fn looks(&self, ids: &[String]) -> Result<Vec<OpenPart>, DfwError> {
        let mut looks = Vec::new();
        for (id, screen) in self.screens() {
            if ids.iter().any(|asked| asked == id) {
                let own = self.opening(&[id.to_string()], false)?.part;
                let shown = self.files_with(screen, true)?.files;
                looks.push(OpenPart {
                    files: shown.iter().map(|path| Recorded::design(path)).collect(),
                    ..own
                });
            }
        }
        Ok(looks)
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
