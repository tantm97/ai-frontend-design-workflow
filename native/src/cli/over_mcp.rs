//! `dfw pause` and `dfw reopen` through the MCP server while the design is locked: nobody is asked
//! there, so the command is refused and given to the user to run in a terminal.

use std::path::Path;

use serde_json::Value;

use super::word::{command, flag};
use crate::core::error::DfwError;
use crate::core::shown::is_unseen;
use crate::core::state::{design_lock, design_name, OpenPart};
use crate::tools::tracking::plain;
use crate::workflow::decisions::{actor, by};
use crate::workflow::gate_command::quoted;

/// Refuse the command `argv` when it came over MCP and the design is locked, paused or not. The
/// server says so in `DFW_HOST`; a `--host` in the call changes nothing.
pub fn refuse_while_locked(argv: &[String], root: &Path, state: &Value) -> Result<(), DfwError> {
    match design_lock(state) {
        Some(version) if actor() == by::AGENT => {
            let root = root.display().to_string();
            let locked = locked(&version, OpenPart::of(state).as_ref());
            Err(DfwError::new(refusal(argv, &root, &locked, cfg!(windows))))
        }
        _ => Ok(()),
    }
}

/// What is locked, for the refusal: with a part open, `version` is a draft.
fn locked(version: &str, open: Option<&OpenPart>) -> String {
    let design = design_name(version);
    match open {
        Some(open) => format!(
            "{design} is open only for {}, and the rest is approved and locked",
            open.names()
        ),
        None => format!("{design} is approved and locked"),
    }
}

/// `locked`: what [`locked`] says.
fn refusal(argv: &[String], root: &str, locked: &str, windows: bool) -> String {
    let mut words = for_a_terminal(argv, windows);
    let place = match word_of(root, windows) {
        Some(folder) => {
            words.extend([flag::ROOT.to_string(), folder]);
            String::new()
        }
        None => format!(
            ", in the project's folder {}",
            root.replace(is_unseen, "\u{fffd}")
        ),
    };
    format!(
        "dfw: {locked}. Over MCP nobody is asked, so the user runs this command. Nothing was changed. (dfw takes the call for one over MCP because the variable DFW_HOST is \"mcp\".) Ask the user to run it in a terminal{place}: {}",
        words.join(" ")
    )
}

/// `word` as one argument to paste, when it can be written so that all of it is seen.
fn word_of(word: &str, windows: bool) -> Option<String> {
    let written = if windows {
        windows_word(word)
    } else {
        Some(quoted(word))
    };
    written.filter(|_| plain(word))
}

/// `word` for cmd.exe and PowerShell alike. Only double quotes are quotes in both, and what one of
/// them still reads between them is not written: `x & calc` in single quotes runs calc in cmd.exe.
fn windows_word(word: &str) -> Option<String> {
    const STILL_READ: &str = "&|<>^%!\"$`\u{201c}\u{201d}\u{201e}";
    // A `\` before the closing quote makes it a part of the word.
    if word.contains(|c| STILL_READ.contains(c)) || word.ends_with('\\') {
        return None;
    }
    // Bare, PowerShell reads `a,b` as two words and `@a` as a variable.
    let bare = |c: char| c.is_ascii_alphanumeric() || "_-./:=+".contains(c);
    if !word.is_empty() && word.chars().all(bare) {
        Some(word.to_string())
    } else {
        Some(format!("\"{word}\""))
    }
}

/// The words of the command to paste, without its project. A value that cannot be written is left
/// for the user to fill in: without its flag, `--screens` would open the whole design.
fn for_a_terminal(argv: &[String], windows: bool) -> Vec<String> {
    let mut out = vec!["dfw".to_string()];
    let mut words = argv.iter().peekable();
    while let Some(word) = words.next() {
        let (name, inline) = match word.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (word.as_str(), None),
        };
        // As `parse_args` reads it: the next word is the value unless it is a flag.
        let own_flag = name.starts_with("--") && inline.is_none();
        let next = words.next_if(|next| own_flag && !next.starts_with("--"));
        if name == flag::ROOT {
            continue;
        }
        let Some(name) = word_of(name, windows) else {
            continue;
        };
        // `--reason=--x` is one word: apart, its value would be read as a flag.
        if let Some(whole) = inline.and_then(|_| word_of(word, windows)) {
            out.push(whole);
            continue;
        }
        let value = inline.or(next.map(String::as_str));
        let value = value.map(|v| word_of(v, windows).unwrap_or_else(|| blank(&name)));
        out.push(name);
        out.extend(value);
    }
    let reason = argv.iter().any(|word| word.starts_with(flag::REASON));
    if argv.iter().any(|word| word == command::REOPEN) && !reason {
        out.extend([flag::REASON.to_string(), blank(flag::REASON)]);
    }
    out
}

