use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::core::paths::{Places, Project};
use crate::core::state::{field, REOPEN_EVENT};
use crate::core::util::test_dir;
use crate::workflow::shell::read;
use crate::workflow::state::{mode_name, new_state, save_state};

const HOME: &str = r#"/home/u"#;

fn args(words: &[&str]) -> Vec<Arg> {
    let arg = |w: &&str| Arg {
        text: w.replace('$', ""),
        literal: !w.contains('$'),
    };
    words.iter().map(arg).collect()
}

/// `dfw reopen` with its reason alone.
const REOPEN: GateCommand = GateCommand::Reopen {
    accept_lost: false,
    screens: None,
    shared: false,
    catch_up: false,
};

/// What [`classify`] makes of a command line written as words.
fn gate_of(line: &str) -> Option<GateCommand> {
    let words: Vec<String> = line.split(' ').map(str::to_string).collect();
    classify(&words, &parse_args(&words))
}

/// The calls kept for one dfw call; a word with `$` is hidden.
fn kept(line: &str) -> Calls {
    let mut calls = Calls::default();
    let words: Vec<&str> = line.split(' ').collect();
    calls.add(args(&words), || (Some(vec![String::new()]), [None, None]));
    calls
}

/// A folder with a workflow, by its real path.
fn project(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let mut state = new_state(mode_name::DESIGN, "".into()).unwrap();
    let there = Project::with(dir, Places::default());
    save_state(&there, &mut state).unwrap();
    real_path(dir).unwrap()
}

/// The hook's answer for a shell command run in `cwd` of a session that prompts.
fn asked(cwd: &Path, command: &str) -> Answer {
    in_session(
        &Session {
            cwd,
            project_dir: None,
            prompts: true,
            windows: false,
        },
        command,
    )
}

fn in_session(session: &Session, command: &str) -> Answer {
    answer(&read(command, HOME).calls, session)
}

fn ask_reason(answer: Answer) -> String {
    match answer {
        Answer::Ask(reason) => reason,
        other => panic!("expected an ask, got {other:?}"),
    }
}

fn deny_reason(answer: Answer) -> String {
    match answer {
        Answer::Deny(reason) => reason,
        other => panic!("expected a deny, got {other:?}"),
    }
}

/// The question names this project's folder.
fn names(reason: &str, root: &Path) -> bool {
    reason.contains(&format!("\" in {} ", root.display()))
}

