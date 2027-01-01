//! Server commands: studio, review and the internal `__studio-server` and `__review-server`
//! processes they spawn.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::word::{command, sub};
use super::{Ctx, Handler};
use crate::core::config::{load_config, studio_port};
use crate::core::error::DfwError;
use crate::core::lock;
use crate::core::paths::{dfw_paths, file, rel, resolve, same_place, Project};
use crate::core::process::{command_line, is_alive, kill, spawn_detached, Pid};
use crate::core::project;
use crate::core::util::{ensure_inside, now_iso, read_json, write_json_inside, Args};
use crate::design::pages::system_link;
use crate::studio::live_proxy::{
    assert_local_target, configured_shortcut, live_info, start_live_server, LiveOptions,
};
use crate::studio::paths;
use crate::studio::server::{self, ping};
use crate::workflow::approved_tree::ignore_cache;
/// The keys of `.dfw/studio.json` and `.dfw/review.json`, which this module writes.
use crate::workflow::server::field as record;

/// The commands of this group.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![
        (command::STUDIO, studio as Handler),
        (command::REVIEW, review as Handler),
        (command::STUDIO_SERVER, studio_server as Handler),
        (command::REVIEW_SERVER, review_server as Handler),
    ]
}

fn port_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// A GET to the local server: status and body, `None` when nothing answers.
fn get(port: u16, path: &str) -> Option<(u16, String)> {
    // A port that swallows the connection counts as "not running" after 2 s (no hang).
    let mut s = crate::core::http::connect("127.0.0.1", port, Duration::from_secs(2)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )
    .ok()?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let code = text.get(9..12)?.parse().ok()?;
    let body = text
        .split_once("\r\n\r\n")
        .map_or(String::new(), |(_, b)| b.to_string());
    Some((code, body))
}

/// How long a server has to answer after its start, and the pause between two asks.
const START_TIME: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(120);

/// Until the server answers 2xx, at most [`START_TIME`].
fn wait_for(port: u16, path: &str) -> Option<String> {
    let end = Instant::now() + START_TIME;
    while Instant::now() < end {
        if let Some((code, body)) = get(port, path) {
            if (200..300).contains(&code) {
                return Some(body);
            }
        }
        std::thread::sleep(POLL);
    }
    None
}

/// Start this binary again as a detached server process, its output appended to `log`.
fn spawn_server(args: &[String], log: &Path) -> Result<u32, DfwError> {
    let exe = std::env::current_exe()?;
    spawn_detached(&exe, args, Some(log))
}

/// `Number(flag || fallback)` for a port flag.
fn port_arg(a: &Args, fallback: u16) -> Result<u16, DfwError> {
    match a.text("port").filter(|p| !p.is_empty()) {
        None => Ok(fallback),
        Some(p) => p
            .trim()
            .parse::<u16>()
            .map_err(|_| DfwError::new(format!("--port {p} is not a port number."))),
    }
}

/// Ports above 1023 that Chrome and Firefox refuse to load (`ERR_UNSAFE_PORT`), from Chromium's
/// `net/base/port_util.cc`: a Studio on one of them cannot be opened, so it is never chosen.
const BROWSER_BLOCKED_PORTS: &[u16] = &[
    1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669,
    6679, 6697, 10080,
];
/// How many ports after the asked one are tried before it is used as is.
const PORT_TRIES: usize = 20;

/// A browser can open a page on `port`.
fn browser_allows(port: u16) -> bool {
    !BROWSER_BLOCKED_PORTS.contains(&port)
}

/// `port`, or the next one a browser allows and nothing listens on.
fn free_from(port: u16) -> u16 {
    free_from_with(port, port_free)
}

fn free_from_with(mut port: u16, free: impl Fn(u16) -> bool) -> u16 {
    for _ in 0..PORT_TRIES {
        if browser_allows(port) && free(port) {
            break;
        }
        port = port.wrapping_add(1);
    }
    port
}

