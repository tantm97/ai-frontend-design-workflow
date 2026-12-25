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

/// Everything in `dir` in one commit, by nobody in particular.
#[allow(dead_code, reason = "not every test file commits")]
pub fn commit(dir: &Path) {
    let git = |args: &[&str]| {
        let ran = Command::new("git").arg("-C").arg(dir).args(args).status();
        assert!(ran.unwrap().success(), "{args:?}");
    };
    git(&["add", "-A"]);
    let who = ["-c", "user.name=test", "-c", "user.email=test@example.com"];
    let commit = ["commit", "-q", "--no-gpg-sign", "--no-verify", "-m", "test"];
    git(&[&who[..], &commit].concat());
}
