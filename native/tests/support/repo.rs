//! A git repository for a test's project: `dfw approve G2` refuses without one.

use std::path::Path;
use std::process::Command;

/// `git init` in `dir`, without the hooks a machine's own template would copy.
pub fn init(dir: &Path) {
    let ran = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["init", "-q", "--template="])
        .status();
    assert!(ran.unwrap().success());
}
