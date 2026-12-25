//! The `hook` command: reads the host's JSON on stdin, runs a handler of `hooks/`, prints the
//! host-specific result; fails open.

use std::io::{self, IsTerminal, Read, Write};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::flag_key;
use super::word::{command, hook_name};
use super::{Ctx, Handler};
use crate::core::error::{exit, DfwError};
use crate::core::host::{
    current_host, event, format_hook_output, normalize_hook_input, HookInput, HookResult,
};
use crate::core::util::{require_flag_values, to_json_compact};
use crate::hooks::post_tool_use::post_tool_use;
use crate::hooks::pre_tool_use::{pre_tool_use, too_late};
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
/// hook: nothing on stdout and exit code 0, so the session goes on without this check. Only a write
/// that could not be checked is refused while a design is locked.
struct Limit {
    stage: Arc<AtomicU8>,
    call: Arc<Mutex<Option<Call>>>,
}

/// What a hook was asked, for the answer at its limit.
struct Call {
    input: Arc<HookInput>,
    host: &'static str,
}

/// How long the refusal at the limit may take: the host waits for two seconds more in all.
const REFUSE_WITHIN: Duration = Duration::from_millis(500);

/// The refusal of a write that was not checked in time, as the host reads it. Worked out beside
/// the thread that waits, because the disk may still not answer.
fn refusal_at_the_limit(call: &Mutex<Option<Call>>) -> Option<String> {
    let call = call.lock().ok()?.take()?;
    let (send, receive) = mpsc::channel();
    let ask = move || {
        let refused = too_late(&call.input).and_then(|result| {
            format_hook_output(call.host, event::PRE_TOOL_USE, &result.to_value()).ok()?
        });
        let _ = send.send(refused);
    };
    thread::Builder::new().spawn(ask).ok()?;
    let refused = receive.recv_timeout(REFUSE_WITHIN).ok()??;
    Some(to_json_compact(&refused))
}

impl Limit {
    const RUNNING: u8 = 0;
    const ANSWERED: u8 = 1;
    const LIFTED: u8 = 2;

    fn start(name: &'static str) -> Limit {
        let stage = Arc::new(AtomicU8::new(Limit::RUNNING));
        let seen = Arc::clone(&stage);
        let call = Arc::new(Mutex::new(None));
        let asked = Arc::clone(&call);
        // Without a thread (the system is out of them) the host's own limit is left.
        let _ = thread::Builder::new().spawn(move || {
            thread::sleep(ANSWER_WITHIN);
            let (running, answered) = (Limit::RUNNING, Limit::ANSWERED);
            match seen.compare_exchange(running, answered, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => match refusal_at_the_limit(&asked) {
                    Some(refused) => tell(move || {
                        let mut stdout = io::stdout().lock();
                        let _ = stdout.write_all(refused.as_bytes()).and_then(|()| stdout.flush());
                    }),
                    None => say(format!(
                        "dfw hook {name} error: no answer within {} seconds; the session goes on without this check. \"dfw verify-snapshot\" compares an approved design with its lock.",
                        ANSWER_WITHIN.as_secs()
                    )),
                },
                Err(Limit::LIFTED) => return,
                // The answer is being printed.
                Err(_) => thread::sleep(REFUSE_WITHIN),
            }
            std::process::exit(exit::OK);
        });
        Limit { stage, call }
    }

    /// What the hook is asked, once it is known.
    fn asked(&self, input: &Arc<HookInput>, host: &'static str) {
        if let Ok(mut call) = self.call.lock() {
            *call = Some(Call {
                input: Arc::clone(input),
                host,
            });
        }
    }

    /// Before the answer is printed: false when the time was up first.
    fn answers(&self) -> bool {
        self.stage.swap(Limit::ANSWERED, Ordering::SeqCst) != Limit::ANSWERED
    }

    /// From here on the programs the hook starts have limits of their own.
    fn lift(&self) {
        let _ = self.stage.compare_exchange(
            Limit::RUNNING,
            Limit::LIFTED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }
}

/// A line on stderr, waited for a moment only: the host may not read it.
fn say(line: String) {
    tell(move || eprintln!("{line}"));
}

/// Writes something for the host, waited for a moment only.
fn tell(write: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().spawn(write);
    thread::sleep(Duration::from_millis(200));
}

/// The payload on stdin; nothing when stdin is a terminal.
fn read_stdin_bytes() -> Vec<u8> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        return Vec::new();
    }
    read_payload(&mut stdin.lock())
}

/// The bytes of `input` up to the end of one whole JSON object, or up to the end of the input. A
/// host sends one object and closes stdin, but a process it started at the same moment can have
/// inherited the pipe and keep it open: waiting for the end would then turn a refusal into the
/// silence of [`Limit`]. Anything else is read to its end: it may still go on.
fn read_payload(input: &mut impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    let mut place = Place::Before;
    while place != Place::After {
        match input.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let read = chunk.get(..n).unwrap_or_default();
                place = read.iter().fold(place, |place, byte| place.next(*byte));
                bytes.extend_from_slice(read);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            // A stdin that cannot be read ends here; what is missing makes the payload empty.
            Err(_) => break,
        }
    }
    bytes
}

/// Where a payload is after the bytes read so far. Only the brackets and the strings count: whether
/// the object is valid JSON is the parser's to say.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// White space only.
    Before,
    /// In the object, this many brackets deep.
    Inside(usize),
    /// In a string of the object; the flag: after a backslash.
    Text(usize, bool),
    /// After the object, with nothing but white space.
    After,
    /// No object, or something after it.
    Other,
}