/// `dfw studio start|stop|status [--port <n>]`.
fn studio(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let p = dfw_paths(&root);
    let sub = a.pos(1).filter(|s| !s.is_empty()).unwrap_or(sub::STATUS);
    // A copied project brings the original's studio.json: only a Studio that answers for this
    // folder is "running" here, and only that one is stopped.
    let look = || recorded(&p.studio, &root, &STUDIO);
    let text = |info: &Value, k: &str| crate::core::js::to_string(info.get(k));
    match sub {
        sub::STATUS => {
            let (info, state) = look()?;
            ctx.say(&if state == State::Serves {
                format!(
                    "studio running: {} (pid {})\n{}",
                    text(&info, record::URL),
                    text(&info, record::PID),
                    system_line(&text(&info, record::URL))
                )
            } else {
                "studio not running".into()
            });
            return Ok(0);
        }
        sub::STOP => {
            stop_server(&root, &p.studio, &STUDIO)?;
            ctx.say("studio stopped");
            return Ok(0);
        }
        sub::START => {}
        _ => return Err(DfwError::new("Usage: dfw studio start|stop|status")),
    }
    let already = |info: &Value| {
        ctx.say(&format!(
            "studio already running: {}\n{}",
            text(info, record::URL),
            system_line(&text(info, record::URL))
        ));
        Ok(0)
    };
    let (info, state) = look()?;
    if state == State::Serves {
        return already(&info);
    }
    // One start at a time, until its Studio answers. Two at once each started a server or took
    // the other's answer for their own, and studio.json then named one that was gone.
    let _held = hold(&root, &STUDIO)?;
    if let Some(info) = settled(&p.studio, &root, &STUDIO)? {
        return already(&info);
    }
    let config = load_config(Some(&root))?;
    let port = free_from(port_arg(a, studio_port(&config))?);
    fs::create_dir_all(&p.dfw)?;
    let log = p.dfw.join(file::STUDIO_LOG);
    // Both files are the project's: refuse a link out before a server runs that no file names.
    ensure_inside(&root, &log)?;
    ensure_inside(&root, &p.studio)?;
    let args: Vec<String> = vec![
        "__studio-server".into(),
        "--root".into(),
        root.display().to_string(),
        "--port".into(),
        port.to_string(),
    ];
    let url = format!("http://127.0.0.1:{port}/");
    let entry = json!({ (record::PID): null, (record::PORT): port, (record::URL): url, (record::STARTED_AT): now_iso() });
    if start_server(&root, &p.studio, &STUDIO, &args, &log, entry)?.is_none() {
        return Err(DfwError::new(format!(
            "Studio did not start; see {}",
            log.display()
        )));
    }
    ctx.say(&format!("studio running: {url}\n{}", system_line(&url)));
    Ok(0)
}

/// What differs between the two servers this module starts: the Studio and the review proxy.
struct Kind {
    /// The command, as the user types it.
    name: &'static str,
    /// The internal command its process runs.
    process: &'static str,
    /// The lock of its record in `.dfw/cache`, held from the look whether one runs until the new
    /// one answers. No command holds the locks of both, so they cannot wait for each other.
    lock: &'static str,
    /// The route that tells which project it serves, and how to read the answer.
    route: &'static str,
    served_root: fn(&str) -> Option<PathBuf>,
}

const STUDIO: Kind = Kind {
    name: command::STUDIO,
    process: command::STUDIO_SERVER,
    lock: "studio.lock",
    route: paths::PING,
    served_root: studio_root,
};

const REVIEW: Kind = Kind {
    name: command::REVIEW,
    process: command::REVIEW_SERVER,
    lock: "review.lock",
    route: paths::LIVE,
    served_root: review_root,
};

impl Kind {
    fn lock_path(&self, root: &Path) -> PathBuf {
        root.join(rel::CACHE).join(self.lock)
    }
}

