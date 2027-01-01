//! Finding and starting the browser: find Chrome / Edge / Chromium, start it headless with a
//! throwaway profile, read its DevTools URL, clean up whatever happens; and the renderer on top of
//! it (`open_renderer`, `fonts_ready`, `browser_status`).
//!
//! Over 800 lines with its tests: a third of the file is the fake browser and the cases that run
//! against it.
//!
//! Cleanup (`process-and-io.md` P5). Every exit dfw makes itself ends the browser and removes
//! its profile: `Browser::close`, `Drop`, and the cleanup of a failed start. When dfw is killed
//! instead, POSIX systems have the `sh` watchdog of [`guard_process`]. Windows has none today:
//! the browser is started with `--remote-debugging-port=0`, so it does not notice that dfw is
//! gone, and a child process outlives its parent there. A dfw that is killed (Task Manager,
//! `taskkill /F`, the MCP tool timeout, a crash that skips `Drop`; `panic = "abort"` in release
//! builds) leaves a headless browser running with its `dfw-browser-*` profile in `%TEMP%`
//! until the user ends it; nothing removes old profiles later. A Job Object that kills its
//! processes when dfw ends needs FFI (unsafe or a new crate, both refused). A std-only
//! watchdog would work the same way as on POSIX: a helper process, for example
//! `powershell -NoProfile -Command` reading its stdin to the end and then running
//! `Stop-Process -Id <pid> -Force` and `Remove-Item -Recurse -Force <profile>`, holding a pipe
//! whose write end only dfw has (Windows closes it when dfw ends, for any reason). It is not
//! built: it costs a PowerShell start (hundreds of milliseconds) per launch and has no test
//! on the Windows runner yet.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cdp::{lock, method, Connection, Context, ContextOptions, Page};
use crate::core::error::DfwError;
use crate::core::paths::{env_nonempty, global_dir};
use crate::core::platform::{system_libc, Libc};
use crate::core::process;
use crate::core::util::make_temp_dir;

/* ---------------------------------------------------------------- finding a browser */

/// A browser dfw can drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundBrowser {
    pub path: PathBuf,
    /// "env" (`DFW_BROWSER` / `CHROME_PATH`), "downloaded" (`dfw setup --browser`) or "system".
    pub source: &'static str,
    /// Known for the downloaded one only.
    pub version: Option<String>,
}

/// The keys of the status of a tool dfw installs (`dfw setup`, `dfw doctor`):
/// `{ installed, path, source, version }`, or `{ installed, detail }` when it is missing.
pub mod status {
    pub const INSTALLED: &str = "installed";
    pub const PATH: &str = "path";
    /// Where it came from (`downloaded`).
    pub const SOURCE: &str = "source";
    pub const VERSION: &str = "version";
    /// Why it is missing.
    pub const DETAIL: &str = "detail";
}

/// The keys of `current.json` in the browser folder: `{ version, platform, path }` of the
/// headless shell `dfw setup --browser` downloaded.
pub(crate) mod current {
    pub const VERSION: &str = "version";
    /// Chrome for Testing's name of the platform.
    pub const PLATFORM: &str = "platform";
    /// The executable.
    pub const PATH: &str = "path";
}

/// Where `dfw setup --browser` keeps the headless shell.
pub(crate) fn browser_dir() -> PathBuf {
    global_dir().join("browser")
}

