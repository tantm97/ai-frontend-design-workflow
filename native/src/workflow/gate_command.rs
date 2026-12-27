//! The dfw commands that record the user's approval, switch the gates off or change which gates
//! apply, and what the pre-tool-use hook answers when the agent's shell runs one: it asks the
//! user, or refuses with the next step.
//!
//! A guard rail, not a protection, like the shell write check: the calls come from
//! `workflow::shell`, which reads the common forms. A gate command it does not see runs without a
//! question (README, "Known limits").

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::js;
use crate::core::paths::{
    env_nonempty, file, find_project_root, plugin_root, project_env, real_path, resolve,
};
use crate::core::state::catching_up;
use crate::core::util::{listed, parse_args, require_flag_values, wants_help, Args};
use crate::core::word::command;
use crate::workflow::names::{removed, word_kind};
use crate::workflow::state::{gate_title, load_state, mode_info, normalize_mode, OpenPart, PHASES};

/// The flags the list and the answers read, by key.
mod key {
    pub const NOTE: &str = "note";
    pub const REASON: &str = "reason";
    pub const FORCE: &str = "force";
    pub const LEVEL: &str = "level";
    pub const VERSION: &str = "version";
    pub const TEXT: &str = "text";
    pub const ACCEPT_LOST: &str = "accept-lost";
    pub const PRUNE: &str = "prune";
    pub const SCREENS: &str = "screens";
    pub const SHARED: &str = "shared";
    pub const CATCH_UP: &str = "catch-up";
    pub const BINARY: &str = "binary";
}

/// Whether a `dfw reopen` with these arguments gives the approved version up when git does not
/// hold it (`--accept-lost`).
pub fn accepts_loss(args: &Args) -> bool {
    args.truthy(key::ACCEPT_LOST)
}

/// Whether a `dfw approve G2` with these arguments deletes the files that were not chosen
/// (`--prune`).
pub fn prunes(args: &Args) -> bool {
    args.truthy(key::PRUNE)
}

/// `--root`, as the command line writes it.
const ROOT_FLAG: &str = "--root";
/// The commands with a form that is a gate command.
const GATE_WORDS: [&str; 6] = [
    command::APPROVE,
    command::REOPEN,
    command::PHASE,
    command::PAUSE,
    command::MODE,
    command::DECIDE,
];
/// The longest folder a command is looked for in, and a `cd` is followed to (PATH_MAX of Linux).
pub const MAX_PATH: usize = 4096;
/// Most possible gate commands kept from one shell call; a fourth only sets [`Calls::more`].
const MAX_CALLS: usize = 3;

/// A gate command, with the word its sentence names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateCommand {
    Approve {
        gate: String,
        /// With `--prune`: it also deletes the design files that were not chosen.
        prune: bool,
    },
    Reopen {
        /// With `--accept-lost`: also when git does not hold the approved version.
        accept_lost: bool,
        /// `--screens`: the only screens to open, as typed.
        screens: Option<String>,
        /// `--shared`: also what all screens share.
        shared: bool,
        /// `--catch-up`: the design of these screens follows the app.
        catch_up: bool,
    },
    /// `phase <phase> --force`.
    Phase(String),
    Pause,
    Mode(String),
    /// `decide --level 1`.
    Decide,
}

/// One word of a dfw call after the program, as the command would receive it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    pub text: String,
    /// False for a word with a variable, a substitution, a glob or a brace list: `text` is then
    /// only its readable part.
    pub literal: bool,
}

/// A folder named by the text of the call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Folder {
    Path(String),
    /// Not a literal path.
    Unreadable,
}

/// A dfw call that is a gate command, or could be one because a word hides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DfwCall {
    pub args: Vec<Arg>,
    /// The folders the command may run in, relative to the session's folder; `None` when one of
    /// them cannot be read. More than one when a `cd` may or may not have happened.
    pub dirs: Option<Vec<String>>,
    /// `DFW_PROJECT_DIR` and `CLAUDE_PROJECT_DIR` written in front of the command, in the order
    /// the command reads them ([`project_env::PROJECT_DIR`]); `Unreadable` also after an `export`.
    pub env: [Option<Folder>; 2],
}