/// Take the lock of the record.
///
/// # Errors
/// When the lock cannot be made in this project, with the file or link in its way.
fn hold(root: &Project, kind: &Kind) -> Result<lock::Lock, DfwError> {
    let lock = kind.lock_path(root);
    // Before anything is made: a linked `.dfw` gets no folder outside the project.
    ensure_inside(root, &lock)?;
    let cache = root.join(rel::CACHE);
    if cache.symlink_metadata().is_ok() && !cache.is_dir() {
        return Err(DfwError::new(format!(
            "{} is a file or a link that leads nowhere, and dfw needs a folder there. Remove it and run the command again.",
            cache.display()
        )));
    }
    ignore_cache(root)?;
    lock::acquire(&lock, &lock::STANDARD)
}

/// What the server that a record names is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// It answers for this project.
    Serves,
    /// Its process runs and is this project's by its command line, but it does not answer: it is
    /// starting, or it hangs.
    Silent,
    /// Its process runs and does not answer, and the system does not say what it is (Windows).
    Unknown,
    /// It is gone, another project's or another program.
    Gone,
}

/// The record at `file` and the state of its server.
fn recorded(file: &Path, root: &Path, kind: &Kind) -> Result<(Value, State), DfwError> {
    let info = read_json(file, Some(Value::Null))?;
    let Some(pid) = Pid::of(info.get(record::PID)).filter(|pid| is_alive(*pid)) else {
        return Ok((info, State::Gone));
    };
    let state = if serves_project(&info, root, kind) {
        State::Serves
    } else {
        match command_line(pid) {
            Some(line) if serves_by_command(&line, root, kind) => State::Silent,
            None if cfg!(windows) => State::Unknown,
            _ => State::Gone,
        }
    };
    Ok((info, state))
}

/// Whether `line` is the command of a server of this kind for the project at `root`.
fn serves_by_command(line: &str, root: &Path, kind: &Kind) -> bool {
    line.split_once(&format!(" {} --root ", kind.process))
        .is_some_and(|(_, rest)| {
            let ends = [" --port ", " --url "].map(|flag| rest.find(flag));
            let end = ends.into_iter().flatten().min().unwrap_or(rest.len());
            same_place(root, Path::new(&rest[..end]))
        })
}

/// [`recorded`], once a server that is starting answers or has had its time.
fn answered(file: &Path, root: &Path, kind: &Kind) -> Result<(Value, State), DfwError> {
    let end = Instant::now() + START_TIME;
    loop {
        let (info, state) = recorded(file, root, kind)?;
        if matches!(state, State::Serves | State::Gone) || Instant::now() >= end {
            return Ok((info, state));
        }
        std::thread::sleep(POLL);
    }
}

/// For a start that holds the lock: the record of the server that runs. A start that was killed
/// leaves a server that may still be starting; one that hangs is ended, as the new record would
/// make it unreachable.
fn settled(file: &Path, root: &Path, kind: &Kind) -> Result<Option<Value>, DfwError> {
    let (info, state) = answered(file, root, kind)?;
    if state == State::Silent {
        kill_recorded(&info);
    }
    Ok((state == State::Serves).then_some(info))
}

/// Whether the recorded process is this project's server by its command line, asked before it is
/// ended: the server can answer on the recorded port while the id is another program's. Where the
/// system does not say it, the answer on the port decides.
fn is_ours(info: &Value, root: &Path, kind: &Kind) -> bool {
    Pid::of(info.get(record::PID))
        .and_then(command_line)
        .is_none_or(|line| serves_by_command(&line, root, kind))
}

fn kill_recorded(info: &Value) {
    if let Some(pid) = Pid::of(info.get(record::PID)) {
        kill(pid);
    }
}

