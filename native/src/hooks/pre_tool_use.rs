//! The write gate on every tool call, and the note that tells the Studio which element the agent is
//! about to edit.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::core::error::DfwError;
use crate::core::host::{file_tools, mode, tool, HookInput, HookResult, Host};
use crate::core::js;
use crate::core::paths::{
    find_project_root, home_dir, is_content, project_dir_from_env, project_paths, resolve, Project,
    LONGEST_PATH,
};
use crate::core::presence::key as presence;
use crate::core::util::{now_iso, write_json_inside};
use crate::design::html::{Attr, Quote, Tag, Token, Tokenizer, VOID};
use crate::workflow::gate_command::{self, Answer, Session};
use crate::workflow::gates::{
    files_from_tool_input, message as gate_message, relative, shell_global_refusal, shell_refusal,
    too_long_for_a_path, GlobalFiles, RealPaths, ShellPaths, WriteGate,
};
use crate::workflow::guards::{guards, Guard, Settings};
use crate::workflow::powershell;
use crate::workflow::shell::{read as read_shell, Reading, MAX_DEPTH, MAX_TARGETS};

use crate::core::host::input as payload;

/// The value of `name="v"` or `name='v'` written without spaces around `=`, when it is not
/// empty and holds no quote (what `[^"']+` accepted).
fn quoted_id(src: &str, attr: &Attr) -> Option<String> {
    let value = attr.value.clone()?;
    let quoted = matches!(attr.quote, Quote::Double | Quote::Single);
    let value = (quoted && value.start == attr.name.end + 2).then(|| &src[value])?;
    (!value.is_empty() && !value.contains(['"', '\''])).then(|| value.to_string())
}

/// The id that names the element of `tag`: its `data-dfw-id`, or the first `id` (or `*-id`)
/// attribute of a `<dfw-use>`, whichever is written first.
fn element_id(src: &str, tag: &Tag) -> Option<String> {
    let instance = tag.name(src) == "dfw-use";
    tag.attrs.iter().find_map(|attr| {
        let name = &src[attr.name.clone()];
        let names =
            name.ends_with("data-dfw-id") || (instance && (name == "id" || name.ends_with("-id")));
        names.then(|| quoted_id(src, attr)).flatten()
    })
}

