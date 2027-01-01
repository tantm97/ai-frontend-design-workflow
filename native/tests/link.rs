//! `.dfw/link.json` in a code repository, end to end: which commands follow it to the design
//! project, and that the code repository stays as it is. And what `dfw init` leaves to git.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs directly"
)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use dfw::testing::test_dir::TestDir;
use dfw::testing::{layout, word};
use layout::{file, rel};
use word::{command, flag};

#[path = "support/home.rs"]
mod home;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");
const DESIGN: &str = "shop-design";
const CODE: &str = "shop-web";
const TO_DESIGN: &str = "../shop-design";
const SCREEN: &str = "home";
/// In `dfw status --json`: the next command.
const NEXT: &str = "next";

struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

/// `dfw <args>` in `cwd` with every home under `homes`.
fn dfw(homes: &Path, cwd: &Path, args: &[&str]) -> Ran {
    let mut cmd = home::command(DFW, cwd, &homes.join(".user"), &homes.join(".home"));
    cmd.args(args);
    let out = run::run(cmd, "");
    Ran {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A folder with a design project and a code repository, whose `src/` is the third value.
fn two_repositories(label: &str) -> (TestDir, PathBuf, PathBuf) {
    let top = TestDir::new(&format!("link-{label}"));
    let (design, src) = (top.join(DESIGN), top.join(CODE).join("src"));
    for dir in [design.join(rel::DESIGN), src.clone()] {
        fs::create_dir_all(dir).unwrap();
    }
    let made = dfw(&top, &design, &[command::INIT]);
    assert_eq!(made.code, 0, "{}", made.stderr);
    link(&top.join(CODE), TO_DESIGN);
    (top, design, src)
}

fn link(folder: &Path, to: &str) {
    fs::create_dir_all(folder.join(rel::DFW)).unwrap();
    let text = json!({ "schema": 1, "design": to }).to_string();
    fs::write(folder.join(rel::LINK), text).unwrap();
}

/// Every file of `dir` with its bytes.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

#[test]
fn status_in_the_code_is_that_of_the_design_project() {
    let (top, design, src) = two_repositories("status");
    let before = files(&top.join(CODE));
    let args = [command::STATUS, flag::JSON];
    let own = dfw(&top, &design, &args);
    let linked = dfw(&top, &src, &args);
    let read = |ran: &Ran| serde_json::from_str::<Value>(&ran.stdout).unwrap();
    let (mut own_answer, mut answer) = (read(&own), read(&linked));
    // The next command names the project: without it, it would work on the code repository.
    let next = answer[NEXT].take();
    assert!(next.as_str().unwrap().contains(flag::ROOT), "{next}");
    own_answer[NEXT].take();
    assert_eq!((linked.code, answer), (0, own_answer));
    assert!(own.stderr.is_empty(), "{}", own.stderr);
    assert_eq!(linked.stderr.lines().count(), 1, "{}", linked.stderr);
    for part in [DESIGN, file::LINK] {
        assert!(linked.stderr.contains(part), "{}", linked.stderr);
    }
    assert_eq!(files(&top.join(CODE)), before);
}

/// These ask for the design project: with nothing approved there, it is the one that refuses.
#[test]
fn handoff_and_verify_go_to_the_design_project() {
    let (top, design, src) = two_repositories("reading");
    let url = "http://127.0.0.1:9";
    for args in [
        &[command::HANDOFF][..],
        &[command::HANDOFF, flag::SCREENS, SCREEN],
        &[command::HANDOFF, "--app", "shop"],
        &[command::VERIFY, flag::SCREENS, SCREEN, flag::URL, url],
    ] {
        let own = dfw(&top, &design, args);
        let linked = dfw(&top, &src, args);
        assert_eq!((own.code, linked.code), (1, 1), "{args:?}");
        // The same words; a command among them names the project (`"dfw init --root <design>"`).
        for part in own.stderr.split('"') {
            assert!(linked.stderr.contains(part), "{}", linked.stderr);
        }
    }
}

#[test]
fn every_other_command_stays_and_names_the_project() {
    let (top, design, src) = two_repositories("staying");
    let before = (files(&top.join(CODE)), files(&design));
    for args in [
        &[command::APPROVE, "G1", flag::NOTE, "ok"][..],
        &[command::PAUSE],
        &[command::INIT, flag::ROOT, &top.join(CODE).to_string_lossy()],
    ] {
        let ran = dfw(&top, &src, args);
        assert_eq!(ran.code, 1, "{args:?}");
        for part in [file::LINK, flag::ROOT] {
            assert!(ran.stderr.contains(part), "{args:?}: {}", ran.stderr);
        }
    }
    assert_eq!((files(&top.join(CODE)), files(&design)), before);
}

/// The root of a new project would be the git repository above the folder with the link.
#[test]
fn init_starts_no_second_project_above_a_link() {
    let (top, _, _) = two_repositories("above");
    let mono = top.join("mono");
    let web = mono.join("web");
    fs::create_dir_all(mono.join(rel::GIT)).unwrap();
    link(&web, "../../shop-design");
    let before = files(&mono);
    let ran = dfw(&top, &web, &[command::INIT]);
    assert_eq!(
        (ran.code, ran.stderr.lines().count()),
        (1, 1),
        "{}",
        ran.stderr
    );
    assert!(ran.stderr.contains(file::LINK), "{}", ran.stderr);
    assert_eq!(files(&mono), before);
}

/// A link below a project: the nearest decides for the commands that follow it, and the others
/// look past it.
#[test]
fn a_link_below_a_project_is_passed_by_the_other_commands() {
    let (top, _, _) = two_repositories("below");
    let shop = top.join("shop");
    let web = shop.join("web");
    fs::create_dir_all(shop.join(rel::DESIGN)).unwrap();
    assert_eq!(dfw(&top, &shop, &[command::INIT]).code, 0);
    link(&web, "../../shop-design");
    let status = dfw(&top, &web, &[command::STATUS]);
    assert!(status.stderr.contains(DESIGN), "{}", status.stderr);
    let paused = dfw(&top, &web, &[command::PAUSE]);
    assert_eq!((paused.code, paused.stderr.as_str()), (0, ""));
    let state = fs::read_to_string(shop.join(rel::STATE)).unwrap();
    assert!(state.contains("\"active\": false"), "{state}");
}

#[test]
fn a_link_that_leads_nowhere_is_an_error() {
    let (top, _, src) = two_repositories("nowhere");
    for to in [
        "../gone",
        "/srv/x",
        r"\\host\share",
        "C:/x",
        "//host/share/x",
    ] {
        link(&top.join(CODE), to);
        let ran = dfw(&top, &src, &[command::STATUS]);
        assert_eq!((ran.code, ran.stdout.as_str()), (1, ""), "{to}");
        for part in [file::LINK, flag::ROOT] {
            assert!(ran.stderr.contains(part), "{to}: {}", ran.stderr);
        }
    }
}

#[test]
fn init_names_what_belongs_to_one_machine_and_keeps_a_list_that_is_there() {
    const OWN: &str = "mine\n";
    let top = TestDir::new("link-ignore");
    let list = |project: &Path| project.join(rel::DFW).join(file::GITIGNORE);
    let (new, old) = (top.join("new"), top.join("old"));
    for project in [&new, &old] {
        fs::create_dir_all(project.join(rel::DESIGN)).unwrap();
        fs::create_dir_all(project.join(rel::DFW)).unwrap();
    }
    fs::write(list(&old), OWN).unwrap();
    for project in [&new, &old] {
        assert_eq!(dfw(&top, project, &[command::INIT]).code, 0);
    }
    assert_eq!(fs::read_to_string(list(&old)).unwrap(), OWN);
    let ignored = fs::read_to_string(list(&new)).unwrap();
    let ignored: Vec<&str> = ignored.lines().collect();
    for machine in [
        "edits/",
        "build/",
        file::LAYOUT_CACHE,
        "*.tmp",
        "reviews/.lock",
    ] {
        assert!(ignored.contains(&machine), "{machine}: {ignored:?}");
    }
    for shared in [file::STATE, file::CONFIG, file::DECISIONS, file::REVIEWS] {
        assert!(!ignored.contains(&shared), "{shared}: {ignored:?}");
    }
}