/// `dfw studio stop`, `dfw review stop`: end this project's server and remove its record. With
/// nothing to stop and no start on its way nothing is written.
///
/// # Errors
/// When the lock cannot be taken or the record not removed: the server is ended all the same.
fn stop_server(root: &Project, file: &Path, kind: &Kind) -> Result<(), DfwError> {
    let used = file.exists() || kind.lock_path(root).exists();
    let held = used.then(|| hold(root, kind)).transpose();
    let (info, mut state) = recorded(file, root, kind)?;
    if state == State::Unknown {
        state = answered(file, root, kind)?.1;
    }
    let ours = matches!(state, State::Serves | State::Silent) && is_ours(&info, root, kind);
    if ours {
        kill_recorded(&info);
    }
    let removed = if file.exists() {
        fs::remove_file(file)
    } else {
        Ok(())
    };
    let why = match (held, removed) {
        (Err(err), _) if ours => format!("its lock could not be taken: {}", err.message()),
        (Err(err), _) => return Err(err),
        (Ok(_), Err(err)) => format!("{} could not be removed: {err}", file.display()),
        (Ok(_), Ok(())) => return Ok(()),
    };
    Err(DfwError::new(if ours {
        format!("{} stopped, but {why}", kind.name)
    } else {
        why
    }))
}

/// The flag that tells a server its record is there ([`claim`]). One that is run by hand has none.
const CLAIMS: &str = "claims-record";

/// Start a server and give its first answer; `None` when it did not answer for this project: it is
/// ended then. The record (`entry`) is written before the server starts, without its process, which
/// the server puts in ([`claim`]): so `stop` reaches the server also when this command is killed at
/// any moment.
fn start_server(
    root: &Project,
    file: &Path,
    kind: &Kind,
    args: &[String],
    log: &Path,
    mut entry: Value,
) -> Result<Option<(Value, String)>, DfwError> {
    write_json_inside(root, file, &entry)?;
    let args = [args, &[format!("--{CLAIMS}")]].concat();
    match spawn_server(&args, log) {
        Ok(pid) => entry[record::PID] = json!(pid),
        Err(err) => {
            fs::remove_file(file)?;
            return Err(err);
        }
    }
    let port = port_of(&entry).unwrap_or_default();
    let body = wait_for(port, kind.route)
        .filter(|body| (kind.served_root)(body).is_some_and(|served| same_place(root, &served)));
    if body.is_none() {
        // Never leave a server running that no record names.
        kill_recorded(&entry);
        fs::remove_file(file)?;
    }
    Ok(body.map(|body| (entry, body)))
}

/// For a server that was started with [`CLAIMS`], before it listens: put its process into the
/// record at `file`.
///
/// # Errors
/// When the record is gone or is another server's: this one was stopped before it ran, and nothing
/// would find it.
fn claim(root: &Project, file: &Path, port: u16) -> Result<(), DfwError> {
    let mut info = read_json(file, Some(Value::Null))?;
    if port_of(&info) != Some(port) || Pid::of(info.get(record::PID)).is_some() {
        return Err(DfwError::new(format!(
            "{} does not name this server, so it was stopped before it ran.",
            file.display()
        )));
    }
    info[record::PID] = json!(std::process::id());
    write_json_inside(root, file, &info)
}

/// The port a record names.
fn port_of(info: &Value) -> Option<u16> {
    u16::try_from(info.get(record::PORT)?.as_u64()?).ok()
}

/// The project folder a Studio's ping answer names; `None` for anything but a Studio.
fn studio_root(body: &str) -> Option<PathBuf> {
    let answer: Value = serde_json::from_str(body).ok()?;
    if answer.get(ping::DFW)?.as_str()? != ping::STUDIO {
        return None;
    }
    Some(PathBuf::from(answer.get(ping::ROOT)?.as_str()?))
}

/// The project folder a review proxy's live answer names; `None` for anything but a proxy.
fn review_root(body: &str) -> Option<PathBuf> {
    let answer: Value = serde_json::from_str(body).ok()?;
    Some(PathBuf::from(answer.get(live_info::ROOT)?.as_str()?))
}

/// The server a record (`.dfw/studio.json`, `.dfw/review.json`) names answers its ping with `root`
/// by real path: not the project this one was copied from, nor a program that got the port since.
fn serves_project(info: &Value, root: &Path, kind: &Kind) -> bool {
    port_of(info)
        .and_then(|port| get(port, kind.route))
        .filter(|(code, _)| (200..300).contains(code))
        .and_then(|(_, body)| (kind.served_root)(&body))
        .is_some_and(|served| same_place(root, &served))
}

