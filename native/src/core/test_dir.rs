//! The one way a test makes a temporary folder (`testing.md` T9): a fresh folder under the
//! system temporary directory, named `dfw-native-<label>-<pid>-<n>-<nanos>`, removed when the
//! guard is dropped, so a test run leaves nothing in `$TMPDIR`. Test code only: unit
//! tests reach it through `core::util::test_dir`, the binary tests through `dfw::testing::test_dir`,
//! for which it is compiled into the library; product code may not use it (`tests/layers.rs`).
//! A test whose folder must outlive a spawned process keeps the guard until that process is done.

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::paths::{Places, Project};
#[cfg(unix)]
use crate::core::process::{command, Spawn};

/// Write a program a test then runs. Another process writes it: were the file open for writing in
/// this one while another thread starts a program, that child would hold it open until it runs its
/// own, and Linux refuses to run a file somebody has open for writing (ETXTBSY, "Text file busy").
#[cfg(unix)]
pub fn program(file: &Path, text: &str) {
    use std::io::Write;
    use std::process::Stdio;
    let script = ["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"];
    let plan = Spawn::direct("/bin/sh", script.map(String::from).to_vec());
    let write = || -> std::io::Result<bool> {
        let mut child = command(&plan).arg(file).stdin(Stdio::piped()).spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        Ok(child.wait()?.success())
    };
    let wrote = write();
    assert!(matches!(wrote, Ok(true)), "{}: {wrote:?}", file.display());
}

/// The start of every test folder's name.
pub const PREFIX: &str = "dfw-native-";

/// A temporary folder of one test; dropping it removes the folder and everything in it. It is also
/// the project in it, with the default places.
#[derive(Debug)]
pub struct TestDir {
    project: Project,
}

impl TestDir {
    /// A new, empty folder (its real path: macOS reaches its temporary directory through a
    /// symlink, and tests compare real paths). Unique per call: process id, a counter and the
    /// time.
    pub fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!(
            "{PREFIX}{label}-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // A folder that cannot be made fails the test at its first write, which names this path.
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.canonicalize().unwrap_or(dir);
        Self {
            project: Project::with(path, Places::default()),
        }
    }

    /// The same folder under another spelling of its path (the caller's own canonical form).
    pub fn respelled(mut self, spell: impl FnOnce(PathBuf) -> PathBuf) -> Self {
        let path = spell(self.project.to_path_buf());
        self.project = Project::with(path, Places::default());
        self
    }

    /// The folder's path.
    pub fn as_path(&self) -> &Path {
        &self.project
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        // A file a process still holds open (Windows) may keep it; nothing to report from a drop.
        let _ = std::fs::remove_dir_all(&self.project);
    }
}

impl Deref for TestDir {
    type Target = Project;
    fn deref(&self) -> &Project {
        &self.project
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        &self.project
    }
}

impl AsRef<OsStr> for TestDir {
    fn as_ref(&self) -> &OsStr {
        self.project.as_os_str()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    /// Programs are written and run while other threads start programs all the time. Linux ends this
    /// with "Text file busy" when the test process itself writes them.
    #[test]
    fn a_program_runs_however_many_others_are_started() {
        use std::process::Command;
        let dir = TestDir::new("program");
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        let _ = Command::new("/usr/bin/true").status();
                    }
                });
            }
            let ran: Vec<_> = (0..40)
                .map(|i| {
                    let file = dir.join(format!("p{i}"));
                    program(&file, "#!/bin/sh\nexit 7\n");
                    Command::new(&file).status().map(|s| s.code())
                })
                .collect();
            done.store(true, Ordering::Relaxed);
            for one in ran {
                assert!(matches!(one, Ok(Some(7))), "{one:?}");
            }
        });
    }
}
