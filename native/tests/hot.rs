//! Tests of the hot path that need the built binary: hook calls as a host makes them, the
//! reviews lock under several writer processes, and the command line from `dfw init` on.
//! Ported from tests/unit/*.test.mjs; each test names its JavaScript original.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs and std::process directly"
)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use dfw::testing::test_dir::TestDir;
use dfw::testing::{fixture, host_id, layout, names, wire, word};
use layout::{file, rel};

use wire::{patch, reply, tool};

use word::{command, flag, hook_name, sub};

use fixture::{
    APP_ENTRY, BUTTON_MASTER, DEMO_PAGE, HANDOFF_NOTE, HTML_FILE, OTHER_HTML_FILE, SCREEN,
    SCREEN_PAGE,
};

#[path = "support/home.rs"]
mod home;
#[path = "support/repo.rs"]
mod repo;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");
/// The component the CLI test copies and lists (its master is [`BUTTON_MASTER`]).
const BUTTON: &str = "button";
/// The keys of `dfw lang status`: whether this session chose a language, and the last one used.
const CHOSEN: &str = "chosen";
const LAST_USED: &str = "lastUsed";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// A fresh, empty folder (its real path), removed when the guard is dropped.
fn tmp_dir(label: &str) -> TestDir {
    TestDir::new(&format!("hot-{label}"))
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of the fixture project (it has `design/`, so `dfw init` runs natively).
fn fixture_project(label: &str) -> TestDir {
    let root = tmp_dir(label);
    copy_tree(&repo().join("tests/fixtures/penpot/project"), &root);
    root
}

/// What a run printed and how it ended.
struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Ran {
    /// The output of a run that must have succeeded.
    fn ok(self) -> String {
        assert_eq!(self.code, 0, "stderr: {}", self.stderr);
        self.stdout
    }

    fn json(self) -> Value {
        serde_json::from_str(&self.ok()).unwrap()
    }
}

/// `dfw <args>` in `root` with a clean environment: nothing of the session that runs the tests
/// (project folder, host, session id, env file) reaches the binary.
fn dfw_command(root: &Path, args: &[&str]) -> Command {
    // An empty user home: no engine or tool the machine has installed is found.
    let mut cmd = home::command(DFW, root, &root.join(".user"), &root.join(".home"));
    cmd.args(args);
    for name in ["IMPECCABLE_BIN", "IMPECCABLE_HOME"] {
        cmd.env_remove(name);
    }
    cmd.env("DFW_PLUGIN_ROOT", repo().join("core"));
    cmd
}

fn run(cmd: Command, stdin: &str) -> Ran {
    let out = run::run(cmd, stdin);
    Ran {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn cli(root: &Path, args: &[&str]) -> Ran {
    run(dfw_command(root, args), "")
}

/// A host that never closes the hook's stdin: the hook ends by itself, and its answer is the one of
/// every failing hook.
#[test]
fn a_hook_that_waits_too_long_lets_the_session_go_on() {
    let root = fixture_project("hook-limit");
    let started = std::time::Instant::now();
    let hooks: Vec<_> = [hook_name::PRE_TOOL_USE, hook_name::STOP]
        .into_iter()
        .map(|name| {
            let mut child = home::start(
                dfw_command(&root, &[command::HOOK, name])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped()),
            );
            let open = child.stdin.take().unwrap();
            (child, open)
        })
        .collect();
    for (child, open) in hooks {
        let out = child.wait_with_output().unwrap();
        drop(open);
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stdout.is_empty());
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("no answer within 8 seconds"), "{said}");
    }
    assert!(started.elapsed().as_secs() >= 8);
}

