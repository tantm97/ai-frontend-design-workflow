//! `dfw pause` and `dfw reopen` through the MCP server while the design is locked: nobody is asked
//! there, so the command is refused and given to the user to run in a terminal.

use std::path::Path;

use serde_json::Value;

use super::word::{command, flag};
use crate::core::error::DfwError;
use crate::core::state::{design_lock, design_name};
use crate::tools::tracking::{is_unseen, plain};
use crate::workflow::decisions::{actor, by};
use crate::workflow::guards::root_for_a_shell;

/// Refuse the command `argv` when it came over MCP and the design is locked, paused or not. The
/// server says so in `DFW_HOST`; a `--host` in the call changes nothing.
pub fn refuse_while_locked(argv: &[String], root: &Path, state: &Value) -> Result<(), DfwError> {
    match design_lock(state) {
        Some(version) if actor() == by::AGENT => {
            let root = root.display().to_string();
            Err(DfwError::new(refusal(argv, &root, &version, cfg!(windows))))
        }
        _ => Ok(()),
    }
}

fn refusal(argv: &[String], root: &str, version: &str, windows: bool) -> String {
    let design = design_name(version);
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
        "dfw: {design} is approved and locked, and over MCP nobody is asked, so the user runs this command. Nothing was changed. (dfw takes the call for one over MCP because the variable DFW_HOST is \"mcp\".) Ask the user to run it in a terminal{place}: {}",
        words.join(" ")
    )
}

/// `word` as one argument to paste, when it can be written so that all of it is seen.
fn word_of(word: &str, windows: bool) -> Option<String> {
    root_for_a_shell(word, windows).filter(|_| plain(word))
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

    fn said(argv: &[&str], root: &str, windows: bool) -> String {
        let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
        let text = refusal(&argv, root, "1", windows);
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
        // PowerShell ends the text at a quote a POSIX shell can write.
        let quote = [command::REOPEN, flag::REASON, "it's"];
        assert!(said(&quote, ROOT, false).contains(r"'it'\''s'"));
        assert!(said(&quote, ROOT, true).contains("--reason \"<why>\""));
        // The folder is named apart from the command.
        let text = refusal(&[command::PAUSE.to_string()], "/w/a\nb", "1", false);
        assert!(text.ends_with(": dfw pause") && text.contains("folder /w/a\u{fffd}b"));
    }
}
