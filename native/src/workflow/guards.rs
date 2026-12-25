//! The projects whose write gate a call has to pass: the session's own, and every project a
//! written path lies in. A session can be opened in a folder above its projects, or in another
//! project, and a design is protected all the same.
//!
//! They are found by looking up from the written path. No folder is listed, so a command that
//! removes a whole folder with projects somewhere below it is not seen from here.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::core::error::DfwError;
use crate::core::paths::{file, real_path, resolve};
use crate::workflow::state::{load_gate_state, GateState};

/// A project whose gate decides.
pub struct Guard {
    pub root: PathBuf,
    pub gate: GateState,
    /// The project a dfw command finds without `--root`.
    pub own: bool,
}

impl Guard {
    /// The gate's reason, with the project to name when it is not the session's.
    pub fn reason(&self, reason: String) -> String {
        if self.own {
            return reason;
        }
        format!(
            "{reason} This belongs to the dfw project {0}, not to the folder this session works in: give dfw commands for it --root \"{0}\".",
            self.root.display()
        )
    }
}

/// The projects that decide a write of `paths` in a session whose project is `own`, that one first;
/// and what kept one from being read, which must not hide the refusal of another.
pub fn guards<'a>(
    own: &Path,
    paths: impl Iterator<Item = &'a Path>,
) -> (Vec<Guard>, Option<DfwError>) {
    let mut found = Vec::new();
    let mut trouble = None;
    let roots = std::iter::once((own.to_path_buf(), true));
    let mut known = HashSet::new();
    for (root, own) in roots.chain(roots_of(paths).into_iter().map(|root| (root, false))) {
        if !known.insert(real_path(&root).unwrap_or_else(|| root.clone())) {
            continue;
        }
        match load_gate_state(&root) {
            Ok(Some(gate)) => found.push(Guard { root, gate, own }),
            Ok(None) => {}
            Err(err) => {
                trouble.get_or_insert(err);
            }
        }
    }
    (found, trouble)
}

/// Every folder with a workflow that holds one of `paths`, by its written or its real path. All of
/// them, not the nearest: a workflow made inside a design must not take it from its project.
fn roots_of<'a>(paths: impl Iterator<Item = &'a Path>) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut roots = Vec::new();
    let mut climb = |path: &Path| {
        for dir in path.ancestors() {
            if !seen.insert(dir.to_path_buf()) {
                break;
            }
            if dir.join(file::DFW).join(file::STATE).exists() {
                roots.push(dir.to_path_buf());
            }
        }
    };
    let mut folders = HashSet::new();
    for path in paths {
        let path = resolve(path);
        climb(&path);
        // Files of one folder have one real folder, but for a file that is a link itself.
        let new = path
            .parent()
            .is_none_or(|dir| folders.insert(dir.to_path_buf()));
        if new || path.is_symlink() {
            if let Some(real) = real_path(&path) {
                climb(&real);
            }
        }
    }
    roots
}
