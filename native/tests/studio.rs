//! Tests of `dfw studio` that need the built binary: start, stop and what is left behind.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs and std::process directly"
)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use dfw::testing::test_dir::TestDir;
use dfw::testing::{fixture, layout, word};
use layout::{file, rel};

use fixture::{SCREEN, SCREEN_PAGE};

use word::{command, sub};

#[path = "support/home.rs"]
mod home;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");
/// The route the Studio answers once it runs (`studio::paths::PING`).
const PING: &str = "/__dfw/api/ping";
/// The route the review proxy answers once it runs (`studio::paths::LIVE`).
const LIVE: &str = "/__dfw/api/live";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn cli(root: &Path, args: &[&str]) -> (i32, String, String) {
    let mut cmd = home::command(DFW, root, &root.join(".home"), &root.join(".home/dfw"));
    cmd.args(args)
        .env("DFW_TELEMETRY", "off")
        .env("DFW_PLUGIN_ROOT", repo().join("core"));
    let out = output_within(cmd, "", Duration::from_secs(60));
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The output of `cmd` (stdin written first), or a failure after `limit` instead of a hang: a
/// process the command started that keeps its output pipes open (Windows hands inheritable
/// handles down to every child) would otherwise stall the whole test run.
fn output_within(mut cmd: Command, stdin: &str, limit: Duration) -> Output {
    let mut child = home::start(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    // A command that does not read its stdin may have closed it already.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let reader = std::thread::spawn(move || {
            let _ = err.read_to_end(&mut e);
            e
        });
        let _ = out.read_to_end(&mut o);
        let _ = tx.send((o, reader.join().unwrap_or_default()));
    });
    match rx.recv_timeout(limit) {
        Ok((stdout, stderr)) => Output {
            status: child.wait().unwrap(),
            stdout,
            stderr,
        },
        Err(_) => {
            let exited = child.try_wait().unwrap();
            let _ = child.kill();
            panic!(
                "{cmd:?}: no end of output after {limit:?} (the command {}): a process it started holds its stdout or stderr open",
                exited.map_or("is still running".to_string(), |s| format!("exited with {s}"))
            );
        }
    }
}

/// A port nothing listens on. Asked for with `home::alone`: the server of another test, started
/// while this listener is open, would inherit it and keep the port.
fn free_port() -> u16 {
    home::alone(|| {
        TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    })
}

/// The server log of a project's `.dfw/`, for a failure message: a start that failed only on
/// windows-latest named the log but CI kept no copy of it.
fn server_log(root: &Path, name: &str) -> String {
    let log = root.join(rel::DFW).join(name);
    match fs::read_to_string(&log) {
        Ok(text) => format!("\n--- {} ---\n{text}", log.display()),
        Err(err) => format!("\n--- {}: {err} ---", log.display()),
    }
}

fn status_of(port: u16, path: &str) -> Option<u16> {
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes())
        .ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    out.get(9..12)?.parse().ok()
}

/// dfw studio start with a broken design.json starts a Studio that "studio stop" can stop:
/// nothing keeps running that no studio.json names
#[test]
fn studio_start_with_a_broken_design_json_can_be_stopped() {
    let root = TestDir::new("studio");
    fs::create_dir_all(root.join(rel::screen(SCREEN))).unwrap();
    fs::write(root.join(rel::screen(SCREEN_PAGE)), "<p>a</p>").unwrap();
    fs::write(root.join(rel::MANIFEST), "{ broken").unwrap();
    let _stop = StopOnDrop(command::STUDIO, vec![root.to_path_buf()]);
    let port = free_port();
    let (code, stdout, stderr) = cli(
        &root,
        &[command::STUDIO, sub::START, "--port", &port.to_string()],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains(&format!("studio running: http://127.0.0.1:{port}/")),
        "asked for port {port}: {stdout}"
    );
    assert!(root.join(rel::join(rel::DFW, file::STUDIO)).exists());
    assert_eq!(status_of(port, PING), Some(200));
    assert_eq!(
        status_of(port, "/__dfw/api/manifest"),
        Some(500),
        "the broken file is reported by its route"
    );
    let (code, stdout, _) = cli(&root, &[command::STUDIO, sub::STOP]);
    assert_eq!((code, stdout.trim()), (0, "studio stopped"));
    let end = Instant::now() + Duration::from_secs(5);
    while status_of(port, PING).is_some() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(status_of(port, PING), None, "the server is gone");
}