impl Place {
    fn next(self, byte: u8) -> Place {
        match (self, byte) {
            (Place::Before | Place::After, b' ' | b'\t' | b'\r' | b'\n') => self,
            (Place::Before, b'{') => Place::Inside(1),
            (Place::Inside(depth), b'"') => Place::Text(depth, false),
            (Place::Inside(depth), b'{' | b'[') => Place::Inside(depth + 1),
            (Place::Inside(1), b'}' | b']') => Place::After,
            (Place::Inside(depth), b'}' | b']') => Place::Inside(depth - 1),
            (Place::Inside(_), _) => self,
            (Place::Text(depth, false), b'"') => Place::Inside(depth),
            (Place::Text(depth, false), b'\\') => Place::Text(depth, true),
            (Place::Text(depth, _), _) => Place::Text(depth, false),
            (Place::Before | Place::After | Place::Other, _) => Place::Other,
        }
    }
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
    let (kind, failed) = match run(ctx, name, event, &payload, &limit) {
        Ok((kind, output)) => {
            let in_time = limit.answers();
            if !in_time {
                // The other thread answers, and ends the process.
                thread::sleep(REFUSE_WITHIN * 3);
            }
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
    limit: &Limit,
) -> Result<(HookOutcome, Option<Value>), DfwError> {
    require_flag_values(&ctx.args)?;
    let host = current_host(ctx.args.get(flag_key::HOST))?;
    let input = Arc::new(normalize_hook_input(payload)?);
    if name == hook_name::PRE_TOOL_USE {
        limit.asked(&input, host.id);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives its parts one read at a time and fails at a read after the last: a host that keeps
    /// stdin open would let the hook wait there.
    struct Open(Vec<Vec<u8>>);

    impl Read for Open {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            assert!(!self.0.is_empty(), "waits for more after the payload");
            let part = self.0.remove(0);
            buf[..part.len()].copy_from_slice(&part);
            Ok(part.len())
        }
    }

    /// At the limit a write is refused while a design is locked; a call that writes nothing, or in a
    /// project with an open design, is let through.
    #[test]
    fn at_the_limit_only_a_locked_design_refuses() {
        use crate::core::fixture::APP_FILE;
        use crate::core::host::{id, reply, tool};
        use crate::core::paths::rel;
        let ask = |root: &std::path::Path, name: &str| {
            let payload = json!({ "cwd": root, "tool_name": name, "tool_input": { "file_path": APP_FILE, "command": "touch a" } });
            let input = Arc::new(normalize_hook_input(&payload).unwrap());
            refusal_at_the_limit(&Mutex::new(Some(Call {
                input,
                host: id::CLAUDE,
            })))
        };
        let root = crate::core::util::test_dir("hook-late");
        std::fs::create_dir_all(root.join(rel::DFW)).unwrap();
        for locked in [true, false] {
            let state = json!({ "schema": 2, "mode": "design", "design": { "version": 1, "status": "approved", "locked": locked } });
            std::fs::write(root.join(rel::STATE), state.to_string()).unwrap();
            for name in [tool::WRITE, tool::alias::BASH] {
                let said = ask(&root, name);
                assert_eq!(said.is_some(), locked, "{name}");
                assert!(said.is_none_or(|said| said.contains(reply::DENY)));
            }
            assert_eq!(ask(&root, "Read"), None);
        }
        assert_eq!(refusal_at_the_limit(&Mutex::new(None)), None);
    }

    const PAYLOAD: &str =
        "\r\n {\"a\": [{\"b\": \"}] \\\" \\\\\"}, [1]], \"c\": \"{\", \"é\": null}";

    #[test]
    fn a_whole_object_is_the_end_of_the_payload_wherever_the_reads_part_it() {
        assert!(serde_json::from_str::<Value>(PAYLOAD).is_ok());
        let bytes = PAYLOAD.as_bytes();
        for at in 1..bytes.len() {
            let (a, b) = bytes.split_at(at);
            let mut open = Open(vec![a.to_vec(), b.to_vec()]);
            assert_eq!(read_payload(&mut open), bytes, "parted at {at}");
            assert!(open.0.is_empty());
        }
        let line = format!("{PAYLOAD}\n");
        assert_eq!(
            read_payload(&mut Open(vec![line.clone().into_bytes()])),
            line.as_bytes()
        );
    }

    #[test]
    fn anything_but_one_object_is_read_to_its_end() {
        for text in [
            "",
            "  \n",
            "{\"a\": 1",
            "{\"a\": \"}",
            "{\"a\": 1} x",
            "{} {}",
            "[1] ",
            "null",
            "not json {}",
            "\u{feff}{}",
        ] {
            // An empty read is the end of the input.
            let mut closed = Open(vec![text.as_bytes().to_vec(), Vec::new()]);
            assert_eq!(read_payload(&mut closed), text.as_bytes());
            let left = usize::from(text.is_empty());
            assert_eq!(closed.0.len(), left, "{text:?} was not read to its end");
        }
    }

    #[test]
    fn a_large_payload_arrives_whole() {
        let text = json!({ "content": "}\\\"{".repeat(200_000) }).to_string();
        assert_eq!(read_payload(&mut text.as_bytes()), text.as_bytes());
    }
}
