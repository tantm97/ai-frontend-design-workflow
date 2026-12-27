//! The dfw commands in a PowerShell command, for the question the pre-tool-use hook asks: the text
//! is written again as the same calls for a POSIX shell, and `workflow::shell` finds the dfw calls
//! and their folders in that. Only the calls are read: PowerShell writes files with other commands,
//! so the write gate does not decide by this text (guide/locks.md).
//!
//! A guard rail, not a protection, as for the POSIX shell. One pass over the text, no nesting: what
//! stands in `( )` and `{ }` is read as commands of the same list, and a `cd` in there makes the
//! folder unknown.

use crate::core::paths::project_env;
use crate::workflow::gate_command::{is_dfw, Calls};
use crate::workflow::shell::read;

/// A word whose value only PowerShell knows.
const UNKNOWN: &str = "\"$X\"";
/// The commands that change the folder.
const GO: [&str; 6] = [
    "cd",
    "chdir",
    "sl",
    "set-location",
    "pushd",
    "push-location",
];
const BACK: [&str; 2] = ["popd", "pop-location"];

/// The dfw calls of a PowerShell command. `home` is what `~` names.
pub fn calls(command: &str, home: &str) -> Calls {
    read(&as_sh(command), home).calls
}

/// One word, with its quotes and escapes taken away.
#[derive(Debug, Default)]
struct Word {
    text: String,
    /// It holds a variable or a substitution; `text` is the readable part.
    dynamic: bool,
    /// It starts with a quote.
    quoted: bool,
    /// The variable it starts with, without the `$`.
    variable: Option<String>,
    /// There is something, also when `text` is empty.
    begun: bool,
}

impl Word {
    /// As one word of a POSIX shell.
    fn sh(&self) -> String {
        let text = format!("'{}'", self.text.replace('\'', r"'\''"));
        if self.dynamic {
            text + UNKNOWN
        } else {
            text
        }
    }
}

#[derive(Default)]
struct Writer {
    out: String,
    words: Vec<Word>,
    word: Word,
    /// Open `(` and `{`.
    depth: usize,
    /// The next word is the file of a redirection.
    skip: bool,
}

impl Writer {
    fn end_word(&mut self) {
        let word = std::mem::take(&mut self.word);
        if word.begun && !std::mem::take(&mut self.skip) {
            self.words.push(word);
        }
    }

    /// The end of a command, at the operator `op` of a POSIX shell.
    fn end(&mut self, op: &str) {
        self.end_word();
        self.skip = false;
        let mut words = std::mem::take(&mut self.words);
        self.assignment(&mut words);
        if words.first().is_some_and(|w| w.text == "." && !w.dynamic) {
            words.remove(0);
        }
        if let Some(first) = words.first() {
            let name = first.text.to_lowercase();
            if is_dfw(&name) {
                self.out.push_str("dfw");
                self.arguments(&words);
            } else if GO.contains(&name.as_str()) && !first.dynamic {
                self.go(&words);
            } else if BACK.contains(&name.as_str()) && !first.dynamic {
                self.out.push_str("popd");
            } else {
                self.out.push_str(&first.sh());
                self.arguments(&words);
            }
        }
        self.out.push_str(op);
    }

    fn arguments(&mut self, words: &[Word]) {
        for word in &words[1..] {
            self.out.push(' ');
            self.out.push_str(&word.sh());
        }
    }

    /// `$name = <command>` runs the command; `$env:NAME = <value>` stays for the calls after it.
    fn assignment(&mut self, words: &mut Vec<Word>) {
        let Some(name) = words.first().and_then(|w| w.variable.clone()) else {
            return;
        };
        let Some(first) = words.first_mut() else {
            return;
        };
        if let Some(value) = first.text.strip_prefix('=') {
            // `$name=value`: the value is what is left of the word.
            first.text = value.to_string();
            first.dynamic = false;
            first.variable = None;
            if first.text.is_empty() {
                words.remove(0);
            }
        } else if words.get(1).is_some_and(|w| w.text == "=" && !w.quoted) {
            words.drain(..2);
        } else {
            return;
        }
        let lower = name.to_lowercase();
        let env = lower.strip_prefix("env:").unwrap_or_default();
        let project = project_env::PROJECT_DIR;
        if let Some(name) = project.iter().find(|p| p.eq_ignore_ascii_case(env)) {
            self.out.push_str(&format!("export {name}={UNKNOWN};"));
        }
        // A value in quotes is a text, not a command.
        if !env.is_empty() || words.first().is_some_and(|w| w.quoted) {
            words.clear();
        }
    }

    fn go(&mut self, words: &[Word]) {
        let to = words[1..].iter().find(|w| !w.text.starts_with('-'));
        self.out.push_str("cd ");
        let known = to.filter(|w| !w.dynamic && self.depth == 0);
        let Some(to) = known else {
            self.out.push_str(UNKNOWN);
            return;
        };
        let path = to.text.replace('\\', "/").replace('\'', r"'\''");
        match path.strip_prefix('~') {
            Some("") => self.out.push('~'),
            Some(rest) if rest.starts_with('/') => {
                self.out.push_str(&format!("~/'{}'", &rest[1..]));
            }
            _ => self.out.push_str(&format!("'{path}'")),
        }
    }
}