/// The line after the Studio's address: the link that opens its Design System page, for the
/// agent to give the user.
fn system_line(studio_url: &str) -> String {
    format!("design system: {}", system_link(studio_url))
}

/// The `--shortcut` flag (alone it never gets here: `require_flag_values`).
fn shortcut_flag(a: &Args) -> Option<String> {
    a.text("shortcut").map(str::to_string)
}

/// The comment-mode key after the "Comment" button in the `review start` line: ` (or
/// Alt/Option+C)`, empty for `off`.
fn shortcut_hint(shortcut: &str) -> String {
    if shortcut == "off" {
        return String::new();
    }
    let label: Vec<String> = shortcut
        .split('+')
        .map(|k| match k {
            "alt" => "Alt/Option".into(),
            "meta" => "Cmd/Meta".into(),
            "ctrl" => "Ctrl".into(),
            "shift" => "Shift".into(),
            other => other.to_uppercase(),
        })
        .collect();
    format!(" (or {})", label.join("+"))
}

/// `dfw review start --url <dev server> [--port <n>] [--shortcut <combo>] [--no-shots] | stop | status`.
fn review(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let p = dfw_paths(&root);
    let file = p.dfw.join(file::REVIEW);
    let sub = a.pos(1).filter(|s| !s.is_empty()).unwrap_or(sub::STATUS);
    // A copied project brings the original's review.json: only a proxy that answers for this
    // folder is "running" here, and only that one is reused or stopped.
    let look = || recorded(&file, &root, &REVIEW);
    let text = |info: &Value, k: &str| crate::core::js::to_string(info.get(k));
    match sub {
        sub::STATUS => {
            let (info, state) = look()?;
            ctx.say(&if state == State::Serves {
                format!(
                    "review running: {} -> {} (pid {})",
                    text(&info, record::URL),
                    text(&info, record::TARGET),
                    text(&info, record::PID)
                )
            } else {
                "review not running".into()
            });
            return Ok(0);
        }
        sub::STOP => {
            stop_server(&root, &file, &REVIEW)?;
            ctx.say("review stopped");
            return Ok(0);
        }
        sub::START => {}
        _ => return Err(DfwError::new("Usage: dfw review start --url <dev server url> [--port <n>] [--shortcut <combo>] [--no-shots] | stop | status")),
    }
    let Some(raw_url) = a.text("url").filter(|u| !u.is_empty()) else {
        return Err(DfwError::new(
            "dfw review start needs --url <the running app, e.g. http://localhost:5173>.",
        ));
    };
    let t = assert_local_target(raw_url)?;
    let target = t.origin();
    // Comment-mode key: --shortcut, else "dfw config set review.shortcut <combo>", else
    // Alt/Option+C ("off": button only).
    let shortcut = configured_shortcut(&root, shortcut_flag(a).as_deref())?;
    let already = |info: &Value| {
        let same = info.get(record::TARGET).and_then(Value::as_str) == Some(target.as_str());
        if same {
            let url = text(info, record::URL);
            ctx.say(&format!("review already running: {url} -> {target}"));
        }
        same
    };
    // One start at a time, as for the Studio. Only a start that gets no lock looks without it: until
    // the start that holds it is done, the record has no more than a provisional address.
    let held = hold(&root, &REVIEW);
    if held.is_err() {
        let (info, state) = look()?;
        if state == State::Serves && already(&info) {
            return Ok(0);
        }
    }
    let _held = held?;
    if let Some(info) = settled(&file, &root, &REVIEW)? {
        if already(&info) {
            return Ok(0);
        }
        if is_ours(&info, &root, &REVIEW) {
            kill_recorded(&info);
        }
    }
    let port = free_from(port_arg(a, 4700)?);
    fs::create_dir_all(&p.dfw)?;
    let log = p.dfw.join(file::REVIEW_LOG);
    ensure_inside(&root, &log)?;
    ensure_inside(&root, &file)?;
    let mut args: Vec<String> = [
        "__review-server",
        "--root",
        &root.display().to_string(),
        "--url",
        &target,
        "--port",
        &port.to_string(),
        "--shortcut",
        &shortcut,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if a.truthy("no-shots") {
        args.push("--no-shots".into());
    }
    let entry = json!({ (record::PID): null, (record::PORT): port, (record::URL): format!("http://127.0.0.1:{port}/"), (record::TARGET): target, (record::SHORTCUT): shortcut, (record::STARTED_AT): now_iso() });
    let started = start_server(&root, &file, &REVIEW, &args, &log, entry)?;
    let Some((mut entry, body)) = started else {
        return Err(DfwError::new(format!(
            "dfw review did not start; see {}",
            log.display()
        )));
    };
    // Always bound on 127.0.0.1; served as http://localhost:<port>/ for a localhost app (its
    // cookies then reach the proxy).
    let url = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.get(record::URL)?.as_str().map(str::to_string))
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}/"));
    entry[record::URL] = json!(url);
    write_json_inside(&root, &file, &entry)?;
    let key = shortcut_hint(&shortcut);
    let shown = match url.strip_suffix('/') {
        Some(base) => format!("{base}{}", t.pathname()),
        None => url.clone(),
    };
    ctx.say(&format!("review running: {shown}  (proxy of {target})\nOpen it, click \"Comment\"{key}, click an element, write, Cmd/Ctrl+Enter. Comments arrive like Studio comments (dfw comments wait)."));
    Ok(0)
}

