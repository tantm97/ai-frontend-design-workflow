//! The project a command works on, with the places its config names (`paths` in
//! `.dfw/config.json`). A locked design is where it was approved, whatever the config says by now:
//! a command that reads or writes the design stops when the two differ.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::config::{key, project_places};
use super::error::DfwError;
use super::paths::{dfw_paths, rel, Places, Project};
use super::state::{approved_places, design_lock, design_name, NotPlaces};
use super::util::read_json;

/// The project at `root`: an error when its places cannot be used or are not those of the locked
/// design.
pub fn at(root: impl Into<PathBuf>) -> Result<Project, DfwError> {
    let root = root.into();
    let places = project_places(&root)?;
    // A state that cannot be read has its own error, in the commands that need it.
    let state = read_json(&dfw_paths(&root).state, None).unwrap_or_default();
    if let Some(version) = design_lock(&state) {
        let approved = approved_places(&state).map_err(|broken| not_places(&root, &broken))?;
        if approved != places {
            return Err(differ(&design_name(&version), &approved, &places));
        }
    }
    Ok(Project::with(root, places))
}

/// [`at`] for a command that has to run whatever the places are: those of the locked design, else
/// the config's, else the default ones; and what is wrong with them.
pub fn whatever(root: impl Into<PathBuf>) -> (Project, Option<DfwError>) {
    let root = root.into();
    match at(&root) {
        Ok(project) => (project, None),
        Err(why) => {
            let state = read_json(&dfw_paths(&root).state, None).unwrap_or_default();
            let locked = design_lock(&state).and_then(|_| approved_places(&state).ok());
            let places = locked.or_else(|| project_places(&root).ok());
            (Project::with(root, places.unwrap_or_default()), Some(why))
        }
    }
}

/// `paths` as the project's config would hold it: what `dfw config set` has to write.
pub fn as_settings(places: &Places) -> [(String, &str); 2] {
    [
        (
            format!("{}.{}", key::PATHS, key::PATHS_DESIGN),
            places.folder(),
        ),
        (
            format!("{}.{}", key::PATHS, key::PATHS_DOCS),
            places.docs_folder(),
        ),
    ]
}

fn differ(design: &str, approved: &Places, config: &Places) -> DfwError {
    let ways: Vec<String> = as_settings(approved)
        .into_iter()
        .zip(as_settings(config))
        .filter(|(approved, config)| approved.1 != config.1)
        .map(|((key, folder), (_, other))| {
            format!("{key} is \"{other}\" in {}, but {design} was approved with \"{folder}\": run \"dfw config set {key} {folder}\"", rel::CONFIG)
        })
        .collect();
    DfwError::new(format!(
        "{design} is locked, and the config names another place for it. {}. To move the design, reopen it after that, move it, and set the new place.",
        ways.join(". ")
    ))
}

/// The refusal of an approval whose places break the rules. `dfw config set` is no way out: it
/// refuses the same value.
pub fn not_places(root: &Path, broken: &NotPlaces) -> DfwError {
    DfwError::new(format!(
        "{}: the approval {} records {} {:?}, which {}. dfw does not write that, so take the file back from git, in a terminal: git checkout <commit> -- {}",
        dfw_paths(root).state.display(),
        broken.version,
        broken.key,
        broken.value,
        broken.why,
        rel::STATE
    ))
}

/// Whether the config or an approval names other places than the default ones: an older dfw must
/// not work on such a project.
pub fn has_other_places(places: &Places, state: &Value) -> bool {
    !places.is_default() || super::state::records_places(state)
}
