//! The `hook` command: reads the host's JSON on stdin, runs a handler of `hooks/`, prints the
//! host-specific result; fails open.

use std::io::{self, IsTerminal, Read, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::flag_key;
use super::word::{command, hook_name};
use super::{Ctx, Handler};
use crate::core::error::{exit, DfwError};
use crate::core::host::{
    current_host, event, format_hook_output, normalize_hook_input, HookResult,
};
use crate::core::util::{require_flag_values, to_json_compact};
use crate::hooks::post_tool_use::post_tool_use;
use crate::hooks::pre_tool_use::pre_tool_use;
use crate::hooks::session_start::session_start;
use crate::hooks::stop::stop;
use crate::hooks::user_prompt_submit::user_prompt_submit;
use crate::telemetry::events::HookOutcome;

/// The commands of this group: `hook <name>` runs one handler of `hooks/`.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![(command::HOOK, hook as Handler)]
}

/// Handler name and the host event its output is formatted for (`HANDLERS`, `HOOK_EVENTS`).
const HOOKS: [(&str, &str); 5] = [
    (hook_name::SESSION_START, event::SESSION_START),
    (hook_name::PRE_TOOL_USE, event::PRE_TOOL_USE),
    (hook_name::POST_TOOL_USE, event::POST_TOOL_USE),
    (hook_name::USER_PROMPT_SUBMIT, event::USER_PROMPT_SUBMIT),
    (hook_name::STOP, event::STOP),
];

/// How long a hook may take. The hosts wait 10 seconds for the hooks that start no program
/// (`adapters/*/plugin/hooks.json`); dfw answers before them, so what happens then is its own choice.
const ANSWER_WITHIN: Duration = Duration::from_secs(8);

/// Ends the process when a hook takes too long, wherever it waits: a host that keeps stdin open, a
/// file that is a pipe, a disk that does not answer. The answer is then the one of every failing
/// hook: nothing on stdout and exit code 0, so the session goes on without this check.
struct Limit(Arc<AtomicU8>);

impl Limit {
    const RUNNING: u8 = 0;
    const ANSWERED: u8 = 1;
    const LIFTED: u8 = 2;

    fn start(name: &'static str) -> Limit {
        let stage = Arc::new(AtomicU8::new(Limit::RUNNING));
        let seen = Arc::clone(&stage);
        // Without a thread (the system is out of them) the host's own limit is left.
        let _ = thread::Builder::new().spawn(move || {
            thread::sleep(ANSWER_WITHIN);
            let (running, answered) = (Limit::RUNNING, Limit::ANSWERED);
            match seen.compare_exchange(running, answered, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => say(format!(
                    "dfw hook {name} error: no answer within {} seconds; the session goes on without this check. \"dfw verify-snapshot\" compares an approved design with its lock.",
                    ANSWER_WITHIN.as_secs()
                )),
                Err(Limit::LIFTED) => return,
                Err(_) => {}
            }
            std::process::exit(exit::OK);
        });
        Limit(stage)
    }

    /// Before the answer is printed: false when the time was up first.
    fn answers(&self) -> bool {
        self.0.swap(Limit::ANSWERED, Ordering::SeqCst) != Limit::ANSWERED
    }

    /// From here on the programs the hook starts have limits of their own.
    fn lift(&self) {
        let _ = self.0.compare_exchange(
            Limit::RUNNING,
            Limit::LIFTED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }
}

/// A line on stderr, waited for a moment only: the host may not read it.
fn say(line: String) {
    let _ = thread::Builder::new().spawn(move || eprintln!("{line}"));
    thread::sleep(Duration::from_millis(200));
}

/// All of stdin as it arrived; nothing when stdin is a terminal.
fn read_stdin_bytes() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut stdin = io::stdin();
    if !stdin.is_terminal() {
        // A stdin that cannot be read is an empty payload.
        let _ = stdin.read_to_end(&mut bytes);
    }
    bytes
}

fn hook(ctx: &Ctx) -> Result<i32, DfwError> {
    let name = ctx.args.pos(1);
    let Some((name, event)) = HOOKS.iter().find(|(n, _)| Some(*n) == name) else {
        return Err(DfwError::new(format!(
            "Unknown hook \"{}\"",
            name.unwrap_or("undefined")
        )));
    };
    let started = Instant::now();
    let limit = Limit::start(name);
    let stdin = read_stdin_bytes();
    if [hook_name::POST_TOOL_USE, hook_name::STOP].contains(name) {
        limit.lift();
    }
    let text = String::from_utf8_lossy(&stdin);
    // A payload that is not JSON is an empty one.
    let payload: Value = if text.is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
    };
    let (kind, failed) = match run(ctx, name, event, &payload) {
        Ok((kind, output)) => {
            let in_time = limit.answers();
            if let Some(output) = output.filter(|_| in_time) {
                let mut stdout = io::stdout().lock();
                let _ = stdout
                    .write_all(to_json_compact(&output).as_bytes())
                    .and_then(|()| stdout.flush());
            }
            (kind, None)
        }
        Err(err) => (HookOutcome::Error, Some(err)),
    };
    if let Some(err) = failed {
        // Fail open: never break the session because of a dfw bug.
        eprintln!("dfw hook {name} error: {}", err.message());
    }
    // After the host has its answer; telemetry cannot change it or the exit code.
    crate::telemetry::hook_finished(name, ctx.args.get(flag_key::HOST), started, kind);
    Ok(0)
}

/// Run the handler and put its result in the host's words: the JSON to print;
/// with it, the kind of result for telemetry.
fn run(
    ctx: &Ctx,
    name: &str,
    event: &str,
    payload: &Value,
) -> Result<(HookOutcome, Option<Value>), DfwError> {
    require_flag_values(&ctx.args)?;
    let host = current_host(ctx.args.get(flag_key::HOST))?;
    let input = normalize_hook_input(payload)?;
    let result: Option<HookResult> = match name {
        hook_name::SESSION_START => session_start(&input, host)?,
        hook_name::PRE_TOOL_USE => pre_tool_use(&input, host)?,
        hook_name::USER_PROMPT_SUBMIT => user_prompt_submit(&input, host)?,
        hook_name::POST_TOOL_USE => post_tool_use(&input, host)?,
        _ => stop(&input, host)?,
    };
    let kind = HookOutcome::of(result.as_ref());
    let neutral = result.map_or(Value::Null, |r| r.to_value());
    let output = format_hook_output(host.id, event, &neutral)?;
    Ok((kind, output))
}
