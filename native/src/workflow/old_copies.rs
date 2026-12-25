//! The copies dfw 0.6 made of every approved version (`design/approved/v1/`): which of them the user can
//! remove without losing anything. Newer versions are read from git. Nothing is deleted here.

use std::fs;

use serde_json::Value;

use super::committed::not_in_last_commit;
use super::lock::{own_lock, snapshot_dir};
use super::state::{approved_versions, field as state_key};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, is_content, project_paths, rel, Project};
use crate::core::util::list_files;
use crate::core::word::command;

/// What the folder of the copies holds.
#[derive(Default)]
struct Copies {
    /// The folders that can go, relative to the project.
    go: Vec<String>,
    /// What stays, and why.
    stay: Vec<String>,
}

/// The version that was approved last and its hash, as the state has them.
fn last_approved(state: &Value) -> Option<(String, String)> {
    let last = approved_versions(state)?.as_array()?.last()?;
    let text = |key: &str| js::to_string(last.get(key));
    Some((text(state_key::VERSION), text(state_key::HASH)))
}

fn copies(root: &Project, state: &Value) -> Result<Copies, DfwError> {
    let p = project_paths(root);
    let mut found = Copies::default();
    if !p.approved.is_dir() {
        return Ok(found);
    }
    // Unless the lock beside the design is the one of the last version, the copy has the only one:
    // dfw wrote none yet, or somebody approved with 0.6 after it did.
    let own = own_lock(&p)?;
    let needed = last_approved(state)
        .filter(|(version, hash)| {
            !own.is_some_and(|lock| lock.version == *version && lock.hash == *hash)
        })
        .map(|(version, _)| version);
    let mut names = Vec::new();
    for entry in fs::read_dir(&p.approved)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort_by_key(|name| (name.len(), name.clone()));
    for name in names.iter().filter(|name| is_content(name)) {
        let place = root.places.approved(name);
        let mut files = match snapshot_dir(&p, name) {
            Ok(dir) => list_files(&dir, &[])?,
            Err(_) => Vec::new(),
        };
        files.retain(|f| is_content(f));
        let files: Vec<String> = files.iter().map(|f| rel::join(&place, f)).collect();
        let why = if files.is_empty() {
            "it is no copy of an approved version".to_string()
        } else if needed.as_ref() == Some(name) {
            "it has the only lock of the version that was approved last; the next \"dfw approve G2\" writes a new one".to_string()
        } else {
            match not_in_last_commit(root, &files)?.as_slice() {
                [] => {
                    found.go.push(place);
                    continue;
                }
                [one, ..] => format!("the last commit does not have all of it as it is (for example {one}); commit it first"),
            }
        };
        found.stay.push(format!("{place} stays: {why}."));
    }
    Ok(found)
}

/// The text of `dfw migrate`: the command that removes the copies, for the user to run.
pub fn advice(root: &Project, state: &Value) -> Result<String, DfwError> {
    let Copies { go, stay } = copies(root, state)?;
    if go.is_empty() && stay.is_empty() {
        return Ok(format!(
            "Nothing to clean up: {}/ has no copies of dfw 0.6.",
            root.design(in_design::APPROVED)
        ));
    }
    let mut lines = Vec::new();
    if !go.is_empty() {
        lines.push(format!(
            "dfw 0.6 copied every approved version. git has these copies, and \"dfw {} <version>\" reads them from its history, so the folders can go. dfw deletes nothing itself; to remove them, run:\n  git rm -r -q {} && git commit -m \"Remove the copies of approved designs\"",
            command::VERIFY_SNAPSHOT,
            go.join(" ")
        ));
    }
    lines.extend(stay);
    Ok(lines.join("\n"))
}
