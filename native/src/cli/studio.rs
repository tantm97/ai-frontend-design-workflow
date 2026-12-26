//! Server commands of `core/lib/cli.mjs`: studio, review (`cmdStudio`, `cmdReview`) and the internal
//! `__studio-server` and `__review-server` processes they spawn.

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
use crate::core::js;
use crate::core::lock;
use crate::core::paths::{dfw_paths, file, rel, resolve, same_place, Project};
use crate::core::process::{is_alive, kill, spawn_detached, Pid};
use crate::core::project;
use crate::core::util::{ensure_inside, now_iso, out, read_json, write_json_inside, Args};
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

/// `waitFor(url)`: until the server answers 2xx, at most 5 s.
fn wait_for(port: u16, path: &str) -> Option<String> {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if let Some((code, body)) = get(port, path) {
            if (200..300).contains(&code) {
                return Some(body);
            }
        }
        std::thread::sleep(Duration::from_millis(120));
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
    let look = || -> Result<(Value, bool), DfwError> {
        let info = read_json(&p.studio, Some(Value::Null))?;
        let alive = serves_project(&info, &root, paths::PING, studio_root);
        Ok((info, alive))
    };
    let text = |info: &Value, k: &str| crate::core::js::to_string(info.get(k));
    match sub {
        sub::STATUS => {
            let (info, alive) = look()?;
            out(&if alive {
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
            // Nothing to stop and no start on its way: nothing is written either.
            let lock = studio_lock(&root);
            let _held = if p.studio.exists() || lock.exists() {
                Some(hold(&root, &lock)?)
            } else {
                None
            };
            let (info, alive) = look()?;
            if alive {
                if let Some(pid) = Pid::of(info.get(record::PID)) {
                    kill(pid);
                }
            }
            if p.studio.exists() {
                fs::remove_file(&p.studio)?;
            }
            out("studio stopped");
            return Ok(0);
        }
        sub::START => {}
        _ => return Err(DfwError::new("Usage: dfw studio start|stop|status")),
    }
    let already = || -> Result<bool, DfwError> {
        let (info, alive) = look()?;
        if alive {
            out(&format!(
                "studio already running: {}\n{}",
                text(&info, record::URL),
                system_line(&text(&info, record::URL))
            ));
        }
        Ok(alive)
    };
    if already()? {
        return Ok(0);
    }
    // One start at a time, until its studio.json is there. Two at once each started a server or
    // took the other's answer for their own, and studio.json then named one that was gone.
    let _held = hold(&root, &studio_lock(&root))?;
    if already()? {
        return Ok(0);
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
    let pid = spawn_server(&args, &log)?;
    let url = format!("http://127.0.0.1:{port}/");
    // The ping route answers even when design.json is broken (the manifest route does not).
    let served = wait_for(port, paths::PING).and_then(|body| studio_root(&body));
    if !served.is_some_and(|served| same_place(&root, &served)) {
        // Never leave a server running that no studio.json names: "studio stop" could not
        // reach it.
        if let Some(pid) = Pid::from_value(&json!(pid)) {
            kill(pid);
        }
        return Err(DfwError::new(format!(
            "Studio did not start; see {}",
            log.display()
        )));
    }
    write_json_inside(
        &root,
        &p.studio,
        &json!({ (record::PID): pid, (record::PORT): port, (record::URL): url, (record::STARTED_AT): now_iso() }),
    )?;
    out(&format!("studio running: {url}\n{}", system_line(&url)));
    Ok(0)
}

/// The lock of `.dfw/studio.json`, from the look whether a Studio runs to the record of the new one.
fn studio_lock(root: &Path) -> PathBuf {
    root.join(rel::CACHE).join("studio.lock")
}

/// The same for `.dfw/review.json`. No command holds both locks, so they cannot wait for each other.
fn review_lock(root: &Path) -> PathBuf {
    root.join(rel::CACHE).join("review.lock")
}

fn hold(root: &Project, lock: &Path) -> Result<lock::Lock, DfwError> {
    ignore_cache(root)?;
    lock::acquire(lock, &lock::STANDARD)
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

/// The server a record (`.dfw/studio.json`, `.dfw/review.json`) names is alive and its ping
/// (`route`, read by `served_root`) names `root` by real path: not the project this one was
/// copied from, nor a program that got the pid or the port since.
fn serves_project(
    info: &Value,
    root: &Path,
    route: &str,
    served_root: fn(&str) -> Option<PathBuf>,
) -> bool {
    let alive = js::truthy(info) && Pid::of(info.get(record::PID)).is_some_and(is_alive);
    let port = info
        .get(record::PORT)
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok());
    let Some(port) = port.filter(|_| alive) else {
        return false;
    };
    get(port, route)
        .filter(|(code, _)| (200..300).contains(code))
        .and_then(|(_, body)| served_root(&body))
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
    let look = || -> Result<(Value, bool), DfwError> {
        let info = read_json(&file, Some(Value::Null))?;
        let running = serves_project(&info, &root, paths::LIVE, review_root);
        Ok((info, running))
    };
    let text = |info: &Value, k: &str| crate::core::js::to_string(info.get(k));
    match sub {
        sub::STATUS => {
            let (info, running) = look()?;
            out(&if running {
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
            // As `studio stop`: with nothing to stop nothing is written.
            let lock = review_lock(&root);
            let used = file.exists() || lock.exists();
            let _held = used.then(|| hold(&root, &lock)).transpose()?;
            let (info, running) = look()?;
            if running {
                if let Some(pid) = Pid::of(info.get(record::PID)) {
                    kill(pid);
                }
            }
            if file.exists() {
                fs::remove_file(&file)?;
            }
            out("review stopped");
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
    // One start at a time, until its review.json is there, as for the Studio.
    let _held = hold(&root, &review_lock(&root))?;
    let (info, running) = look()?;
    if running {
        if info.get(record::TARGET).and_then(Value::as_str) == Some(target.as_str()) {
            out(&format!(
                "review already running: {} -> {target}",
                text(&info, record::URL)
            ));
            return Ok(0);
        }
        if let Some(pid) = Pid::of(info.get(record::PID)) {
            kill(pid);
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
    let pid = spawn_server(&args, &log)?;
    // Always bound on 127.0.0.1; served as http://localhost:<port>/ for a localhost app (its
    // cookies then reach the proxy).
    let body = wait_for(port, paths::LIVE)
        .filter(|body| review_root(body).is_some_and(|served| same_place(&root, &served)));
    let Some(body) = body else {
        // Never leave a proxy running that no review.json names: "review stop" could not reach
        // it.
        if let Some(pid) = Pid::from_value(&json!(pid)) {
            kill(pid);
        }
        return Err(DfwError::new(format!(
            "dfw review did not start; see {}",
            log.display()
        )));
    };
    let url = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.get(record::URL)?.as_str().map(str::to_string))
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("http://127.0.0.1:{port}/"));
    write_json_inside(
        &root,
        &file,
        &json!({ (record::PID): pid, (record::PORT): port, (record::URL): url, (record::TARGET): target, (record::SHORTCUT): shortcut, (record::STARTED_AT): now_iso() }),
    )?;
    let key = shortcut_hint(&shortcut);
    let shown = match url.strip_suffix('/') {
        Some(base) => format!("{base}{}", t.pathname()),
        None => url.clone(),
    };
    out(&format!("review running: {shown}  (proxy of {target})\nOpen it, click \"Comment\"{key}, click an element, write, Cmd/Ctrl+Enter. Comments arrive like Studio comments (dfw comments wait)."));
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

/// `dfw __studio-server --root <dir> --port <n>` (spawned by `dfw studio start`).
fn studio_server(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let port = a
        .text("port")
        .filter(|p| !p.is_empty())
        .map(|p| p.trim().parse::<u16>())
        .transpose()
        .map_err(|_| DfwError::new("--port is not a port number."))?;
    server::serve(&project::at(root_flag(a))?, port)
}

/// `dfw __review-server --root <dir> --url <app> --port <n> [--shortcut <combo>] [--no-shots]`
/// (spawned by `dfw review start`).
fn review_server(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = project::at(root_flag(a))?;
    let target = a.text("url").unwrap_or_default().to_string();
    let port = a
        .text("port")
        .and_then(|p| p.trim().parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(4700);
    let opts = LiveOptions {
        root: root.clone(),
        target: target.clone(),
        shots: !a.truthy("no-shots"),
        shortcut: shortcut_flag(a),
    };
    let (server, mut listeners, url) = start_live_server(&opts, port)?;
    out(&format!(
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
