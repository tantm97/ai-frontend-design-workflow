//! The projects whose write gate a call has to pass: the session's own, and every project a
//! written path lies in. A session can be opened in a folder above its projects, or in another
//! project, and a design is protected all the same.
//!
//! They are found by looking up from the written path. No folder is listed, so a command that
//! removes a whole folder with projects somewhere below it is not seen from here.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::config::{load_config, load_readable_config, merged_places};
use crate::core::error::DfwError;
use crate::core::paths::{file, is_there, real_path, resolve, to_posix, Places, Protected};
use crate::core::state::approved_places;
use crate::workflow::gate_command::quoted;
use crate::workflow::gates::message;
use crate::workflow::state::{design_lock, field, load_gate_state, GateState};

/// A project whose gate decides.
pub struct Guard {
    pub root: PathBuf,
    pub gate: GateState,
    /// The project a dfw command finds without `--root`.
    pub own: bool,
}

impl Guard {
    /// The places the gate protects. A locked design is where it was approved, whatever the config
    /// says by now; what the config names is protected besides, and opens nothing.
    fn protected(&self, config: &Value) -> Protected {
        let named = merged_places(config);
        if design_lock(&self.gate.state).is_none() {
            return Protected {
                own: named,
                also: Vec::new(),
            };
        }
        let own = approved_places(&self.gate.state).unwrap_or_else(|broken| {
            // The path is not opened: nobody looks for a design at `//host/share`.
            eprintln!("{}", message::places_of_approval(&broken));
            Places::default()
        });
        let also = if named == own {
            Vec::new()
        } else {
            vec![named]
        };
        Protected { own, also }
    }

    /// The settings the gate decides with. A file of them that cannot be read is an error, which
    /// lets a call pass; only while a design is locked the gate goes on with the other files.
    pub fn settings(&self) -> Result<Settings, DfwError> {
        if !self.locks() {
            let config = load_config(Some(&self.root))?;
            return Ok(Settings {
                places: self.protected(&config),
                config,
                unreadable: Vec::new(),
                trouble: Vec::new(),
            });
        }
        let (config, broken) = load_readable_config(&self.root)?;
        let name = |file: &Path| {
            let file = file.strip_prefix(&self.root).unwrap_or(file);
            to_posix(&file.to_string_lossy())
        };
        Ok(Settings {
            places: self.protected(&config),
            config,
            unreadable: broken.iter().map(|b| name(&b.file)).collect(),
            trouble: broken.into_iter().map(|b| b.why).collect(),
        })
    }

    /// Whether the workflow is not paused.
    pub fn active(&self) -> bool {
        self.gate.state.get(field::ACTIVE) != Some(&Value::Bool(false))
    }

    /// Whether it protects an approved design now.
    pub fn locks(&self) -> bool {
        self.active() && design_lock(&self.gate.state).is_some()
    }

    /// The gate's reason, with the project to name when it is not the session's.
    pub fn reason(&self, reason: String) -> String {
        if self.own {
            return reason;
        }
        let root = self.root.display().to_string();
        let how = match root_for_a_shell(&root, cfg!(windows)) {
            Some(word) => format!("give dfw commands for it --root {word}"),
            None => "run dfw commands for it in that folder".into(),
        };
        format!(
            "{reason} This belongs to the dfw project {root}, not to the folder this session works in: {how}."
        )
    }
}

/// The settings of a project's gate.
pub struct Settings {
    pub config: Value,
    pub places: Protected,
    /// The files that could not be read, as a refusal names them.
    unreadable: Vec<String>,
    /// Why.
    pub trouble: Vec<DfwError>,
}

impl Settings {
    /// The gate's reason, with the files that could not be read.
    pub fn reason(&self, reason: String) -> String {
        if self.unreadable.is_empty() {
            return reason;
        }
        message::unreadable_config(&reason, &self.unreadable.join(", "))
    }
}

/// `root` as an argument to paste. On Windows the shell can be PowerShell, which takes the text
/// in single quotes as it is, like a POSIX shell, but ends it at another kind of quote and has
/// another way to write one: a path with such a quote has no form for both.
fn root_for_a_shell(root: &str, windows: bool) -> Option<String> {
    let quote = |c: char| matches!(c, '\'' | '\u{2018}'..='\u{201b}');
    (!(windows && root.contains(quote))).then(|| quoted(root))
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
    // Whether each folder looked at exists.
    let mut seen: HashMap<PathBuf, bool> = HashMap::new();
    let mut roots = Vec::new();
    // Downwards: below a folder that does not exist there is no project, however deep the path.
    let mut search = |path: &Path| {
        let above: Vec<&Path> = path.ancestors().collect();
        for dir in above.into_iter().rev() {
            let there = match seen.get(dir) {
                Some(there) => *there,
                None => {
                    let there = is_there(dir);
                    if there && dir.join(file::DFW).join(file::STATE).exists() {
                        roots.push(dir.to_path_buf());
                    }
                    seen.insert(dir.to_path_buf(), there);
                    there
                }
            };
            if !there {
                break;
            }
        }
    };
    let mut folders = HashSet::new();
    for path in paths {
        let path = resolve(path);
        search(&path);
        // Files of one folder have one real folder, but for a file that is a link itself.
        let new = path
            .parent()
            .is_none_or(|dir| folders.insert(dir.to_path_buf()));
        if new || path.is_symlink() {
            if let Some(real) = real_path(&path) {
                search(&real);
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PowerShell has more quotes than a POSIX shell, and writes one in another way.
    #[test]
    fn a_root_is_one_argument_for_each_shell_or_none() {
        for (root, posix, windows) in [
            (r#"/w/shop"#, Some(r#"/w/shop"#), true),
            (r#"/w/a b$(x)`y`"#, Some(r#"'/w/a b$(x)`y`'"#), true),
            (r#"\\srv\share"#, Some(r#"'\\srv\share'"#), true),
            (r#"/w/it's"#, Some(r#"'/w/it'\''s'"#), false),
            ("/w/it\u{2019}s;x", Some("'/w/it\u{2019}s;x'"), false),
        ] {
            assert_eq!(root_for_a_shell(root, false).as_deref(), posix);
            let there = posix.filter(|_| windows);
            assert_eq!(root_for_a_shell(root, true).as_deref(), there, "{root}");
        }
    }
}