/// The dfw calls of one shell command the hook has to answer for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calls {
    /// At most [`MAX_CALLS`].
    pub list: Vec<DfwCall>,
    /// There were more.
    pub more: bool,
    /// A `dfw init` is in the call.
    pub init: bool,
    /// A `dfw hook` or `dfw __*` is in the call.
    pub internal: bool,
    /// A `dfw setup --binary` is in the call, or a `dfw setup` with a word that hides it.
    pub download: bool,
    /// A part of the call that was not read names one of these commands ([`mentions`]).
    pub unread: bool,
    /// The call holds a command that is neither dfw nor a change of folder, or writes a file: it
    /// can make the workflow a folder does not have yet.
    pub others: bool,
}

/// The program is dfw (also by a Windows path in quotes).
pub fn is_dfw(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    matches!(name, "dfw" | "dfw.cmd" | "dfw.exe")
}

/// Whether text that cannot be read as a command still names one this module answers for: `dfw`
/// and a word of the list in one simple command. Quotes are not understood here, so it may be
/// prose; the hook then asks for a call of its own, it does not guess.
pub fn mentions(text: &str) -> bool {
    let joined = text.replace("\\\n", " ");
    joined.split(['\n', ';', '|', '&', '(', ')']).any(|part| {
        let mut words = part
            .split(|c: char| c.is_whitespace() || "'\"`".contains(c))
            .filter(|w| !w.is_empty());
        words.by_ref().any(is_dfw)
            && words.any(|w| GATE_WORDS.contains(&w) || w == command::HOOK || w.starts_with("__"))
    })
}

impl Calls {
    /// Whether the hook has nothing to answer for.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && !self.internal && !self.unread && !self.download
    }

    /// Take note of a dfw call with these arguments; `call` builds the rest when it is kept.
    pub fn add(
        &mut self,
        args: Vec<Arg>,
        call: impl FnOnce() -> (Option<Vec<String>>, [Option<Folder>; 2]),
    ) {
        let words = words_of(&args);
        let parsed = parse_args(&words);
        if internal(&words, &parsed) {
            self.internal = true;
        } else if runs(&words, &parsed) == Some(command::INIT) {
            self.init = true;
        } else if runs(&words, &parsed) == Some(command::SETUP) {
            self.download |= parsed.truthy(key::BINARY) || args.iter().any(|a| !a.literal);
        } else if runs(&words, &parsed) == Some(HIDDEN) && parsed.truthy(key::BINARY) {
            // No other command has `--binary`.
            self.download = true;
        } else if possible(&args, &words, &parsed) {
            if self.list.len() >= MAX_CALLS {
                self.more = true;
                return;
            }
            let (dirs, env) = call();
            self.list.push(DfwCall { args, dirs, env });
        }
    }
}

/// What stands for a word that cannot be read, where the arguments are parsed. No argument holds
/// a NUL.
const HIDDEN: &str = "\0";

/// The arguments as `parse_args` takes them. A hidden word keeps its place; one whose readable
/// part is a flag (`--note="$N"`) stays that flag.
fn words_of(args: &[Arg]) -> Vec<String> {
    args.iter()
        .map(|a| {
            if a.literal || a.text.starts_with("--") {
                a.text.clone()
            } else {
                HIDDEN.to_string()
            }
        })
        .collect()
}

/// The command word when dfw would run it (not its help or the version).
fn runs<'a>(words: &[String], args: &'a Args) -> Option<&'a str> {
    if args.truthy(key::VERSION) || wants_help(words, args) {
        return None;
    }
    args.pos(0)
}