/// The headless shell downloaded by "dfw setup --browser", if any.
fn downloaded_browser() -> Option<FoundBrowser> {
    let text = fs::read_to_string(browser_dir().join("current.json")).ok()?;
    let cur: Value = serde_json::from_str(&text).ok()?;
    let path = PathBuf::from(cur.get(current::PATH)?.as_str().filter(|p| !p.is_empty())?);
    path.exists().then(|| FoundBrowser {
        path,
        source: "downloaded",
        version: cur
            .get(current::VERSION)
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn system_candidates() -> Vec<PathBuf> {
    let home = env::home_dir().unwrap_or_default();
    if cfg!(target_os = "macos") {
        let apps = [
            "Google Chrome",
            "Google Chrome Beta",
            "Google Chrome Dev",
            "Google Chrome Canary",
            "Chromium",
            "Microsoft Edge",
            "Brave Browser",
        ];
        return apps
            .iter()
            .flat_map(|a| {
                let rel = format!("Applications/{a}.app/Contents/MacOS/{a}");
                [Path::new("/").join(&rel), home.join(&rel)]
            })
            .collect();
    }
    if cfg!(windows) {
        let roots = ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"];
        let rels = [
            "Google\\Chrome\\Application\\chrome.exe",
            "Microsoft\\Edge\\Application\\msedge.exe",
            "Chromium\\Application\\chrome.exe",
            "BraveSoftware\\Brave-Browser\\Application\\brave.exe",
        ];
        return roots
            .iter()
            .filter_map(|r| env_nonempty(r))
            .flat_map(|r| rels.iter().map(move |x| Path::new(&r).join(x)))
            .collect();
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
    ];
    let mut dirs: Vec<PathBuf> =
        env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    dirs.extend(
        [
            "/usr/bin",
            "/usr/local/bin",
            "/snap/bin",
            "/opt/google/chrome",
        ]
        .map(PathBuf::from),
    );
    names
        .iter()
        .flat_map(|n| dirs.iter().map(move |d| d.join(n)))
        .collect()
}

/// First usable browser: `$DFW_BROWSER` (or `$CHROME_PATH`), then the downloaded headless shell,
/// then an installed browser.
pub fn find_browser() -> Option<FoundBrowser> {
    find_browser_on(system_libc())
}

/// [`find_browser`] on a system with this C library.
pub(crate) fn find_browser_on(libc: Libc) -> Option<FoundBrowser> {
    let from_env = env_nonempty("DFW_BROWSER").or_else(|| env_nonempty("CHROME_PATH"));
    pick_browser(
        from_env.map(PathBuf::from),
        downloaded_browser,
        || system_candidates().into_iter().find(|p| p.is_file()),
        libc,
    )
}

/// [`find_browser`] with its sources given. The downloaded shell is a glibc build: on a system
/// without glibc it is skipped (it cannot start), so a system Chromium is found instead.
fn pick_browser(
    from_env: Option<PathBuf>,
    downloaded: impl FnOnce() -> Option<FoundBrowser>,
    installed: impl FnOnce() -> Option<PathBuf>,
    libc: Libc,
) -> Option<FoundBrowser> {
    if let Some(path) = from_env.filter(|p| p.exists()) {
        return Some(FoundBrowser {
            path,
            source: "env",
            version: None,
        });
    }
    libc.runs_glibc_programs()
        .then(downloaded)
        .flatten()
        .or_else(|| {
            installed().map(|path| FoundBrowser {
                path,
                source: "system",
                version: None,
            })
        })
}

/// Which browser dfw would use, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserStatus {
    Installed(FoundBrowser),
    Missing { detail: String },
}

impl BrowserStatus {
    /// `status.installed`.
    pub fn installed(&self) -> bool {
        matches!(self, BrowserStatus::Installed(_))
    }
}

/// The next step on a Linux system without glibc, where the headless Chrome dfw downloads (a glibc
/// build) cannot start. Every message about a missing browser uses it there.
pub const NO_GLIBC_NEXT_STEP: &str = "this Linux has no glibc, which dfw's downloaded headless Chrome needs: install the system Chromium (apk add chromium on Alpine) or set DFW_BROWSER=/path/to/chromium";
/// The same when dfw could not read which C library the system has.
pub const UNKNOWN_LIBC_NEXT_STEP: &str = "dfw could not tell whether this Linux has glibc, which dfw's downloaded headless Chrome needs: install the system Chromium (apk add chromium on Alpine) or set DFW_BROWSER=/path/to/chromium";

/// What to do when no browser is found on a system with this C library.
pub fn browser_next_step(libc: Libc) -> &'static str {
    match libc {
        Libc::Glibc | Libc::NotLinux => "dfw setup --browser",
        Libc::Musl => NO_GLIBC_NEXT_STEP,
        Libc::Unknown => UNKNOWN_LIBC_NEXT_STEP,
    }
}

/// The refusal of a command that renders and found no browser: `<command> renders in
/// Chrome/Edge/Chromium: none found (<next step>).`
pub fn needs_a_browser(command: &str, libc: Libc) -> String {
    format!(
        "{command} renders in Chrome/Edge/Chromium: none found ({}).",
        browser_next_step(libc)
    )
}

/// Whether a browser for renders is available, and which.
pub fn browser_status() -> BrowserStatus {
    let libc = system_libc();
    match find_browser_on(libc) {
        Some(b) => BrowserStatus::Installed(b),
        None => BrowserStatus::Missing {
            detail: missing_detail(libc),
        },
    }
}

/// Why no browser is ready, with the next step for this system's C library.
fn missing_detail(libc: Libc) -> String {
    if libc.runs_glibc_programs() {
        "no Chrome, Edge or Chromium found (dfw setup --browser downloads a headless one)".into()
    } else {
        format!(
            "no Chrome, Edge or Chromium found ({})",
            browser_next_step(libc)
        )
    }
}

/// The error of a render that found no browser, with the next step for this system.
fn no_browser_error(libc: Libc) -> DfwError {
    if libc.runs_glibc_programs() {
        DfwError::new("No Chrome, Edge or Chromium found. Install one, set DFW_BROWSER=/path/to/chrome, or run: dfw setup --browser")
    } else {
        DfwError::new(format!(
            "No Chrome, Edge or Chromium found: {}.",
            browser_next_step(libc)
        ))
    }
}

/* ---------------------------------------------------------------- launch */

const BROWSER_ARGS: [&str; 25] = [
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-sync",
    "--disable-features=Translate,MediaRouter,OptimizationHints,DialMediaRouteProvider,CalculateNativeWinOcclusion,InterestFeedContentSuggestions",
    // Renders run in parallel tabs: none of them is "in the background".
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-ipc-flooding-protection",
    "--disable-hang-monitor",
    "--disable-breakpad",
    "--disable-client-side-phishing-detection",
    "--disable-popup-blocking",
    "--no-service-autorun",
    // A throwaway profile must never touch the user's keychain / password store.
    "--use-mock-keychain",
    "--password-store=basic",
    "--mute-audio",
    // An animated GIF, PNG, WebP or SVG file shows its first frame, also as a background: what is
    // pictured must not depend on the moment (Blink's `ImageAnimationPolicy::kNoAnimation`).
    "--blink-settings=imageAnimationPolicy=2",
    "--hide-scrollbars",
    "--force-color-profile=srgb",
    "--allow-file-access-from-files",
    "about:blank",
];

/// Options of [`launch_with`].
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// How long the browser may take to start and accept the connection (default 20 s).
    pub timeout_ms: Option<u64>,
    /// Per-command timeout of the connection (default 120 s).
    pub command_timeout_ms: Option<u64>,
    /// Start this executable instead of the one [`find_browser`] picks.
    pub browser: Option<PathBuf>,
    /// Parent of the temporary profile (default: the system temporary directory).
    pub temp_dir: Option<PathBuf>,
    /// Extra environment variables for the browser process.
    pub env: Vec<(String, String)>,
}

/// A running headless browser (`class Browser`). Closing it (or dropping it) ends the process
/// and removes its profile.
pub struct Browser {
    proc: Mutex<Child>,
    conn: Arc<Connection>,
    data_dir: PathBuf,
    guard: Mutex<Option<Guard>>,
    closed: AtomicBool,
}

