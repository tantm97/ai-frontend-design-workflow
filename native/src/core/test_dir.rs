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
