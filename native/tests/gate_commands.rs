//! The dfw commands that record the user's decision, end to end: what the pre-tool-use hook
//! answers when the agent's shell runs one, on both hosts, and what the command itself records.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs and std::process directly"
)]

use std::fs;
use std::path::Path;

use serde_json::{json, Value};

#[path = "support/product.rs"]
mod product;
use layout::{project_env, rel};
use product::test_dir::TestDir;
use product::{host_id, layout, mcp_names, names, wire, word};

use names::mode;
use wire::{input, reply, tool};
use word::{command, flag, hook_name};

#[path = "support/home.rs"]
mod home;
#[path = "support/repo.rs"]
mod repo;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!(r#"CARGO_BIN_EXE_dfw"#);
const NOTE: &str = r#"ok"#;

struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

/// `dfw <args>` in `cwd` with every home under `homes`.
fn dfw(homes: &Path, cwd: &Path, args: &[&str], stdin: &str, env: &[(&str, &Path)]) -> Ran {
    let mut cmd = home::command(DFW, cwd, &homes.join(r#".user"#), &homes.join(r#".home"#));
    cmd.args(args).envs(env.iter().copied());
    let out = run::run(cmd, stdin);
    Ran {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// A folder with a workflow in `web/` and none of its own.
fn workspace(label: &str) -> (TestDir, std::path::PathBuf) {
    let top = TestDir::new(&format!(r#"gate-commands-{label}"#));
    let web = top.join(r#"web"#);
    fs::create_dir_all(web.join(rel::DESIGN)).unwrap();
    let root = web.to_string_lossy().into_owned();
    let ran = dfw(&top, &web, &[command::INIT, flag::ROOT, &root], "", &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    (top, web)
}

/// The decision and the reason the hook printed for a shell command, `None` for no output.
fn hook(
    homes: &Path,
    cwd: &Path,
    shell: &str,
    host: &str,
    env: &[(&str, &Path)],
) -> Option<(String, String)> {
    let payload = json!({
        (input::CWD): cwd,
        (input::PERMISSION_MODE): r#"default"#,
        (input::TOOL_NAME): tool::alias::BASH,
        (input::TOOL_INPUT): { (input::COMMAND): shell },
    });
    let args = [command::HOOK, hook_name::PRE_TOOL_USE, flag::HOST, host];
    let ran = dfw(homes, cwd, &args, &payload.to_string(), env);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    if ran.stdout.is_empty() {
        return None;
    }
    let out: Value = serde_json::from_str(&ran.stdout).unwrap();
    let out = out.get(reply::HOOK_SPECIFIC_OUTPUT).unwrap_or(&out);
    let text = |key: &str| out[key].as_str().unwrap().to_string();
    Some((
        text(reply::PERMISSION_DECISION),
        text(reply::PERMISSION_DECISION_REASON),
    ))
}

/// The last line of the project's decision log.
fn last_decision(root: &Path) -> Value {
    let log = fs::read_to_string(root.join(rel::DECISIONS)).unwrap();
    serde_json::from_str(log.lines().last().unwrap()).unwrap()
}

/// Claude Code asks the user; GitHub Copilot, which is not known to, sends them to a terminal.
#[test]
fn a_gate_command_from_the_agents_shell_goes_to_the_user() {
    let (top, web) = workspace(r#"ask"#);
    let shell = r#"dfw approve G1 --note ok"#;
    let before = fs::read_dir(web.join(rel::DFW)).unwrap().count();
    let (decision, reason) = hook(&top, &web, shell, host_id::CLAUDE, &[]).unwrap();
    assert_eq!(decision, reply::ASK, "{reason}");
    assert!(
        reason.starts_with(r#"dfw: "dfw approve G1 --note ok" in "#),
        "{reason}"
    );
    assert_eq!(
        fs::read_dir(web.join(rel::DFW)).unwrap().count(),
        before,
        "the hook leaves nothing in the project"
    );
    // On Windows Copilot names PowerShell `Bash` too, so the hook does not read its shell calls.
    if !cfg!(windows) {
        let (decision, reason) = hook(&top, &web, shell, host_id::COPILOT, &[]).unwrap();
        assert_eq!(decision, reply::DENY, "{reason}");
        assert!(
            reason.contains(r#"in a terminal"#) && reason.ends_with(shell),
            "{reason}"
        );
    }
    for shell in [r#"dfw status"#, r#"dfw resume"#, r#"npx dfw pause"#] {
        assert_eq!(
            hook(&top, &web, shell, host_id::CLAUDE, &[]),
            None,
            "{shell}"
        );
    }
}

/// The host gives its project variable to hooks only: the command in the agent's shell looks
/// from its own folder, so the hook does too.
#[test]
fn the_hosts_project_variable_does_not_move_the_commands_project() {
    let (top, web) = workspace(r#"variable"#);
    let env = [(project_env::CLAUDE_PROJECT_DIR, &*top)];
    let shell = r#"dfw pause"#;
    let (decision, reason) = hook(&top, &web, shell, host_id::CLAUDE, &env).unwrap();
    assert_eq!(decision, reply::ASK, "{reason}");
    assert!(reason.contains(r#"web switches"#), "{reason}");
    assert_eq!(hook(&top, &top, shell, host_id::CLAUDE, &env), None);
}

/// No gate command writes `user`: dfw cannot tell who typed or allowed it.
#[test]
fn a_gate_command_records_how_it_ran() {
    let (top, web) = workspace(r#"actor"#);
    let run = |args: &[&str]| {
        let ran = dfw(&top, &web, args, "", &[]);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        ran.stdout
    };
    let by = || last_decision(&web)[r#"by"#].clone();
    run(&[command::APPROVE, "G1", flag::NOTE, NOTE]);
    assert_eq!(by(), r#"cli"#);
    assert!(
        run(&[command::DECISIONS]).ends_with("approved - ok (by cli)\n"),
        "the actor is printed"
    );
    let call = json!({
        (mcp_names::key::JSONRPC): "2.0",
        (mcp_names::key::ID): 1,
        (mcp_names::key::METHOD): r#"tools/call"#,
        (mcp_names::key::PARAMS): {
            (mcp_names::key::NAME): mcp_names::tool::CLI,
            r#"arguments"#: { r#"args"#: [command::APPROVE, "G1", flag::NOTE, NOTE], r#"cwd"#: web },
        },
    });
    let ran = dfw(&top, &web, &[command::MCP], &format!("{call}\n"), &[]);
    assert!(ran.stdout.contains(r#"G1 approved"#), "{}", ran.stdout);
    assert_eq!(by(), "agent");
    fs::write(web.join(rel::MANIFEST), "{}").unwrap();
    repo::init(&web);
    run(&[
        command::APPROVE,
        "G2",
        flag::NOTE,
        NOTE,
        flag::ACCEPT_FINDINGS,
        flag::ACCEPT_UNVERIFIED,
    ]);
    let frozen = last_decision(&web);
    assert_eq!(frozen[r#"topic"#], r#"gate:G2:accepted-unverified"#);
    assert_eq!(frozen[r#"by"#], r#"cli"#);
}

/// Switching the gates off or on, changing the mode and opening a frozen design are decisions.
#[test]
fn pause_resume_mode_and_reopen_are_recorded() {
    let (top, web) = workspace(r#"changes"#);
    let run = |args: &[&str]| dfw(&top, &web, args, "", &[]);
    let reason = [flag::REASON, r#"hotfix"#];
    for (args, topic, text) in [
        (
            [&[command::PAUSE][..], &reason].concat(),
            r#"gate:pause"#,
            r#"Gates and hooks paused - hotfix"#,
        ),
        (
            vec![command::RESUME],
            r#"gate:resume"#,
            r#"Gates and hooks resumed"#,
        ),
        (
            [&[command::MODE, mode::UI_REFINEMENT][..], &reason].concat(),
            r#"mode"#,
            r#"Mode changed from design to ui-refinement - hotfix"#,
        ),
    ] {
        let ran = run(&args);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        let last = last_decision(&web);
        assert_eq!(last[r#"topic"#], topic);
        assert_eq!(last[r#"decision"#], text);
        assert_eq!(last[r#"by"#], "cli");
    }
    let before = fs::read(web.join(rel::DECISIONS)).unwrap();
    for args in [
        &[command::MODE, mode::QUICK_CHANGE][..],
        &[command::REOPEN][..],
    ] {
        let ran = run(args);
        assert_eq!(ran.code, 1, "{args:?}");
        assert!(ran.stderr.contains(flag::REASON), "{}", ran.stderr);
    }
    assert_eq!(fs::read(web.join(rel::DECISIONS)).unwrap(), before);
}

/// The decision and the reason of the hook in a session of this permission mode.
fn hook_in_mode(homes: &Path, cwd: &Path, shell: &str, mode: &str) -> Option<(String, String)> {
    let payload = json!({
        (input::CWD): cwd,
        (input::PERMISSION_MODE): mode,
        (input::TOOL_NAME): tool::alias::BASH,
        (input::TOOL_INPUT): { (input::COMMAND): shell },
    });
    let args = [command::HOOK, hook_name::PRE_TOOL_USE];
    let ran = dfw(homes, cwd, &args, &payload.to_string(), &[]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let out: Value = serde_json::from_str(&ran.stdout).ok()?;
    let out = &out[reply::HOOK_SPECIFIC_OUTPUT];
    let text = |key: &str| out[key].as_str().unwrap().to_string();
    Some((
        text(reply::PERMISSION_DECISION),
        text(reply::PERMISSION_DECISION_REASON),
    ))
}

/// The modes of Claude Code this looks at: one that shows a question and one that does not.
const MODES: [&str; 2] = [r#"default"#, r#"bypassPermissions"#];

/// A project whose state is there and cannot be read must not carry an approval past the user:
/// not in front of another project in the same call, nor when the call mends it first.
#[test]
fn a_gate_command_in_a_broken_project_is_refused() {
    let (top, web) = workspace(r#"broken"#);
    let bad = top.join(r#"bad"#);
    fs::create_dir_all(bad.join(rel::DFW)).unwrap();
    let approve = r#"dfw approve G2 --note x"#;
    for state in ["{", r#"{"schema":99,"mode":"design"}"#] {
        fs::write(bad.join(rel::STATE), state).unwrap();
        let root = bad.to_string_lossy().replace('\\', "/");
        for mode in MODES {
            for shell in [
                format!("{approve} --root '{root}'; {approve}"),
                format!("{approve}; {approve} --root '{root}'"),
            ] {
                let (decision, reason) = hook_in_mode(&top, &web, &shell, mode).expect(&shell);
                assert_eq!(decision, reply::DENY, "{shell}");
                assert!(reason.contains(r#"one per call"#), "{shell}: {reason}");
            }
            // The write gate still knows the files of a later dfw, so it refuses the first one there.
            let mended = format!("git checkout -- {} && {approve}", rel::STATE);
            for (shell, says) in [
                (
                    mended.as_str(),
                    if state == "{" {
                        r#"Mend that first"#
                    } else {
                        rel::STATE
                    },
                ),
                (approve, r#"Mend that first"#),
            ] {
                let (decision, reason) = hook_in_mode(&top, &bad, shell, mode).expect(shell);
                assert_eq!(decision, reply::DENY, "{shell}");
                assert!(reason.contains(says), "{shell} ({says}): {reason}");
            }
        }
    }
}

/// A folder without a workflow is left alone, unless another command of the same call can bring one.
#[test]
fn a_workflow_the_same_call_can_bring_does_not_skip_the_question() {
    let (top, _) = workspace(r#"brought"#);
    let plain = top.join(r#"plain"#);
    fs::create_dir_all(&plain).unwrap();
    let approve = r#"dfw approve G2 --note x"#;
    for mode in MODES {
        for before in [
            r#"git checkout -- .dfw/state.json &&"#,
            r#"git stash pop;"#,
            r#"cp -R ../web/.dfw . &&"#,
            r#"git clone ../web here && cd here &&"#,
            r#"dfw status --json > .dfw/state.json;"#,
            r#"$MAKE;"#,
            r#"X=init; dfw $X --mode design;"#,
        ] {
            let shell = format!("{before} {approve}");
            let (decision, reason) = hook_in_mode(&top, &plain, &shell, mode).expect(&shell);
            assert_eq!(decision, reply::DENY, "{shell}");
            assert!(reason.contains(r#"a call of its own"#), "{shell}: {reason}");
        }
        for shell in [
            approve.to_string(),
            format!("cd . && {approve} 2>/dev/null"),
            format!("dfw status; {approve}"),
        ] {
            assert_eq!(hook_in_mode(&top, &plain, &shell, mode), None, "{shell}");
        }
    }
}
