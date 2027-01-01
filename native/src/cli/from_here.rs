//! The commands dfw prints are for the project it worked on. Given with `--root`, or reached
//! through a link, that project is not the one a command without `--root` finds from where the
//! person stands: [`FromHere`] then puts the project into each of them.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::word::{command, flag};
use crate::core::js::regex::fixed_regex;
use crate::core::paths::{find_project_root, same_place};
use crate::core::process::typed;

/// The commands that are not about a project.
const WITHOUT_PROJECT: [&str; 9] = [
    command::VERSION,
    command::HELP,
    command::INSTALL,
    command::UNINSTALL,
    command::SETUP,
    command::MCP,
    command::TELEMETRY,
    command::LANG,
    command::HOOK,
];

/// Whether `dfw <name>` is a command that works on a project.
pub fn of_project(name: &str) -> bool {
    !name.starts_with("__")
        && !WITHOUT_PROJECT.contains(&name)
        && super::commands().iter().any(|(known, _)| *known == name)
}

/// `dfw <name>` as a command to run: in quotes, or after the words dfw puts before one. Anywhere
/// else the two words are a sentence ("dfw review did not start").
static COMMAND: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex("(\"|`|\\(|: |[Tt]hen |[Rr]un )dfw ([a-z][a-z-]*)"));

/// A git command that works on the folder it is run in.
static GIT: LazyLock<Regex> = LazyLock::new(|| {
    fixed_regex(
        r#"(?m)(^\s*|["(`]|: |&& )git (add|rm|commit|checkout|restore|init|status|diff|worktree)\b"#,
    )
});

/// A word of a command before its flags: `G2`, `direction`, `<id>`, `a|b`.
static WORD: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"^ (?:<[^<>\n]*>|[A-Za-z0-9|][^\s"`<>;:()]*)+"#));

/// What the commands in a text need to work from where the person stands.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FromHere {
    /// The project, when a command without `--root` finds another one.
    project: Option<PathBuf>,
    /// The project, when it is not the current folder: git's paths start there.
    folder: Option<PathBuf>,
}

impl FromHere {
    /// For the project at `root`, seen from the current folder.
    pub fn to(root: &Path) -> Self {
        let here = std::env::current_dir().unwrap_or_default();
        let away = |from: &Path| (!same_place(from, root)).then(|| root.to_path_buf());
        FromHere {
            project: away(&find_project_root(None)),
            folder: away(&here),
        }
    }

    /// `text`, a text of dfw, with its commands as the person can run them.
    pub fn say(&self, text: &str) -> String {
        let text = match &self.project {
            Some(root) => with_root(text, &typed(&root.to_string_lossy())),
            None => text.to_string(),
        };
        match &self.folder {
            Some(root) => {
                let root = typed(&root.to_string_lossy());
                GIT.replace_all(&text, |c: &regex::Captures| {
                    format!("{}git -C {root} {}", &c[1], &c[2])
                })
                .into_owned()
            }
            None => text,
        }
    }
}

/// `text` with `--root <root>` in every command of a project that has none: before its flags.
fn with_root(text: &str, root: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for found in COMMAND.captures_iter(text) {
        let (Some(all), before, name) = (found.get(0), &found[1], &found[2]) else {
            continue;
        };
        let rest = &text[all.end()..];
        let line = rest.lines().next().unwrap_or_default();
        let quoted = ["\"", "`"].contains(&before);
        let own = match before {
            "\"" | "`" => line.split(before).next().unwrap_or_default(),
            _ => line,
        };
        let usage = text[..all.start()].ends_with("Usage");
        let ends = rest.is_empty() || rest.starts_with([' ', '\n', '"', '`', ')', '.', ',']);
        if all.start() < done || usage || !ends || own.contains(flag::ROOT) || !of_project(name) {
            continue;
        }
        let at = all.end() + words(rest, quoted);
        out.push_str(&text[done..at]);
        out.push_str(&format!(" {} {root}", flag::ROOT));
        done = at;
    }
    out.push_str(&text[done..]);
    out
}

/// How much of `rest`, what follows `dfw <command>`, belongs to the command before its flags.
/// Without quotes around the command, words that no flag, value or `<blank>` follows may be the rest
/// of the sentence: none of them counts then.
fn words(rest: &str, quoted: bool) -> usize {
    let mut at = 0;
    let mut blank = false;
    let mut count = 0;
    while let Some(word) = WORD.find(&rest[at..]) {
        let word = word.as_str();
        blank |= word.contains('<');
        count += word.split(' ').skip(1).count();
        let kept = word.trim_end_matches(['.', ',']);
        at += kept.len();
        if kept.len() < word.len() {
            break;
        }
    }
    let goes_on = [" --", " \"", " ["]
        .iter()
        .any(|s| rest[at..].starts_with(s));
    let ends = rest[at..].trim_end_matches('.').is_empty() && count == 1;
    let all = ends || rest[at..].starts_with(')');
    if quoted || blank || goes_on || all {
        at
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = "/my shop";
    const ROOT: &str = "'/my shop'";

    #[test]
    fn a_command_gets_the_project_before_its_flags() {
        for (text, want) in [
            (
                "start \"dfw comments wait --timeout 3600\" again",
                "start \"dfw comments wait --root '/my shop' --timeout 3600\" again",
            ),
            (
                "when they approve: \"dfw approve G2 --note ...\"",
                "when they approve: \"dfw approve G2 --root '/my shop' --note ...\"",
            ),
            (
                "\"dfw phase done\"; go",
                "\"dfw phase done --root '/my shop'\"; go",
            ),
            (
                "\"dfw handoff\" writes",
                "\"dfw handoff --root '/my shop'\" writes",
            ),
            (
                "then dfw comments fixed <id> --message \"<what changed>\".",
                "then dfw comments fixed <id> --root '/my shop' --message \"<what changed>\".",
            ),
            (
                "first: dfw system choose <preset>.",
                "first: dfw system choose <preset> --root '/my shop'.",
            ),
            (
                "quotes: dfw stack set \"Plain HTML\"",
                "quotes: dfw stack set --root '/my shop' \"Plain HTML\"",
            ),
            (
                "yet (dfw comments wait).",
                "yet (dfw comments wait --root '/my shop').",
            ),
            (
                "Run dfw build and look",
                "Run dfw build --root '/my shop' and look",
            ),
        ] {
            assert_eq!(with_root(text, ROOT), want);
        }
    }

    #[test]
    fn what_is_no_command_of_a_project_stays() {
        for text in [
            "Unknown command \"x\". Run \"dfw help\".",
            "(\"dfw doctor-x\"; \"dfw setup --a11y\" downloads axe)",
            "dfw review did not start; see /x",
            "dfw studio: no port",
            "Usage: dfw stack detect [--write]",
            "in a terminal: dfw reopen --reason x --root /other",
            "\"dfw status --root /other\"",
            "git keeps these files",
        ] {
            assert_eq!(with_root(text, ROOT), text);
        }
    }

    #[test]
    fn git_works_in_the_project_from_another_folder() {
        let away = FromHere {
            project: None,
            folder: Some(PathBuf::from(SHOP)),
        };
        let root = typed(SHOP);
        assert_eq!(
            away.say("Commit it: git add design .dfw && git commit. \"dfw reopen\" works"),
            format!("Commit it: git -C {root} add design .dfw && git -C {root} commit. \"dfw reopen\" works")
        );
        assert_eq!(
            away.say("(\"git checkout -- <file>\")"),
            format!("(\"git -C {root} checkout -- <file>\")")
        );
        let there = "git add x";
        assert_eq!(FromHere::default().say(there), there);
    }
}
