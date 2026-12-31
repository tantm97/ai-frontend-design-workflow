//! The programs of older versions in `<dfw home>/bin/`: which of them something still runs by its
//! version, and their removal at the end of an install.

use std::fs;
use std::path::{Path, PathBuf};

use super::binary::binary_path_in;
use super::mcp_install::MCP_TARGETS;
use crate::core::paths::{canonicalize, file as names, global_dir, home_dir};
use crate::core::platform::PROGRAM_VERSION;
use crate::core::process::PATH_VAR;

/// The script is a few lines; anything longer is not it.
const SCRIPT_LIMIT: u64 = 4096;

/// What an install says of them.
pub mod message {
    use super::{Older, Reason};

    /// What `dfw install` says about the older programs, a line each; nothing when there was none.
    pub fn older(found: &[Older]) -> Vec<String> {
        let removed: Vec<&str> = found
            .iter()
            .filter(|o| o.kept.is_none())
            .map(|o| o.version.as_str())
            .collect();
        let mut lines = Vec::new();
        if !removed.is_empty() {
            lines.push(format!(
                "Removed the older dfw programs: {} (a plugin of such a version runs the newest one)",
                removed.join(", ")
            ));
        }
        lines.extend(found.iter().filter_map(|o| {
            let version = &o.version;
            Some(match o.kept.as_ref()? {
                Reason::Runs(by) => format!(
                    "Kept the older dfw {version}: {} runs it. To let it go: {}, then dfw install",
                    by.file.display(),
                    by.mend
                ),
                Reason::Failed(why) => format!(
                    "Kept the older dfw {version}: it could not be removed ({why}); the next dfw install tries again"
                ),
            })
        }));
        lines
    }
}

/// An older program in `<dfw home>/bin/`.
#[derive(Debug, PartialEq, Eq)]
pub struct Older {
    pub version: String,
    /// Why it is still there; `None` when it was removed.
    pub kept: Option<Reason>,
}

/// A file that runs one program of dfw's folder by its version: a `dfw` of the user's shell, or the
/// config of a tool that starts dfw's MCP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunBy {
    pub version: String,
    pub file: PathBuf,
    /// What makes it run another program.
    pub mend: String,
}

/// Why an older program stays.
#[derive(Debug, PartialEq, Eq)]
pub enum Reason {
    /// A file outside dfw's folder names it.
    Runs(RunBy),
    /// Windows does not delete a program that runs, for one.
    Failed(String),
}

/// Remove the programs of versions before this one from `<dfw home>/bin/`, after an install. Only a
/// program that runs from there itself does it, so one that works is in place. A plugin of an older
/// version then runs the newest program (`core/bin/dfw`).
pub fn remove_older() -> Vec<Older> {
    let bins = global_dir().join(names::BIN);
    let Ok(own) = canonicalize(&binary_path_in(&bins, PROGRAM_VERSION)) else {
        return Vec::new();
    };
    let me = std::env::current_exe().and_then(|exe| canonicalize(&exe));
    // A folder of this version that is a link leads to another version's: nothing is safe to remove.
    let in_its_folder = own.parent().and_then(Path::file_name) == Some(PROGRAM_VERSION.as_ref());
    if !in_its_folder || me.ok().as_ref() != Some(&own) {
        return Vec::new();
    }
    let mut runs = shell_programs(&bins);
    runs.extend(served());
    remove_older_in(&bins, PROGRAM_VERSION, &runs)
}

/// [`remove_older`] for the version `than`; `runs`: what other files run. Only a real
/// folder called after a version is looked at, and only the program in it is deleted: anything else in
/// the folder stays, and then the folder too.
fn remove_older_in(bins: &Path, than: &str, runs: &[RunBy]) -> Vec<Older> {
    let mut versions: Vec<String> = fs::read_dir(bins)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|v| is_later(than, v))
        .collect();
    versions.sort_by(|a, b| is_later(a, b).cmp(&is_later(b, a)));
    versions
        .into_iter()
        .filter_map(|version| {
            let dir = bins.join(&version);
            let programs: Vec<PathBuf> = ["dfw", "dfw.exe"]
                .iter()
                .map(|exe| dir.join(exe))
                .filter(|f| f.is_file())
                .collect();
            if programs.is_empty() {
                return None;
            }
            let kept = match runs.iter().find(|by| by.version == version) {
                Some(by) => Some(Reason::Runs(by.clone())),
                None => programs
                    .iter()
                    .try_for_each(fs::remove_file)
                    .err()
                    .map(|e| Reason::Failed(e.to_string())),
            };
            if kept.is_none() {
                // Fails when something else is in it.
                let _ = fs::remove_dir(&dir);
            }
            Some(Older { version, kept })
        })
        .collect()
}