impl Browser {
    /// A new browser context: its own cookies, cache and pages.
    pub fn new_context(&self, opts: ContextOptions) -> Result<Context, DfwError> {
        Context::create(&self.conn, opts)
    }

    /// Whether the browser is ended and its profile removed if this process dies first.
    #[cfg(all(test, unix))]
    pub fn guarded(&self) -> bool {
        lock(&self.guard).is_some()
    }

    /// End the browser, remove its profile, drop the guard. Safe to call twice.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // Read first: a browser that ends in the normal way removes the link before the folder.
        let mut socket = socket_folder(&self.data_dir);
        {
            let mut proc = lock(&self.proc);
            if matches!(proc.try_wait(), Ok(None)) {
                // Browser.close often gets no reply (the socket dies first): wait for the
                // process instead.
                let (tx, _) = mpsc::channel();
                let _ = self.conn.post(method::BROWSER_CLOSE, json!({}), None, tx);
                if !exited_within(&mut proc, 1500) {
                    process::end_group(&proc);
                    let _ = proc.kill();
                    exited_within(&mut proc, 1500);
                }
            }
            // A helper process of Chrome (the network service) can outlive it by seconds on a busy
            // machine, and write a profile again that was removed.
            process::end_rest_of_group(&proc);
        }
        self.conn.close();
        socket = socket.or_else(|| socket_folder(&self.data_dir));
        // Before the profile: the watchdog finds it only by the link in there.
        if let Some(dir) = socket {
            remove_socket_folder(&dir);
        }
        // Our own temporary profile directory (created by make_temp_dir below).
        remove_dir(&self.data_dir);
        if let Some(guard) = lock(&self.guard).take() {
            guard.disarm();
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.close();
    }
}

fn exited_within(proc: &mut Child, ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(ms);
    loop {
        match proc.try_wait() {
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => return false,
            _ => return true,
        }
    }
}

/// Remove a profile folder, with a few retries: the browser's helpers may still be writing for a
/// moment after it ended.
fn remove_dir(dir: &Path) {
    for _ in 0..4 {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                thread::sleep(Duration::from_millis(100))
            }
            _ => return,
        }
    }
}

/// The names Chrome gives the socket of its single instance and the cookie beside it, in the
/// profile (links) and in the folder [`socket_folder`] finds.
#[cfg(unix)]
const SOCKET: &str = "SingletonSocket";
#[cfg(unix)]
const COOKIE: &str = "SingletonCookie";

/// The folder Chrome made for its socket (`com.google.Chrome.4dyjeT`): it stays when Chrome is ended
/// before it cleaned up. It lies in the temporary folder, on macOS in the system's whatever `TMPDIR`
/// says, where the user's own Chrome has one too: so only the link in the profile dfw made names it,
/// and only a folder of that form and of the same user is taken. A browser ended after it made the
/// folder and before it wrote the link (the start failed) leaves an empty folder that nothing tells
/// apart, so that one stays.
#[cfg(unix)]
fn socket_folder(profile: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let target = fs::read_link(profile.join(SOCKET)).ok()?;
    let dir = target.parent()?;
    let (rest, random) = dir.file_name()?.to_str()?.rsplit_once('.')?;
    let form = rest.trim_start_matches('.').contains('.')
        && random.len() == 6
        && random.bytes().all(|b| b.is_ascii_alphanumeric());
    let real = fs::symlink_metadata(dir).ok()?;
    let ours = real.is_dir() && real.uid() == fs::symlink_metadata(profile).ok()?.uid();
    (target.is_absolute() && target.ends_with(SOCKET) && form && ours).then(|| dir.to_path_buf())
}

/// Chrome names its single instance in another way there.
#[cfg(not(unix))]
fn socket_folder(_profile: &Path) -> Option<PathBuf> {
    None
}

/// Removes what [`socket_folder`] found, when it holds nothing but the socket and the cookie.
#[cfg(unix)]
fn remove_socket_folder(dir: &Path) {
    let known = |e: io::Result<fs::DirEntry>| {
        e.is_ok_and(|e| [SOCKET, COOKIE].iter().any(|name| e.file_name() == *name))
    };
    if fs::read_dir(dir).is_ok_and(|mut list| list.all(known)) {
        for name in [SOCKET, COOKIE] {
            let _ = fs::remove_file(dir.join(name));
        }
        let _ = fs::remove_dir(dir);
    }
}

#[cfg(not(unix))]
fn remove_socket_folder(_dir: &Path) {}

/// Ends the browser and removes its profile when this process ends without `Browser::close` (crash,
/// kill, SIGTERM from "dfw studio stop" or the MCP tool timeout).
///
/// The standard library has no signal handlers, so a small `sh` watchdog holds the read end of a
/// pipe whose write end only this process has. When this process ends, for any reason, the pipe
/// closes and the watchdog cleans up. That also covers SIGKILL.
struct Guard {
    watchdog: Child,
}

// $1 = browser pid, which leads its process group ([`process::lead_group`]), $2 = profile directory.
// Signals of the terminal's process group must not end the watchdog before it has done its work.
// The last part is [`socket_folder`] and [`remove_socket_folder`].
#[cfg(unix)]
const WATCHDOG: &str = r#"trap '' INT HUP TERM
read -r _
s=$(readlink "$2/SingletonSocket")
kill "$1" 2>/dev/null
n=0
while kill -0 "$1" 2>/dev/null && [ "$n" -lt 30 ]; do sleep 0.1; n=$((n+1)); done
kill -9 "$1" 2>/dev/null
n=0
while kill -KILL "-$1" 2>/dev/null && [ "$n" -lt 40 ]; do sleep 0.025; n=$((n+1)); done
[ -n "$s" ] || s=$(readlink "$2/SingletonSocket")
rm -rf "$2"
d=${s%/SingletonSocket}
[ "$d" != "$s" ] && [ -d "$d" ] && [ ! -L "$d" ] && [ -O "$d" ] || exit 0
case $d in [!/]*) exit 0;; esac
case ${d##*/} in *[!.]*.*.[[:alnum:]][[:alnum:]][[:alnum:]][[:alnum:]][[:alnum:]][[:alnum:]]) ;; *) exit 0;; esac
for f in "$d"/* "$d"/.[!.]* "$d"/..?*; do
  case ${f##*/} in SingletonSocket|SingletonCookie|'*'|'.[!.]*'|'..?*') ;; *) exit 0;; esac