/// PowerShell takes the typographic quotes for quotes too.
fn is_single(c: char) -> bool {
    matches!(c, '\'' | '‘' | '’' | '‚' | '‛')
}

fn is_double(c: char) -> bool {
    matches!(c, '"' | '“' | '”' | '„')
}

/// The text as commands of a POSIX shell.
fn as_sh(command: &str) -> String {
    let chars: Vec<char> = command.chars().filter(|c| *c != '\0').collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut w = Writer::default();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '`' => {
                if at(i) == '\r' {
                    i += 1;
                }
                if at(i) != '\n' && i < chars.len() {
                    w.word.begun = true;
                    w.word.text.push(at(i));
                }
                i += 1;
            }
            '@' if (is_single(at(i)) || is_double(at(i))) && matches!(at(i + 1), '\r' | '\n') => {
                let Some(end) = here_string_end(&chars, i) else {
                    return unclosed(w, &chars[i..]);
                };
                w.word.begun = true;
                w.word.quoted = true;
                w.word.dynamic = true;
                i = end;
            }
            _ if is_single(c) || is_double(c) => {
                w.word.quoted |= !w.word.begun;
                w.word.begun = true;
                let Some(end) = quoted(&chars, i, is_double(c), &mut w.word) else {
                    return unclosed(w, &chars[i..]);
                };
                i = end;
            }
            '$' => i = variable(&chars, i, &mut w.word),
            '#' if !w.word.begun => {
                while i < chars.len() && at(i) != '\n' {
                    i += 1;
                }
            }
            '<' if at(i) == '#' => {
                while i < chars.len() && !(at(i) == '#' && at(i + 1) == '>') {
                    i += 1;
                }
                i += 2;
            }
            '>' => {
                // `2>&1`, `*> file`, `>> file`.
                if w.word.text.chars().all(|c| c.is_ascii_digit() || c == '*') {
                    w.word = Word::default();
                }
                w.end_word();
                i += usize::from(at(i) == '>');
                if at(i) == '&' {
                    i += 2;
                } else {
                    w.skip = true;
                }
            }
            '&' | '|' if at(i) == c => {
                i += 1;
                w.end(if c == '&' { "&&" } else { "||" });
            }
            '|' => w.end("|"),
            // The call operator; after a command it is the background operator.
            '&' if !w.word.begun && w.words.is_empty() => {}
            ';' | '\n' | '&' => w.end("\n"),
            '(' | '{' => {
                w.end("\n");
                w.depth += 1;
            }
            ')' | '}' => {
                w.end("\n");
                w.depth = w.depth.saturating_sub(1);
            }
            _ if c.is_whitespace() => w.end_word(),
            _ => {
                w.word.begun = true;
                w.word.text.push(c);
            }
        }
    }
    w.end("\n");
    w.out
}

/// What was read, then the rest as a text whose quote is open, so that the reader of the POSIX
/// shell says of it what it says of its own.
fn unclosed(mut w: Writer, rest: &[char]) -> String {
    w.word.dynamic = true;
    w.end(" '");
    w.out.extend(rest.iter().filter(|c| **c != '\''));
    w.out
}

/// The text in quotes from `i` to its end quote, into `word`; the place after it.
fn quoted(chars: &[char], mut i: usize, double: bool, word: &mut Word) -> Option<usize> {
    let ends = |c: char| if double { is_double(c) } else { is_single(c) };
    while let Some(&c) = chars.get(i) {
        i += 1;
        let next = chars.get(i).copied();
        if ends(c) {
            if !next.is_some_and(ends) {
                return Some(i);
            }
            // Twice is the quote itself.
            word.text.push(c);
            i += 1;
        } else if double && c == '`' {
            word.text.extend(next);
            i += 1;
        } else if double && c == '$' {
            i = variable(chars, i, word);
        } else {
            word.text.push(c);
        }
    }
    None
}

/// A variable whose `$` stands before `i`; the place after its name. `$(` ends before the bracket.
fn variable(chars: &[char], mut i: usize, word: &mut Word) -> usize {
    let start = i;
    let braces = chars.get(i) == Some(&'{');
    let of_name = |c: char| {
        if braces {
            c != '}'
        } else {
            c.is_alphanumeric() || matches!(c, '_' | ':' | '?')
        }
    };
    while chars.get(i).is_some_and(|c| of_name(*c)) {
        i += 1;
    }
    if !word.begun {
        let name: String = chars[start..i].iter().collect();
        word.variable = Some(name.trim_start_matches('{').to_string());
    }
    word.begun = true;
    word.dynamic = true;
    i + usize::from(braces)
}