/// One of dfw's internal commands: for the host and dfw's own tests, never for an agent's shell.
fn internal(words: &[String], args: &Args) -> bool {
    let hidden_server = words.first().is_some_and(|w| w.starts_with("__"));
    hidden_server || runs(words, args).is_some_and(|c| c == command::HOOK || c.starts_with("__"))
}

/// The gate command these arguments are, read as the command line is read.
fn classify(words: &[String], args: &Args) -> Option<GateCommand> {
    let named = || args.pos(1).unwrap_or_default().to_string();
    Some(match runs(words, args)? {
        command::APPROVE => GateCommand::Approve {
            gate: named().to_uppercase(),
            prune: prunes(args),
        },
        command::REOPEN => GateCommand::Reopen {
            accept_lost: accepts_loss(args),
            screens: args
                .get(key::SCREENS)
                .map(|_| args.text(key::SCREENS).unwrap_or_default().to_string()),
            shared: args.get(key::SHARED).is_some(),
            catch_up: args.get(key::CATCH_UP).is_some(),
        },
        command::PHASE if args.truthy(key::FORCE) => GateCommand::Phase(named()),
        command::PAUSE => GateCommand::Pause,
        command::MODE => GateCommand::Mode(named()),
        command::DECIDE if args.text(key::LEVEL).map(js::str_to_number) == Some(1.0) => {
            GateCommand::Decide
        }
        _ => return None,
    })
}

/// Whether the call is a gate command, or could be one because a word hides it.
fn possible(args: &[Arg], words: &[String], parsed: &Args) -> bool {
    let cmd = parsed.pos(0).unwrap_or_default();
    let hidden = args.iter().any(|a| !a.literal);
    cmd == HIDDEN
        || (hidden && GATE_WORDS.contains(&cmd) && runs(words, parsed).is_some())
        || classify(words, parsed).is_some()
}

/// Why `dfw reopen` refuses `--catch-up` as it was typed: without the screens it would open the
/// whole design. Asked by the command and by the hook, so that nobody is asked in vain.
pub fn catch_up_fault(args: &Args) -> Option<&'static str> {
    args.get(key::CATCH_UP)?;
    if args.text(key::CATCH_UP).is_some() {
        return Some("--catch-up takes no value.");
    }
    let named = args
        .text(key::SCREENS)
        .is_some_and(|ids| !listed(ids).is_empty());
    (!named).then_some("--catch-up needs the screens whose design follows the app. Usage: dfw reopen --screens <id>[,<id>...] --catch-up [--shared] --reason <text>.")
}

/// Why dfw would refuse the command whatever the user answers: it names no gate, phase or mode
/// dfw knows, or a flag's value or the decision's text is missing.
fn incomplete(gate: &GateCommand, args: &Args) -> Option<String> {
    if let Err(err) = require_flag_values(args) {
        return Some(err.message().into());
    }
    let gone = match gate {
        GateCommand::Approve { gate, .. } => removed(word_kind::GATE, gate),
        GateCommand::Phase(name) => removed(word_kind::PHASE, name),
        GateCommand::Mode(name) => removed(word_kind::MODE, name),
        _ => None,
    };
    if gone.is_some() {
        return gone;
    }
    let (what, known) = match gate {
        GateCommand::Approve { gate, .. } => ("a gate", gate_title(gate).is_some()),
        GateCommand::Phase(name) => ("a phase", PHASES.contains(&name.as_str())),
        GateCommand::Mode(name) => ("a mode", mode_info(normalize_mode(name)).is_some()),
        GateCommand::Decide => (
            "a text for the decision",
            args.pos(1).is_some() || args.text(key::TEXT).is_some_and(|t| !t.is_empty()),
        ),
        GateCommand::Reopen { .. } => return catch_up_fault(args).map(str::to_string),
        GateCommand::Pause => return None,
    };
    let command = args.pos(0).unwrap_or_default();
    (!known).then(|| format!("\"dfw {command}\" needs {what} dfw knows."))
}