done
rm -f "$d/SingletonSocket" "$d/SingletonCookie"
rmdir "$d" 2>/dev/null
exit 0"#;

#[cfg(unix)]
fn guard_process(pid: u32, data_dir: &Path) -> Option<Guard> {
    // A long-lived watchdog that outlives this call: not a run-and-wait for core::process.
    #[allow(
        clippy::disallowed_methods,
        reason = "long-lived watchdog child whose lifetime the guard manages"
    )]
    let mut watchdog = Command::new("/bin/sh");
    // Whoever ends the process group of dfw (Ctrl-C, a time-out) does not reach the browser, so not
    // the watchdog either: it is the only one that ends the browser then.
    process::lead_group(&mut watchdog);
    watchdog
        .args(["-c", WATCHDOG, "dfw-browser-guard"])
        .arg(pid.to_string())
        .arg(data_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
        .map(|watchdog| Guard { watchdog })
}

/// No watchdog off POSIX: `Browser::close` and `Drop` cover every exit dfw makes itself; a
/// killed dfw leaves the browser and its profile behind (see the module comment).
#[cfg(not(unix))]
fn guard_process(_pid: u32, _data_dir: &Path) -> Option<Guard> {
    None
}

impl Guard {
    /// The undo: the browser was closed in the normal way. The watchdog is killed before its
    /// pipe closes, so it never acts on a process id that may belong to someone else by now.
    fn disarm(mut self) {
        let _ = self.watchdog.kill();
        let _ = self.watchdog.wait();
    }
}

/// Start a headless browser and connect to it.
pub fn launch_with(opts: &LaunchOptions) -> Result<Browser, DfwError> {
    let exe = match &opts.browser {
        Some(path) => path.clone(),
        None => {
            let libc = system_libc();
            find_browser_on(libc)
                .map(|b| b.path)
                .ok_or_else(|| no_browser_error(libc))?
        }
    };
    let timeout_ms = opts.timeout_ms.unwrap_or(20_000);
    let base = opts.temp_dir.clone().unwrap_or_else(env::temp_dir);
    let data_dir = make_temp_dir(&base, "dfw-browser-")?;
    // The browser runs for the whole session and is killed by its guard: not a run-and-wait.
    #[allow(
        clippy::disallowed_methods,
        reason = "long-lived browser child; its guard and close() end it"
    )]
    let mut command = Command::new(&exe);
    command
        .args(["--headless", "--remote-debugging-port=0"])
        .arg(format!("--user-data-dir={}", data_dir.display()))
        .args(&BROWSER_ARGS[..BROWSER_ARGS.len() - 1]);
    if is_linux_root() {
        command.arg("--no-sandbox");
    }
    command
        .arg(BROWSER_ARGS[BROWSER_ARGS.len() - 1])
        .envs(opts.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    process::lead_group(&mut command);
    let mut proc = match command.spawn() {
        Ok(proc) => proc,
        Err(e) => {
            remove_dir(&data_dir);
            return Err(DfwError::internal(format!(
                "cannot start {}: {e}",
                exe.display()
            )));
        }
    };
    let guard = guard_process(proc.id(), &data_dir);
    let connected = startup_url(&mut proc, timeout_ms, &exe)
        .and_then(|url| Connection::connect(&url, timeout_ms, opts.command_timeout_ms));
    match connected {
        Ok(conn) => Ok(Browser {
            proc: Mutex::new(proc),
            conn: Arc::new(conn),
            data_dir,
            guard: Mutex::new(guard),
            closed: AtomicBool::new(false),
        }),
        Err(e) => {
            // Never leave a browser or its temporary profile behind when the start fails.
            let mut socket = socket_folder(&data_dir);
            process::end_group(&proc);
            let _ = proc.kill();
            let _ = proc.wait();
            process::end_rest_of_group(&proc);
            // It can have written the link in between.
            socket = socket.or_else(|| socket_folder(&data_dir));
            if let Some(dir) = socket {
                remove_socket_folder(&dir);
            }
            remove_dir(&data_dir);
            if let Some(guard) = guard {
                guard.disarm();
            }
            Err(e)
        }
    }
}

/// Chrome refuses to run as root with its sandbox on (containers, CI).
fn is_linux_root() -> bool {
    #[cfg(target_os = "linux")]
    {
        // /proc/self belongs to the effective user of this process.
        use std::os::unix::fs::MetadataExt;
        fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0)
    }
    #[cfg(not(target_os = "linux"))]
    false
}

enum Startup {
    Ready(String),
    /// stderr closed before the URL appeared; what was printed until then.
    Ended(String),
}

/// The `ws://` URL of "DevTools listening on ...", once the whole line is there.
fn devtools_url(buf: &str) -> Option<String> {
    const MARK: &str = "DevTools listening on ";
    let rest = &buf[buf.find("DevTools listening on ws://")? + MARK.len()..];
    rest.find(char::is_whitespace)
        .map(|end| rest[..end].to_string())
}

