//! The command table. Each `cli/<group>.rs` lists the commands of its group with their handlers.
//!
//! `help.txt` is the `dfw help` text, one line per public command; the golden tests record it.

mod browser;
mod comments;
mod debug;
mod design;
mod edit;
mod from_here;
#[cfg(test)]
mod help_check;
mod hook;
mod idea;
mod over_mcp;
mod penpot;
mod screen;
mod studio;
mod telemetry;
mod tools;
mod tracking;
pub use crate::core::word;
mod workflow;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use crate::core::error::DfwError;
use crate::core::link::{self, Nearest};
use crate::core::paths::project_paths;
use crate::core::paths::{file, find_project_root, rel, search_start, Project};
use crate::core::platform::{unreleased, PROGRAM_VERSION};
use crate::core::project;
use crate::core::util::{out, Args};
use crate::workflow::state::{no_workflow, projects_below};
use from_here::FromHere;
use word::{command, sub};

/// The flags by the key the commands read them with: the name without its dashes.
pub(crate) mod flag_key {
    pub const HOST: &str = "host";
    pub const GLOBAL: &str = "global";
    pub const JSON: &str = "json";
    pub const ROOT: &str = "root";
    pub const APP: &str = "app";
    pub const SCREENS: &str = "screens";
    pub const SHARED: &str = "shared";
    pub const CATCH_UP: &str = "catch-up";
    /// The document of requirements a project starts from (`dfw init`).
    pub const FROM: &str = "from";
    pub const STRICT: &str = "strict";
    pub const ACCENT: &str = "accent";
    pub const SIGNATURE: &str = "signature";
}

/// What a command handler receives.
pub struct Ctx {
    /// The arguments as typed, without the program name.
    pub argv: Vec<String>,
    /// The same, parsed (`args.pos(0)` is the command).
    pub args: Args,
    /// The command asked for a project that has no state of its own.
    without_state: Cell<bool>,
    /// The commands dfw prints, seen from the current folder: known with the project.
    from_here: RefCell<FromHere>,
}

impl Ctx {
    pub fn new(argv: Vec<String>, args: Args) -> Self {
        Ctx {
            argv,
            args,
            without_state: Cell::new(false),
            from_here: RefCell::default(),
        }
    }

    /// The folder of `--root`.
    fn given(&self) -> Option<&Path> {
        let root = self.args.text("root").filter(|r| !r.is_empty());
        root.map(Path::new)
    }

    /// The project the command works on: `--root`, else the search of `find_project_root`.
    pub fn root(&self) -> PathBuf {
        let root = find_project_root(self.given());
        self.without_state.set(!root.join(rel::STATE).exists());
        *self.from_here.borrow_mut() = FromHere::to(&root);
        root
    }

    /// `text`, a text of dfw, with its commands as they work from where the person stands.
    pub fn runnable(&self, text: &str) -> String {
        self.from_here.borrow().say(text)
    }

    /// Print `text` as [`Self::runnable`] gives it. Data and JSON go through `out`.
    pub fn say(&self, text: &str) {
        out(&self.runnable(text));
    }

    /// [`Self::project`] for a command that only reads the design: from a code repository, the
    /// project its `.dfw/link.json` names, which is said on stderr.
    pub fn design_project(&self) -> Result<Project, DfwError> {
        project::at(self.design_root()?)
    }

    /// The root of [`Self::design_project`].
    pub fn design_root(&self) -> Result<PathBuf, DfwError> {
        let Some(folder) = self.linked() else {
            return Ok(self.root());
        };
        let root = link::target(&folder)?;
        eprintln!("design project: {} (from {})", root.display(), rel::LINK);
        *self.from_here.borrow_mut() = FromHere::to(&root);
        Ok(root)
    }

    /// The folder with a link that is nearer than any state.
    pub fn linked(&self) -> Option<PathBuf> {
        match link::nearest(&search_start(self.given())) {
            Nearest::Link(folder) => Some(folder),
            Nearest::State(_) | Nearest::None => None,
        }
    }

    /// After a command that looked for a project and found none: the design project a link here
    /// names. The command does not follow it.
    pub fn say_linked(&self) {
        if !self.without_state.get() {
            return;
        }
        let Some(folder) = self.linked() else {
            return;
        };
        let link = folder.join(rel::LINK);
        match link::target(&folder) {
            Ok(root) => eprintln!(
                "dfw: no workflow is here. {} names the design project {}; this command does not follow it, so run it with --root.",
                link.display(),
                root.display()
            ),
            Err(err) => eprintln!("dfw: no workflow is here. {}", err.message()),
        }
    }