/// Several `dfw studio start` of one project at once: one server runs, every start prints its
/// address, it answers when they return, and `studio stop` reaches it. Before, each start could
/// leave a server of its own, or studio.json named a process that was gone.
#[test]
fn starts_at_the_same_time_share_one_studio() {
    let root = TestDir::new("studio-race");
    fs::create_dir_all(root.join(rel::screen(SCREEN))).unwrap();
    fs::write(root.join(rel::screen(SCREEN_PAGE)), "<p>a</p>").unwrap();
    let _stop = StopOnDrop(command::STUDIO, vec![root.to_path_buf()]);
    // A port of its own for each: two servers cannot hide behind one port.
    let ports: Vec<u16> = (0..4).map(|_| free_port()).collect();
    let addresses: Vec<String> = std::thread::scope(|scope| {
        let starts: Vec<_> = ports
            .iter()
            .map(|port| {
                let root: &Path = &root;
                scope.spawn(move || {
                    let port = port.to_string();
                    let args = [command::STUDIO, sub::START, "--port", &port];
                    let (code, stdout, stderr) = cli(root, &args);
                    let log = server_log(root, file::STUDIO_LOG);
                    assert_eq!(code, 0, "{stdout}{stderr}{log}");
                    let line = stdout.lines().next().unwrap_or_default();
                    line.rsplit(' ').next().unwrap_or_default().to_string()
                })
            })
            .collect();
        starts.into_iter().map(|s| s.join().unwrap()).collect()
    });
    let running = || -> Vec<u16> {
        let answers = |port: &u16| status_of(*port, PING).is_some();
        ports.iter().copied().filter(answers).collect()
    };
    let one = running();
    assert_eq!(one.len(), 1, "one server for all: {addresses:?}");
    let address = format!("http://127.0.0.1:{}/", one[0]);
    assert_eq!(addresses, vec![address; ports.len()]);
    cli(&root, &[command::STUDIO, sub::STOP]);
    wait_gone(one[0], PING);
    assert_eq!(running(), Vec::<u16>::new(), "stop reached it");
}

/// The same for `dfw review start`: one proxy for several starts at once, and `review stop`
/// reaches it.
#[test]
fn review_starts_at_the_same_time_share_one_proxy() {
    let root = TestDir::new("review-race");
    let _stop = StopOnDrop(command::REVIEW, vec![root.to_path_buf()]);
    // The app is never reached: the proxy connects to it only for a page request.
    let app = format!("http://localhost:{}", free_port());
    let ports: Vec<u16> = (0..4).map(|_| free_port()).collect();
    let start = |port: u16| {
        let port = port.to_string();
        let args = [
            command::REVIEW,
            sub::START,
            "--url",
            &app,
            "--port",
            &port,
            "--no-shots",
        ];
        let (code, stdout, stderr) = cli(&root, &args);
        let log = server_log(&root, file::REVIEW_LOG);
        assert_eq!(code, 0, "{stdout}{stderr}{log}");
        let (_, rest) = stdout.split_once("running: ").unwrap_or_default();
        rest.split(' ').next().unwrap_or_default().to_string()
    };
    let addresses: Vec<String> = std::thread::scope(|scope| {
        let start = &start;
        let starts: Vec<_> = ports
            .iter()
            .map(|port| scope.spawn(move || start(*port)))
            .collect();
        starts.into_iter().map(|s| s.join().unwrap()).collect()
    });
    let running = || -> Vec<u16> {
        let answers = |port: &u16| status_of(*port, LIVE).is_some();
        ports.iter().copied().filter(answers).collect()
    };
    let one = running();
    assert_eq!(one.len(), 1, "one proxy for all: {addresses:?}");
    let address = format!("http://localhost:{}/", one[0]);
    assert_eq!(addresses, vec![address; ports.len()]);
    cli(&root, &[command::REVIEW, sub::STOP]);
    wait_gone(one[0], LIVE);
    assert_eq!(running(), Vec::<u16>::new(), "stop reached it");
}