fn watch_stderr(mut stderr: ChildStderr) -> Receiver<Startup> {
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("dfw-browser-stderr".into())
        .spawn(move || {
            let mut buf = String::new();
            let mut chunk = [0u8; 4096];
            let mut ready = false;
            loop {
                match stderr.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    // Keep draining after the URL so the browser never blocks on a full pipe.
                    Ok(_) if ready => {}
                    Ok(n) => {
                        buf.push_str(&String::from_utf8_lossy(&chunk[..n]));
                        if let Some(url) = devtools_url(&buf) {
                            ready = true;
                            let _ = tx.send(Startup::Ready(url));
                        }
                    }
                }
            }
            if !ready {
                let _ = tx.send(Startup::Ended(buf));
            }
        });
    // Without the thread the sender is dropped and the caller reports the start as timed out.
    drop(spawned);
    rx
}

/// Wait for the browser to print its DevTools URL.
fn startup_url(proc: &mut Child, timeout_ms: u64, exe: &Path) -> Result<String, DfwError> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let late = || {
        DfwError::internal(format!(
            "browser did not start within {timeout_ms} ms ({})",
            exe.display()
        ))
    };
    let Some(stderr) = proc.stderr.take() else {
        return Err(late());
    };
    match watch_stderr(stderr).recv_timeout(Duration::from_millis(timeout_ms)) {
        Ok(Startup::Ready(url)) => Ok(url),
        Ok(Startup::Ended(printed)) => loop {
            match proc.try_wait() {
                Ok(Some(status)) => return Err(exited_early(status, &printed)),
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                _ => return Err(late()),
            }
        },
        Err(_) => Err(late()),
    }
}

fn exited_early(status: ExitStatus, printed: &str) -> DfwError {
    let code = status
        .code()
        .map_or_else(|| "null".to_string(), |c| c.to_string());
    let lines: Vec<&str> = printed.trim().split('\n').collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" ");
    DfwError::internal(format!(
        "browser exited ({code}) before it was ready: {tail}"
    ))
}

/* ---------------------------------------------------------------- renderer */

/// A browser plus one shared context per device scale (shared memory cache, cached fonts).
pub struct Renderer {
    browser: Browser,
    ctxs: Mutex<HashMap<u64, Arc<Context>>>,
}

impl Renderer {
    /// `r.page({ width, height, scale })`: a new blank page with that viewport.
    pub fn page(&self, width: u32, height: u32, scale: f64) -> Result<Page, DfwError> {
        let ctx = {
            // Held while the context is created, so parallel callers share it.
            let mut ctxs = lock(&self.ctxs);
            match ctxs.get(&scale.to_bits()) {
                Some(ctx) => Arc::clone(ctx),
                None => {
                    let ctx = Arc::new(self.browser.new_context(ContextOptions {
                        device_scale_factor: scale,
                        ..ContextOptions::default()
                    })?);
                    ctxs.insert(scale.to_bits(), Arc::clone(&ctx));
                    ctx
                }
            }
        };
        let mut page = ctx.new_page()?;
        page.set_viewport_size(width, height)?;
        Ok(page)
    }

    /// A context with cookies and a storage of its own, which no other page sees.
    pub fn context_apart(&self, scale: f64) -> Result<Context, DfwError> {
        self.browser.new_context(ContextOptions {
            device_scale_factor: scale,
            ..ContextOptions::default()
        })
    }

    /// `r.close()`: close the browser.
    pub fn close(&self) {
        self.browser.close();
    }
}

/// Start a browser for a batch of renders.
pub fn open_renderer() -> Result<Renderer, DfwError> {
    open_renderer_with(&LaunchOptions::default())
}

/// [`open_renderer`] with launch options.
pub fn open_renderer_with(opts: &LaunchOptions) -> Result<Renderer, DfwError> {
    Ok(Renderer {
        browser: launch_with(opts)?,
        ctxs: Mutex::new(HashMap::new()),
    })
}

/// Wait until web fonts are in (bounded: a missing font must not stall a check). Callers wait 3000
/// ms unless they have a reason.
pub fn fonts_ready(page: &Page, ms: u64) -> Result<(), DfwError> {
    const READY: &str = "(t) => Promise.race([document.fonts ? document.fonts.ready.then(() => true) : true, new Promise((r) => setTimeout(r, t))])";
    page.evaluate(READY, Some(&json!(ms))).map(|_| ())
}

/// Wait until the pictures of the page can be painted (bounded, like the fonts): one that is loaded
/// but not decoded yet is an empty place in a screenshot. A broken picture is not waited for.
pub fn images_ready(page: &Page, ms: u64) -> Result<(), DfwError> {
    const READY: &str = "(t) => Promise.race([Promise.allSettled([...document.images].filter((i) => i.complete && i.getClientRects().length).map((i) => i.decode())).then(() => true), new Promise((r) => setTimeout(r, t))])";
    page.evaluate(READY, Some(&json!(ms))).map(|_| ())
}

#[cfg(test)]
mod libc_tests {
    use super::*;

    fn shell() -> FoundBrowser {
        FoundBrowser {
            path: PathBuf::from("/home/u/.config/dfw/browser/1/chrome-headless-shell"),
            source: "downloaded",
            version: Some("1".into()),
        }
    }

    /// The browser a system package installs.
    const SYSTEM_CHROMIUM: &str = "/usr/bin/chromium";
    /// The next step on a system with glibc.
    const SETUP: &str = "dfw setup --browser";