/// A host may not expect that the hook ends before all of the payload is written (a broken pipe): each
/// hook reads it first, whatever it answers. The payload is larger than what a pipe holds.
#[test]
fn every_hook_reads_the_whole_payload() {
    let root = fixture_project("whole-payload");
    cli(&root, &[command::INIT]).ok();
    let payload = json!({ "cwd": root.as_path(), "text": "x".repeat(1 << 20) }).to_string();
    let read = |args: &[&str]| {
        let mut child = home::start(
            dfw_command(&root, args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        let written = child.stdin.take().unwrap().write_all(payload.as_bytes());
        let out = child.wait_with_output().unwrap();
        assert!(written.is_ok(), "{args:?}: {written:?}");
        assert_eq!(out.status.code(), Some(0), "{args:?}");
    };
    for name in [
        hook_name::SESSION_START,
        hook_name::PRE_TOOL_USE,
        hook_name::POST_TOOL_USE,
        hook_name::USER_PROMPT_SUBMIT,
        hook_name::STOP,
    ] {
        read(&[command::HOOK, name]);
        // A flag without its value is refused after the payload is read, too.
        read(&[command::HOOK, name, flag::HOST]);
    }
}

/// The whole payload arrived but stdin stays open, as when a process the host started at the same
/// moment inherited the pipe: the refusal is given, not lost at the limit.
#[test]
fn a_payload_is_answered_while_stdin_stays_open() {
    let root = fixture_project("open-stdin");
    cli(&root, &[command::INIT]).ok();
    let input = json!({ "tool_name": tool::WRITE, "tool_input": { "file_path": root.join(rel::STATE) }, "cwd": root.as_path() });
    let asked = |hook: &str, payload: &str| {
        let mut child = home::start(
            dfw_command(&root, &[command::HOOK, hook])
                .env("CLAUDE_PROJECT_DIR", root.root())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        );
        let mut open = child.stdin.take().unwrap();
        open.write_all(payload.as_bytes()).unwrap();
        (child, open)
    };
    let runs = [input.to_string(), format!(" {input:#}\n")]
        .map(|payload| asked(hook_name::PRE_TOOL_USE, &payload));
    for (child, open) in runs {
        let out = child.wait_with_output().unwrap();
        drop(open);
        let said = String::from_utf8_lossy(&out.stderr);
        // Empty when the hook waited for the end of stdin until its limit.
        let answer: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{said}"));
        assert_eq!(
            answer[reply::HOOK_SPECIFIC_OUTPUT][reply::PERMISSION_DECISION],
            reply::DENY
        );
    }
}

/// The host closed stdin, and the hook waits for a file nobody writes: the limit holds there, too.
/// While a design is locked, a write that was not checked is refused.
#[cfg(unix)]
#[test]
fn a_hook_that_waits_for_a_file_lets_the_session_go_on() {
    for (label, locked) in [("hook-limit-file", false), ("hook-limit-locked", true)] {
        waits_for_a_file(label, locked);
    }
}

/// An edit of a page that is a pipe, in a project where the gate lets that page be edited.
#[cfg(unix)]
fn waits_for_a_file(label: &str, locked: bool) {
    let root = fixture_project(label);
    cli(&root, &[command::INIT]).ok();
    if locked {
        let file = root.join(rel::STATE);
        let mut state: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        state["design"]["locked"] = json!(true);
        fs::write(&file, state.to_string()).unwrap();
        let config = json!({ "gate": { "allow": [rel::design(OTHER_HTML_FILE)] } });
        fs::write(root.join(rel::CONFIG), config.to_string()).unwrap();
    }
    let page = root.join(rel::design(OTHER_HTML_FILE));
    let made = Command::new("mkfifo").arg(&page).status().unwrap();
    assert!(made.success());
    let input = json!({ "tool_name": tool::EDIT, "tool_input": { "file_path": path_str(&page), "old_string": "x" } });
    let mut child = home::start(
        dfw_command(&root, &[command::HOOK, hook_name::PRE_TOOL_USE])
            .env("CLAUDE_PROJECT_DIR", root.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.to_string().as_bytes()).unwrap();
    drop(stdin);
    let started = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed().as_secs() > 20 {
            child.kill().unwrap();
            break;
        }
        // T12: polls a process this test started.
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "it did not end by itself");
    let answer = String::from_utf8_lossy(&out.stdout);
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(answer.contains(reply::DENY), locked, "{answer}{said}");
    assert_eq!(answer.is_empty(), !locked);
    assert_eq!(
        said.contains("no answer within 8 seconds"),
        !locked,
        "{said}"
    );
}

/// `dfw hook <name>` with a payload, the project given the way Claude Code gives it.
fn hook(root: &Path, name: &str, input: &Value) -> String {
    let mut cmd = dfw_command(root, &[command::HOOK, name]);
    cmd.env("CLAUDE_PROJECT_DIR", root);
    run(cmd, &input.to_string()).ok()
}

fn node_available() -> bool {
    Command::new("node")
        .arg(flag::VERSION)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// hooks: pre-tool-use denies a gate file, allows app code, fails open on bad input (tests/unit/dfw.test.mjs)
#[test]
fn hooks_pre_tool_use_denies_gate_files_fails_open_on_bad_input() {
    let root = fixture_project("pre");
    cli(&root, &[command::INIT]).ok();
    let run_hook = |tool: &str, file: &str| {
        hook(
            &root,
            hook_name::PRE_TOOL_USE,
            &json!({ "tool_name": tool, "tool_input": { "file_path": root.join(file) }, "cwd": root.as_path() }),
        )
    };
    let deny: Value = serde_json::from_str(&run_hook(tool::WRITE, rel::STATE)).unwrap();
    assert_eq!(
        deny[reply::HOOK_SPECIFIC_OUTPUT][reply::PERMISSION_DECISION],
        reply::DENY
    );
    assert_eq!(run_hook(tool::WRITE, &rel::design(OTHER_HTML_FILE)), "");
    assert_eq!(run_hook(tool::WRITE, APP_ENTRY), "", "app code");
    assert_eq!(run_hook("Read", rel::STATE), "");
    let mut bad = dfw_command(&root, &[command::HOOK, hook_name::PRE_TOOL_USE]);
    bad.env("CLAUDE_PROJECT_DIR", &root);
    let bad = run(bad, "not json");
    assert_eq!((bad.code, bad.stdout.as_str()), (0, ""));
}

/// The pre-tool-use hook denies a Write of a frozen snapshot or a gate file under another letter
/// case on every operating system and volume, and of the folder `design/approved` links to by its
/// real name; each reply names its reason.
#[test]
fn pre_tool_use_denies_protected_paths_in_another_case_and_through_a_link() {
    const FROZEN_REASON: &str = "is part of a frozen, approved design snapshot";
    const GATE_REASON: &str = "holds dfw's gates";
    let root = fixture_project("case");
    cli(&root, &[command::INIT]).ok();
    fs::create_dir_all(root.join(rel::approved("v1"))).unwrap();
    let reason = |file: &str| -> String {
        let out = hook(
            &root,
            hook_name::PRE_TOOL_USE,
            &json!({ "tool_name": tool::WRITE, "tool_input": { "file_path": root.join(file) }, "cwd": root.as_path() }),
        );
        let reply: Value =
            serde_json::from_str(&out).unwrap_or_else(|_| panic!("allowed: {file}: {out}"));
        let decided = &reply[reply::HOOK_SPECIFIC_OUTPUT];
        assert_eq!(decided[reply::PERMISSION_DECISION], reply::DENY, "{file}");
        decided[reply::PERMISSION_DECISION_REASON]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let frozen = reason(&rel::approved(HTML_FILE).replacen(file::APPROVED, "Approved", 1));
    assert!(frozen.contains(FROZEN_REASON), "{frozen}");
    let gate = reason(&rel::STATE.to_uppercase());
    assert!(gate.contains(GATE_REASON), "{gate}");
    #[cfg(unix)]
    {
        use fixture::SNAPSHOTS_DIR;
        let snapshots = rel::design(SNAPSHOTS_DIR);
        fs::rename(root.join(rel::APPROVED), root.join(&snapshots)).unwrap();
        std::os::unix::fs::symlink(SNAPSHOTS_DIR, root.join(rel::APPROVED)).unwrap();
        let by_real_name = rel::join(&snapshots, HTML_FILE);
        let linked = reason(&by_real_name);
        assert!(
            linked.starts_with(&format!("dfw gate: \"{by_real_name}\" {FROZEN_REASON}")),
            "{linked}"
        );
        assert!(!root.join(&by_real_name).exists());
    }
}

/// hook CLI: --host copilot denies in Copilot format (tests/unit/host.test.mjs)
#[test]
fn hook_cli_host_copilot_denies_in_copilot_format() {
    let root = fixture_project(host_id::COPILOT);
    cli(&root, &[command::INIT, flag::ROOT, &path_str(&root)]).ok();
    // No project folder in the environment: the payload's cwd names the project.
    let run_hook = |input: Value, host: Option<&str>| {
        let mut args = vec![command::HOOK, hook_name::PRE_TOOL_USE];
        if let Some(host) = host {
            args.extend([flag::HOST, host]);
        }
        run(dfw_command(&root, &args), &input.to_string()).ok()
    };
    let create = |path: &str| json!({ "cwd": root.as_path(), "toolName": tool::alias::CREATE, "toolArgs": json!({ "path": path }).to_string() });
    let out: Value =
        serde_json::from_str(&run_hook(create(rel::STATE), Some(host_id::COPILOT))).unwrap();
    assert_eq!(out[reply::PERMISSION_DECISION], reply::DENY);
    assert_eq!(
        run_hook(create(&rel::design(HTML_FILE)), Some(host_id::COPILOT)),
        ""
    );
    let claude: Value = serde_json::from_str(&run_hook(
        json!({ "cwd": root.as_path(), "tool_name": tool::WRITE, "tool_input": { "file_path": root.join(rel::STATE) } }),
        None,
    ))
    .unwrap();
    assert_eq!(
        claude[reply::HOOK_SPECIFIC_OUTPUT][reply::PERMISSION_DECISION],
        reply::DENY
    );
    // Relative patch paths resolve against the session cwd (here .dfw/), not the project root.
    let patch = |cwd: &Path, file: &str| {
        run_hook(
            json!({ "cwd": cwd, "toolName": tool::alias::APPLY_PATCH, "toolArgs": patch::body(&[(patch::ADD, file)]) }),
            Some(host_id::COPILOT),
        )
    };
    let in_dfw = root.join(rel::DFW);
    assert_eq!(patch(&root, file::STATE), "");
    let denied: Value = serde_json::from_str(&patch(&in_dfw, file::STATE)).unwrap();
    assert_eq!(denied[reply::PERMISSION_DECISION], reply::DENY);
}

/// hooks: user-prompt-submit and stop inject undelivered comments once (tests/unit/inbox.test.mjs)
#[test]
fn hooks_user_prompt_submit_and_stop_inject_undelivered_comments_once() {
    let root = fixture_project("inbox");
    cli(&root, &[command::INIT]).ok();
    let add = |input: Value| {
        cli(
            &root,
            &[command::COMMENTS, sub::ADD, flag::JSON, &input.to_string()],
        )
        .ok();
    };
    let prompt = json!({ "cwd": root.as_path(), "prompt": "hi" });
    assert_eq!(
        hook(&root, hook_name::USER_PROMPT_SUBMIT, &prompt).trim(),
        ""
    );
    const COMMENT: &str = "Too much padding";
    add(json!({ "comment": COMMENT, "screen": "history", "target": { "dfwId": "history.table" } }));
    let ups: Value =
        serde_json::from_str(&hook(&root, hook_name::USER_PROMPT_SUBMIT, &prompt)).unwrap();
    assert!(ups[reply::HOOK_SPECIFIC_OUTPUT][reply::ADDITIONAL_CONTEXT]
        .as_str()
        .unwrap()
        .contains(COMMENT));
    assert_eq!(
        hook(&root, hook_name::STOP, &json!({ "cwd": root.as_path() })).trim(),
        ""
    );
    add(json!({ "comment": "Use the danger variant", "screen": "assets" }));
    let st: Value = serde_json::from_str(&hook(
        &root,
        hook_name::STOP,
        &json!({ "cwd": root.as_path() }),
    ))
    .unwrap();
    assert_eq!(st[reply::DECISION], reply::BLOCK);
    assert!(st[reply::REASON]
        .as_str()
        .unwrap()
        .contains("danger variant"));
    add(json!({ "comment": "x" }));
    let looping = json!({ "cwd": root.as_path(), "stop_hook_active": true });
    assert_eq!(
        hook(&root, hook_name::STOP, &looping).trim(),
        "",
        "never loops"
    );
}

/// presence: written only for an edit the gate allows (tests/unit/studio-presence.test.mjs)
#[test]
fn presence_written_only_for_an_edit_the_gate_allows() {
    let root = fixture_project("presence");
    fs::create_dir_all(root.join(rel::REVIEWS)).unwrap();
    fs::write(
        root.join(rel::STATE),
        json!({ "mode": names::mode::DESIGN, "phase": "concepts", "active": true, "design": { "version": 1, "status": "draft", "locked": false, "approved": [] }, "gates": {} }).to_string(),
    )
    .unwrap();
    let file = root.join(rel::screen(DEMO_PAGE));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "<main data-dfw-id=\"demo.main\">\n  <h1 data-dfw-id=\"demo.title\">Hello</h1>\n  <p>Plain line</p>\n  <dfw-use c=\"button\" id=\"demo.cta\">Go</dfw-use>\n  <span>After</span>\n</main>\n").unwrap();
    let note = root.join(rel::join(rel::DFW, file::PRESENCE));
    let edit = |f: &Path| {
        let mut cmd = dfw_command(&root, &[command::HOOK, hook_name::PRE_TOOL_USE]);
        cmd.env("DFW_PROJECT_DIR", &root);
        let input = json!({ "cwd": root.as_path(), "tool_name": tool::EDIT, "tool_input": { "file_path": f, "old_string": "Hello", "new_string": "Hi" } });
        run(cmd, &input.to_string()).ok()
    };
    assert!(
        edit(&root.join(rel::approved(HTML_FILE))).contains("\"permissionDecision\":\"deny\""),
        "a snapshot is frozen"
    );
    assert!(!note.exists());
    assert_eq!(edit(&file), "");
    let written: Value = serde_json::from_str(&fs::read_to_string(&note).unwrap()).unwrap();
    assert_eq!(written["dfwId"], "demo.title");
}

/// Reading a state of 0.6 converts it in memory only: `dfw status` and every hook leave the file's
/// bytes. The first command that saves writes schema 2 and one `upgrade` event.
#[test]
fn reading_an_old_state_writes_nothing() {
    let root = fixture_project("old-state");
    let old = r#"{"schema":1,"product":"Shop","mode":"implement-approved","phase":"implement","active":true,"design":{"version":2,"status":"approved","locked":true,"approved":[{"version":"v2"}]},"gates":{"G1":null,"DS":null,"G2":{"note":"ok"},"G3":{"note":"Vue"},"G4":null},"waived":{},"history":[],"mine":1}"#;
    let state = root.join(rel::STATE);
    fs::create_dir_all(root.join(rel::DFW)).unwrap();
    fs::write(&state, old).unwrap();
    let unchanged = |by: &str| assert_eq!(fs::read_to_string(&state).unwrap(), old, "{by}");

    let status = cli(&root, &[command::STATUS]).ok();
    assert!(status.contains("mode=design phase=verify"), "{status}");
    unchanged(command::STATUS);
    let screen = root.join(rel::screen(DEMO_PAGE));
    for name in [
        hook_name::SESSION_START,
        hook_name::USER_PROMPT_SUBMIT,
        hook_name::PRE_TOOL_USE,
        hook_name::POST_TOOL_USE,
        hook_name::STOP,
    ] {
        let input = json!({ "cwd": root.as_path(), "session_id": "old", "tool_name": tool::WRITE, "tool_input": { "file_path": screen } });
        let answer = hook(&root, name, &input);
        if name == hook_name::PRE_TOOL_USE {
            assert!(answer.contains(reply::DENY), "still locked: {answer}");
        }
        unchanged(name);
    }

    cli(&root, &[command::PAUSE]).ok();
    let saved: Value = serde_json::from_str(&fs::read_to_string(&state).unwrap()).unwrap();
    assert_eq!((&saved["schema"], &saved["mine"]), (&json!(2), &json!(1)));
    let upgrades = saved["history"].as_array().unwrap().iter();
    assert_eq!(upgrades.filter(|e| e["event"] == "upgrade").count(), 1);
}

/// Every file under `dir` with its bytes, in order.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

/// What dfw generates on the way of a check, a hook or a Studio edit stays as it was approved
/// while the design is locked, also while the workflow is paused; an open design gets it again.
#[test]
fn generated_css_of_a_locked_design_is_left_alone() {
    let root = fixture_project("frozen-css");
    fs::create_dir_all(root.join(rel::DFW)).unwrap();
    let state = |locked: bool, active: bool| {
        let state = json!({ "active": active, "design": { "version": 3, "locked": locked } });
        fs::write(root.join(rel::STATE), state.to_string()).unwrap();
    };
    let css = root.join(rel::COMPONENTS_CSS);
    // What another version of dfw generated.
    fs::write(&css, "/* another dfw */\n").unwrap();
    let design = root.join(rel::DESIGN);
    let master = fs::read_dir(root.join(rel::COMPONENTS)).unwrap().next();
    let master = master.unwrap().unwrap().path();
    let edited = json!({ "cwd": root.as_path(), "session_id": "css", "tool_name": tool::WRITE, "tool_input": { "file_path": master } });
    let approved = tree(&design);
    for active in [true, false] {
        state(true, active);
        cli(&root, &[command::CHECK]);
        hook(&root, hook_name::POST_TOOL_USE, &edited);
        assert!(tree(&design) == approved, "active: {active}");
    }
    state(false, true);
    hook(&root, hook_name::POST_TOOL_USE, &edited);
    assert!(fs::read_to_string(&css).unwrap().contains(rel::COMPONENTS));
}

/// comments from concurrent processes are all stored with unique ids (tests/unit/studio-guard.test.mjs)
#[test]
fn comments_from_concurrent_processes_are_all_stored_with_unique_ids() {
    let root = fixture_project("lock");
    fs::create_dir_all(root.join(rel::REVIEWS)).unwrap();
    fs::write(
        root.join(rel::STATE),
        r#"{"design":{"version":1,"status":"draft","locked":false}}"#,
    )
    .unwrap();
    cli(
        &root,
        &[
            command::COMMENTS,
            sub::ADD,
            flag::JSON,
            r#"{"comment":"first"}"#,
        ],
    )
    .ok();
    let root_arg = path_str(&root);
    // Three writer processes at once, 40 comments each, as the Studio server and the CLI do.
    let writers: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|tag| {
            let args = [command::DEBUG, "hot", "add-comments", &root_arg, tag, "40"];
            home::start(
                dfw_command(&root, &args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped()),
            )
        })
        .collect();
    for writer in writers {
        let out = writer.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let all = cli(&root, &[command::COMMENTS, sub::LIST, flag::JSON]).json();
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 121);
    let ids: std::collections::HashSet<&str> =
        all.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 121);
    assert!(!root
        .join(rel::join(rel::REVIEWS, file::REVIEWS_LOCK))
        .exists());
}

/// language: asked once per session, last used remembered (tests/unit/dfw.test.mjs)
#[test]
fn language_asked_once_per_session_last_used_remembered() {
    let root = tmp_dir("lang");
    const SESSION: &str = "abc";
    let st = cli(&root, &[command::LANG, sub::STATUS, flag::SESSION, SESSION]).json();
    assert_eq!(st[CHOSEN], false);
    assert_eq!(st[LAST_USED], "en");
    cli(
        &root,
        &[command::LANG, sub::SET, "vi", flag::SESSION, SESSION],
    )
    .ok();
    assert_eq!(
        cli(&root, &[command::LANG, sub::STATUS, flag::SESSION, SESSION]).json()[CHOSEN],
        true
    );
    let other = cli(&root, &[command::LANG, sub::STATUS, flag::SESSION, "def"]).json();
    assert_eq!(other[CHOSEN], false, "new session asks again");
    assert_eq!(other[LAST_USED], "vi", "offers last used as default");
}

/// `dfw <args>` in `root` with the browser pinned to a stand-in file, so the machine's own
/// browsers are never looked at: axe's reason is "axe-core not downloaded" whether or not the
/// machine has a Chrome (the arm64 release runner has none). Nothing these commands run starts it.
fn cli_without_machine_browser(root: &Path, args: &[&str]) -> Ran {
    let browser = root.join(".browser-stand-in");
    if !browser.exists() {
        fs::write(&browser, "").unwrap();
    }
    let mut cmd = dfw_command(root, args);
    cmd.env("DFW_BROWSER", &browser).env_remove("CHROME_PATH");
    run(cmd, "")
}

/// The Impeccable engine's NOT VERIFIED reason in an empty home. It depends on the system's C
/// library, read from /bin/sh (no variable overrides it): Linux without glibc has no engine build.
const ENGINE_NOT_VERIFIED: [&str; 2] = [
    "NOT VERIFIED: impeccable (Engine not downloaded yet",
    "NOT VERIFIED: impeccable (No Impeccable engine build for Linux without glibc",
];

/// cli: init, gates, approve G2 blocked by MUST findings (tests/unit/dfw.test.mjs)
///
/// The native commands (phase, approve G1, status, decisions) run between the ones still
/// forwarded to Node (init of an empty folder, system, approve DS/G2, stack, handoff), on the
/// same state file.
#[test]
fn cli_init_gates_approve_g2_blocked_by_must_findings() {
    if !node_available() {
        eprintln!("skipped: node is not on PATH (this case also runs the forwarded commands)");
        return;
    }
    let root = tmp_dir("cli");
    let cli = cli_without_machine_browser;
    let ok = |args: &[&str]| cli(&root, args).ok();
    let fails = |args: &[&str], with: &str| {
        let r = cli(&root, args);
        assert_ne!(r.code, 0, "{args:?} should fail");
        assert!(r.stderr.contains(with), "{args:?}: {}", r.stderr);
    };
    ok(&[command::INIT, flag::PRODUCT, "Test"]);
    assert!(root.join(rel::PRODUCT_DOC).exists());
    assert!(root.join(rel::join(rel::TOKENS, file::TOKENS_CSS)).exists());
    fails(&[command::PHASE, names::phase::CONCEPTS], "G1");
    ok(&[command::PHASE, names::phase::DIRECTION]);
    ok(&[command::APPROVE, "G1", flag::NOTE, "Direction A"]);
    fails(&[command::PHASE, names::phase::CONCEPTS], "DS");
    ok(&[command::PHASE, names::phase::SYSTEM]);
    fails(
        &[command::APPROVE, "DS", flag::NOTE, "x"],
        "needs a design system",
    );
    fails(
        &[command::SYSTEM, sub::INIT, "--only", BUTTON],
        "--only was removed",
    );
    assert!(ok(&[command::SYSTEM, sub::INIT, "--preset", "industrial"])
        .contains("No components were copied"));
    assert!(ok(&[command::SYSTEM, "ref"]).contains(BUTTON));
    fs::write(root.join(rel::component(BUTTON_MASTER)), "<dfw-component name=\"button\" variants=\"primary\"><style>.b { min-height: var(--size-control); color: var(--color-on-accent); background: var(--color-accent); }\n.b:focus-visible { outline: var(--focus-width) solid var(--color-focus); }</style><template><button class=\"b\" type=\"button\"><dfw-slot>Go</dfw-slot></button></template><dfw-examples><dfw-use c=\"button\">Issue tool</dfw-use></dfw-examples></dfw-component>").unwrap();
    fails(&[command::APPROVE, "DS", flag::NOTE, "x"], "inventory");
    fs::write(
        root.join(rel::INVENTORY),
        json!({ "components": [{ "name": BUTTON, "purpose": "Confirm the issue at the counter", "usedBy": ["counter"] }] }).to_string(),
    )
    .unwrap();
    assert!(ok(&[command::SYSTEM, sub::INVENTORY]).contains("Inventory and masters agree"));
    fails(&[command::APPROVE, "DS", flag::NOTE, "x"], "Rationale");
    let rationale: String = [
        "Accent is signal blue because red/green/yellow already mean stop/go/caution on the floor.",
        "Neutrals are cool steel because the counter sits under fluorescent light.",
        "Base 16 with a 1.2 UI ratio because operators read from one metre.",
        "Large density because users wear gloves at the counter.",
        "Hazard tape motif only on the scan zone because it marks where to act.",
    ]
    .iter()
    .map(|x| format!("- {x}\n"))
    .collect();
    let design_md = fs::read_to_string(root.join(rel::DESIGN_DOC)).unwrap();
    fs::write(
        root.join(rel::DESIGN_DOC),
        format!("{design_md}\n## Rationale\n{rationale}"),
    )
    .unwrap();
    ok(&[
        command::APPROVE,
        "DS",
        flag::NOTE,
        "Industrial preset, button",
    ]);
    ok(&[command::PHASE, names::phase::CONCEPTS]);
    let screen = |img: &str| {
        format!("<!doctype html><html lang=\"en\"><head><link rel=\"stylesheet\" href=\"../../tokens/tokens.css\"></head><body>{img}</body></html>")
    };
    fs::create_dir_all(root.join(rel::screen(SCREEN))).unwrap();
    fs::write(
        root.join(rel::screen(SCREEN_PAGE)),
        screen("<img src=\"x.png\" data-dfw-id=\"hero.img\">"),
    )
    .unwrap();
    let manifest = root.join(rel::MANIFEST);
    let mut m: Value = serde_json::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
    m["screens"] =
        json!([{ "id": "home", "variants": [{ "id": "a", "file": "screens/home/a.html" }] }]);
    fs::write(&manifest, m.to_string()).unwrap();
    repo::init(&root);
    fails(&[command::APPROVE, "G2", flag::NOTE, "v1"], "MUST finding");
    fs::write(
        root.join(rel::screen(SCREEN_PAGE)),
        screen("<img src=\"x.png\" alt=\"\" data-dfw-id=\"hero.img\">"),
    )
    .unwrap();
    // Neither axe nor the Impeccable engine is downloaded in these empty homes: the freeze needs
    // the user's acceptance (recorded), and both are reported as not verified.
    fails(
        &[command::APPROVE, "G2", flag::NOTE, "v1"],
        flag::ACCEPT_UNVERIFIED,
    );
    let frozen = ok(&[
        command::APPROVE,
        "G2",
        flag::NOTE,
        "v1",
        flag::ACCEPT_UNVERIFIED,
    ]);
    assert!(frozen.contains("Design frozen as v1"), "{frozen}");
    assert!(
        ENGINE_NOT_VERIFIED
            .iter()
            .any(|reason| frozen.contains(reason))
            && frozen.contains("; axe (axe-core not downloaded"),
        "{frozen}"
    );
    ok(&[
        command::STACK,
        sub::SET,
        flag::JSON,
        r#"{"framework":{"name":"Vue"}}"#,
    ]);
    ok(&[command::PHASE, names::phase::DONE]);
    let status = ok(&[command::STATUS]);
    assert!(status.contains("phase=done") && status.contains("stack: Vue"));
    assert!(ok(&[command::HANDOFF]).contains(&rel::join(rel::HANDOFF, HANDOFF_NOTE)));
    let decisions = ok(&[command::DECISIONS]);
    assert!(decisions.contains("gate:G1"));
    assert!(decisions.contains("gate:G2:accepted-unverified"));
    assert!(ok(&[command::VERIFY_SNAPSHOT]).starts_with("Design v1 matches its lock.\nIts files: "));
}

/// The coding is not dfw's any more: the old words say so, with `--force` too, and write nothing.
#[test]
fn the_removed_words_are_refused() {
    let root = tmp_dir("removed-words");
    cli(&root, &[command::INIT, flag::PRODUCT, "Test"]).ok();
    let before = fs::read(root.join(rel::STATE)).unwrap();
    for (args, said) in [
        (
            &[command::PHASE, names::old::IMPLEMENT, flag::FORCE][..],
            "Phase \"implement\" was removed",
        ),
        (
            &[command::APPROVE, names::old::G3, flag::NOTE, "Vue"],
            "Gate \"G3\" was removed",
        ),
    ] {
        let r = cli(&root, args);
        assert!(
            r.code == 1 && r.stderr.contains(said),
            "{args:?}: {}",
            r.stderr
        );
    }
    assert_eq!(fs::read(root.join(rel::STATE)).unwrap(), before);
}

/// Every override of a gate check is a decision in the log (AGENTS.md rule 1): at DS
/// the MUST findings and the preset option themes, at G2 the checks not run and the open
/// comments, each with its flag, count, items and the note, after the gate entry.
#[test]
fn every_gate_override_is_recorded_as_a_decision() {
    // The keys of an override entry, and the system subcommand that makes option themes.
    const FLAG: &str = "flag";
    const COUNT: &str = "count";
    const NOTE: &str = "note";
    const OPTIONS: &str = "options";
    let root = tmp_dir("overrides");
    let ok = |args: &[&str]| cli(&root, args).ok();
    ok(&[command::INIT, flag::PRODUCT, "Test"]);
    ok(&[command::PHASE, names::phase::DIRECTION]);
    ok(&[command::APPROVE, "G1", flag::NOTE, "Direction A"]);
    ok(&[command::PHASE, names::phase::SYSTEM]);
    ok(&[command::SYSTEM, sub::INIT, "--preset", "industrial"]);
    ok(&[command::SYSTEM, OPTIONS, "crisp", "soft"]);
    fs::write(root.join(rel::component(BUTTON_MASTER)), "<dfw-component name=\"button\" variants=\"primary\"><style>.b { min-height: var(--size-control); }</style><template><button class=\"b\" type=\"button\"><dfw-slot>Go</dfw-slot></button></template><dfw-examples><dfw-use c=\"button\">Go</dfw-use></dfw-examples></dfw-component>").unwrap();
    // Without the flags the gate refuses, and records nothing.
    for flags in [&[][..], &[flag::ACCEPT_FINDINGS][..]] {
        let r = cli(
            &root,
            &[&[command::APPROVE, "DS", flag::NOTE, "x"][..], flags].concat(),
        );
        assert_eq!(r.code, 1, "{flags:?}: {}", r.stderr);
    }
    const DS_NOTE: &str = "as is";
    ok(&[
        command::APPROVE,
        "DS",
        flag::NOTE,
        DS_NOTE,
        flag::ACCEPT_FINDINGS,
        flag::FORCE,
    ]);
    ok(&[command::PHASE, names::phase::CONCEPTS]);
    let added = cli(
        &root,
        &[
            command::COMMENTS,
            sub::ADD,
            flag::JSON,
            r#"{"comment":"Bigger"}"#,
        ],
    )
    .json();
    let id = added["id"].as_str().unwrap().to_string();
    let g2 = [
        command::APPROVE,
        "G2",
        flag::NOTE,
        "v1",
        flag::ACCEPT_FINDINGS,
        flag::ACCEPT_UNVERIFIED,
    ];
    repo::init(&root);
    let refused = cli(&root, &g2);
    assert!(
        refused.stderr.contains(flag::ACCEPT_OPEN_COMMENTS),
        "{}",
        refused.stderr
    );
    ok(&[&g2[..], &[flag::ACCEPT_OPEN_COMMENTS]].concat());
    let log = cli(&root, &[command::DECISIONS, flag::JSON]).json();
    let log = log.as_array().unwrap();
    let entry = |topic: &str| {
        let at = log.iter().position(|d| d["topic"] == topic);
        (
            at.unwrap_or_else(|| panic!("no {topic} in {log:?}")),
            &log[at.unwrap()],
        )
    };
    let (ds, _) = entry("gate:DS");
    let (findings_at, findings) = entry("gate:DS:accepted-findings");
    assert!(findings_at > ds);
    assert_eq!(findings[FLAG], flag::ACCEPT_FINDINGS);
    assert_eq!(findings[NOTE], DS_NOTE);
    assert_eq!(findings["by"], "cli");
    assert!(findings[COUNT].as_u64().unwrap() > 0);
    assert!(!findings["findings"].as_array().unwrap().is_empty());
    let (options_at, options) = entry("gate:DS:accepted-options");
    assert!(options_at > ds);
    assert_eq!(options[FLAG], flag::FORCE);
    assert_eq!(options[OPTIONS], json!(["opt-crisp.json", "opt-soft.json"]));
    let (g2_at, _) = entry("gate:G2");
    let (unverified_at, unverified) = entry("gate:G2:accepted-unverified");
    assert!(unverified_at > g2_at);
    assert_eq!(unverified[FLAG], flag::ACCEPT_UNVERIFIED);
    let (open_at, open) = entry("gate:G2:accepted-open-comments");
    assert!(open_at > g2_at);
    assert_eq!(open[FLAG], flag::ACCEPT_OPEN_COMMENTS);
    assert_eq!(open[COUNT], 1);
    assert_eq!(open["comments"], json!([id]));
    assert_eq!(open[NOTE], "v1");
    let text = ok(&[command::DECISIONS]);
    assert!(
        text.contains(&format!(
            "[gate:G2:accepted-open-comments] Accepted 1 open review comment(s) at G2: {id}. (by cli)"
        )),
        "{text}"
    );
}

/// `dfw init --canvas` records where the user reviews; a value other than `studio` or `penpot`
/// is refused before anything is written, and `dfw status` names the canvas.
#[test]
fn init_records_and_checks_the_canvas() {
    let refused = tmp_dir("init-canvas-refused");
    let r = cli(&refused, &[command::INIT, flag::CANVAS, "figma"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains("--canvas penpot"), "{}", r.stderr);
    assert!(!refused.join(rel::DFW).exists(), "nothing written");
    let bare = cli(&refused, &[command::INIT, flag::CANVAS]);
    assert_eq!(bare.code, 1);
    assert!(
        bare.stderr.contains("--canvas needs a value."),
        "{}",
        bare.stderr
    );

    let root = fixture_project("init-canvas");
    let penpot = "penpot";
    let init = cli(&root, &[command::INIT, flag::CANVAS, penpot]).ok();
    assert!(init.ends_with(&format!("canvas: {penpot}\n")), "{init}");
    let config: Value =
        serde_json::from_str(&fs::read_to_string(root.join(rel::CONFIG)).unwrap()).unwrap();
    assert_eq!(
        config,
        json!({ "schema": 1, "review": { "canvas": penpot } })
    );
    let status = cli(&root, &[command::STATUS]).ok();
    assert!(
        status.contains(&format!("\ncanvas: {penpot}\n")),
        "{status}"
    );
    let json = cli(&root, &[command::STATUS, flag::JSON]).json();
    let last = json.as_object().unwrap().iter().next_back();
    let last = last.map(|(k, v)| (k.as_str(), v.as_str()));
    assert_eq!(last, Some(("canvas", Some(penpot))));
}