/// The flag dfw would refuse the command for, when it is missing or empty.
fn missing_flag(gate: &GateCommand, args: &Args) -> Option<&'static str> {
    let flag = match gate {
        GateCommand::Approve { .. } => key::NOTE,
        GateCommand::Reopen { .. } | GateCommand::Mode(_) => key::REASON,
        _ => return None,
    };
    args.text(flag).is_none_or(str::is_empty).then_some(flag)
}

/// What the hook knows about the session a shell call comes from.
#[derive(Debug)]
pub struct Session<'a> {
    /// The folder the shell starts in.
    pub cwd: &'a Path,
    /// `DFW_PROJECT_DIR` of the hook's environment, which the agent's shell has too. The host's
    /// own project variable is given to hooks only, so it is not read here.
    pub project_dir: Option<String>,
    /// The host shows the user a prompt when a hook asks.
    pub prompts: bool,
    /// The shell is a POSIX shell on Windows, with its own names for drives.
    pub windows: bool,
}

impl<'a> Session<'a> {
    pub fn new(cwd: &'a Path, prompts: bool) -> Self {
        Session {
            cwd,
            project_dir: env_nonempty(project_env::DFW_PROJECT_DIR),
            prompts,
            windows: cfg!(windows),
        }
    }
}

/// What the hook answers for the dfw calls of a shell command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    Ask(String),
    Deny(String),
}

/// A project with a workflow, and the folder the command's search for it starts in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Workplace {
    start: PathBuf,
    root: PathBuf,
}

/// Where a call works.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// No project with a workflow: the command fails there by itself.
    NoWorkflow,
    One(Workplace),
    Several(Vec<Workplace>),
    /// The folder cannot be told from the text.
    Unreadable,
    /// The state of this project is there and cannot be read. It is no reason to let the call
    /// pass: another part of the call can mend it, or approve in another project.
    Broken(PathBuf, String),
}

/// The answer for the dfw calls of one shell command. Every refusal comes before the question.
pub fn answer(calls: &Calls, session: &Session) -> Answer {
    if calls.internal {
        return Answer::Deny(message::internal());
    }
    if calls.unread {
        return Answer::Deny(message::unread());
    }
    if calls.list.is_empty() {
        return match (calls.download, session.prompts) {
            (false, _) => Answer::Nothing,
            (true, true) => Answer::Ask(message::download()),
            (true, false) => Answer::Deny(message::download_in_a_terminal()),
        };
    }
    if calls.download {
        return Answer::Deny(message::download_alone());
    }
    if calls.init {
        return Answer::Deny(message::init_first());
    }
    if calls.more {
        return Answer::Deny(message::one_per_call());
    }
    if let [call] = calls.list.as_slice() {
        return match target(call, session) {
            Target::NoWorkflow if calls.others => Answer::Deny(message::no_workflow_yet()),
            target => answer_one(call, target, session.prompts),
        };
    }
    let outside = |call| matches!(target(call, session), Target::NoWorkflow);
    if !calls.list.iter().all(outside) {
        return Answer::Deny(message::one_per_call());
    }
    // A hidden word of one of them can be `init`.
    let hidden = calls.list.iter().flat_map(|c| &c.args).any(|a| !a.literal);
    if calls.others || hidden {
        return Answer::Deny(message::no_workflow_yet());
    }
    Answer::Nothing
}