    #[test]
    fn a_downloaded_glibc_shell_is_skipped_on_a_system_without_glibc() {
        let system = || Some(PathBuf::from(SYSTEM_CHROMIUM));
        for libc in [Libc::Glibc, Libc::NotLinux] {
            let b = pick_browser(None, || Some(shell()), system, libc).unwrap();
            assert_eq!(b.source, "downloaded", "{libc:?}");
        }
        for libc in [Libc::Musl, Libc::Unknown] {
            let b = pick_browser(None, || Some(shell()), system, libc).unwrap();
            assert_eq!(
                (b.source, b.path),
                ("system", PathBuf::from("/usr/bin/chromium"))
            );
            assert_eq!(pick_browser(None, || Some(shell()), || None, libc), None);
        }
        // DFW_BROWSER wins everywhere.
        let me = std::env::current_exe().unwrap();
        let b = pick_browser(Some(me.clone()), || Some(shell()), system, Libc::Musl).unwrap();
        assert_eq!((b.source, b.path), ("env", me));
    }

    #[test]
    fn a_missing_browser_names_the_next_step_for_this_system() {
        let glibc = missing_detail(Libc::Glibc);
        assert!(glibc.contains(SETUP), "{glibc}");
        assert!(no_browser_error(Libc::Glibc).message().contains(SETUP));
        assert_eq!(browser_next_step(Libc::Musl), NO_GLIBC_NEXT_STEP);
        assert_eq!(browser_next_step(Libc::Glibc), SETUP);
        assert_eq!(browser_next_step(Libc::NotLinux), SETUP);
        // The texts `dfw tokens extract` and `dfw penpot export` refuse with.
        /// One of the commands that render.
        const TOKENS_EXTRACT: &str = "dfw tokens extract";
        for command in [TOKENS_EXTRACT, "dfw penpot export"] {
            assert_eq!(
                needs_a_browser(command, Libc::Glibc),
                format!("{command} renders in Chrome/Edge/Chromium: none found ({SETUP}).")
            );
            let musl = needs_a_browser(command, Libc::Musl);
            assert!(
                musl.starts_with(command) && musl.contains(NO_GLIBC_NEXT_STEP),
                "{musl}"
            );
        }
        assert_eq!(browser_next_step(Libc::Unknown), UNKNOWN_LIBC_NEXT_STEP);
        for (libc, step, says) in [
            (Libc::Musl, NO_GLIBC_NEXT_STEP, "this Linux has no glibc"),
            (
                Libc::Unknown,
                UNKNOWN_LIBC_NEXT_STEP,
                "dfw could not tell whether this Linux has glibc",
            ),
        ] {
            for text in [
                missing_detail(libc),
                no_browser_error(libc).message().to_string(),
                needs_a_browser(TOKENS_EXTRACT, libc),
            ] {
                assert!(text.contains(step) && text.contains(says), "{text}");
                assert!(text.contains("apk add chromium") && text.contains("DFW_BROWSER"));
                assert!(!text.contains(SETUP), "{text}");
            }
        }
    }
}

// clippy's allow-unwrap-in-tests looks for a plain cfg(test).
#[cfg(test)]
#[cfg(unix)]
mod tests {
    //! Against a fake browser: a shell script that prints the DevTools line and a WebSocket server
    //! in the test that speaks just enough of the protocol. It never answers Page.navigate or
    //! Runtime.evaluate, like a dev server that stalls or a page stuck in a loop. No Chrome needed.
    use super::*;
    use crate::browser::cdp::{ShotOptions, METHOD};
    use crate::core::test_dir::program;
    use crate::core::util::test_dir;
    use std::net::{TcpListener, TcpStream};
    use tungstenite::Message;