    /// The same with its places.
    pub fn project(&self) -> Result<Project, DfwError> {
        project::at(self.root())
    }
}

/// A command's handler: runs the command and returns its exit code.
pub type Handler = fn(&Ctx) -> Result<i32, DfwError>;

/// Internal commands, recognised only as the first argument ("dfw studio start" and
/// "dfw review start" spawn them).
pub const INTERNAL: [&str; 2] = [command::STUDIO_SERVER, command::REVIEW_SERVER];

/// Every command of the CLI.
pub fn commands() -> Vec<(&'static str, Handler)> {
    let mut all: Vec<(&'static str, Handler)> = vec![
        (command::VERSION, version as Handler),
        (command::HELP, help as Handler),
    ];
    all.extend(workflow::commands());
    all.extend(hook::commands());
    all.extend(comments::commands());
    all.extend(design::commands());
    all.extend(screen::commands());
    all.extend(idea::commands());
    all.extend(studio::commands());
    all.extend(browser::commands());
    all.extend(penpot::commands());
    all.extend(tools::commands());
    all.extend(telemetry::commands());
    all.extend(debug::commands());
    all
}

/// `dfw version`: `dfw <version> (native)`. That a build is no release goes to stderr: programs read
/// the one line of stdout.
fn version(_ctx: &Ctx) -> Result<i32, DfwError> {
    out(&format!("dfw {PROGRAM_VERSION} (native)"));
    if let Some(note) = unreleased() {
        eprintln!("{note}");
    }
    Ok(0)
}

/// The `dfw help` text.
const HELP: &str = include_str!("help.txt");

/// `dfw help`, `dfw` alone, or `--help`, `-h` or a lone `help` after a command: that command's
/// lines of the help, or all of it for a word the help does not name.
fn help(ctx: &Ctx) -> Result<i32, DfwError> {
    let cmd = ctx
        .args
        .pos(0)
        .filter(|c| !["", command::HELP, "-h"].contains(c));
    match cmd.and_then(command_help) {
        Some(text) => out(&text),
        None => out(HELP),
    }
    Ok(0)
}

/// The lines of the help about one command: its usage lines and the lines that continue them.
/// `None` for a word the help does not name.
pub fn command_help(cmd: &str) -> Option<String> {
    let mut lines = Vec::new();
    let mut taking = false;
    for line in HELP.lines() {
        if let Some(usage) = line.strip_prefix("  dfw ") {
            let words: Vec<&str> = usage.split_whitespace().collect();
            // "dfw pause | resume" names two commands.
            taking = words.first() == Some(&cmd)
                || (words.get(1) == Some(&"|") && words.get(2) == Some(&cmd));
        } else if !line.starts_with("        ") {
            taking = false;
        }
        if taking {
            lines.push(line);
        }
    }
    (!lines.is_empty()).then(|| {
        format!(
            "{}\n\nRun \"dfw help\" for every command.",
            lines.join("\n")
        )
    })
}

/// The command is about screens: named with `--screens`, or by their app.
pub(crate) fn of_screens(args: &Args) -> bool {
    [flag_key::SCREENS, flag_key::APP]
        .iter()
        .any(|flag| args.get(flag).is_some())
}

