//! `dfw config set paths.design|paths.docs`: where the project's design and its two documents are.
//! dfw moves no file: the user does (the gate refuses such a move to the agent), and the command
//! takes the new place only when nothing of the design is left at the old one.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::lock::own_lock;
use super::server::running_studio;
use super::state::{approved_versions, design_lock, field, load_state, save_state};
use crate::core::config::{
    key, project_places, set_config_value, stated_places, with_place, Scope,
};
use crate::core::error::DfwError;
use crate::core::paths::{allowed, doc, file, project_paths, same_place, Places, Project};
use crate::core::process::quoted;
use crate::core::project;
use crate::core::state::{approved_places, design_name};
use crate::core::util::to_json_compact;

/// What marks a folder as the one of the design.
const OF_A_DESIGN: [&str; 3] = [file::MANIFEST, file::APPROVAL_LOCK, file::CHANGELOG];

/// Whether `name` is a setting of this module, or holds one.
pub fn is_place(name: &str) -> bool {
    name.split('.').next() == Some(key::PATHS)
}

/// The config file the place is in now, and what there is to say about it.
pub fn set_place(
    root: &Path,
    name: &str,
    value: &Value,
    scope: Scope,
) -> Result<(PathBuf, Vec<String>), DfwError> {
    let below = name.strip_prefix(key::PATHS).unwrap_or_default();
    let Some(which) = [key::PATHS_DESIGN, key::PATHS_DOCS]
        .into_iter()
        .find(|key| below.strip_prefix('.') == Some(key))
    else {
        return Err(DfwError::new(format!(
            "\"{name}\" is no setting. The places are {0}.{1} and {0}.{2}, one at a time.",
            key::PATHS,
            key::PATHS_DESIGN,
            key::PATHS_DOCS
        )));
    };
    if scope != Scope::Project {
        return Err(DfwError::new(format!(
            "{name} is a setting of the project, the same for everyone who works on it: leave out --global and --local."
        )));
    }
    let refused = |why: &str| DfwError::new(format!("{name}: {} {why}", to_json_compact(value)));
    let old = stated_places(root)?;
    let mut new = with_place(&old, which, value).map_err(|not| refused(&not.why))?;
    let mut state = load_state(root)?;
    if let Some(version) = state.as_ref().and_then(design_lock) {
        let approved = approved_places(state.as_ref().unwrap_or(&Value::Null))
            .map_err(|broken| project::not_places(root, &broken))?;
        if with_place(&approved, which, value).ok().as_ref() != Some(&approved) {
            let design = design_name(&version);
            return Err(DfwError::new(format!(
                "{design} is locked with {name} \"{}\", and a locked design does not move. Ask the user; on their word: dfw reopen --reason <why>, then move the files, then set {name} again.",
                folder_of(&approved, which)
            )));
        }
        new = with_place(&old, which, value).unwrap_or(new);
    } else if new != old || project_places(root).is_err() {
        if which == key::PATHS_DESIGN {
            let spelled = Value::from(as_on_disk(root, new.folder()));
            new = with_place(&old, which, &spelled).map_err(|not| refused(&not.why))?;
        }
        refuse_while_a_studio_runs(root)?;
        let (from, to) = (
            Project::with(root, old.clone()),
            Project::with(root, new.clone()),
        );
        refuse_a_design_left_behind(&from, &to, state.as_ref())?;
        refuse_documents_elsewhere(&from, &to)?;
    }
    // The state first: a stop in between leaves the project closed to an older dfw.
    if let Some(state) = &mut state {
        save_state(&Project::with(root, new.clone()), state)?;
    }
    let file = set_config_value(Scope::Project, root, name, folder_of(&new, which).into())?;
    let mut notes = Vec::new();
    if !new.is_default() {
        notes.push("Every machine that works on this project needs dfw 0.9.0 or later: an older dfw stops in its commands, and its hook does not protect the design at this place.".into());
    }
    Ok((file, notes))
}

fn folder_of<'a>(places: &'a Places, which: &str) -> &'a str {
    if which == key::PATHS_DESIGN {
        places.folder()
    } else {
        places.docs_folder()
    }
}

fn refuse_while_a_studio_runs(root: &Path) -> Result<(), DfwError> {
    match running_studio(root)? {
        Some(url) => Err(DfwError::new(format!(
            "The Studio of this project runs at {url} and would go on with the old place. Stop it first: dfw studio stop."
        ))),
        None => Ok(()),
    }
}