    const FAKE: &str = r#"#!/bin/sh
echo $$ > "$DFW_FAKE_BROWSER_PID"
[ "$DFW_FAKE_BROWSER_MODE" = exit ] && exit 3
# A helper process that does not notice the end of the browser and writes its profile again.
for arg; do case "$arg" in --user-data-dir=*) profile=${arg#*=};; esac; done
case "$DFW_FAKE_BROWSER_MODE" in helper|badws)
  # The folder of Chrome's socket, which stays when Chrome is ended.
  socket=${profile%/*}/com.google.Chrome.4dyjeT
  mkdir "$socket"
  : > "$socket/SingletonSocket"
  ln -s 1 "$socket/SingletonCookie"
  ln -s "$socket/SingletonSocket" "$profile/SingletonSocket"
  while :; do mkdir -p "$profile/Default"; sleep 0.02; done &
  echo $! > "$DFW_FAKE_BROWSER_PID.helper";;
esac
echo "DevTools listening on ws://127.0.0.1:$DFW_FAKE_BROWSER_PORT/devtools/browser/x" >&2
exec sleep 300
"#;

    /// The mode with a helper process, and the ending of the file with its process id.
    const HELPER: &str = "helper";

    struct Fake {
        _dir: crate::core::test_dir::TestDir,
        tmp: PathBuf,
        pid_file: PathBuf,
        opts: LaunchOptions,
    }

    impl Fake {
        /// The helper process ends with the browser, and the profile it wrote does not come back.
        fn assert_nothing_left(&self, how: &str) {
            let pid = fs::read_to_string(self.pid_file.with_extension(HELPER)).unwrap();
            let ended = until(|| !alive(pid.trim()));
            let _ = Command::new("kill")
                .arg(pid.trim())
                .stderr(Stdio::null())
                .status();
            assert!(ended, "a helper outlives the browser after {how}");
            assert_eq!(leftovers(&self.tmp), Vec::<String>::new(), "after {how}");
        }

        fn pid(&self) -> String {
            fs::read_to_string(&self.pid_file)
                .unwrap()
                .trim()
                .to_string()
        }
    }

    /// Whether the process runs. One that was killed and that nobody waits for (a container without
    /// an init) does not.
    fn alive(pid: &str) -> bool {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if stat.contains(") Z ") {
            return false;
        }
        Command::new("kill")
            .args(["-0", pid])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn until(mut done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }
        done()
    }

    fn serve(stream: TcpStream, pid_file: PathBuf) {
        let Ok(mut ws) = tungstenite::accept(stream) else {
            return;
        };
        while let Ok(message) = ws.read() {
            let Message::Text(text) = message else {
                continue;
            };
            let m: Value = serde_json::from_str(text.as_str()).unwrap();
            let result = match m[METHOD].as_str().unwrap() {
                method::PAGE_NAVIGATE | method::RUNTIME_EVALUATE => continue,
                method::BROWSER_CLOSE => {
                    let pid = fs::read_to_string(&pid_file).unwrap();
                    let _ = Command::new("kill").arg(pid.trim()).status();
                    continue;
                }
                method::TARGET_CREATE_BROWSER_CONTEXT => json!({ "browserContextId": "c1" }),
                method::TARGET_CREATE_TARGET => json!({ "targetId": "t1" }),
                method::TARGET_ATTACH_TO_TARGET => json!({ "sessionId": "s1" }),
                _ => json!({}),
            };
            let reply = json!({ "id": m["id"], "result": result }).to_string();
            if ws.send(Message::text(reply)).is_err() {
                return;
            }
        }
    }

    /// The fake browser as `LaunchOptions`, with an empty temp dir (so leftovers are visible).
    fn fake(mode: &str) -> Fake {
        let dir = test_dir("cdp");
        let exe = dir.join("fake-browser.sh");
        program(&exe, FAKE);
        let tmp = dir.join("tmp");
        fs::create_dir(&tmp).unwrap();
        let pid_file = dir.join("pid");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = if mode == "badws" {
            1
        } else {
            listener.local_addr().unwrap().port()
        };
        let for_server = pid_file.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let pid_file = for_server.clone();
                thread::spawn(move || serve(stream, pid_file));
            }
        });
        let env = [
            ("DFW_FAKE_BROWSER_MODE", mode.to_string()),
            ("DFW_FAKE_BROWSER_PID", pid_file.display().to_string()),
            ("DFW_FAKE_BROWSER_PORT", port.to_string()),
        ];
        Fake {
            opts: LaunchOptions {
                browser: Some(exe),
                temp_dir: Some(tmp.clone()),
                env: env.map(|(k, v)| (k.to_string(), v)).to_vec(),
                ..LaunchOptions::default()
            },
            tmp,
            pid_file,
            _dir: dir,
        }
    }

    fn new_page(browser: &Browser) -> Page {
        let ctx = browser
            .new_context(ContextOptions {
                cache_fonts: false,
                ..ContextOptions::default()
            })
            .unwrap();
        ctx.new_page().unwrap()
    }

    fn leftovers(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    /// cdp: a navigation that never answers is a caught timeout, not an unhandled rejection
    #[test]
    fn navigation_that_never_answers_is_a_timeout() {
        let f = fake("ok");
        let browser = launch_with(&f.opts).unwrap();
        assert!(
            browser.guarded(),
            "the browser is killed if this process ends first"
        );
        assert_eq!(leftovers(&f.tmp).len(), 1, "one temporary profile");
        let page = new_page(&browser);
        let t0 = Instant::now();
        let err = page.goto("http://127.0.0.1:9/slow", 200).unwrap_err();
        assert_eq!(
            err.message(),
            "timeout 200ms waiting for Page.loadEventFired"
        );
        assert!(
            t0.elapsed() < Duration::from_millis(2000),
            "goto returns at its timeout, not when Page.navigate answers"
        );
        browser.close();
        assert!(!browser.guarded(), "guard removed on close");
        assert!(until(|| !alive(&f.pid())), "browser process gone");
        assert_eq!(
            leftovers(&f.tmp),
            Vec::<String>::new(),
            "temporary profile removed"
        );
    }

    /// cdp: a command the browser never answers fails after the command timeout
    #[test]
    fn command_without_a_reply_fails_after_the_command_timeout() {
        let f = fake("ok");
        let browser = launch_with(&LaunchOptions {
            command_timeout_ms: Some(200),
            ..f.opts.clone()
        })
        .unwrap();
        let page = new_page(&browser);
        let err = page.evaluate("() => 1", None).unwrap_err();
        assert_eq!(
            err.message(),
            "Runtime.evaluate: no reply from the browser within 200 ms"
        );
        assert_eq!(
            page.send(method::PAGE_ENABLE, json!({})).unwrap(),
            json!({}),
            "the connection still works"
        );
        // With a command timeout below the load timeout, the navigation fails on the former.
        let err = page.goto("http://127.0.0.1:9/slow", 30_000).unwrap_err();
        assert_eq!(
            err.message(),
            "Page.navigate: no reply from the browser within 200 ms"
        );
        // An answer without image data is an error, not an empty file.
        let err = page.screenshot(&ShotOptions::default()).unwrap_err();
        assert_eq!(err.message(), "Page.captureScreenshot: no image data");
        browser.close();
        assert!(page
            .send(method::PAGE_ENABLE, json!({}))
            .is_err_and(|e| e.message() == "browser connection closed"));
    }

    /// cdp: a browser that fails to start leaves no process and no temporary profile
    #[test]
    fn failed_start_leaves_no_process_and_no_profile() {
        let f = fake("exit");
        let err = launch_with(&f.opts).err().unwrap();
        assert!(
            err.message()
                .starts_with("browser exited (3) before it was ready"),
            "{err}"
        );
        assert_eq!(leftovers(&f.tmp), Vec::<String>::new());

        let f = fake("badws");
        let err = launch_with(&LaunchOptions {
            timeout_ms: Some(5000),
            ..f.opts.clone()
        })
        .err()
        .unwrap();
        assert!(
            err.message().starts_with("cannot connect to the browser"),
            "{err}"
        );
        assert!(until(|| !alive(&f.pid())), "browser process killed");
        f.assert_nothing_left("a failed start");

        let missing = launch_with(&LaunchOptions {
            browser: Some(f.tmp.join("no-such-browser")),
            ..f.opts.clone()
        })
        .err()
        .unwrap();
        assert!(missing.message().starts_with("cannot start "), "{missing}");
        assert_eq!(leftovers(&f.tmp), Vec::<String>::new());
    }

    /// Chrome's network service was seen up to 12 s after the browser on a busy machine, and once it
    /// wrote a removed profile again.
    #[test]
    fn helpers_of_the_browser_end_with_it() {
        let f = fake(HELPER);
        launch_with(&f.opts).unwrap().close();
        f.assert_nothing_left("close()");

        // dfw was killed: the watchdog does the same.
        let browser = launch_with(&f.opts).unwrap();
        let mut guard = lock(&browser.guard).take().unwrap();
        drop(guard.watchdog.stdin.take());
        assert!(guard.watchdog.wait().unwrap().success());
        f.assert_nothing_left("the end of dfw");
    }

    /// The temporary folder also holds the folder of the user's own Chrome, and a link proves nothing
    /// about a folder of another form. dfw and the watchdog decide the same.
    #[test]
    fn only_the_socket_folder_of_this_browser_goes() {
        const NAME: &str = "com.google.Chrome.4dyjeT";
        let check = |target: &str, more: Option<&str>, goes: bool| {
            for watchdog in [false, true] {
                let dir = test_dir("socket");
                let profile = dir.join("tmp/dfw-browser-x");
                let users = dir.join("tmp/com.google.Chrome.uSer01");
                let own = dir.join("tmp").join(target);
                for folder in [&profile, &users, &own] {
                    fs::create_dir_all(folder).unwrap();
                    fs::write(folder.join(COOKIE), "").unwrap();
                }
                for name in more.into_iter().chain([SOCKET]) {
                    fs::write(own.join(name), "").unwrap();
                }
                std::os::unix::fs::symlink(own.join(SOCKET), profile.join(SOCKET)).unwrap();
                if watchdog {
                    let mut browser = Command::new("sleep").arg("300").spawn().unwrap();
                    let mut guard = guard_process(browser.id(), &profile).unwrap();
                    // Waited for at once: the watchdog takes one that nobody waits for as running.
                    let ended = thread::spawn(move || browser.wait());
                    drop(guard.watchdog.stdin.take());
                    assert!(guard.watchdog.wait().unwrap().success());
                    ended.join().unwrap().unwrap();
                } else if let Some(dir) = socket_folder(&profile) {
                    remove_socket_folder(&dir);
                }
                let case = format!("{target} {more:?} watchdog: {watchdog}");
                assert_eq!(own.exists(), !goes, "{case}");
                assert!(goes || own.join(SOCKET).exists(), "{case}");
                assert!(users.join(COOKIE).exists(), "{case}");
            }
        };
        check(NAME, None, true);
        check(".org.chromium.Chromium.a1B2c3", None, true);
        check(NAME, Some("notes.txt"), false);
        check(NAME, Some(".hidden"), false);
        check("../com.google.Chrome.4dyjeT", None, true);
        check("notes", None, false);
        check("my.folder", None, false);
        check("com.google.Chrome.4dyj-T", None, false);
    }

    #[test]
    fn a_browser_that_never_prints_its_url_times_out_and_is_killed() {
        let f = fake("ok");
        let exe = f.tmp.parent().unwrap().join("silent.sh");
        program(
            &exe,
            "#!/bin/sh\necho $$ > \"$DFW_FAKE_BROWSER_PID\"\necho starting >&2\nexec sleep 300\n",
        );
        let err = launch_with(&LaunchOptions {
            browser: Some(exe.clone()),
            timeout_ms: Some(300),
            ..f.opts.clone()
        })
        .err()
        .unwrap();
        assert_eq!(
            err.message(),
            format!("browser did not start within 300 ms ({})", exe.display())
        );
        assert!(until(|| !alive(&f.pid())));
        assert_eq!(leftovers(&f.tmp), Vec::<String>::new());
    }

    /// The watchdog: when the owner ends without closing the browser, the browser is ended and its
    /// profile removed.
    #[test]
    fn guard_cleans_up_when_the_owner_dies() {
        let dir = test_dir("guard");
        let profile = dir.join("dfw-browser-test");
        fs::create_dir_all(profile.join("Default")).unwrap();
        // A process that runs longer than the test: it stands in for the browser.
        let browser_stand_in = || Command::new("sleep").arg("300").spawn().unwrap();
        let mut browser = browser_stand_in();
        let mut guard = guard_process(browser.id(), &profile).unwrap();
        // What the kernel does when this process ends: the pipe's only write end closes.
        drop(guard.watchdog.stdin.take());
        assert!(guard.watchdog.wait().unwrap().success());
        assert!(until(|| matches!(browser.try_wait(), Ok(Some(_)))));
        assert!(!profile.exists());

        // Disarmed (normal close): nothing is touched afterwards.
        fs::create_dir_all(&profile).unwrap();
        let mut other = browser_stand_in();
        guard_process(other.id(), &profile).unwrap().disarm();
        // T12: proves nothing happens, so it can only wait and look.
        thread::sleep(Duration::from_millis(200));
        assert!(matches!(other.try_wait(), Ok(None)) && profile.exists());
        other.kill().unwrap();
        other.wait().unwrap();
    }

    #[test]
    fn devtools_url_needs_the_whole_line() {
        assert_eq!(
            devtools_url("DevTools listening on ws://127.0.0.1:9222/dev"),
            None
        );
        assert_eq!(
            devtools_url(
                "[1:2] warn\nDevTools listening on ws://127.0.0.1:9222/devtools/browser/ab-1\n"
            ),
            Some("ws://127.0.0.1:9222/devtools/browser/ab-1".to_string())
        );
        assert_eq!(devtools_url("nothing yet\n"), None);
    }
}