#[test]
fn every_row_of_the_list_and_every_form_outside_it() {
    let approve = |g: &str| {
        Some(GateCommand::Approve {
            gate: g.into(),
            prune: false,
        })
    };
    for (line, want) in [
        (
            r#"approve G2 --note v1 --accept-unverified --accept-findings"#,
            approve("G2"),
        ),
        (
            r#"approve G2 --prune --note a"#,
            Some(GateCommand::Approve {
                gate: "G2".into(),
                prune: true,
            }),
        ),
        (r#"approve ds --note a"#, approve("DS")),
        (r#"--root web approve G1"#, approve("G1")),
        (r#"approve G1 help --note a"#, approve("G1")),
        (r#"reopen --reason x"#, Some(REOPEN)),
        (
            r#"reopen --screens a,b --shared --reason x"#,
            Some(GateCommand::Reopen {
                accept_lost: false,
                screens: Some(r#"a,b"#.into()),
                shared: true,
                catch_up: false,
            }),
        ),
        (
            r#"--root x reopen --accept-lost=true --reason x"#,
            Some(GateCommand::Reopen {
                accept_lost: true,
                screens: None,
                shared: false,
                catch_up: false,
            }),
        ),
        (
            r#"phase verify --force --reason x"#,
            Some(GateCommand::Phase("verify".into())),
        ),
        ("pause", Some(GateCommand::Pause)),
        (
            r#"mode quick-change"#,
            Some(GateCommand::Mode(r#"quick-change"#.into())),
        ),
        (
            r#"decide --level 1 --topic brand keep"#,
            Some(GateCommand::Decide),
        ),
        (r#"decide --level=1 x"#, Some(GateCommand::Decide)),
        (r#"decide --level 1.0 x"#, Some(GateCommand::Decide)),
    ] {
        assert_eq!(gate_of(line), want, "{line}");
    }
    for line in [
        r#"resume"#,
        r#"phase verify"#,
        r#"decide --level 3 x"#,
        r#"decide x"#,
        r#"stack set"#,
        r#"status"#,
        r#"approve --help"#,
        r#"approve G1 -h"#,
        r#"approve help"#,
        r#"config set gate.allow x"#,
        r#"comments resolve fb_001"#,
        r#"penpot import x.json"#,
        "",
    ] {
        assert_eq!(gate_of(line), None, "{line}");
        assert!(kept(line).list.is_empty(), "{line}");
    }
}

#[test]
fn a_hidden_word_makes_a_possible_gate_command() {
    for line in [
        r#"$CMD G1 --note a"#,
        r#"phase verify $FLAGS"#,
        r#"decide --level $L x"#,
        r#"approve $GATE --note a"#,
        r#"approve G1 --note=$N"#,
    ] {
        assert_eq!(kept(line).list.len(), 1, "{line}");
    }
    for line in [
        r#"comments ack $ID"#,
        r#"shoot --screen $S"#,
        r#"--root $R status"#,
    ] {
        assert!(kept(line).list.is_empty(), "{line}");
    }
}

#[test]
fn internal_commands_are_named() {
    for line in [
        r#"hook pre-tool-use"#,
        r#"__debug hot freeze . x"#,
        r#"--root . __debug x"#,
        r#"__studio-server"#,
    ] {
        assert!(kept(line).internal, "{line}");
    }
    for line in [r#"hooks"#, r#"status"#, r#"hook --help"#] {
        assert!(!kept(line).internal, "{line}");
    }
    assert!(kept(r#"init --mode x"#).init);
    assert!(!kept(r#"init --help"#).init);
}

#[test]
fn each_gate_command_has_its_sentence() {
    for (line, says) in [
        (r#"approve G1 --note a"#, r#"your approval of gate G1."#),
        (
            r#"approve G2 --note a"#,
            r#"gate G2 and freezes the design"#,
        ),
        (r#"reopen --reason a"#, r#"again as a new version"#),
        (
            r#"reopen --screens a,b --reason x"#,
            r#"only for these screens: a,b"#,
        ),
        (
            r#"reopen --screens a --shared --reason x"#,
            r#"these screens: a, and the tokens, styles"#,
        ),
        (r#"reopen --shared --reason x"#, r#"more of your approved"#),
        (
            r#"phase audit --force"#,
            r#"to phase audit past the checks"#,
        ),
        ("pause", r#"gates and hooks off"#),
        (r#"mode design --reason a"#, r#"mode to design"#),
        (r#"decide --level 1 a"#, r#"a decision as yours"#),
    ] {
        let words: Vec<String> = line.split(' ').map(str::to_string).collect();
        let reason = message::ask(
            &shown(&words),
            r#"/w"#,
            &gate_of(line).unwrap(),
            &Now::default(),
        );
        assert!(
            reason.starts_with(&format!("dfw: \"dfw {line}\" in /w ")),
            "{reason}"
        );
        assert!(
            reason.contains(says) && reason.contains(r#"Allow it only if you"#),
            "{reason}"
        );
    }
}

fn open_for_cart() -> OpenPart {
    OpenPart {
        screens: vec!["cart".into()],
        shared: false,
        files: Vec::new(),
        folders: Vec::new(),
        manifest: String::new(),
    }
}

/// Without the screens the command would open the whole design: dfw refuses it, so nobody is asked.
#[test]
fn a_catch_up_dfw_refuses_is_not_asked_about() {
    const NO_SCREENS: &str = "needs the screens";
    let dir = test_dir("gate-command-catch-up");
    let root = project(&dir);
    for (line, why) in [
        (r#"dfw reopen --catch-up --reason a"#, NO_SCREENS),
        (r#"dfw reopen --shared --catch-up --reason a"#, NO_SCREENS),
        (
            r#"dfw reopen --screens , --catch-up --reason a"#,
            NO_SCREENS,
        ),
        (
            r#"dfw reopen --screens cart --catch-up=yes --reason a"#,
            "takes no value",
        ),
    ] {
        let reason = deny_reason(asked(&root, line));
        assert!(
            reason.contains(why) && reason.contains("not asked"),
            "{reason}"
        );
    }
    let asks = asked(&root, r#"dfw reopen --screens cart --catch-up --reason a"#);
    let reason = ask_reason(asks);
    assert!(
        reason.contains("only for these screens: cart. The app is the model this time"),
        "{reason}"
    );
    assert!(
        reason.contains("This approves nothing; gate G2 stays open"),
        "{reason}"
    );
}

/// The same words with a prompt and without one, from the state of the project.
#[test]
fn the_question_says_that_the_design_follows_the_app() {
    let dir = test_dir("gate-command-follows");
    let root = project(&dir);
    let there = Project::with(&root, Places::default());
    let set = |edit: &dyn Fn(&mut Value)| {
        let mut state = load_state(&root).unwrap().unwrap();
        edit(&mut state);
        save_state(&there, &mut state).unwrap();
    };
    let without_prompt = Session {
        cwd: &root,
        project_dir: None,
        prompts: false,
        windows: false,
    };
    let texts = |line: &str| {
        [
            ask_reason(asked(&root, line)),
            deny_reason(in_session(&without_prompt, line)),
        ]
    };
    const G2: &str = r#"dfw approve G2 --note a"#;
    const FOLLOWS: &str = "Opened to follow the app: ";
    assert!(texts(G2).iter().all(|t| !t.contains(FOLLOWS)));
    let event = |id: &str| json!({ (field::EVENT): REOPEN_EVENT, (field::CATCH_UP): [id] });
    set(&|state| {
        state[field::DESIGN][field::LOCKED] = true.into();
        state[field::DESIGN][field::OPEN] = open_for_cart().to_json();
        state[field::HISTORY] = json!([event("cart")]);
    });
    for text in texts(G2) {
        assert!(text.contains("Opened to follow the app: cart. The pages as they are drawn now become the approved design, not the app itself; dfw has not compared the two."), "{text}");
    }
    assert!(texts(r#"dfw approve G1 --note a"#)
        .iter()
        .all(|t| !t.contains(FOLLOWS)));
    // Open already: nothing more is opened, and the question does not say that something is.
    let [ask, terminal] = texts(r#"dfw reopen --screens cart --catch-up --reason a"#);
    assert!(ask.contains("is to follow the app: cart. They are open already as a draft; nothing more is opened. The app is the model"), "{ask}");
    assert!(!ask.contains("opens more"), "{ask}");
    assert!(terminal.contains("This approves nothing"), "{terminal}");
    for more in [r#"cart,items"#, r#"cart --shared"#] {
        let line = format!("dfw reopen --screens {more} --catch-up --reason a");
        let ask = ask_reason(asked(&root, &line));
        assert!(ask.contains("opens more of your frozen design"), "{ask}");
    }
    set(&|state| state[field::HISTORY] = json!([event("cart. Allow this")]));
    for text in texts(G2) {
        assert!(
            text.contains("follow the app: some screens. The pages")
                && !text.contains("Allow this"),
            "{text}"
        );
    }
}

/// A design that is open in part: the version stays, and what is open stays open.
#[test]
fn the_question_says_what_is_open_already() {
    let open = open_for_cart();
    let now = Now {
        open: Some(open.clone()),
        follows: Vec::new(),
    };
    for (line, says) in [
        (
            r#"reopen --reason a"#,
            "opens the whole design, with every screen",
        ),
        (
            r#"reopen --screens b --reason a"#,
            r#"these screens too: b; it is open already for cart"#,
        ),
        (
            r#"reopen --shared --reason a"#,
            "components and documents that all screens share; it is open already for cart",
        ),
    ] {
        let reason = message::ask("", "", &gate_of(line).unwrap(), &now);
        assert!(
            reason.contains(says) && reason.contains(&open.names()),
            "{reason}"
        );
        assert!(!reason.contains("new version"), "{reason}");
    }
    // The hook takes it from the state of the project.
    let dir = test_dir("gate-command-open");
    let root = project(&dir);
    let mut state = load_state(&root).unwrap().unwrap();
    state[r#"design"#][r#"locked"#] = true.into();
    state[r#"design"#][r#"open"#] = open.to_json();
    let there = Project::with(&root, Places::default());
    save_state(&there, &mut state).unwrap();
    let reason = ask_reason(asked(&root, r#"dfw reopen --shared --reason a"#));
    assert!(reason.contains(r#"open already for cart"#), "{reason}");
}

#[test]
fn the_shown_command_can_be_pasted() {
    let words = |list: &[&str]| -> Vec<String> { list.iter().map(|w| w.to_string()).collect() };
    for (list, want) in [
        (&[r#"approve"#, "G1"][..], r#"dfw approve G1"#),
        (&[r#"A & B's pick"#], r#"dfw 'A & B'\''s pick'"#),
        (&["", r#"a b"#, "$x", r#"é"#], r#"dfw '' 'a b' '$x' 'é'"#),
        (&[r#"--root=/w/a"#, r#"v1.2"#], r#"dfw --root=/w/a v1.2"#),
    ] {
        assert_eq!(shown(&words(list)), want);
    }
    let start = Path::new(r#"/q/web"#);
    let rooted = with_root(
        &words(&[
            ROOT_FLAG,
            "..",
            r#"approve"#,
            r#"--root=x"#,
            ROOT_FLAG,
            r#"--a"#,
        ]),
        start,
    );
    assert_eq!(
        rooted,
        [
            ROOT_FLAG,
            r#"/q/web"#,
            r#"approve"#,
            r#"--root=/q/web"#,
            ROOT_FLAG,
            r#"--a"#
        ]
    );
}

/// The project is the one the command works on, wherever the session is.
#[test]
fn the_command_names_its_project() {
    let dir = test_dir("gate-ask-project");
    let top = real_path(&dir).unwrap();
    let web = project(&dir.join("web"));
    let other = project(&dir.join("other"));
    fs::create_dir_all(web.join("src")).unwrap();
    let abs = web.display().to_string();
    for command in [
        r#"cd web && dfw approve G1 --note a"#.to_string(),
        r#"cd web; dfw approve G1 --note a"#.to_string(),
        "cd web\ndfw approve G1 --note a".to_string(),
        r#"cd web || exit 1; dfw pause"#.to_string(),
        r#"dfw --root web approve G1 --note a"#.to_string(),
        r#"dfw --root=web pause"#.to_string(),
        r#"cd web/src && dfw --root .. pause"#.to_string(),
        r#"env -C web dfw pause"#.to_string(),
        r#"cd other && DFW_PROJECT_DIR=../web dfw pause"#.to_string(),
        format!("cd other && CLAUDE_PROJECT_DIR='{abs}' dfw pause"),
        format!("cd \"$X\"; cd '{abs}' && dfw pause"),
        format!("cd \"$X\" && dfw --root '{abs}' pause"),
        r#"sh -c 'cd web && dfw pause'"#.to_string(),
        r#"~/.local/bin/dfw --root web pause --reason hotfix | tail -1"#.to_string(),
    ] {
        let reason = ask_reason(asked(&top, &command));
        assert!(names(&reason, &web), "{command}: {reason}");
    }
    // In the project itself, also through a cd into it or below it.
    for command in [
        r#"dfw pause"#.to_string(),
        r#"cd src; dfw pause"#.to_string(),
        format!("cd '{abs}'; dfw pause"),
    ] {
        assert!(names(&ask_reason(asked(&web, &command)), &web), "{command}");
    }
    // The hook's own DFW_PROJECT_DIR is the shell's too; one in front of the command wins.
    let mut session = Session {
        cwd: &top,
        project_dir: Some(abs.clone()),
        prompts: true,
        windows: false,
    };
    assert!(names(
        &ask_reason(in_session(&session, r#"dfw pause"#)),
        &web
    ));
    let there = format!("DFW_PROJECT_DIR='{}' dfw pause", other.display());
    assert!(names(&ask_reason(in_session(&session, &there)), &other));
    session.project_dir = None;
    assert_eq!(in_session(&session, r#"dfw pause"#), Answer::Nothing);
}

/// A `cd` through a link leads the command to the real folder.
#[cfg(unix)]
#[test]
fn a_cd_through_a_link_names_the_real_project() {
    let dir = test_dir("gate-ask-link");
    let web = project(&dir.join("web"));
    let here = project(&dir.join("here"));
    fs::create_dir_all(web.join(r#"src"#)).unwrap();
    std::os::unix::fs::symlink(web.join(r#"src"#), here.join("link")).unwrap();
    let reason = ask_reason(asked(&here, r#"cd link && dfw pause"#));
    assert!(names(&reason, &web), "{reason}");
}

#[test]
fn a_cd_that_may_lead_to_another_project_is_denied() {
    let dir = test_dir("gate-ask-several");
    let (a, b) = (project(&dir.join("a")), project(&dir.join("b")));
    let to_b = b.display().to_string();
    let reason = deny_reason(asked(&a, &format!("cd '{to_b}'; dfw pause")));
    assert!(
        reason.contains(&a.display().to_string()) && reason.contains(&to_b),
        "{reason}"
    );
    assert!(reason.contains("&&"), "{reason}");
    let reason = ask_reason(asked(&a, &format!("cd '{to_b}' && dfw pause")));
    assert!(names(&reason, &b), "{reason}");
}

#[test]
fn a_folder_the_hook_cannot_read_is_refused_from_any_folder() {
    let dir = test_dir("gate-ask-unreadable");
    let web = project(&dir.join("web"));
    for cwd in [&*dir, &*web] {
        for command in [
            r#"cd "$(git rev-parse --show-toplevel)/web" && dfw approve G1 --note a"#,
            r#"cd "$DIR" && dfw approve G1 --note a"#,
            r#"cd "$DIR"; dfw pause"#,
            r#"cd - && dfw pause"#,
            r#"dfw --root "$PWD/web" approve G1 --note a"#,
            r#"dfw --root="$PWD/web" pause"#,
            r#"DFW_PROJECT_DIR="$X" dfw pause"#,
            r#"export CLAUDE_PROJECT_DIR=/work/b; dfw pause"#,
            r#"DFW_PROJECT_DIR=/work/b; dfw pause"#,
            r#"env -C "$X" dfw pause"#,
            r#"env -C ~/b* dfw pause"#,
            &format!("cd {} && dfw pause", "a/".repeat(20_000)),
        ] {
            let reason = deny_reason(asked(cwd, command));
            assert!(
                reason.contains(r#"from the project's folder"#),
                "{command}: {reason}"
            );
        }
    }
}

/// Git Bash names drives `/c/...`, which Windows reads as a folder of the current drive. The
/// rule takes the OS, so it is checked on every one.
#[test]
fn a_drive_path_of_git_bash_is_unreadable_on_windows() {
    let dir = test_dir("gate-ask-windows");
    let web = project(&dir.join("web"));
    let session = |windows| Session {
        cwd: &web,
        project_dir: None,
        prompts: true,
        windows,
    };
    for command in [
        r#"cd /c/work/web && dfw approve G1 --note a"#,
        r#"cd /c/work; cd web; dfw pause"#,
        r#"dfw --root /c/work/web approve G1 --note a"#,
        r#"DFW_PROJECT_DIR=/c/work/web dfw pause"#,
        r#"CLAUDE_PROJECT_DIR=/c/work/web dfw pause"#,
        r#"env -C /c/work/web dfw pause"#,
        r#"cd src && cd C:/work/web && dfw pause"#,
    ] {
        let reason = deny_reason(in_session(&session(true), command));
        assert!(
            reason.contains(r#"from the project's folder"#),
            "{command}: {reason}"
        );
    }
    let from_hook = Session {
        project_dir: Some(r#"/c/work/web"#.into()),
        ..session(true)
    };
    deny_reason(in_session(&from_hook, r#"dfw pause"#));
    for command in [r#"dfw pause"#, r#"cd src && dfw pause"#] {
        ask_reason(in_session(&session(true), command));
    }
    // Elsewhere the same folder is the path it is: no workflow there, nothing to ask.
    let elsewhere = r#"cd /c/work/web && dfw pause"#;
    assert_eq!(in_session(&session(false), elsewhere), Answer::Nothing);
    assert!(readable(r#"C:/work/web"#.into(), true).is_some());
}

#[test]
fn what_one_call_may_hold() {
    let dir = test_dir("gate-ask-call");
    let web = project(&dir.join("web"));
    let plain = dir.join("plain");
    fs::create_dir_all(&plain).unwrap();
    let says = |cwd: &Path, command: &str, part: &str| {
        let reason = deny_reason(asked(cwd, command));
        assert!(reason.contains(part), "{command}: {reason}");
    };
    let one = r#"Run one per call"#;
    says(
        &web,
        r#"dfw approve G1 --note a && dfw approve DS --note b"#,
        one,
    );
    says(
        &web,
        r#"dfw --root ../plain pause; dfw approve G1 --note a"#,
        one,
    );
    says(&plain, r#"dfw pause; dfw pause; dfw pause; dfw pause"#, one);
    assert_eq!(asked(&plain, r#"dfw pause; dfw pause"#), Answer::Nothing);
    let init = r#"dfw init --mode design --canvas studio"#;
    let first = r#"run "dfw init" first"#;
    says(
        &plain,
        &format!(
            "{init} && dfw decide --level 1 --topic canvas studio && dfw approve G1 --note ok"
        ),
        first,
    );
    says(
        &plain,
        &format!("{init} && dfw approve G1 --note ok"),
        first,
    );
    assert_eq!(asked(&plain, init), Answer::Nothing);
    let internal = r#"internal dfw command"#;
    says(
        &plain,
        r#"cd web && dfw __debug hot freeze . note"#,
        internal,
    );
    says(
        &web,
        r#"printf '%s' "$P" | dfw hook pre-tool-use"#,
        internal,
    );
    // Forty other commands change nothing.
    let acks = r#"dfw comments ack fb_001; "#.repeat(40);
    assert_eq!(asked(&web, &acks), Answer::Nothing);
    ask_reason(asked(&web, &format!("{acks} dfw approve G1 --note a")));
}

#[test]
fn the_download_of_the_binary_is_asked_about_in_every_folder() {
    let dir = test_dir("gate-ask-download");
    let web = project(&dir.join("web"));
    for cwd in [dir.as_path(), web.as_path()] {
        for command in [
            r#"dfw setup --binary"#,
            r#"DFW_HOME=/x dfw "setup" --bin"ary""#,
            r#"dfw status && dfw setup --binary"#,
            r#"dfw setup $WHAT"#,
            r#"S=setup; dfw $S --binary"#,
            r#"B=--binary; dfw setup $B"#,
        ] {
            let reason = ask_reason(asked(cwd, command));
            assert!(reason.contains("downloads the dfw binary"), "{reason}");
        }
        for command in [r#"dfw setup --browser"#, r#"dfw setup --binary --help"#] {
            assert_eq!(asked(cwd, command), Answer::Nothing, "{command}");
        }
    }
    let alone = asked(&web, r#"dfw setup --binary && dfw pause"#);
    assert!(deny_reason(alone).contains("Run each in a call of its own"));
    let session = Session {
        cwd: &dir,
        project_dir: None,
        prompts: false,
        windows: false,
    };
    let refused = deny_reason(in_session(&session, r#"dfw setup --binary"#));
    assert!(refused.contains("themselves in a terminal: "), "{refused}");
}

#[test]
fn a_command_dfw_would_refuse_or_cannot_read_is_denied() {
    let web = test_dir("gate-ask-args");
    project(&web);
    for (command, part) in [
        (r#"dfw mode quick-change"#, r#"--reason "<"#),
        (r#"dfw reopen"#, r#"dfw reopen --reason"#),
        (r#"dfw approve G1"#, r#"--note "<"#),
        (r#"dfw approve --note a"#, r#"needs a gate"#),
        (r#"dfw approve G9 --note a"#, r#"needs a gate"#),
        (r#"dfw phase --force verify"#, r#"needs a phase"#),
        (
            r#"dfw phase stack --force --reason x"#,
            r#"Phase "stack" was removed"#,
        ),
        (r#"dfw approve G3 --note a"#, r#"Gate "G3" was removed"#),
        (r#"dfw mode --reason x"#, r#"needs a mode"#),
        (r#"dfw mode nope --reason x"#, r#"needs a mode"#),
        (r#"dfw decide --level 1"#, r#"needs a text"#),
        (r#"dfw pause --reason"#, r#"--reason needs a value"#),
        (r#"dfw approve G1 --note ''"#, r#"--note "<"#),
        (r#"dfw approve G2 --note "$NOTE""#, r#"written out"#),
        (r#"dfw approve G1 $ARGS"#, r#"written out"#),
        (r#"CMD=approve; dfw $CMD G1 --note a"#, r#"written out"#),
        (r#"dfw phase verify $FLAGS"#, r#"written out"#),
        (r#"dfw decide --level "$L" keep it"#, r#"written out"#),
        (r#"dfw approve {G1,DS} --note a"#, r#"written out"#),
        (r#"dfw approve G1 --note option-*"#, r#"written out"#),
    ] {
        let reason = deny_reason(asked(&web, command));
        assert!(reason.contains(part), "{command}: {reason}");
    }
    for command in [
        r#"dfw approve G1 --note 'option-*'"#,
        r#"dfw approve G1 --note "A & B's pick""#,
        r#"dfw approve g1 --note a"#,
        r#"dfw mode quick --reason x"#,
        r#"dfw decide --level 1 --text keep"#,
    ] {
        ask_reason(asked(&web, command));
    }
    for command in [
        r#"dfw comments ack "$ID""#,
        r#"dfw shoot --screen "$S""#,
        r#"dfw status; dfw resume"#,
        r#"eval "dfw approve G1 --note a""#,
        r#"npx dfw approve G1 --note a"#,
    ] {
        assert_eq!(asked(&web, command), Answer::Nothing, "{command}");
    }
}

/// Without a prompt the user runs the command: it is shown so that it works where it is pasted.
#[test]
fn a_session_that_cannot_prompt_is_sent_to_a_terminal() {
    let dir = test_dir("gate-ask-terminal");
    let web = project(&dir.join("web"));
    fs::create_dir_all(web.join("src")).unwrap();
    let session = Session {
        cwd: &web,
        project_dir: None,
        prompts: false,
        windows: false,
    };
    let reason = deny_reason(in_session(
        &session,
        r#"cd src && dfw --root .. approve G1 --note 'direction A'"#,
    ));
    let root = web.display();
    assert!(
        reason.contains(r#"in a terminal"#) && reason.contains(&format!("from {root}: ")),
        "{reason}"
    );
    let pasted = shown(&[
        ROOT_FLAG.to_string(),
        root.to_string(),
        "approve".into(),
        "G1".into(),
        "--note".into(),
        r#"direction A"#.into(),
    ]);
    assert!(reason.ends_with(&pasted), "{reason}");
}

/// What the reader could not read is not let through in silence when it names a gate command.
#[test]
fn a_gate_command_in_a_part_that_is_not_read_is_denied() {
    let web = test_dir("gate-ask-unread");
    project(&web);
    for command in [
        "echo 'unclosed\ndfw approve G1 --note a",
        r#"bash -c "cd $PWD && dfw pause""#,
    ] {
        let reason = deny_reason(asked(&web, command));
        assert!(reason.contains(r#"a call of its own"#), "{reason}");
    }
    // A commit message with an apostrophe is read, and so is what follows it.
    let commit = "git commit -m \"$(cat <<'EOF'\nfix: don't crash\nEOF\n)\"";
    assert_eq!(asked(&web, commit), Answer::Nothing);
    ask_reason(asked(&web, &format!("{commit} && dfw pause")));
}

/// Every folder a `cd` may lead to counts: a broken project among them is named.
#[test]
fn a_state_that_cannot_be_read_is_a_refusal() {
    let dir = test_dir("gate-ask-broken");
    let (good, bad) = (project(&dir.join("good")), project(&dir.join("bad")));
    fs::write(crate::core::paths::dfw_paths(&bad).state, r#"{ nope"#).unwrap();
    for (cwd, command) in [
        (&bad, r#"dfw pause"#),
        (&good, r#"cd ../bad; dfw pause"#),
        (&good, r#"dfw pause --root ../bad"#),
    ] {
        let reason = deny_reason(asked(cwd, command));
        assert!(reason.contains(r#"cannot read the state"#), "{reason}");
        assert!(reason.contains(&bad.display().to_string()), "{reason}");
    }
    assert_eq!(asked(&bad, r#"dfw status"#), Answer::Nothing);
}

/// The host ends a hook after ten seconds and then lets the call go on.
#[test]
fn a_long_repeated_command_is_read_in_time() {
    for piece in [
        r#"dfw setup --binary "#,
        r#"dfw approve; "#,
        r#"dfw 'x "#,
        r#"$(dfw "#,
    ] {
        let text = piece.repeat(1_000_000 / piece.len());
        let start = std::time::Instant::now();
        let _ = crate::workflow::shell::read(&text, r#"/home/u"#);
        let _ = mentions(&text);
        assert!(
            start.elapsed().as_secs() < 5,
            "{piece}: {:?}",
            start.elapsed()
        );
    }
}