fn answer_one(call: &DfwCall, target: Target, prompts: bool) -> Answer {
    let project = match target {
        Target::NoWorkflow => return Answer::Nothing,
        Target::Unreadable => return Answer::Deny(message::folder_unreadable()),
        Target::Broken(root, why) => {
            let folder = root.display().to_string();
            return Answer::Deny(message::state_unreadable(&folder, &why));
        }
        Target::Several(found) => {
            let roots: Vec<String> = found.iter().map(|p| p.root.display().to_string()).collect();
            return Answer::Deny(message::several_projects(&roots));
        }
        Target::One(project) => project,
    };
    let words = words_of(&call.args);
    let parsed = parse_args(&words);
    let folder = project.root.display().to_string();
    // A hidden word first: it may hold the flag that looks missing.
    let literal = call.args.iter().all(|a| a.literal);
    let Some(gate) = classify(&words, &parsed).filter(|_| literal) else {
        return Answer::Deny(message::write_out(&folder));
    };
    if let Some(flag) = missing_flag(&gate, &parsed) {
        return Answer::Deny(message::missing(&gate, flag, &folder));
    }
    if let Some(why) = incomplete(&gate, &parsed) {
        return Answer::Deny(message::incomplete(&why));
    }
    let state = load_state(&project.root).ok().flatten();
    let now = state.as_ref().map(Now::of).unwrap_or_default();
    if prompts {
        Answer::Ask(message::ask(&shown(&words), &folder, &gate, &now))
    } else {
        let pasted = shown(&with_root(&words, &project.start));
        Answer::Deny(message::in_a_terminal(&pasted, &folder, &gate, &now))
    }
}

/// What the question says of the design as it is.
#[derive(Debug, Default)]
struct Now {
    /// The part that is open already.
    open: Option<OpenPart>,
    /// The screens whose design follows the app.
    follows: Vec<String>,
}

impl Now {
    fn of(state: &Value) -> Now {
        Now {
            open: OpenPart::of(state),
            follows: catching_up(state),
        }
    }

    /// The screens as typed and the shared files are open already.
    fn holds(&self, screens: &str, shared: bool) -> bool {
        self.open.as_ref().is_some_and(|open| {
            let is_open = |id: &String| open.screens.contains(id);
            (open.shared || !shared) && listed(screens).iter().all(is_open)
        })
    }
}

/// The project the command will work on, found as the command finds it in the agent's shell:
/// `--root`, the project variables, then the folder it runs in.
fn target(call: &DfwCall, session: &Session) -> Target {
    let Some(starts) = starts(call, session) else {
        return Target::Unreadable;
    };
    let mut found: Vec<Workplace> = Vec::new();
    for start in starts {
        let root = find_project_root(Some(&start));
        let state = load_state(&root);
        let root = real_path(&root).unwrap_or(root);
        match state {
            Ok(None) => continue,
            Ok(Some(_)) => {}
            Err(why) => return Target::Broken(root, why.message().into()),
        }
        if found.iter().all(|p| p.root != root) {
            found.push(Workplace { start, root });
        }
    }
    match (found.pop(), found.is_empty()) {
        (None, _) => Target::NoWorkflow,
        (Some(one), true) => Target::One(one),
        (Some(last), false) => {
            found.push(last);
            Target::Several(found)
        }
    }
}

/// The folders the command may search its project from; `None` when one cannot be read.
fn starts(call: &DfwCall, session: &Session) -> Option<Vec<PathBuf>> {
    let named = match named_folder(call, session) {
        Some(Folder::Unreadable) => return None,
        Some(Folder::Path(path)) => Some(readable(path, session.windows)?),
        None => None,
    };
    if let Some(path) = named.as_deref().map(Path::new).filter(|p| p.is_absolute()) {
        return Some(vec![resolve(path)]);
    }
    call.dirs
        .as_ref()?
        .iter()
        .map(|dir| {
            let dir = resolve(session.cwd.join(readable(dir.clone(), session.windows)?));
            // The command starts in the real folder, also after a `cd` through a link.
            let dir = real_path(&dir).unwrap_or(dir);
            Some(match &named {
                Some(path) => resolve(dir.join(path)),
                None => dir,
            })
        })
        .collect()
}