fn root_flag(a: &Args) -> PathBuf {
    resolve(
        a.text("root")
            .filter(|r| !r.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default()),
    )
}

/// `dfw __studio-server --root <dir> --port <n> [--claims-record]` (spawned by `dfw studio start`).
fn studio_server(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let port = a
        .text("port")
        .filter(|p| !p.is_empty())
        .map(|p| p.trim().parse::<u16>())
        .transpose()
        .map_err(|_| DfwError::new("--port is not a port number."))?;
    let root = project::at(root_flag(a))?;
    if let Some(port) = port.filter(|_| a.truthy(CLAIMS)) {
        claim(&root, &dfw_paths(&root).studio, port)?;
    }
    server::serve(&root, port)
}

/// `dfw __review-server --root <dir> --url <app> --port <n> [--shortcut <combo>] [--no-shots]
/// [--claims-record]` (spawned by `dfw review start`).
fn review_server(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = project::at(root_flag(a))?;
    let target = a.text("url").unwrap_or_default().to_string();
    let port = a
        .text("port")
        .and_then(|p| p.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(4700);
    if a.truthy(CLAIMS) {
        claim(&root, &dfw_paths(&root).dfw.join(file::REVIEW), port)?;
    }
    let opts = LiveOptions {
        root: root.clone(),
        target: target.clone(),
        shots: !a.truthy("no-shots"),
        shortcut: shortcut_flag(a),
    };
    let (server, mut listeners, url) = start_live_server(&opts, port)?;
    ctx.say(&format!(
        "dfw review: {url} -> {target}  (project: {})",
        root.display()
    ));
    let first = listeners.remove(0);
    for extra in listeners {
        let s = std::sync::Arc::clone(&server);
        let address = extra
            .local_addr()
            .map_or_else(|_| "another address".to_string(), |a| a.to_string());
        // No thread for it (the system is out of them): the proxy still answers on the first
        // address, and says which one it does not listen on.
        if let Err(err) = std::thread::Builder::new().spawn(move || s.serve(extra)) {
            eprintln!("dfw review: not listening on {address} ({err}); open {url} instead.");
        }
    }
    server.serve(first);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_the_browser_refuses_is_skipped() {
        // ERR_UNSAFE_PORT in the Studio e2e: `--port 5060` started a Studio Chrome cannot open.
        assert_eq!(free_from_with(5060, |_| true), 5062);
        assert_eq!(free_from_with(6665, |_| true), 6670);
    }

    #[test]
    fn a_free_allowed_port_is_kept_and_a_busy_one_moves_on() {
        assert_eq!(free_from_with(4600, |_| true), 4600);
        assert_eq!(free_from_with(4600, |p| p != 4600), 4601);
    }
}