/// `folder` as the disk spells it: a disk that ignores letter case takes both, git does not.
fn as_on_disk(root: &Path, folder: &str) -> String {
    let mut at = root.to_path_buf();
    let names = folder.split('/').map(|name| {
        let there = at.join(name);
        let mut spelled = name.to_string();
        if there.exists() {
            let listed: Vec<String> = fs::read_dir(&at)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            if !listed.iter().any(|own| own == name) {
                let lower = name.to_lowercase();
                let same = listed.iter().find(|own| own.to_lowercase() == lower);
                spelled = same.unwrap_or(&spelled).clone();
            }
        }
        at = there;
        spelled
    });
    names.collect::<Vec<_>>().join("/")
}

/// What the user runs so that `from` is at `to`.
fn how_to_move(root: &Path, from: &str, to: &str) -> String {
    let parent = to.rsplit_once('/').map(|(parent, _)| parent);
    let first = parent
        .filter(|parent| !root.join(parent).is_dir())
        .map(|parent| format!("create the folder {parent}, then run "))
        .unwrap_or_default();
    format!("{first}git mv {} {}", quoted(from), quoted(to))
}

fn refuse_a_design_left_behind(
    from: &Project,
    to: &Project,
    state: Option<&Value>,
) -> Result<(), DfwError> {
    let (old, new) = (from.places.folder(), to.places.folder());
    // Another spelling of one folder is no move. A link to it is: an approval refuses links.
    let one =
        old.to_lowercase() == new.to_lowercase() && same_place(&from.join(old), &to.join(new));
    let mut left = OF_A_DESIGN
        .iter()
        .filter(|name| from.design_path(name).symlink_metadata().is_ok());
    if let Some(name) = left.next().filter(|_| !one && old != new) {
        let there = OF_A_DESIGN.iter().any(|name| to.design_path(name).exists());
        let how = if there {
            format!("{new}/ has a design too. A copy does not take its place: the user keeps one of the two folders and removes the other")
        } else {
            format!(
                "dfw moves no files. The user moves it, in a terminal: {}",
                how_to_move(from, old, new)
            )
        };
        return Err(DfwError::new(format!(
            "{old}/ still has the design ({old}/{name}). {how}; then set {}.{} again.",
            key::PATHS,
            key::PATHS_DESIGN
        )));
    }
    let Some(state) = state.filter(|_| old != new) else {
        return Ok(());
    };
    if !to.design_path(file::MANIFEST).exists() {
        return Err(DfwError::new(format!(
            "There is no design in {new}/ ({new}/{} is missing).",
            file::MANIFEST
        )));
    }
    let lock = own_lock(&project_paths(to))?;
    let known = lock.as_ref().is_some_and(|lock| {
        let all = approved_versions(state).and_then(Value::as_array);
        all.into_iter().flatten().any(|entry| {
            let is = |key: &str, text: &str| entry.get(key).and_then(Value::as_str) == Some(text);
            is(field::VERSION, &lock.version) && is(field::HASH, &lock.hash)
        })
    });
    let there = to.design_path(file::APPROVAL_LOCK);
    if there.symlink_metadata().is_ok() && !known {
        return Err(DfwError::new(format!(
            "{} is not the lock of a version this project approved, so an approval was interrupted or the folder is of another project. Finish the approval where the design was, with the user's word: dfw approve G2; or put the folder back.",
            to.design(file::APPROVAL_LOCK)
        )));
    }
    Ok(())
}

/// The documents in a folder the design checks read before the project's own: those would count
/// there, not the project's.
pub fn documents_read_first(root: &Project) -> Vec<String> {
    let own = root.places.docs_folder();
    let before = allowed::DOCS
        .into_iter()
        .take_while(|folder| *folder != own);
    let at =
        before.filter_map(|folder| with_place(&root.places, key::PATHS_DOCS, &folder.into()).ok());
    let files = at.flat_map(|places| places.docs());
    files.filter(|file| root.join(file).exists()).collect()
}

/// The documents have to be in the new folder, and in none that the design checks read before it.
fn refuse_documents_elsewhere(from: &Project, to: &Project) -> Result<(), DfwError> {
    let (old, new) = (from.places.docs_folder(), to.places.docs_folder());
    if old == new {
        return Ok(());
    }
    let before = allowed::DOCS
        .into_iter()
        .take_while(|folder| *folder != new);
    for folder in before.chain([old]) {
        let there = with_place(&to.places, key::PATHS_DOCS, &folder.into());
        let Ok(there) = there else { continue };
        for name in doc::ALL {
            let (at, wanted) = (there.doc(name), to.places.doc(name));
            if !from.join(&at).exists() {
                continue;
            }
            let how = if to.join(&wanted).exists() {
                format!("{wanted} is there too: the user keeps one of the two")
            } else {
                format!(
                    "dfw moves no files. The user moves it, in a terminal: {}",
                    how_to_move(from, &at, &wanted)
                )
            };
            return Err(DfwError::new(format!(
                "{at} is not in the new folder yet. {how}; then set {}.{} again.",
                key::PATHS,
                key::PATHS_DOCS
            )));
        }
    }
    Ok(())
}