/// The folder the command is told to work on: its `--root`, else the first project variable
/// that is set and not empty.
fn named_folder(call: &DfwCall, session: &Session) -> Option<Folder> {
    let given = |folder: &Folder| !matches!(folder, Folder::Path(p) if p.is_empty());
    let [dfw, claude] = &call.env;
    let dfw = dfw
        .clone()
        .or_else(|| session.project_dir.clone().map(Folder::Path));
    root_arg(&call.args)
        .filter(given)
        .or_else(|| dfw.filter(given))
        .or_else(|| claude.clone().filter(given))
}

/// The value of `--root`, the last one given as `parse_args` takes it.
fn root_arg(args: &[Arg]) -> Option<Folder> {
    let mut found = None;
    for (i, arg) in args.iter().enumerate() {
        let (text, literal) = if arg.literal && arg.text == ROOT_FLAG {
            match args.get(i + 1).filter(|next| !next.text.starts_with("--")) {
                Some(next) => (next.text.as_str(), next.literal),
                None => continue,
            }
        } else if let Some(inline) = inline_root(&arg.text) {
            (inline, arg.literal)
        } else {
            continue;
        };
        found = Some(if literal {
            Folder::Path(text.to_string())
        } else {
            Folder::Unreadable
        });
    }
    found
}

/// The value in `--root=<value>`.
fn inline_root(text: &str) -> Option<&str> {
    text.strip_prefix(ROOT_FLAG)?.strip_prefix('=')
}

/// The folder `path`, unless it cannot be read: on Windows a path that starts with `/` is named
/// after Git Bash's own mounts (`/c/work`), which Windows reads as another folder, and a drive
/// after other folders (`web/C:/x`, a `cd` joined to a `cd`) is no path. Nor is one longer than
/// any file system takes.
fn readable(path: String, windows: bool) -> Option<String> {
    let foreign = path.starts_with('/') || path.chars().skip(2).any(|c| c == ':');
    (path.len() <= MAX_PATH && !(windows && foreign)).then_some(path)
}

/// The arguments with every `--root` value made the absolute folder it means, so the command
/// works from whatever folder it is pasted in.
fn with_root(words: &[String], start: &Path) -> Vec<String> {
    let folder = start.display().to_string();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut value = false;
    for word in words {
        let is_value = std::mem::take(&mut value) && !word.starts_with("--");
        if is_value {
            out.push(folder.clone());
        } else if inline_root(word).is_some() {
            out.push(format!("{ROOT_FLAG}={folder}"));
        } else {
            value = word == ROOT_FLAG;
            out.push(word.clone());
        }
    }
    out
}