/// The place after the here-string whose quote is at `i`: its end is a line that starts with the
/// quote and `@`.
fn here_string_end(chars: &[char], i: usize) -> Option<usize> {
    let quote = chars[i];
    let ends = |c: char| {
        if is_double(quote) {
            is_double(c)
        } else {
            is_single(c)
        }
    };
    (i + 1..chars.len().saturating_sub(2))
        .find(|&j| chars[j] == '\n' && ends(chars[j + 1]) && chars[j + 2] == '@')
        .map(|j| j + 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::gate_command::Folder;

    const HOME: &str = "/home/u";

    /// The arguments of each kept call; a hidden word as `?`.
    fn kept(command: &str) -> Vec<String> {
        let words = |c: &crate::workflow::gate_command::DfwCall| {
            let word = |a: &crate::workflow::gate_command::Arg| match a.literal {
                true => a.text.clone(),
                false => format!("{}?", a.text),
            };
            c.args.iter().map(word).collect::<Vec<_>>().join("|")
        };
        calls(command, HOME).list.iter().map(words).collect()
    }

    #[test]
    fn the_calls_are_found_in_every_common_spelling() {
        let pause = [
            "dfw pause",
            "dfw.cmd pause",
            "DFW.CMD pause",
            r#"& "C:\Program Files\it's\bin\dfw.cmd" pause"#,
            r"& 'C:\it''s\bin\dfw.cmd' pause",
            r#"& "$env:CLAUDE_PLUGIN_ROOT\bin\dfw.cmd" pause"#,
            r"C:\plugin\bin\dfw.exe pause 2>&1",
            "dfw pause > $null",
            "dfw pause 2> err.txt | Out-Null",
            "$out = dfw pause",
            "$out=dfw pause",
            "$env:A='b c'; dfw pause # why",
            "Get-Date; if ($?) { dfw pause }",
            "npm test && (dfw pause)",
            "dfw `\r\n  pause",
            "<# dfw mode x #> dfw 'pause'",
        ];
        for command in pause {
            assert_eq!(kept(command), ["pause"], "{command}");
        }
        let approve = r#"dfw approve G1 --note "it's `"good`" for ""us""""#;
        assert_eq!(kept(approve), [r#"approve|G1|--note|it's "good" for "us""#]);
        assert_eq!(kept("dfw approve G1 --note $n"), ["approve|G1|--note|?"]);
        assert_eq!(
            kept("dfw approve G1 --note \"v$n\""),
            ["approve|G1|--note|v?"]
        );
    }

    #[test]
    fn what_is_no_call_is_none() {
        for command in [
            "",
            "dfw status",
            "Write-Output 'dfw pause'",
            "Write-Output \"a `\" dfw pause\"",
            "# dfw pause",
            "Set-Content notes.md @'\ndfw pause\n'@",
            "Get-ChildItem | Where-Object { $_.Name -like '*.ts' }",
            "$dfw = 'dfw pause'",
        ] {
            assert!(calls(command, HOME).is_empty(), "{command}");
        }
        // An open quote: the rest is not read, and it names a gate command.
        assert!(calls("echo \"open\ndfw pause", HOME).unread);
    }

    #[test]
    fn the_folder_of_a_call_is_told_or_unknown() {
        let dirs = |command: &str| calls(command, HOME).list[0].dirs.clone();
        let both = |dir: &str| Some(vec![String::new(), dir.to_string()]);
        assert_eq!(dirs("dfw pause"), Some(vec![String::new()]));
        assert_eq!(dirs(r"cd apps\web; dfw pause"), both("apps/web"));
        assert_eq!(
            dirs(r"Set-Location -Path 'my web' && dfw pause"),
            Some(vec!["my web".into()])
        );
        assert_eq!(dirs(r"sl ~\web; dfw pause"), both("/home/u/web"));
        assert_eq!(dirs("cd $where; dfw pause"), None);
        assert_eq!(dirs("if ($x) { cd web }; dfw pause"), None);
        let set = calls(r"$env:DFW_PROJECT_DIR = 'C:\web'; dfw pause", HOME);
        assert_eq!(set.list[0].env[0], Some(Folder::Unreadable));
    }

    #[test]
    fn the_download_is_seen() {
        for command in [
            r#"& "C:\Users\x y\.claude\plugins\dfw\bin\dfw.cmd" setup --binary"#,
            "$env:DFW_VERSION='0.10.1'; dfw setup --binary",
            "$env:DFW_VERSION = \"0.10.1\"\ndfw.cmd setup '--binary'",
            "dfw setup $what",
        ] {
            assert!(calls(command, HOME).download, "{command}");
        }
        assert!(!calls("dfw setup --browser", HOME).download);
    }

    /// Twice the text takes about twice the time, whatever it is made of.
    #[test]
    fn a_long_text_is_read_in_one_pass() {
        for piece in [
            "dfw setup ",
            "\"$a\" ",
            "@'\n",
            "( { ",
            "`\" ",
            "<# ",
            "'' ",
        ] {
            let text = piece.repeat(1_000_000 / piece.len());
            let start = std::time::Instant::now();
            let _ = calls(&text, HOME);
            let took = start.elapsed();
            assert!(took.as_secs() < 5, "{piece:?}: {took:?}");
        }
    }
}