/// The flags and the number of words after the command name that a command takes which has effects
/// outside the project, or is newer than 0.7.0; `None` for every other command.
fn strict_form(args: &Args) -> Option<(&'static [&'static str], usize)> {
    let form: (&[&str], usize) = match (args.pos(0)?, args.pos(1)) {
        (command::INSTALL, _) => (
            &[
                "host",
                "scope",
                "source",
                "marketplace",
                "no-runtime",
                "no-binary",
                "quiet",
            ],
            0,
        ),
        (command::UNINSTALL, _) => (&["host", "scope", "marketplace", "quiet"], 0),
        (command::SETUP, _) => (
            &[
                "browser",
                "playwright",
                "a11y",
                "binary",
                "marketplace-repo",
            ],
            0,
        ),
        (command::MCP, Some(sub::INSTALL | sub::UNINSTALL)) => (&["print"], 2),
        (command::TELEMETRY, None) => (&[], 0),
        (command::TELEMETRY, Some(sub::ENDPOINT)) => (&[], 2),
        (command::TELEMETRY, Some(sub::SHOW)) => (&["raw"], 1),
        (command::TELEMETRY, Some(_)) => (&[], 1),
        (command::CONFIG, _) if args.get(flag_key::GLOBAL).is_some() => {
            (&["global", "project", "local", "root"], 3)
        }
        (command::SCREEN, Some(sub::LINK | sub::UNLINK)) => (&tracking::FLAGS_OF_LINK, 2),
        (command::SCREEN, Some(sub::MARK)) => (&tracking::FLAGS_OF_MARK, 2),
        (command::IDEA, Some(sub::ADD)) => (&idea::FLAGS_OF_ADD, 2),
        (command::IDEA, Some(sub::LIST)) | (command::IDEA, None) => (&["json", "root"], 1),
        (command::IDEA, Some(sub::CHOOSE)) => (&idea::FLAGS_OF_DECISION, 2),
        (command::IDEA, Some(_)) => (&idea::FLAGS_OF_DECISION, usize::MAX - 1),
        (command::INIT, _) if args.get(flag_key::FROM).is_some() => {
            (&["from", "mode", "product", "canvas", "root"], 0)
        }
        (command::STATUS, _) if of_screens(args) => (&["screens", "app", "json", "root"], 0),
        (command::VERIFY, _) => (&browser::FLAGS_OF_VERIFY, 0),
        (command::REOPEN, _)
            if [flag_key::SCREENS, flag_key::SHARED, flag_key::CATCH_UP]
                .iter()
                .any(|flag| args.get(flag).is_some()) =>
        {
            (
                &[
                    "screens",
                    "shared",
                    "catch-up",
                    "reason",
                    "accept-lost",
                    "root",
                ],
                0,
            )
        }
        (command::HANDOFF, _) if of_screens(args) => (&["screens", "app", "json", "root"], 0),
        _ => return None,
    };
    Some(form)
}

/// The commands that would begin a project's records in a folder that is none.
fn needs(args: &Args) -> Option<Need> {
    match (args.pos(0)?, args.pos(1)) {
        (command::COMMENTS, _) => Some(Need::Comments),
        (command::STUDIO | command::REVIEW, Some(sub::START))
        | (command::SYSTEM, Some(sub::INIT)) => Some(Need::NoneBelow),
        (command::LAYOUT, Some(sub::CHECK))
        | (command::SCREEN, Some(sub::ADD))
        | (command::IDEA, _)
        | (command::PENPOT, Some(sub::EXPORT))
        | (command::SYSTEM, Some("options" | "choose"))
        | (command::STYLE, Some("apply"))
        | (command::ICONS, Some(sub::ADD)) => Some(Need::Design),
        _ => None,
    }
}

/// What [`needs`] says a command needs to be there.
enum Need {
    /// What holds comments: the state, a design, or a review that runs or ran there.
    Comments,
    /// A design, with or without the state.
    Design,
    /// Any folder will do, but one above a project is there by mistake.
    NoneBelow,
}

/// Refuse a command in a folder without the project it works on, before it writes anything: one
/// that forgot `--root` would leave files there and look as if it had nothing to do.
pub fn check_project(ctx: &Ctx) -> Result<(), DfwError> {
    let Some(need) = needs(&ctx.args) else {
        return Ok(());
    };
    let root = ctx.root();
    if root.join(rel::STATE).exists() {
        return Ok(());
    }
    match need {
        _ if project_paths(&ctx.project()?).manifest.exists() => Ok(()),
        Need::Comments if reviewed(&root) => Ok(()),
        Need::NoneBelow if projects_below(&root).is_empty() => Ok(()),
        _ => Err(no_workflow(&root)),
    }
}

/// Whether a Studio or a review of the running app runs in `root`, or comments were written there.
fn reviewed(root: &Path) -> bool {
    let dfw = root.join(file::DFW);
    let records = [file::STUDIO, file::REVIEW, file::REVIEWS];
    records.iter().any(|name| dfw.join(name).exists())
}

/// The names of the flags as typed (`--k`, `--k=v`, `--k v`), read as `parse_args` reads them.
fn typed_flags(argv: &[String]) -> Vec<&str> {
    let mut flags = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        if let Some(body) = argv[i].strip_prefix("--") {
            match body.split_once('=') {
                Some((key, _)) => flags.push(key),
                None => {
                    flags.push(body);
                    if argv.get(i + 1).is_some_and(|next| !next.starts_with("--")) {
                        i += 1;
                    }
                }
            }
        }
        i += 1;
    }
    flags
}