/// `word` as a POSIX shell reads it back: one argument, and nothing in it runs.
pub fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:=,@%+".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The command line as a POSIX shell reads it back: pasting it runs the same arguments.
fn shown(words: &[String]) -> String {
    std::iter::once("dfw".to_string())
        .chain(words.iter().map(|word| quoted(word)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The command that downloads the plugin's binary, through the launcher that started this one: a
/// user's terminal has no `dfw` of the plugin, and another `dfw` would fetch its own version.
pub fn setup_line() -> String {
    let (name, call) = if cfg!(windows) {
        ("dfw.cmd", "& ")
    } else {
        ("dfw", "")
    };
    plugin_root()
        .map(|root| root.join(file::BIN).join(name))
        .filter(|launcher| launcher.is_file())
        .map_or("dfw setup --binary".into(), |launcher| {
            format!("{call}\"{}\" setup --binary", launcher.display())
        })
}

/// What the hook says. Each refusal names the next step.
mod message {
    use super::{command, setup_line, GateCommand, Now};
    use crate::core::paths::{env_nonempty, file, global_dir, rel};
    use crate::core::platform::{dfw_version, RELEASE_REPO};
    use crate::core::state::screen_names;
    use crate::workflow::state::{gate, OpenPart};

    /// The question, in the host's own prompt.
    pub fn ask(shown: &str, folder: &str, gate: &GateCommand, now: &Now) -> String {
        let (does, only_if) = match gate {
            GateCommand::Approve { gate: name, .. } if name == gate::G2 => (
                format!("records your approval of gate {name} and freezes the design"),
                "you approve this",
            ),
            GateCommand::Approve { gate: name, .. } => (
                format!("records your approval of gate {name}"),
                "you approve this",
            ),
            GateCommand::Reopen {
                screens: Some(screens),
                shared,
                catch_up: true,
                ..
            } if now.holds(screens, *shared) => (
                format!("records that the design of these screens is to follow the app: {screens}. They are open already as a draft; nothing more is opened"),
                "you asked for this",
            ),
            GateCommand::Reopen {
                screens, shared, ..
            } => (
                reopening(screens.as_deref(), *shared, now.open.as_ref()),
                "you asked for this",
            ),
            GateCommand::Phase(name) => (
                format!("moves the project to phase {name} past the checks that block it"),
                "you asked for this",
            ),
            GateCommand::Pause => (
                "switches the gates and hooks off for this project".into(),
                "you asked for this",
            ),
            GateCommand::Mode(name) => (
                format!("changes the workflow mode to {name}, which changes the gates that apply"),
                "you asked for this",
            ),
            GateCommand::Decide => (
                "records a decision as yours".into(),
                "you made this decision",
            ),
        };
        format!(
            "dfw: \"{shown}\" in {folder} {does}. {}{}Allow it only if {only_if}.",
            loss(gate),
            model(gate, now)
        )
    }

    /// How much a reopening opens.
    fn reopening(screens: Option<&str>, shared: bool, open: Option<&OpenPart>) -> String {
        let more = if shared {
            "the tokens, styles, components and documents that all screens share"
        } else {
            ""
        };
        if let Some(open) = open {
            let what = match (screens, shared) {
                (None, false) => {
                    return format!("opens the whole design, with every screen and what they share; so far it is open only for {}", open.names());
                }
                (None, true) => more.into(),
                (Some(screens), false) => format!("these screens too: {screens}"),
                (Some(screens), true) => format!("these screens too: {screens}, and {more}"),
            };
            return format!(
                "opens more of your frozen design, {what}; it is open already for {}",
                open.names()
            );
        }
        match (screens, shared) {
            (None, false) => {
                "opens your whole approved, frozen design again as a new version".into()
            }
            (None, true) => format!("opens more of your approved, frozen design: {more}"),
            (Some(screens), false) => {
                format!(
                    "opens your approved, frozen design again, only for these screens: {screens}"
                )
            }
            (Some(screens), true) => format!(
                "opens your approved, frozen design again, for these screens: {screens}, and {more}"
            ),
        }
    }

    /// The sentence for a command that can lose the approved version or deletes files, else nothing.
    fn loss(gate: &GateCommand) -> &'static str {
        match gate {
            GateCommand::Reopen { accept_lost: true, .. } => {
                "The approved version may be lost for good: with --accept-lost the design is opened also when git cannot give that version back. "
            }
            GateCommand::Approve { prune: true, .. } => {
                "With --prune it also deletes the design files of the variants that were not chosen; it does so only when the last commit holds them. "
            }
            _ => "",
        }
    }

    /// The sentence that says that the app is the model for the design, else nothing.
    fn model(gate: &GateCommand, now: &Now) -> String {
        match gate {
            GateCommand::Reopen { catch_up: true, .. } => "The app is the model this time: the design of these screens is drawn again as the app shows them. This approves nothing; gate G2 stays open until you approve the new pages. ".into(),
            GateCommand::Approve { gate: name, .. } if name == gate::G2 && !now.follows.is_empty() => format!(
                "Opened to follow the app: {}. The pages as they are drawn now become the approved design, not the app itself; dfw has not compared the two. ",
                screen_names(&now.follows)
            ),
            _ => String::new(),
        }
    }

    /// The host or the session shows no prompt.
    pub fn in_a_terminal(shown: &str, folder: &str, gate: &GateCommand, now: &Now) -> String {
        let (loss, model) = (loss(gate), model(gate, now));
        format!("dfw: this command records the user's decision, and dfw cannot ask them here. {loss}{model}Ask the user to run it themselves in a terminal, from {folder}: {shown}")
    }

    /// The launcher says the same where the binary is missing (`core/bin/dfw`).
    fn downloads() -> String {
        // The environment names another version than the plugin's.
        let version = env_nonempty("DFW_VERSION").unwrap_or_else(dfw_version);
        format!("downloads the dfw binary (version {version}, or the one the command names; 8 to 10 MB) from github.com/{RELEASE_REPO}, checks it against the SHA256SUMS of the release and puts it into {}", global_dir().join(file::BIN).display())
    }

    pub fn download() -> String {
        format!(
            "dfw: this {}. Allow it only if you agreed to the download.",
            downloads()
        )
    }

    pub fn download_in_a_terminal() -> String {
        format!("dfw: this {}, and dfw cannot ask the user here. Ask the user to run it themselves in a terminal: {}", downloads(), setup_line())
    }

    pub fn download_alone() -> String {
        "dfw: this call downloads the dfw binary and holds a command that records the user's decision. Run each in a call of its own, so the user answers for each.".into()
    }

    pub fn missing(gate: &GateCommand, flag: &str, folder: &str) -> String {
        let (form, says) = match gate {
            GateCommand::Approve { .. } => ("dfw approve <gate>", "what the user approved"),
            GateCommand::Mode(_) => ("dfw mode <mode>", "why the mode changes"),
            _ => ("dfw reopen", "why the design changes"),
        };
        format!("dfw: this command needs --{flag} (project {folder}). Run: {form} --{flag} \"<{says}>\"")
    }

    pub fn write_out(folder: &str) -> String {
        format!("dfw: this command may record the user's decision in {folder}, and dfw can only ask them about a command it can read. Run it again with every argument written out (no variables, substitutions, globs or brace lists).")
    }

    pub fn incomplete(why: &str) -> String {
        format!("dfw: this command would fail, so the user is not asked about it: {why} Complete it and run it again.")
    }

    pub fn unread() -> String {
        "dfw: dfw could not read all of this call, and the part it could not read may hold a command that records the user's decision. Run that dfw command in a call of its own, with every argument written out.".into()
    }

    pub fn folder_unreadable() -> String {
        "dfw: this command records the user's decision, and dfw cannot tell which project it is for. Run it from the project's folder, in a call of its own, with no cd or --root.".into()
    }

    /// `why` ends with a full stop or not, as the error was written.
    pub fn state_unreadable(folder: &str, why: &str) -> String {
        let why = why.trim_end_matches('.');
        format!("dfw: this command records the user's decision, and dfw cannot read the state of the project {folder}: {why}. Mend that first, in a call of its own (bring a damaged {} back from version control); then run the command again.", rel::STATE)
    }

    pub fn no_workflow_yet() -> String {
        "dfw: this command records the user's decision, and the folder it is for has no dfw workflow yet; another part of this call may bring one. Run the dfw command in a call of its own, after the rest.".into()
    }

    pub fn several_projects(roots: &[String]) -> String {
        format!("dfw: this command records the user's decision, and it may run in more than one project ({}), because the cd before it may not have happened. Join the cd with && or run the command in a call of its own.", roots.join(", "))
    }

    pub fn one_per_call() -> String {
        "dfw: this call holds more than one command that records the user's decision. Run one per call, so the user answers for each.".into()
    }

    pub fn init_first() -> String {
        format!(
            "dfw: run \"dfw {}\" first, in a call of its own; then run the command that records the user's decision.",
            command::INIT
        )
    }

    pub fn internal() -> String {
        "dfw: this is an internal dfw command, for the host's hooks and dfw's own tests; the agent does not run it. \"dfw help\" lists the commands to use.".into()
    }
}

#[cfg(test)]
mod tests;