/// What the user's shell runs from `bins`: every `dfw` on `PATH`, and the one of `install.sh` when its
/// folder is not on `PATH`. Not a plugin's launcher, which finds another binary when its own is gone.
pub fn shell_programs(bins: &Path) -> Vec<RunBy> {
    let path = std::env::var_os(PATH_VAR).unwrap_or_default();
    let dirs = std::env::split_paths(&path).chain([home_dir().join(".local").join("bin")]);
    programs_in(dirs, bins)
}

pub fn programs_in(dirs: impl Iterator<Item = PathBuf>, bins: &Path) -> Vec<RunBy> {
    dirs.filter(|dir| dir.is_absolute())
        .flat_map(|dir| ["dfw", "dfw.exe", "dfw.cmd"].map(|n| dir.join(n)))
        .filter(|f| f.is_file())
        .flat_map(|file| {
            let versions = match in_bins(&file, bins) {
                Some(version) => vec![version],
                // A script, dfw's or the user's own.
                None => named_versions(&small_text(&file).unwrap_or_default()),
            };
            let mend = if file.starts_with(bins) {
                "take its folder out of PATH"
            } else {
                "make it run another version"
            };
            versions.into_iter().map(move |version| RunBy {
                version,
                file: file.clone(),
                mend: mend.to_string(),
            })
        })
        .collect()
}

/// The versions of the programs `<version>/dfw` or `<version>/dfw.exe` that a text names, with either
/// slash, also a doubled `\\` of JSON and TOML.
pub fn named_versions(text: &str) -> Vec<String> {
    let text = text.replace("\\\\", "/").replace('\\', "/");
    text.match_indices("/dfw")
        .filter(|(at, name)| {
            let after = &text[at + name.len()..];
            let after = after.strip_prefix(".exe").unwrap_or(after);
            !after.starts_with(|c: char| c.is_alphanumeric() || "-_./".contains(c))
        })
        .filter_map(|(at, _)| is_version(text[..at].rsplit('/').next()?))
        .collect()
}

/// The version of a file or link that is a binary of `bins`.
pub fn in_bins(file: &Path, bins: &Path) -> Option<String> {
    let real = canonicalize(file).ok()?;
    version_folder(real.strip_prefix(canonicalize(bins).ok()?).ok()?)
}

/// The text of a file that is short enough for a script of a few lines.
pub fn small_text(file: &Path) -> Option<String> {
    let small = fs::metadata(file).ok()?.len() <= SCRIPT_LIMIT;
    small.then(|| fs::read_to_string(file).ok())?
}

/// The programs of dfw's folder that the tools' configs name, by version. The server's command is one
/// of them where there is no launcher.
fn served() -> Vec<RunBy> {
    MCP_TARGETS
        .iter()
        .filter_map(|target| {
            let file = target.file();
            Some((fs::read_to_string(&file).ok()?, file, target.id))
        })
        .flat_map(|(text, file, id)| {
            named_versions(&text).into_iter().map(move |version| RunBy {
                version,
                file: file.clone(),
                mend: format!("dfw mcp install {id}"),
            })
        })
        .collect()
}

/// `<version>` of `.../<version>/dfw`.
fn version_folder(binary: &Path) -> Option<String> {
    is_version(binary.parent()?.file_name()?.to_str()?)
}

/// The text when it is `1.2.3`.
pub fn is_version(text: &str) -> Option<String> {
    numbers(text).map(|_| text.to_string())
}