/// What stands for a value the user fills in.
fn blank(name: &str) -> String {
    match name {
        flag::REASON => "\"<why>\"",
        flag::SCREENS => "\"<ids>\"",
        _ => "\"<value>\"",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/w/shop";
    const LOCKED: &str = "design v1 is approved and locked";

    fn said(argv: &[&str], root: &str, windows: bool) -> String {
        let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
        let text = refusal(&argv, root, LOCKED, windows);
        let (_, command) = text.rsplit_once(": ").unwrap();
        assert!(plain(&text), "{text:?}");
        command.to_string()
    }

    #[test]
    fn the_command_is_given_with_its_words_and_the_project() {
        const PAUSE_THERE: &str = "dfw pause --root /w/shop";
        for (argv, expected) in [
            (vec![command::PAUSE], PAUSE_THERE),
            (vec!["--root", "../x", command::PAUSE], PAUSE_THERE),
            (vec![command::PAUSE, "--root=../x"], PAUSE_THERE),
            (
                vec![command::REOPEN, flag::REASON, "a b", "--screens", "items"],
                "dfw reopen --reason 'a b' --screens items --root /w/shop",
            ),
            (
                vec![command::REOPEN, "--reason=$(touch x)", "--shared"],
                "dfw reopen '--reason=$(touch x)' --shared --root /w/shop",
            ),
            (
                vec![
                    command::REOPEN,
                    flag::SCREENS,
                    "cart",
                    "--catch-up",
                    "--reason=x",
                ],
                "dfw reopen --screens cart --catch-up --reason=x --root /w/shop",
            ),
            (
                vec![command::REOPEN],
                "dfw reopen --reason \"<why>\" --root /w/shop",
            ),
        ] {
            assert_eq!(said(&argv, ROOT, false), expected);
        }
    }

    #[test]
    fn what_cannot_be_written_safely_is_left_to_the_user() {
        let reason = "it's $(touch x)\nrm -r y";
        let argv = [
            command::REOPEN,
            flag::REASON,
            reason,
            "--screens",
            "a\u{202e}b",
        ];
        let command = "dfw reopen --reason \"<why>\" --screens \"<ids>\"";
        for windows in [false, true] {
            assert_eq!(
                said(&argv, ROOT, windows),
                format!("{command} --root /w/shop")
            );
        }
        let quote = [command::REOPEN, flag::REASON, "it's"];
        assert!(said(&quote, ROOT, false).contains(r"'it'\''s'"));
        assert!(said(&quote, ROOT, true).contains(r#"--reason "it's""#));
        // The folder is named apart from the command.
        let text = refusal(&[command::PAUSE.to_string()], "/w/a\nb", LOCKED, false);
        assert!(text.ends_with(": dfw pause") && text.contains("folder /w/a\u{fffd}b"));
    }
    /// cmd.exe knows no single quotes, so what it reads between any quotes is left to the user.
    #[test]
    fn on_windows_no_word_runs_in_either_shell() {
        for reason in [
            "x & calc & y",
            "x | calc",
            "x > y",
            "x ^y",
            "%PATH%",
            "a!b",
            "a\" & calc",
            "$(calc)",
            "`calc`",
            "\u{201d}; calc",
            "ends\\",
        ] {
            let argv = [command::REOPEN, flag::REASON, reason];
            assert_eq!(
                said(&argv, "C:/shop", true),
                "dfw reopen --reason \"<why>\" --root C:/shop",
                "{reason}"
            );
            let inline = format!("--reason={reason}");
            assert!(!said(&[command::REOPEN, &inline], ROOT, true).contains(reason));
            let folder = refusal(&[command::PAUSE.to_string()], reason, LOCKED, true);
            assert!(folder.ends_with(": dfw pause"), "{folder}");
        }
        let two = [
            command::REOPEN,
            flag::REASON,
            "a b",
            flag::SCREENS,
            "cart,items",
        ];
        assert_eq!(
            said(&two, r"C:\my shop", true),
            r#"dfw reopen --reason "a b" --screens "cart,items" --root "C:\my shop""#
        );
    }

    #[test]
    fn a_design_that_is_open_in_part_is_not_called_approved() {
        let state = serde_json::json!({ "design": {
            "version": 2, "status": "draft", "locked": true, "approved": [{ "version": "v1" }],
            "open": { "screens": ["cart"], "shared": false, "files": [], "folders": [], "manifest": "" },
        } });
        let open = OpenPart::of(&state).unwrap();
        let text = locked("2", Some(&open));
        assert!(text.contains("open only for cart"), "{text}");
        assert!(!locked("1", None).contains("open"));
    }
}
