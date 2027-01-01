//! `dfw` run from a folder above the project: what needs a workflow refuses and leaves nothing
//! there, and the commands dfw prints work from where the person stands.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs and std::process directly"
)]

use std::fs;
use std::path::Path;
use std::process::Command;

use dfw::testing::layout;
use dfw::testing::test_dir::TestDir;
use dfw::testing::word::{command, flag};

#[path = "support/home.rs"]
mod home;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");
/// The project of these tests: its name needs quotes in a shell.
const PROJECT: &str = "my shop";
const WAIT: [&str; 4] = [command::COMMENTS, "wait", "--timeout", "1"];

/// The exit code of `dfw <args>` run in `here`, and all it printed.
fn dfw(here: &Path, homes: &Path, args: &[&str]) -> (i32, String) {
    let user = homes.join(".user");
    let mut cmd: Command = home::command(DFW, here, &user, &homes.join(".home"));
    cmd.args(args);
    let done = run::run(cmd, "");
    let text = [done.stdout, done.stderr].map(|t| String::from_utf8_lossy(&t).into_owned());
    (done.status.code().unwrap_or(-1), text.concat())
}

/// A folder with one project below it.
fn above(label: &str) -> (TestDir, TestDir) {
    let homes = TestDir::new(&format!("{label}-homes"));
    let dir = TestDir::new(label);
    let project = dir.join(PROJECT);
    fs::create_dir_all(&project).unwrap();
    let made = dfw(&project, &homes, &[command::INIT, "--product", "Shop"]);
    assert_eq!(made.0, 0, "{}", made.1);
    (dir, homes)
}

/// What is in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// `dfw <args>` refuses in `dir`, names the project below and leaves nothing.
fn refuses(dir: &Path, homes: &Path, args: &[&str]) {
    let (code, text) = dfw(dir, homes, args);
    assert_eq!(code, 1, "{args:?}: {text}");
    for part in [PROJECT, flag::ROOT] {
        assert!(text.contains(part), "{args:?} does not say {part}: {text}");
    }
    assert_eq!(names(dir), [PROJECT], "{args:?} left something");
}

#[test]
fn a_command_of_the_project_refuses_above_it_and_writes_nothing() {
    let (dir, homes) = above("above-refuses");
    refuses(&dir, &homes, &[command::COMMENTS, "inbox"]);
    refuses(&dir, &homes, &WAIT);
    refuses(&dir, &homes, &[command::STUDIO, "start"]);
    refuses(&dir, &homes, &[command::LAYOUT, command::CHECK]);
    refuses(&dir, &homes, &[command::IDEA, "list"]);
}

#[test]
fn a_command_that_dfw_prints_carries_the_project() {
    let (dir, homes) = above("above-hints");
    let root = dir.join(PROJECT);
    let root_arg = root.to_string_lossy().into_owned();
    let (code, text) = dfw(
        &dir,
        &homes,
        &[&WAIT[..], &[flag::ROOT, &root_arg]].concat(),
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("dfw comments wait --root "), "{text}");
    assert!(text.contains(PROJECT), "no project in {text}");
    let (_, inside) = dfw(&root, &homes, &WAIT);
    assert!(!inside.contains(flag::ROOT), "not needed there: {inside}");
}

#[test]
fn a_named_file_that_is_not_there_is_no_pass() {
    let (dir, homes) = above("above-missing");
    let gone = format!("{}/gone.html", layout::rel::DESIGN);
    for name in [command::LINT, command::CHECK] {
        let (code, text) = dfw(&dir.join(PROJECT), &homes, &[name, &gone]);
        let said = text.contains(&format!("No such file: {gone}"));
        assert!(code == 1 && said, "{name}: {code} {text}");
    }
}

/// A review of a running app, and a Studio of a design without the workflow, tell the agent to run
/// `dfw comments wait`: it works there.
#[test]
fn comments_are_waited_for_where_a_review_runs_without_a_workflow() {
    let homes = TestDir::new("wait-homes");
    for record in [layout::file::REVIEW, layout::file::STUDIO] {
        let dir = TestDir::new("wait-review");
        assert_eq!(dfw(&dir, &homes, &WAIT).0, 1, "nothing is there yet");
        fs::create_dir_all(dir.join(layout::file::DFW)).unwrap();
        fs::write(dir.join(layout::file::DFW).join(record), "{}").unwrap();
        let (code, text) = dfw(&dir, &homes, &WAIT);
        assert!(code == 0 && text.contains("No new comments"), "{text}");
    }
    let dir = TestDir::new("wait-design");
    fs::create_dir_all(dir.join(layout::rel::DESIGN)).unwrap();
    fs::write(
        dir.join(layout::rel::DESIGN).join(layout::file::MANIFEST),
        "{}",
    )
    .unwrap();
    assert_eq!(dfw(&dir, &homes, &WAIT).0, 0);
}