/// Whether `version` is a later one than `than`; not when one of them is no `1.2.3`.
pub fn is_later(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

pub fn numbers(version: &str) -> Option<[u64; 3]> {
    let parts: Vec<u64> = version
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::marketplace::PLUGIN;
    use crate::core::util::test_dir;

    const THIS: &str = "0.14.3";

    /// Older programs go, compared as numbers; this version, a later one and whatever is not a dfw
    /// program in a version's folder stay.
    #[test]
    fn older_programs_are_removed_and_nothing_else() {
        const NODE: &str = "0.5.2";
        const TENTH: &str = "0.6.10";
        const RUNS: &str = "0.13.0";
        const NOTES: &str = "notes.txt";
        const SHELL: &str = "/home/me/bin/dfw";
        const LATER: &str = "0.15.0";
        const NO_PROGRAM: &str = "0.4.0";
        const NOT_A_VERSION: &str = "latest";
        const WITH_NOTES: &str = "0.6.9";
        let bins = test_dir("bin-older");
        for v in [NODE, WITH_NOTES, TENTH, RUNS, THIS, LATER, NOT_A_VERSION] {
            fs::create_dir_all(bins.join(v)).unwrap();
            fs::write(bins.join(v).join(PLUGIN), "x").unwrap();
        }
        fs::create_dir_all(bins.join(NO_PROGRAM)).unwrap();
        fs::write(bins.join(WITH_NOTES).join(NOTES), "mine").unwrap();
        let by = RunBy {
            version: RUNS.to_string(),
            file: PathBuf::from(SHELL),
            mend: "change it".to_string(),
        };
        let found = remove_older_in(&bins, THIS, std::slice::from_ref(&by));
        let gone = |v: &str| Older {
            version: v.to_string(),
            kept: None,
        };
        assert_eq!(
            found,
            [
                gone(NODE),
                gone(WITH_NOTES),
                gone(TENTH),
                Older {
                    version: RUNS.to_string(),
                    kept: Some(Reason::Runs(by)),
                },
            ]
        );
        for kept in [RUNS, THIS, LATER, NOT_A_VERSION] {
            assert!(bins.join(kept).join(PLUGIN).exists(), "{kept}");
        }
        assert!(bins.join(NO_PROGRAM).exists());
        assert!(!bins.join(NODE).exists() && !bins.join(TENTH).exists());
        assert!(!bins.join(WITH_NOTES).join(PLUGIN).exists());
        assert!(bins.join(WITH_NOTES).join(NOTES).exists());
        let said = message::older(&found);
        assert!(said[0].contains("0.5.2, 0.6.9, 0.6.10 "), "{said:?}");
        assert!(
            said[1].contains("0.13.0: /home/me/bin/dfw runs it"),
            "{said:?}"
        );
        assert_eq!(said.len(), 2);
        assert!(remove_older_in(&bins.join("missing"), THIS, &[]).is_empty());
        assert!(message::older(&[]).is_empty());
        fs::remove_dir_all(&bins).unwrap();
    }

    /// A version's folder that is a link (a developer's own build) is not followed, and a program
    /// that cannot be deleted is told.
    #[cfg(unix)]
    #[test]
    fn a_linked_folder_stays_and_a_failure_is_told() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let bins = test_dir("bin-older-link");
        let build = test_dir("bin-older-build");
        fs::write(build.join(PLUGIN), "x").unwrap();
        symlink(&build, bins.join("0.6.0")).unwrap();
        assert!(remove_older_in(&bins, THIS, &[]).is_empty());
        assert!(build.join(PLUGIN).exists());
        let locked = bins.join("0.7.0");
        fs::create_dir_all(&locked).unwrap();
        fs::write(locked.join(PLUGIN), "x").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let found = remove_older_in(&bins, THIS, &[]);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        // The superuser may delete there too.
        if locked.join(PLUGIN).exists() {
            assert!(
                matches!(found[0].kept, Some(Reason::Failed(_))),
                "{found:?}"
            );
            assert!(message::older(&found)[0].contains("could not be removed"));
        }
        fs::remove_dir_all(&bins).unwrap();
        fs::remove_dir_all(&build).unwrap();
    }
    #[test]
    fn the_programs_a_text_names_are_found() {
        const NINTH: &str = "0.6.9";
        const TENTH: &str = "0.6.10";
        for (text, versions) in [
            (
                r#"exec '/c/Users/O'\''Brien/.config/dfw/bin/0.6.9/dfw.exe' "$@""#,
                &[NINTH][..],
            ),
            (
                r#""command": "C:\\Users\\a\\dfw\\bin\\0.6.10\\dfw.exe""#,
                &[TENTH],
            ),
            (r"command = 'C:\a\dfw\bin\0.6.11\dfw.exe'", &["0.6.11"]),
            ("/b/0.6.9/dfw and /b/0.6.10/dfw", &[NINTH, TENTH]),
            (
                "/cache/dfw/0.13.0/bin/dfw /b/0.6.9/dfw-old /b/latest/dfw dfw",
                &[],
            ),
        ] {
            assert_eq!(named_versions(text), versions, "{text}");
        }
    }
}