/// The id of the element an edit of `src[edit]` is about, read with the tokenizer. An edit that
/// starts in text: the innermost element with an id around it. Else the first element with an id
/// whose opening tag the edit touches, also when it holds a part of that tag only; else the
/// innermost one around the start of the edit (its closing tag). White space around the edit is
/// not part of it. Tags in comments are not elements, and a comment that never closes hides the
/// rest of the file.
fn edited_element(src: &str, edit: Range<usize>) -> Option<String> {
    let text = &src[edit.clone()];
    let trimmed = text.trim_start();
    let start = if trimmed.is_empty() {
        edit.start
    } else {
        edit.end - trimmed.len()
    };
    let end = start + src[start..edit.end].trim_end().len().max(1);
    // The elements open at the current token, outermost first: name and id.
    let mut open: Vec<(&str, Option<String>)> = Vec::new();
    // How many of each name are open: a closing tag that closes nothing searches nothing.
    let mut count: HashMap<String, usize> = HashMap::new();
    let innermost = |open: &[(&str, Option<String>)]| open.iter().rev().find_map(|e| e.1.clone());
    let mut around = None;
    for token in Tokenizer::new(src) {
        let range = token.range();
        if range.start >= end {
            break;
        }
        if range.contains(&start) {
            around = innermost(&open);
            if around.is_some() && matches!(token, Token::Text(_) | Token::RawText(_)) {
                return around;
            }
        }
        match token {
            Token::Text(range) if src[range.clone()].starts_with("<!--") => {
                return around.or_else(|| innermost(&open));
            }
            Token::Open(tag) => {
                let id = element_id(src, &tag);
                if id.is_some() && range.end > start {
                    return id;
                }
                let name = tag.name(src);
                if !tag.self_closing && !VOID.iter().any(|v| name.eq_ignore_ascii_case(v)) {
                    *count.entry(name.to_ascii_lowercase()).or_default() += 1;
                    open.push((name, id));
                }
            }
            // A closing tag also ends what was left open inside its element; one that closes
            // nothing is ignored.
            Token::Close(tag) => {
                if count
                    .get(&tag.name(src).to_ascii_lowercase())
                    .is_none_or(|n| *n == 0)
                {
                    continue;
                }
                while let Some((name, _)) = open.pop() {
                    if let Some(n) = count.get_mut(&name.to_ascii_lowercase()) {
                        *n -= 1;
                    }
                    if tag.is(src, name) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    around
}

/// The session's working directory from the payload, else the process's. A `cwd` that is not
/// text is an error (the hook fails open with it on stderr).
fn session_cwd(input: &HookInput) -> Result<PathBuf, DfwError> {
    match js::truthy_value(input.raw.get(payload::CWD)) {
        Some(Value::String(cwd)) => Ok(PathBuf::from(cwd)),
        Some(other) => Err(DfwError::new(format!(
            "the host sent a \"cwd\" that is not a path ({}); the write gate could not check this call. Update the host CLI or report it to the dfw maintainers.",
            js::to_string(Some(other))
        ))),
        None => Ok(env::current_dir()?),
    }
}

/// The project a hook call is about: the one the environment names (as for every command,
/// [`project_dir_from_env`]), the payload's `cwd`, then the working directory.
pub fn root_from(input: &HookInput) -> Result<PathBuf, DfwError> {
    let start = match project_dir_from_env() {
        Some(dir) => dir,
        None => session_cwd(input)?,
    };
    Ok(find_project_root(Some(&start)))
}

/// Absolute paths of the files the tool call writes. Relative paths (apply_patch bodies) are
/// relative to the session's cwd, not the project root.
pub fn tool_files(input: &HookInput) -> Result<Vec<PathBuf>, DfwError> {
    let (cwd, files) = named_files(input)?;
    Ok(files.iter().map(|f| resolve(cwd.join(f))).collect())
}

/// The files the tool call names as it writes them, and the folder they are seen from.
fn named_files(input: &HookInput) -> Result<(PathBuf, Vec<PathBuf>), DfwError> {
    let files = files_from_tool_input(input.tool_name.as_deref(), &input.tool_input)?;
    if files.is_empty() {
        return Ok((PathBuf::new(), Vec::new()));
    }
    let files = files.into_iter().map(PathBuf::from).collect();
    Ok((session_cwd(input)?, files))
}

/// Refuse a write the gate protects a file from; otherwise note what is edited.
pub fn pre_tool_use(input: &HookInput, host: &Host) -> Result<Option<HookResult>, DfwError> {
    match input.tool_name.as_deref() {
        Some(tool::SHELL) => return shell_gate(input, host),
        Some(tool::POWERSHELL) => return powershell_gate(input, host),
        _ => {}
    }
    // By every place each may be: a host may take a `..` away before it writes, or not.
    let mut reals = RealPaths::default();
    let (cwd, named) = named_files(input)?;
    if named.is_empty() {
        return Ok(None);
    }
    // What the text alone shows to be too much is refused before any path is worked out.
    let too_many = named.len() > MAX_TARGETS;
    if too_many || named.iter().any(|f| too_long_for_a_path(f)) {
        let first = named.iter().take(MAX_TARGETS).map(|f| resolve(cwd.join(f)));
        let first: Vec<PathBuf> = first.collect();
        if locks_a_design(input, first.iter().map(PathBuf::as_path))? {
            return Ok(Some(HookResult::Deny(if too_many {
                gate_message::too_many_to_check(MAX_TARGETS)
            } else {
                gate_message::too_long_to_check(LONGEST_PATH)
            })));
        }
    }
    let readings = named.iter().flat_map(|f| reals.readings(&cwd, f));
    let files: Vec<PathBuf> = readings.collect();
    // dfw's global settings are refused in any folder, before the project's state is read.
    let global = GlobalFiles::default();
    if let Some(refused) = files.iter().find_map(|f| global.refusal(f, false)) {
        return Ok(Some(HookResult::Deny(refused.reason.unwrap_or_default())));
    }
    let (mut guards, trouble) = guards(&root_from(input)?, files.iter().map(PathBuf::as_path));
    let mut own_places = None;
    let refused = first_refusal(&mut guards, trouble, |guard| {
        let settings = gate_settings(guard)?;
        if guard.own {
            own_places = Some(settings.places.own.clone());
        }
        let gate = WriteGate::new(
            &guard.root,
            Some(&guard.gate.state),
            &settings.config,
            &settings.places,
        );
        let mut decided = files.iter().map(|f| gate.decide(f));
        let refused = decided.find(|decision| !decision.allow);
        Ok(refused.map(|decision| settings.reason(decision.reason.unwrap_or_default())))
    })?;
    if let Some(reason) = refused {
        return Ok(Some(HookResult::Deny(reason)));
    }
    if named.iter().any(|f| too_long_for_a_path(f)) && guards.iter().any(Guard::locks) {
        let reason = gate_message::too_long_to_check(LONGEST_PATH);
        return Ok(Some(HookResult::Deny(reason)));
    }
    if let Some(own) = guards.iter().find(|guard| guard.own && guard.active()) {
        // Presence is a nicety: it never blocks an edit.
        let project = Project::with(&own.root, own_places.unwrap_or_default());
        let _ = note_presence(&project, &input.tool_input, &files[0]);
    }
    Ok(None)
}

/// Whether an approved design is locked in the session's project, or in one that holds one of
/// `files`. The session's own is asked first: `files` may be what takes too long.
fn locks_a_design<'a>(
    input: &HookInput,
    files: impl Iterator<Item = &'a Path>,
) -> Result<bool, DfwError> {
    let own = root_from(input)?;
    let locks = |(guards, _): (Vec<Guard>, _)| guards.iter().any(Guard::locks);
    Ok(locks(guards(&own, std::iter::empty())) || locks(guards(&own, files)))
}

/// The answer to a tool call that could not be checked in time: a refusal while a design is
/// locked, else none.
pub fn too_late(input: &HookInput) -> Option<HookResult> {
    let name = input.tool_name.as_deref()?;
    // Of a PowerShell call only its dfw commands are read, so one without them has passed.
    let names_dfw = || {
        let command = input.tool_input.get(payload::COMMAND);
        let text = command.and_then(Value::as_str).unwrap_or_default();
        text.to_lowercase().contains("dfw")
    };
    let checked = name == tool::SHELL
        || tool::WRITES.contains(&name)
        || (name == tool::POWERSHELL && names_dfw());
    if !checked {
        return None;
    }
    let late = || HookResult::Deny(gate_message::too_late_to_check());
    if locks_a_design(input, std::iter::empty()).unwrap_or(false) {
        return Some(late());
    }
    let files = tool_files(input).ok()?;
    let first = files.iter().take(MAX_TARGETS).map(PathBuf::as_path);
    locks_a_design(input, first).unwrap_or(false).then(late)
}

/// The refusal of the first project that gives one. What went wrong in a project (`trouble`: one
/// that could not be read) lets the call pass, with its reason, only when none refuses; so does a
/// state of a later dfw.
fn first_refusal(
    guards: &mut [Guard],
    mut trouble: Option<DfwError>,
    mut judge: impl FnMut(&Guard) -> Result<Option<String>, DfwError>,
) -> Result<Option<String>, DfwError> {
    for guard in guards.iter() {
        match judge(guard) {
            Ok(Some(reason)) => return Ok(Some(guard.reason(reason))),
            Ok(None) => {}
            Err(err) => {
                trouble.get_or_insert(err);
            }
        }
    }
    let later = || guards.iter_mut().find_map(|guard| guard.gate.later.take());
    trouble.or_else(later).map_or(Ok(None), Err)
}

/// [`Guard::settings`], with the files that could not be read on stderr.
fn gate_settings(guard: &Guard) -> Result<Settings, DfwError> {
    let settings = guard.settings()?;
    for why in &settings.trouble {
        eprintln!("{}", why.message());
    }
    Ok(settings)
}

/// Whether the gate reads a host's shell calls. GitHub Copilot's Claude-compatible payload names
/// its PowerShell tool `Bash` too, and on Windows it has no bash tool: nothing there is POSIX.
fn reads_shell(host: &Host, windows: bool) -> bool {
    !(windows && host.id == crate::core::host::id::COPILOT)
}

/// Largest shell command the gate reads: 1 MB.
const MAX_COMMAND_BYTES: usize = 1_048_576;

/// Whether the user sees a prompt when the hook asks. Claude Code names the session's permission
/// mode in every payload of this hook: one that is missing or not known to prompt counts as one
/// that does not.
fn prompts(input: &HookInput, host: &Host) -> bool {
    let mode = input.raw.get(payload::PERMISSION_MODE);
    host.prompts
        && mode
            .and_then(Value::as_str)
            .is_some_and(|m| mode::PROMPTS.contains(&m))
}

/// The pre-check of a shell call: refuse a command whose text visibly writes a path the write
/// gate refuses, then ask the user about a dfw command that records their decision
/// (`workflow::gate_command`). A guard rail, not a protection (`workflow::shell`). A command it
/// cannot read at all, or a project it cannot read when there is nothing to ask, is an error, so the hook allows the call with one line on standard error.
fn shell_gate(input: &HookInput, host: &Host) -> Result<Option<HookResult>, DfwError> {
    if !reads_shell(host, cfg!(windows)) {
        return Ok(None);
    }
    let command = command_text(input)?;
    let reading = read_shell(command, &home_dir().to_string_lossy());
    if reading.nul {
        let why = "holds a NUL character outside quotes";
        return Err(DfwError::new(gate_message::unreadable_command(why)));
    }
    if reading.targets.is_empty() && reading.calls.is_empty() && !reading.too_deep {
        return Ok(None);
    }
    let cwd = session_cwd(input)?;
    let mut trouble = None;
    if !reading.targets.is_empty() || reading.too_deep {
        match write_refusal(input, host, &cwd, &reading) {
            Ok(Some(refused)) => return Ok(Some(HookResult::Deny(refused))),
            Ok(None) => {}
            Err(err) => trouble = Some(err),
        }
    }
    // A written path that could not be checked must not keep the user from being asked.
    let session = Session::new(&cwd, prompts(input, host));
    match gate_command::answer(&reading.calls, &session) {
        Answer::Ask(reason) => Ok(Some(HookResult::Ask(reason))),
        Answer::Deny(reason) => Ok(Some(HookResult::Deny(reason))),
        Answer::Nothing => trouble.map_or(Ok(None), Err),
    }
}

/// The command of a shell call.
fn command_text(input: &HookInput) -> Result<&str, DfwError> {
    let unreadable = |why: &str| Err(DfwError::new(gate_message::unreadable_command(why)));
    match input.tool_input.get(payload::COMMAND) {
        Some(Value::String(command)) if command.len() > MAX_COMMAND_BYTES => {
            unreadable("is longer than 1 MB (1,048,576 bytes)")
        }
        Some(Value::String(command)) => Ok(command),
        None | Some(Value::Null) => unreadable("is missing"),
        Some(_) => unreadable("is not text"),
    }
}

/// The pre-check of a PowerShell call: only the question about a dfw command. What the command
/// writes is not read, so the write gate refuses none.
fn powershell_gate(input: &HookInput, host: &Host) -> Result<Option<HookResult>, DfwError> {
    let calls = powershell::calls(command_text(input)?, &home_dir().to_string_lossy());
    if calls.is_empty() {
        return Ok(None);
    }
    let cwd = session_cwd(input)?;
    let session = Session::new(&cwd, prompts(input, host));
    Ok(match gate_command::answer(&calls, &session) {
        Answer::Ask(reason) => Some(HookResult::Ask(reason)),
        Answer::Deny(reason) => Some(HookResult::Deny(reason)),
        Answer::Nothing => None,
    })
}

/// The refusal of the paths a shell command writes, if the gate refuses one.
fn write_refusal(
    input: &HookInput,
    host: &Host,
    cwd: &Path,
    reading: &Reading,
) -> Result<Option<String>, DfwError> {
    let mut words = reading.targets.iter().map(|target| Path::new(&target.word));
    if words.any(too_long_for_a_path) && locks_a_design(input, std::iter::empty())? {
        return Ok(Some(gate_message::too_long_to_check(LONGEST_PATH)));
    }
    let paths = ShellPaths::new(cwd, reading);
    if let Some(reason) = shell_global_refusal(reading, &paths) {
        return Ok(Some(reason));
    }
    let (mut guards, trouble) = guards(&root_from(input)?, paths.written());
    let locked = guards.iter().any(Guard::locks);
    let refused = first_refusal(&mut guards, trouble, |guard| {
        if !guard.active() {
            return Ok(None);
        }
        let settings = gate_settings(guard)?;
        let refusal = shell_refusal(
            &guard.root,
            &guard.gate.state,
            &settings.config,
            &settings.places,
            reading,
            &paths,
            file_tools(host),
        );
        Ok(refusal.map(|reason| settings.reason(reason)))
    })?;
    if refused.is_some() {
        return Ok(refused);
    }
    // What was not looked at is not let through while a design is locked.
    if reading.capped || paths.capped {
        if locked {
            return Ok(Some(gate_message::too_many_to_check(MAX_TARGETS)));
        }
        eprintln!("{}", gate_message::too_many_targets(MAX_TARGETS));
    }
    if !locked {
        return Ok(None);
    }
    Ok(if reading.too_deep {
        Some(gate_message::too_deep_to_check(MAX_DEPTH))
    } else if reading.unknown_folder {
        Some(gate_message::unknown_folder())
    } else {
        let too_long = || gate_message::too_long_to_check(LONGEST_PATH);
        paths.too_long.then(too_long)
    })
}

/// Tell the Studio what the agent is about to edit (`.dfw/presence.json`), so it can show a cursor
/// on that element before the change lands. Only for design files; the element is the one
/// [`edited_element`] finds for the text being replaced. Returns the note written, `None` for a
/// file that is not a design file.
pub fn note_presence(
    root: &Project,
    tool_input: &Value,
    abs_file: &Path,
) -> Result<Option<Value>, DfwError> {
    let p = project_paths(root);
    let rel = relative(&resolve(&p.design), &resolve(abs_file));
    // "..x.html" is a design file; only ".." and "../..." are outside.
    if rel == ".." || rel.starts_with("../") || !is_content(&rel) {
        return Ok(None);
    }
    let first_edit = tool_input
        .get(payload::EDITS)
        .and_then(|e| e.get(0))
        .and_then(|e| e.get(payload::OLD_STRING));
    let old = js::truthy_value(tool_input.get(payload::OLD_STRING))
        .or(js::truthy_value(first_edit))
        .map(|o| js::to_string(Some(o)))
        .unwrap_or_default();
    let mut dfw_id = None;
    if !old.is_empty() && rel.ends_with(".html") && abs_file.exists() {
        let text = String::from_utf8_lossy(&fs::read(abs_file)?).into_owned();
        if let Some(at) = text.find(&old) {
            dfw_id = edited_element(&text, at..at + old.len());
        }
    }
    let note =
        json!({ (presence::FILE): rel, (presence::DFW_ID): dfw_id, (presence::AT): now_iso() });
    write_json_inside(root, &p.presence, &note)?;
    Ok(Some(note))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{APP_MODULE, DEMO_PAGE};
    use crate::core::paths::file;
    use crate::core::util::test_dir;
    use crate::workflow::state::field;
    use crate::workflow::state::load_gate_state;

    /// Presence: the hook names the element the agent is about to edit
    #[test]
    fn presence_the_hook_names_the_element_the_agent_is_about_to_edit() {
        let root = test_dir("presence");
        let file = root.join(rel::screen(DEMO_PAGE));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "<main data-dfw-id=\"demo.main\">\n  <h1 data-dfw-id=\"demo.title\">Hello</h1>\n  <p>Plain line</p>\n  <dfw-use c=\"button\" id=\"demo.cta\">Go</dfw-use>\n  <span>After</span>\n</main>\n").unwrap();
        let note = |input: Value, f: &Path| note_presence(&root, &input, f).unwrap();
        let at = |old: &str| note(json!({ "old_string": old }), &file).unwrap();
        /// The id of the heading the edits land in.
        const TITLE: &str = "demo.title";
        /// The id of the element around everything.
        const MAIN: &str = "demo.main";
        let title = at("<h1 data-dfw-id=\"demo.title\">Hello</h1>");
        assert_eq!(title["file"], "screens/demo/a.html");
        assert_eq!(title[presence::DFW_ID], TITLE);
        assert_eq!(
            at("Plain line")[presence::DFW_ID],
            MAIN,
            "text of an element without an id: the element around it"
        );
        assert_eq!(
            at("After")[presence::DFW_ID],
            MAIN,
            "not the instance before it"
        );
        assert_eq!(
            at("Go")[presence::DFW_ID],
            "demo.cta",
            "an instance id counts"
        );
        assert_eq!(at("not in the file")[presence::DFW_ID], Value::Null);
        assert_eq!(
            note(json!({ "edits": [{ "old_string": "Hello" }] }), &file).unwrap()[presence::DFW_ID],
            TITLE,
            "MultiEdit: the first edit"
        );
        assert_eq!(
            note(json!({}), &file).unwrap()[presence::DFW_ID],
            Value::Null,
            "Write: the file only"
        );
        assert_eq!(
            note(json!({}), &root.join(APP_MODULE)),
            None,
            "not a design file"
        );
        assert_eq!(
            note(json!({}), &root.join(rel::approved("v1/a.html"))),
            None
        );
        // The note on disk is the one returned.
        let written = fs::read_to_string(root.join(rel::join(rel::DFW, file::PRESENCE))).unwrap();
        assert!(written.starts_with(
            "{\n  \"file\": \"screens/demo/a.html\",\n  \"dfwId\": null,\n  \"at\": \""
        ));
    }

    /// Presence: ids in HTML comments are skipped and single quotes are read
    #[test]
    fn presence_ids_in_html_comments_are_skipped_and_single_quotes_are_read() {
        let root = test_dir("presence-comments");
        let file = root.join(rel::screen(DEMO_PAGE));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "<main data-dfw-id=\"page\">\n<!-- <section data-dfw-id=\"old.hero\"> removed -->\n<header data-dfw-id='nav'><a>Home</a></header>\n<section data-dfw-id='hero'><h1>Title</h1></section>\n<!-- <p data-dfw-id=\"never.closed\">\n</main>\n").unwrap();
        let at = |old: &str| {
            note_presence(&root, &json!({ "old_string": old }), &file)
                .unwrap()
                .unwrap()[presence::DFW_ID]
                .clone()
        };
        const HERO: &str = "hero";
        assert_eq!(at("<section data-dfw-id='hero'><h1>Title</h1>"), HERO);
        assert_eq!(
            at("<a>Home</a>"),
            "nav",
            "the commented-out id before it is not an element"
        );
        assert_eq!(
            at("</main>"),
            "page",
            "an unclosed comment hides the rest: its element is around it"
        );
        // "..x.html" is inside design/ (two leading dots of a name are not "outside").
        const DOTS: &str = "..x.html";
        let dots = root.join(rel::design(DOTS));
        assert_eq!(
            note_presence(&root, &json!({}), &dots).unwrap().unwrap()["file"],
            DOTS
        );
    }

    fn shell_call(cwd: &Path, command: Option<Value>) -> HookInput {
        let mut payload = json!({ "tool_name": "Bash", "tool_input": {}, "cwd": cwd });
        if let Some(command) = command {
            payload["tool_input"]["command"] = command;
        }
        crate::core::host::normalize_hook_input(&payload).unwrap()
    }

    fn claude() -> &'static Host {
        crate::core::host::get_host(Some(crate::core::host::id::CLAUDE)).unwrap()
    }

    /// A shell payload the gate cannot read is an error: the hook allows the call and says so on
    /// standard error.
    #[test]
    fn a_shell_payload_the_gate_cannot_read_fails_open() {
        let root = test_dir("shell-payload");
        for command in [
            None,
            Some(json!(5)),
            Some(json!({ "a": 1 })),
            Some(json!("echo x\0 > a")),
            Some(json!("x".repeat(1_048_577))),
        ] {
            let err = pre_tool_use(&shell_call(&root, command.clone()), claude()).unwrap_err();
            assert!(
                err.message().contains("the write gate could not check it"),
                "{command:?}: {}",
                err.message()
            );
        }
    }

    /// Claude Code's PowerShell tool: a dfw command is asked about, a write is not judged by the
    /// rules of a POSIX shell.
    #[test]
    fn a_powershell_call_is_asked_about_and_never_refused_as_a_write() {
        let answer = |command: &str, mode: &str| {
            let (_root, mut input) = gated("powershell", command, Some(mode));
            input.tool_name = Some(tool::POWERSHELL.into());
            pre_tool_use(&input, claude()).unwrap()
        };
        let prompts = r#"default"#;
        for command in [
            r#"& "C:\plugin\bin\dfw.cmd" approve G1 --note 'the calm one'"#,
            r#"$env:DFW_VERSION='0.10.1'; & "C:\a b\dfw.cmd" setup --binary"#,
        ] {
            let asked = answer(command, prompts);
            assert!(matches!(asked, Some(HookResult::Ask(_))), "{asked:?}");
            let refused = answer(command, r#"bypassPermissions"#);
            assert!(matches!(refused, Some(HookResult::Deny(_))), "{refused:?}");
        }
        for command in [
            r#"Set-Content .dfw/state.json x"#,
            r#"echo x > .dfw/state.json"#,
            r#"rm -Recurse .dfw"#,
            r#"npm test"#,
        ] {
            assert_eq!(answer(command, prompts), None, "{command}");
        }
    }

    /// Copilot on Windows sends PowerShell as `Bash`: the gate does not read it there.
    #[test]
    fn copilot_on_windows_is_not_read() {
        let copilot = crate::core::host::get_host(Some(crate::core::host::id::COPILOT)).unwrap();
        assert!(!reads_shell(copilot, true));
        assert!(reads_shell(copilot, false));
        assert!(reads_shell(claude(), true));
    }

    /// A project in discovery, and a shell call in it in a session of the permission mode `mode`.
    fn gated(
        label: &str,
        command: &str,
        mode: Option<&str>,
    ) -> (crate::core::test_dir::TestDir, HookInput) {
        let root = test_dir(label);
        let mut state =
            crate::workflow::state::new_state(crate::workflow::names::mode::DESIGN, "".into())
                .unwrap();
        crate::workflow::state::save_state(&root, &mut state).unwrap();
        let mut input = shell_call(&root, Some(json!(command)));
        if let Some(mode) = mode {
            input.raw[payload::PERMISSION_MODE] = json!(mode);
        }
        (root, input)
    }

    /// The user is asked only where the host is known to show the question; everywhere else the
    /// command goes to a terminal.
    #[test]
    fn an_unknown_or_missing_permission_mode_is_denied() {
        let command = r#"dfw approve G1 --note a"#;
        let copilot = crate::core::host::get_host(Some(crate::core::host::id::COPILOT)).unwrap();
        for (mode, host, asks) in [
            (Some(r#"default"#), claude(), true),
            (Some(r#"acceptEdits"#), claude(), true),
            (Some("plan"), claude(), true),
            (Some("auto"), claude(), true),
            (Some(r#"bypassPermissions"#), claude(), false),
            (Some(r#"dontAsk"#), claude(), false),
            (Some(r#"someNewMode"#), claude(), false),
            (None, claude(), false),
            (Some(r#"default"#), copilot, false),
        ] {
            let (_root, input) = gated("ask-mode", command, mode);
            match pre_tool_use(&input, host).unwrap() {
                Some(HookResult::Ask(reason)) if asks => {
                    assert!(reason.contains(r#"gate G1"#), "{reason}")
                }
                Some(HookResult::Deny(reason)) if !asks => {
                    assert!(reason.contains(r#"in a terminal"#), "{reason}")
                }
                // Copilot's shell on Windows is PowerShell, which the hook does not read.
                None if !reads_shell(host, cfg!(windows)) => {}
                other => panic!("{mode:?} {}: {other:?}", host.id),
            }
        }
    }

    /// A write the gate refuses is named first; a paused workflow still asks.
    #[test]
    fn a_refused_write_wins_over_the_question() {
        let command = r#"dfw approve G1 --note a > .dfw/state.json"#;
        let (root, input) = gated("ask-write", command, Some(r#"default"#));
        let Some(HookResult::Deny(reason)) = pre_tool_use(&input, claude()).unwrap() else {
            panic!("expected a deny");
        };
        assert!(reason.contains(r#".dfw/state.json"#), "{reason}");
        let mut state = load_gate_state(&root).unwrap().unwrap().state;
        state[field::ACTIVE] = json!(false);
        crate::workflow::state::save_state(&root, &mut state).unwrap();
        assert!(matches!(
            pre_tool_use(&input, claude()).unwrap(),
            Some(HookResult::Ask(_))
        ));
    }

    /// Without a workflow a shell call is allowed, and one that writes nothing reads no state.
    #[test]
    fn a_shell_call_outside_a_workflow_is_allowed() {
        let root = test_dir("shell-no-workflow");
        for command in ["ls -la", "echo x > src/App.tsx"] {
            assert_eq!(
                pre_tool_use(&shell_call(&root, Some(json!(command))), claude()).unwrap(),
                None
            );
        }
    }

    /// With a locked design a visible shell write of a design file is denied; reading it and
    /// writing app code are not.
    #[test]
    fn a_shell_write_of_a_locked_design_is_denied() {
        let root = test_dir("shell-hook");
        fs::create_dir_all(root.join(rel::DFW)).unwrap();
        let mut state =
            crate::workflow::state::new_state(crate::workflow::names::mode::DESIGN, "".into())
                .unwrap();
        state["design"]["locked"] = true.into();
        fs::write(
            root.join(rel::join(rel::DFW, file::STATE)),
            state.to_string(),
        )
        .unwrap();
        let deny = pre_tool_use(
            &shell_call(&root, Some(json!(r#"echo x > design/a.html"#))),
            claude(),
        )
        .unwrap();
        let Some(HookResult::Deny(reason)) = deny else {
            panic!("expected a deny, got {deny:?}");
        };
        assert!(
            reason.starts_with(
                r#"dfw gate: the shell command writes "design/a.html" (redirection)."#
            ),
            "{reason}"
        );
        for command in [r#"cat design/a.html"#, r#"touch src/App.tsx"#] {
            let call = shell_call(&root, Some(json!(command)));
            assert_eq!(pre_tool_use(&call, claude()).unwrap(), None, "{command}");
        }
    }

    /// The ids that name an element: the first `id` of an instance, else `data-dfw-id`; no
    /// empty or quoted values, no space around `=`.
    #[test]
    fn element_id_reads_the_tag() {
        let id = |src: &str| match Tokenizer::new(src).next() {
            Some(Token::Open(tag)) => element_id(src, &tag),
            other => panic!("{src}: {other:?}"),
        };
        let some = |id: &str| Some(id.to_string());
        let instance = "<dfw-use c=\"x\" id=\"\" data-id=\"a\" id=\"b\" data-dfw-id='c'>";
        assert_eq!(id(instance), some("a"));
        let element = "<p id=\"n\" data-dfw-id=\"it's\" data-dfw-id = \"sp\" data-dfw-id=\"d\">";
        assert_eq!(id(element), some("d"));
        assert_eq!(id("<p id=\"n\">"), None);
    }

    /// The Studio's box is on the element that is edited, also when the edit holds only a part
    /// of a tag; before, it was on the element with an id before it.
    #[test]
    fn an_edit_of_a_part_of_an_element_names_that_element() {
        const PAGE: &str = "<main data-dfw-id=\"main\" class=\"m\">\n  <h1 class=\"big\" data-dfw-id=\"title\" title=\"a > b\">Hello <b>you</b></h1>\n  <ul data-dfw-id=\"list\">\n    <li data-dfw-id=\"one\">First</li>\n    <br>\n    Loose\n  </ul>\n  <dfw-use c=\"button\" size=\"lg\" id=\"cta\">Go</dfw-use><p class=\"plain\">Plain</p>\n  <img src=\"x.png\" data-dfw-id=\"pic\" />\n  <footer data-dfw-id=\"foot\">End</footer>\n</main>\n";
        // The element with this id, for each edit of a part of it.
        let table: [(&str, &[(&str, &str)]); 7] = [
            (
                "title",
                &[
                    ("<h1 class=\"big\"", "the start of an opening tag"),
                    ("h1 class", "inside an opening tag, before its id"),
                    ("\" title=\"a", "inside an opening tag, after its id"),
                    ("big", "in the value of an attribute before the id"),
                    ("a > b", "in the value of an attribute after the id"),
                    ("data-dfw-id=\"tit", "in the id itself"),
                    ("Hello", "in the text"),
                    ("you", "in the text of an element inside without an id"),
                    ("</h1>", "the closing tag"),
                ],
            ),
            (
                "cta",
                &[
                    ("size=\"lg\"", "in an attribute of an instance"),
                    ("Go</dfw-use>", "the very end of an instance"),
                    (
                        "Go</dfw-use><p",
                        "an edit over the end of an element is about where it starts",
                    ),
                ],
            ),
            ("pic", &[("x.png", "in a void element")]),
            (
                "list",
                &[
                    ("Loose", "in the text after a child with an id"),
                    ("/ul", "a closing tag after children with ids"),
                    ("\n  <ul", "the very start, with the white space before it"),
                    (
                        "<ul data-dfw-id=\"list\">\n    <li data-dfw-id=\"one\">",
                        "of two elements the first",
                    ),
                ],
            ),
            (
                "main",
                &[
                    ("Plain", "in an element without an id"),
                    ("plain", "in a tag without an id"),
                    ("</main>", "the closing tag of the outermost element"),
                    ("<", "the very start of an element"),
                ],
            ),
            (
                "one",
                &[("First</li", "from the text into the closing tag")],
            ),
            (
                "foot",
                &[("</footer>\n", "the very end, with the white space after it")],
            ),
        ];
        for (element, edits) in table {
            for (edit, why) in edits {
                let at = PAGE
                    .find(edit)
                    .unwrap_or_else(|| panic!("{edit} is not in the page"));
                assert_eq!(
                    edited_element(PAGE, at..at + edit.len()).as_deref(),
                    Some(element),
                    "{why}: {edit}"
                );
            }
        }
        let edited = |src: &str, edit: &str| {
            let at = src.find(edit).unwrap();
            edited_element(src, at..at + edit.len())
        };
        assert_eq!(edited("<p>a</p>", "a"), None, "no element has an id");
        assert_eq!(
            edited("<i data-dfw-id=\"a\">x</i> after", "after"),
            None,
            "outside every element"
        );
        assert_eq!(
            edited("<li data-dfw-id=\"a\">A<li data-dfw-id=\"b\">B", "B").as_deref(),
            Some("b"),
            "elements that are never closed"
        );
        assert_eq!(
            edited("<i data-dfw-id=\"a\"> </i>", " </").as_deref(),
            Some("a")
        );
        assert_eq!(
            edited("é <i data-dfw-id=\"a\">é</i>", "é <i").as_deref(),
            Some("a")
        );
        // An edit that starts in text is about the element around it, not one inside or after it.
        let read = "<p data-dfw-id=\"p\">Read <a data-dfw-id=\"link\">this</a> now</p>";
        let words = "Read <a data-dfw-id=\"link\">this</a> now";
        assert_eq!(edited(read, words).as_deref(), Some("p"));
    }

    /// Closing tags that close nothing do not search every open element again: 20,000 of each took
    /// the 8 s a hook has.
    #[test]
    fn the_edited_element_is_found_in_linear_time() {
        let page = |n: usize| "<li>".repeat(n) + &"</b>".repeat(n) + "end";
        crate::core::growth::assert_linear("edited_element", 20_000, page, |src| {
            assert_eq!(edited_element(src, src.len() - 3..src.len()), None);
        });
    }
}