/// A command with effects outside the project (install, uninstall, setup, mcp install and
/// uninstall, telemetry, config --global), and one newer than 0.7.0, refuses a flag it does not know
/// and a stray word: a typo must not run it with defaults.
pub fn check_strict(ctx: &Ctx) -> Result<(), DfwError> {
    let Some((flags, words)) = strict_form(&ctx.args) else {
        return Ok(());
    };
    let cmd = ctx.args.pos(0).unwrap_or_default();
    let usage = || command_help(cmd).unwrap_or_default();
    if let Some(flag) = typed_flags(&ctx.argv)
        .into_iter()
        .find(|f| !flags.contains(f))
    {
        return Err(DfwError::new(format!(
            "Unknown option --{flag} for \"dfw {cmd}\".\n{}",
            usage()
        )));
    }
    if let Some(word) = ctx.args.positionals.get(1 + words) {
        return Err(DfwError::new(format!(
            "Unexpected word \"{word}\" for \"dfw {cmd}\".\n{}",
            usage()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::host::id;
    use std::collections::HashSet;
    use word::flag;

    #[test]
    fn every_command_is_listed_once() {
        let names: Vec<&str> = commands().iter().map(|(n, _)| *n).collect();
        let unique: HashSet<&str> = names.iter().copied().collect();
        assert_eq!(names.len(), unique.len(), "{names:?}");
        // Every public command.
        use command::*;
        for cmd in [
            VERSION,
            HELP,
            HOOK,
            MCP,
            INSTALL,
            UNINSTALL,
            STUDIO_SERVER,
            REVIEW_SERVER,
            INIT,
            STATUS,
            MODE,
            PHASE,
            APPROVE,
            REOPEN,
            PAUSE,
            RESUME,
            DECIDE,
            DECISIONS,
            BUILD,
            TOKENS,
            SYSTEM,
            STYLE,
            TYPE,
            PALETTE,
            BLUEPRINT,
            LAYOUT,
            ICONS,
            FONTS,
            LINT,
            CHECK,
            STUDIO,
            SHOOT,
            REVIEW,
            INSPECTOR,
            DIFF,
            VERIFY_SNAPSHOT,
            MIGRATE,
            PENPOT,
            HANDOFF,
            COMMENTS,
            STACK,
            LANG,
            CONFIG,
            DOCTOR,
            SETUP,
            SCREEN,
            IDEA,
            VERIFY,
        ] {
            assert!(
                unique.contains(cmd),
                "{cmd} is missing from the command table"
            );
        }
        // Besides those: `__debug` (hidden; see cli/debug.rs) and `telemetry`.
        assert!(unique.contains(DEBUG) && !include_str!("help.txt").contains(DEBUG));
        assert!(unique.contains(TELEMETRY));
        assert_eq!(names.len(), 50, "a command missing from the list above");
        for name in INTERNAL.iter().chain([MCP, INSTALL, UNINSTALL].iter()) {
            assert!(unique.contains(name));
        }
    }

    fn ctx(argv: &[&str]) -> Ctx {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        let args = crate::core::util::parse_args(&argv);
        Ctx::new(argv, args)
    }

    #[test]
    fn command_help_is_the_lines_of_that_command() {
        let install = command_help(command::INSTALL).unwrap();
        assert!(install.starts_with("  dfw install [--host auto|claude|copilot|all]"));
        assert!(install.contains("\n                                                Register dfw"));
        assert!(install.ends_with("\n\nRun \"dfw help\" for every command."));
        assert!(!install.contains(command::UNINSTALL));
        let approve = command_help(command::APPROVE).unwrap();
        assert!(
            approve.contains("[--accept-findings]") && approve.contains("[--accept-unverified]")
        );
        assert!(command_help("resume")
            .unwrap()
            .starts_with("  dfw pause | resume"));
        assert_eq!(
            command_help("comments")
                .unwrap()
                .matches("  dfw comments")
                .count(),
            12
        );
        assert_eq!(command_help("nope"), None);
        // Every command of the table has help lines, except the hidden ones.
        for (name, _) in commands() {
            if !name.starts_with("__") && name != command::HELP {
                assert!(command_help(name).is_some(), "{name}");
            }
        }
    }

    /// The other direction: the help names no command that is gone, and none that is internal.
    #[test]
    fn the_help_names_only_public_commands_of_the_table() {
        let known: HashSet<&str> = commands().iter().map(|(name, _)| *name).collect();
        assert!(!HELP.contains("dfw __"));
        for usage in HELP.lines().filter_map(|l| l.strip_prefix("  dfw ")) {
            let words: Vec<&str> = usage.split_whitespace().collect();
            // "dfw pause | resume" names two commands.
            let second = (words.get(1) == Some(&"|")).then(|| words[2]);
            for name in words.first().copied().into_iter().chain(second) {
                assert!(known.contains(name), "{name} is in the help only: {usage}");
            }
        }
    }

    /// TR-3: commands with effects outside the project refuse unknown flags and stray words.
    #[test]
    fn commands_outside_the_project_refuse_unknown_flags_and_words() {
        use command::{CONFIG, INSTALL, MCP, SCREEN, SETUP, TELEMETRY, UNINSTALL};
        use flag::{GLOBAL, HOST, RAW};
        use sub::{ENDPOINT, SET};
        /// A stray word after a command.
        const NOW: &str = "now";
        /// A collector address.
        const ENDPOINT_URL: &str = "https://a.example";
        /// A misspelt flag of `config set --global`.
        const TYPO: &str = "--forse";
        let refused = |argv: &[&str]| check_strict(&ctx(argv)).unwrap_err().message().to_string();
        let ok = |argv: &[&str]| check_strict(&ctx(argv)).is_ok();
        assert!(refused(&[INSTALL, "--hots", id::CLAUDE])
            .starts_with("Unknown option --hots for \"dfw install\".\n  dfw install ["));
        assert!(
            refused(&[INSTALL, NOW]).starts_with("Unexpected word \"now\" for \"dfw install\".")
        );
        assert!(refused(&[UNINSTALL, "--source", "x"]).starts_with("Unknown option --source"));
        assert!(refused(&[SETUP, "--a11y", flag::FORCE]).starts_with("Unknown option --force"));
        assert!(refused(&[SETUP, "browser"]).starts_with("Unexpected word \"browser\""));
        assert!(refused(&[MCP, sub::INSTALL, id::CODEX, id::CURSOR])
            .starts_with("Unexpected word \"cursor\""));
        assert!(refused(&[MCP, sub::UNINSTALL, id::CODEX, flag::DRY_RUN])
            .starts_with("Unknown option --dry-run"));
        assert!(refused(&[TELEMETRY, sub::ON, NOW]).starts_with("Unexpected word \"now\""));
        assert!(
            refused(&[TELEMETRY, ENDPOINT, ENDPOINT_URL, "x"]).starts_with("Unexpected word \"x\"")
        );
        assert!(refused(&[TELEMETRY, sub::OFF, RAW]).starts_with("Unknown option --raw"));
        assert!(refused(&[CONFIG, SET, "a", "1", "2", GLOBAL]).starts_with("Unexpected word \"2\""));
        assert!(
            refused(&[CONFIG, SET, "a", "1", GLOBAL, TYPO]).starts_with("Unknown option --forse")
        );
        assert!(refused(&[SCREEN, sub::LINK, "a", "--tickets", "x"])
            .starts_with("Unknown option --tickets for \"dfw screen\"."));
        assert!(refused(&[SCREEN, sub::MARK, "a", "b"]).starts_with("Unexpected word \"b\""));
        assert!(refused(&[command::STATUS, flag::SCREENS, "--jsn"]).starts_with("Unknown option"));
        assert!(refused(&[command::REOPEN, "--catch-up", "--screen", "a"])
            .starts_with("Unknown option --screen"));
        for good in [
            &[
                INSTALL,
                HOST,
                id::CLAUDE,
                "--scope=project",
                "--no-runtime",
                "--quiet",
            ][..],
            &[INSTALL, "--no-binary"],
            &[UNINSTALL, HOST, "all", "--scope", "user"],
            &[SETUP, "--marketplace-repo", "/x"],
            &[MCP, sub::INSTALL, id::CODEX, flag::PRINT],
            &[MCP],
            &[TELEMETRY],
            &[TELEMETRY, ENDPOINT, ENDPOINT_URL],
            &[TELEMETRY, sub::SHOW, RAW],
            &[CONFIG, SET, "a", "1", GLOBAL],
            &[SCREEN, sub::LINK, "a,b", "--ticket", "x"],
            &[SCREEN, sub::MARK, "a", "--status=verified", flag::JSON],
            &[command::STATUS, flag::SCREENS, flag::JSON],
            &[command::STATUS, "--app", "a", flag::JSON],
            &[command::HANDOFF, "--app=a"],
            // Inside the project: not checked here.
            &[CONFIG, SET, "a", "1", "2", TYPO],
            &[command::STATUS, "--whatever", "x", "y"],
        ] {
            assert!(ok(good), "{good:?}");
        }
    }

    #[test]
    fn help_text_is_the_node_help() {
        let help = HELP;
        assert!(help.starts_with("dfw - design-first workflow CLI\n"));
        assert!(help.ends_with("  dfw version\n"));
    }
}