/// `dfw <command> start` on `port`, as a process of its own.
fn start_command(root: &Path, server: &str, port: u16) -> Command {
    let mut cmd = home::command(DFW, root, &root.join(".home"), &root.join(".home/dfw"));
    cmd.args([server, sub::START, "--port", &port.to_string()])
        .env("DFW_TELEMETRY", "off")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if server == command::REVIEW {
        cmd.args(["--url", "http://localhost:9", "--no-shots"]);
    }
    cmd
}

/// The commands that start a server, each with the route it answers and the file of its record.
const SERVERS: [(&str, &str, &str); 2] = [
    (command::STUDIO, PING, file::STUDIO),
    (command::REVIEW, LIVE, file::REVIEW),
];

/// Until the server answers `path` on `port`, at most 30 s (Windows: PowerShell starts it).
fn wait_up(port: u16, path: &str) {
    let end = Instant::now() + Duration::from_secs(30);
    while status_of(port, path).is_none() {
        assert!(Instant::now() < end, "no server on {port}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A start that is killed (kill -9, a time limit) while it waits for its server leaves a server
/// that `stop` ends. Before, stop said "stopped" and the server ran on.
///
/// The record names the server before it answers, whoever of the two wrote it.
#[test]
fn a_server_whose_start_was_killed_can_be_stopped() {
    std::thread::scope(|scope| {
        for (server, route, record) in SERVERS {
            scope.spawn(move || {
                let root = TestDir::new("start-killed");
                let port = free_port();
                let mut start = home::start(&mut start_command(&root, server, port));
                // The start looks every 120 ms: at the first answer it still waits.
                wait_up(port, route);
                let record = root.join(rel::join(rel::DFW, record));
                start.kill().unwrap();
                start.wait().unwrap();
                assert!(record.exists(), "{server}: no record of the server");
                let (code, stdout, stderr) = cli(&root, &[server, sub::STOP]);
                assert_eq!(code, 0, "{stdout}{stderr}");
                wait_gone(port, route);
                assert_eq!(status_of(port, route), None, "{server}: stop reached it");
            });
        }
    });
}

/// The start was killed right after it had started its server: its record names no process yet. The
/// server puts itself in, so `stop` ends it; after a `stop` it does not run.
#[test]
fn a_server_puts_itself_into_the_record_of_a_start_that_was_killed() {
    for (server, route, record) in SERVERS {
        let root = TestDir::new("start-killed-early");
        fs::create_dir_all(root.join(rel::DFW)).unwrap();
        let record = root.join(rel::join(rel::DFW, record));
        let port = free_port();
        let serve = || {
            let mut cmd = home::command(DFW, &root, &root.join(".home"), &root.join(".home/dfw"));
            let process = if server == command::STUDIO {
                command::STUDIO_SERVER
            } else {
                command::REVIEW_SERVER
            };
            cmd.args([process, "--root", &root.display().to_string()]);
            if server == command::REVIEW {
                cmd.args(["--url", "http://localhost:9", "--no-shots"]);
            }
            cmd.args(["--port", &port.to_string(), "--claims-record"])
                .env("DFW_TELEMETRY", "off")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            home::start(&mut cmd)
        };
        let left = serde_json::json!({ "pid": null, "port": port });
        fs::write(&record, left.to_string()).unwrap();
        let mut running = serve();
        wait_up(port, route);
        let (code, stdout, stderr) = cli(&root, &[server, sub::STOP]);
        wait_gone(port, route);
        let ended = running.try_wait().unwrap().is_some();
        // Cleanup: the server that was not found.
        let _ = running.kill();
        let _ = running.wait();
        assert!(ended, "{server}: stop reached it: {code} {stdout}{stderr}");
        assert!(!record.exists(), "{server}: the record is gone");
        // Stopped before it came to that.
        let mut late = serve();
        let end = Instant::now() + Duration::from_secs(30);
        while late.try_wait().unwrap().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let ended = late.try_wait().unwrap().is_some();
        let _ = late.kill();
        let _ = late.wait();
        assert!(ended, "{server}: it ran without a record");
    }
}

/// `stop` ends a recorded server that does not answer (it starts, or it hangs) when its command
/// line is that of this project's server, and leaves another program with that id alone.
#[cfg(unix)]
#[test]
fn stop_ends_a_silent_server_of_this_project_only() {
    let root = TestDir::new("silent");
    fs::create_dir_all(root.join(rel::DFW)).unwrap();
    let other = TestDir::new("silent-other");
    for (project, ended) in [(root.to_path_buf(), true), (other.to_path_buf(), false)] {
        // A shell that waits, with the arguments of a Studio server.
        let mut silent = home::start(
            Command::new("sh")
                .args(["-c", "sleep 60 & wait", "dfw", command::STUDIO_SERVER])
                .args(["--root", &project.display().to_string(), "--port", "9"]),
        );
        let info = serde_json::json!({ "pid": silent.id(), "port": free_port() });
        fs::write(
            root.join(rel::join(rel::DFW, file::STUDIO)),
            info.to_string(),
        )
        .unwrap();
        let (code, stdout, stderr) = cli(&root, &[command::STUDIO, sub::STOP]);
        assert_eq!(code, 0, "{stdout}{stderr}");
        let end = Instant::now() + Duration::from_secs(if ended { 5 } else { 1 });
        while silent.try_wait().unwrap().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let gone = silent.try_wait().unwrap().is_some();
        // Cleanup: the shell that was left alone.
        let _ = silent.kill();
        let _ = silent.wait();
        assert_eq!(gone, ended, "the server of {}", project.display());
    }
}

/// `path` with these rights while `work` runs.
#[cfg(unix)]
fn with_mode<T>(path: &Path, mode: u32, work: impl FnOnce() -> T) -> T {
    use std::os::unix::fs::PermissionsExt;
    let set = |mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    set(mode);
    let done = work();
    set(0o755);
    done
}

/// Without the right to write in the project `stop` ends the server all the same, and says what is
/// in the way; a start that finds the server running needs no lock to say so.
#[cfg(unix)]
#[test]
fn a_running_server_is_found_and_ended_in_a_project_that_cannot_be_written() {
    let cases = [
        (rel::CACHE, "its lock could not be taken"),
        (rel::DFW, "could not be removed"),
    ];
    for (server, route, record) in SERVERS {
        for (folder, why) in cases {
            let root = TestDir::new("stop-locked");
            let port = free_port();
            let start = || start_command(&root, server, port).status().unwrap();
            assert!(start().success());
            let (again, (code, _, stderr)) = with_mode(&root.join(folder), 0o555, || {
                (start(), cli(&root, &[server, sub::STOP]))
            });
            wait_gone(port, route);
            let running = status_of(port, route).is_some();
            cli(&root, &[server, sub::STOP]);
            assert!(!running, "{server} stopped");
            assert!(again.success(), "{server}: already running");
            assert_eq!(code, 1, "{stderr}");
            assert!(
                stderr.contains(&format!("{server} stopped, but ")) && stderr.contains(why),
                "{stderr}"
            );
            assert!(folder != rel::DFW || stderr.contains(record), "{stderr}");
        }
    }
}

/// A record whose id is another program's, while this project's server answers on its port: that
/// program is not ended, by `stop` nor by a review of another app.
#[cfg(unix)]
#[test]
fn the_process_of_another_program_is_never_ended() {
    for (server, route, record) in SERVERS {
        let root = TestDir::new("foreign-pid");
        let port = free_port();
        assert!(start_command(&root, server, port)
            .status()
            .unwrap()
            .success());
        let file = root.join(rel::join(rel::DFW, record));
        let ours = fs::read_to_string(&file).unwrap();
        let mut foreign = home::start(Command::new("sleep").arg("60"));
        let mut info: serde_json::Value = serde_json::from_str(&ours).unwrap();
        info["pid"] = foreign.id().into();
        let mut ended = Vec::new();
        let mut run = |args: &[&str]| {
            fs::write(&file, info.to_string()).unwrap();
            cli(&root, args);
            std::thread::sleep(Duration::from_millis(200));
            if foreign.try_wait().unwrap().is_some() {
                ended.push(args.join(" "));
            }
        };
        if server == command::REVIEW {
            let other = free_port().to_string();
            let app = "http://localhost:10";
            run(&[server, sub::START, "--port", &other, "--url", app]);
            cli(&root, &[server, sub::STOP]);
        }
        run(&[server, sub::STOP]);
        // Cleanup: the program, and the server by its own record.
        let _ = foreign.kill();
        let _ = foreign.wait();
        fs::write(&file, &ours).unwrap();
        cli(&root, &[server, sub::STOP]);
        wait_gone(port, route);
        assert_eq!(status_of(port, route), None, "{server}: its own record");
        assert_eq!(ended, Vec::<String>::new(), "the other program was ended");
    }
}

/// A linked `.dfw` gets no folder outside the project, and a file or a dead link where the cache
/// belongs is named.
#[cfg(unix)]
#[test]
fn a_start_says_what_is_in_the_way_of_its_lock() {
    use std::os::unix::fs::symlink;
    for (server, _, _) in SERVERS {
        let start = |root: &Path| {
            let port = free_port().to_string();
            let mut args = vec![server, sub::START, "--port", &port];
            if server == command::REVIEW {
                args.extend(["--url", "http://localhost:9"]);
            }
            let (code, _, stderr) = cli(root, &args);
            cli(root, &[server, sub::STOP]);
            (code, stderr)
        };
        let (linked, outside) = (TestDir::new("linked"), TestDir::new("outside"));
        symlink(&*outside, linked.join(rel::DFW)).unwrap();
        let (code, stderr) = start(&linked);
        assert_eq!(code, 1, "{stderr}");
        assert!(stderr.contains("leads outside the project"), "{stderr}");
        let made: Vec<_> = fs::read_dir(&*outside).unwrap().collect();
        assert!(made.is_empty(), "nothing is made outside: {made:?}");

        for dead_link in [false, true] {
            let root = TestDir::new("no-cache");
            fs::create_dir_all(root.join(rel::DFW)).unwrap();
            let cache = root.join(rel::CACHE);
            if dead_link {
                symlink(root.join("nowhere"), &cache).unwrap();
            } else {
                fs::write(&cache, "").unwrap();
            }
            let (code, stderr) = start(&root);
            assert_eq!(code, 1, "{stderr}");
            assert!(stderr.contains("dfw needs a folder there"), "{stderr}");
        }
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Until nothing answers the ping `path` on `port`, at most 5 s.
fn wait_gone(port: u16, path: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    while status_of(port, path).is_some() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// How `studio start` and `studio status` begin for a Studio of this project.
const RUNNING: &str = "studio running: ";

/// Stops the server of the command (`studio`, `review`) of each project when the test ends,
/// also when it fails.
struct StopOnDrop(&'static str, Vec<PathBuf>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        for root in &self.1 {
            cli(root, &[self.0, sub::STOP]);
        }
    }
}

/// A copy of a project (`cp -R`) carries the original's `.dfw/studio.json`: the copy does not
/// take the original's Studio for its own. status says not running, start starts a Studio for
/// the copy, stop leaves the original's Studio alone.
#[test]
fn a_copied_project_does_not_trust_the_copied_studio_json() {
    // Declared first, so dropped last: after the Studios are stopped.
    let dir = TestDir::new("studio-copy");
    let original = dir.join("original");
    fs::create_dir_all(original.join(rel::screen(SCREEN))).unwrap();
    let original = original.canonicalize().unwrap();
    fs::write(original.join(rel::screen(SCREEN_PAGE)), "<p>a</p>").unwrap();
    let port = free_port();
    // Each project starts on a port of its own: the next port up from the original's may be
    // the one another test was just given (tests run in parallel).
    let start = |root: &Path, port: u16| {
        let port = port.to_string();
        let args = [command::STUDIO, sub::START, "--port", &port];
        let (code, stdout, stderr) = cli(root, &args);
        assert_eq!(
            code,
            0,
            "{stdout}{stderr}{}",
            server_log(root, file::STUDIO_LOG)
        );
        stdout
    };
    let _stop_original = StopOnDrop(command::STUDIO, vec![original.clone()]);
    start(&original, port);
    let copy = dir.join("copy");
    copy_dir(&original, &copy);
    let copy = copy.canonicalize().unwrap();
    let _stop_copy = StopOnDrop(command::STUDIO, vec![copy.clone()]);
    assert!(copy.join(rel::join(rel::DFW, file::STUDIO)).exists());

    let (_, stdout, _) = cli(&copy, &[command::STUDIO, sub::STATUS]);
    assert_eq!(stdout.trim(), "studio not running");
    let stdout = start(&copy, free_port());
    assert!(stdout.starts_with(RUNNING), "{stdout}");
    assert!(
        !stdout.contains(&format!(":{port}/")),
        "the copy's Studio has its own port: {stdout}"
    );
    let (_, stdout, _) = cli(&copy, &[command::STUDIO, sub::START]);
    assert!(stdout.starts_with("studio already running: "), "{stdout}");

    let (code, _, _) = cli(&copy, &[command::STUDIO, sub::STOP]);
    assert_eq!(code, 0);
    assert_eq!(
        status_of(port, PING),
        Some(200),
        "the original's Studio still runs"
    );
    let (_, stdout, _) = cli(&original, &[command::STUDIO, sub::STATUS]);
    assert!(stdout.starts_with(RUNNING), "{stdout}");
    cli(&original, &[command::STUDIO, sub::STOP]);
    wait_gone(port, PING);
}

/// How `review start` and `review status` begin for a review proxy of this project.
const REVIEW_RUNNING: &str = "review running: ";

/// A copy of a project carries the original's `.dfw/review.json`, which names a live proxy of the
/// original: the copy does not reuse or report it. status says not running, start starts a proxy
/// for the copy, stop leaves the original's proxy alone.
#[test]
fn a_copied_project_does_not_trust_the_copied_review_json() {
    // Declared first, so dropped last: after the proxies are stopped.
    let dir = TestDir::new("review-copy");
    let original = dir.join("original");
    fs::create_dir_all(&original).unwrap();
    let original = original.canonicalize().unwrap();
    // The app is never reached: the proxy connects to it only for a page request.
    let app = format!("http://localhost:{}", free_port());
    let port = free_port();
    // Each project starts on a port of its own, as in the Studio test above.
    let start = |root: &Path, port: u16| {
        let port = port.to_string();
        let args = [
            command::REVIEW,
            sub::START,
            "--url",
            &app,
            "--port",
            &port,
            "--no-shots",
        ];
        let (code, stdout, stderr) = cli(root, &args);
        assert_eq!(
            code,
            0,
            "{stdout}{stderr}{}",
            server_log(root, file::REVIEW_LOG)
        );
        stdout
    };
    let _stop_original = StopOnDrop(command::REVIEW, vec![original.clone()]);
    start(&original, port);
    let copy = dir.join("copy");
    copy_dir(&original, &copy);
    let copy = copy.canonicalize().unwrap();
    let _stop_copy = StopOnDrop(command::REVIEW, vec![copy.clone()]);
    assert!(copy.join(rel::join(rel::DFW, file::REVIEW)).exists());

    let (_, stdout, _) = cli(&copy, &[command::REVIEW, sub::STATUS]);
    assert_eq!(stdout.trim(), "review not running");
    let stdout = start(&copy, free_port());
    assert!(stdout.starts_with(REVIEW_RUNNING), "{stdout}");
    assert!(
        !stdout.contains(&format!(":{port}/")),
        "the copy's proxy has its own port: {stdout}"
    );
    let stdout = start(&copy, free_port());
    assert!(stdout.starts_with("review already running: "), "{stdout}");

    let (code, _, _) = cli(&copy, &[command::REVIEW, sub::STOP]);
    assert_eq!(code, 0);
    assert_eq!(
        status_of(port, LIVE),
        Some(200),
        "the original's proxy still runs"
    );
    let (_, stdout, _) = cli(&original, &[command::REVIEW, sub::STATUS]);
    assert!(stdout.starts_with(REVIEW_RUNNING), "{stdout}");
    cli(&original, &[command::REVIEW, sub::STOP]);
    wait_gone(port, LIVE);
}
