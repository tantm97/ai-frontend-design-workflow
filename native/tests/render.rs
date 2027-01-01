//! Render checks through the built binary: `layout check`, the stop hook's layout check,
//! `tokens extract` and the axe check. The tests that open a page need a real browser and are
//! ignored by default (`cargo test -- --ignored`); each gives the browser its own temporary
//! directory and fails when a browser process or profile is left behind. Nothing is downloaded:
//! axe-core is copied from this machine's dfw home when it is there.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs and std::process directly"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use dfw::testing::test_dir::TestDir;
use dfw::testing::{fixture, layout, wire, word};
use layout::{file, rel};

use fixture::screen_page;

use wire::event;

use word::{command, flag, hook_name, sub};

#[path = "support/home.rs"]
mod home;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// A fresh folder with `project/` (the project root), `tmp/` (the browser's TMPDIR) and
/// `home/` (the dfw home).
fn sandbox(label: &str) -> TestDir {
    let dir = TestDir::new(&format!("render-{label}"));
    for sub in ["project/.dfw", "tmp", "home"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let file = root.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// `dfw <args>` in the sandbox's project: (exit code, stdout, stderr).
fn dfw(sandbox: &Path, args: &[&str], stdin: &str) -> (i32, String, String) {
    let root = sandbox.join("project");
    let mut cmd = home::command(DFW, &root, &sandbox.join("user"), &sandbox.join("home"));
    cmd.args(args)
        .env("DFW_PROJECT_DIR", &root)
        .env("DFW_PLUGIN_ROOT", repo().join("core"))
        .env("DFW_NOW", "2026-01-02T03:04:05.678Z")
        .env("TMPDIR", sandbox.join("tmp"));
    let out = run::run(cmd, stdin);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// No browser profile and no browser process of this sandbox is left.
fn assert_no_browser_left(sandbox: &Path) {
    let tmp = sandbox.join("tmp");
    let no_profile = || {
        let profiles: Vec<_> = fs::read_dir(&tmp)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(profiles.is_empty(), "profiles left: {profiles:?}");
    };
    no_profile();
    // pgrep is a POSIX tool: on Windows the profile check above is the evidence.
    if cfg!(windows) {
        return;
    }
    // A killed process is still listed for a moment: poll with a deadline (T12), red when one stays.
    let left = || {
        let out = Command::new("pgrep")
            .args(["-f", &tmp.display().to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let mut pids = left();
    while !pids.is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
        pids = left();
    }
    assert!(pids.is_empty(), "browser processes left behind: {pids}");
    // A process that was still there can have written one again.
    no_profile();
}

fn page(body: &str) -> String {
    format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>T</title><style>body{{margin:0;font:16px/1.4 sans-serif}}</style></head><body>{body}</body></html>")
}

fn design(root: &Path, screens: &[(&str, &str)]) {
    let list: Vec<Value> = screens
        .iter()
        .map(|(id, _)| json!({ "id": id, "variants": [{ "id": "a", "file": format!("screens/{id}/a.html") }] }))
        .collect();
    let manifest = json!({ "schema": 1, "product": "T", "breakpoints": [{ "id": "mobile", "width": 390, "height": 844 }, { "id": "desktop", "width": 1440, "height": 900 }], "screens": list });
    write(root, rel::MANIFEST, &manifest.to_string());
    for (id, html) in screens {
        write(root, &rel::screen(&screen_page(id)), html);
    }
}

fn findings(stdout: &str) -> Vec<Value> {
    let result: Value = serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    assert_eq!(result["status"], "ran");
    result["findings"].as_array().unwrap().clone()
}

/// The axe-core of this machine's dfw home, copied into the sandbox's; false when there is none.
fn copy_axe(sandbox: &Path) -> bool {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let from = home.join(".config/dfw/tools/axe-core/4.14.0");
    if !from.join("axe.min.js").is_file() {
        return false;
    }
    let to = sandbox.join("home/tools/axe-core/4.14.0");
    fs::create_dir_all(&to).unwrap();
    for name in ["axe.min.js", "LICENSE"] {
        if from.join(name).is_file() {
            fs::copy(from.join(name), to.join(name)).unwrap();
        }
    }
    true
}

#[test]
fn usage_errors_need_no_browser() {
    let sb = sandbox("usage");
    let (code, _, stderr) = dfw(&sb, &[command::LAYOUT, "measure"], "");
    assert_eq!((code, stderr.as_str()), (1, "Usage: dfw layout check [--screen a,b] [--bp ids] [--states] [--no-stress] [--changed] [--no-system] [--json]\n"));
    let (code, _, stderr) = dfw(&sb, &[command::TOKENS, sub::EXTRACT], "");
    assert_eq!(
        (code, stderr),
        (
            1,
            format!(
                "Usage: dfw tokens extract --url <reference site or running app> [--out {}]\n",
                rel::EXTRACTED_TOKENS
            )
        )
    );
}

/// Without axe-core the check is unverifiable, never a pass; no page is opened.
#[test]
fn a11y_without_axe_is_unverifiable() {
    let sb = sandbox("no-axe");
    let (code, stdout, stderr) = dfw(
        &sb,
        &[command::DEBUG, "a11y", flag::URL, "http://127.0.0.1:9/"],
        "",
    );
    assert_eq!(code, 0, "{stderr}");
    let result: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (&result["tool"], &result["status"], &result["findings"]),
        (&json!("axe"), &json!("unverifiable"), &json!([]))
    );
    assert_no_browser_left(&sb);
}

/// layout: small tappable controls on touch breakpoints are a touch-target finding (needs Chrome)
#[test]
#[ignore = "needs Chrome"]
fn layout_small_tappable_controls_on_touch_breakpoints_are_a_touch_target_finding() {
    let sb = sandbox("touch");
    let root = sb.join("project");
    write(&root, rel::STATE, "{}");
    fs::create_dir_all(root.join(rel::TOKENS)).unwrap();
    write(
        &root,
        rel::MANIFEST,
        r#"{"schema":1,"product":"T","screens":[]}"#,
    );
    let (code, _, stderr) = dfw(&sb, &[command::SYSTEM, sub::INIT, "--preset", "crisp"], "");
    assert_eq!(code, 0, "{stderr}");
    design(&root, &[("s", "<!doctype html><html lang=\"en\"><head><dfw-head></dfw-head></head><body><main><button data-dfw-id=\"tiny\" style=\"height:30px;width:120px\">Small</button><button data-dfw-id=\"ok\" style=\"height:48px;width:120px\">Big</button><p>Read the <a href=\"#\" data-dfw-id=\"inline\">terms</a> first.</p></main></body></html>")]);
    let (_, stdout, stderr) = dfw(
        &sb,
        &[
            command::LAYOUT,
            sub::CHECK,
            "--no-system",
            "--no-stress",
            flag::JSON,
        ],
        "",
    );
    let all = findings(&stdout);
    let touch: Vec<&str> = all
        .iter()
        .filter(|f| f["rule"] == "touch-target")
        .map(|f| f["message"].as_str().unwrap())
        .collect();
    assert_eq!(touch.len(), 1, "{all:?} {stderr}");
    assert!(
        touch[0].contains("@ mobile") && touch[0].contains("\"tiny\" 120x30"),
        "{touch:?}"
    );
    assert!(
        !touch[0].contains("\"main")
            && !touch[0].contains("\"ok\"")
            && !touch[0].contains("\"inline\"")
    );
    assert_no_browser_left(&sb);
}

/// Screens with one known problem each: the MUST rules end the command with 2 and leave the
/// design unmarked; a clean screen is marked as checked.
#[test]
#[ignore = "needs Chrome"]
fn layout_check_finds_overlap_overflow_anchor_and_void() {
    /// The screen whose content ends early.
    const VOID: &str = "void";
    let sb = sandbox("problems");
    let root = sb.join("project");
    design(&root, &[
        ("overlap", &page("<main><p data-dfw-id=\"first\" style=\"position:absolute;left:20px;top:20px;width:200px;height:40px;margin:0\">First block of text</p><p data-dfw-id=\"second\" style=\"position:absolute;left:60px;top:30px;width:200px;height:40px;margin:0\">Second block of text</p><div style=\"height:860px;background:#eee\"></div></main>")),
        ("overflow", &page("<main><div data-dfw-id=\"wide\" style=\"width:2000px;height:880px;background:#ccd\">Wider than any screen</div></main>")),
        ("anchor", &page("<main><div style=\"height:1500px;background:#eee\">Long content</div><button data-dfw-anchor=\"save\" style=\"height:48px;width:160px\">Save</button></main>")),
        (VOID, &page("<main><p data-dfw-id=\"top\" style=\"margin:0;height:60px;background:#dde\">Top</p></main>")),
    ]);
    let (code, stdout, stderr) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::JSON], "");
    assert_eq!(code, 2, "{stderr}");
    let found: Vec<String> = findings(&stdout)
        .iter()
        .map(|f| {
            let at = f["message"].as_str().unwrap().split(':').next().unwrap();
            format!(
                "{} {} {at}",
                f["level"].as_str().unwrap(),
                f["rule"].as_str().unwrap()
            )
        })
        .collect();
    for expected in [
        "error overlap overlap/a @ desktop",
        "error h-overflow overflow/a @ mobile",
        "warn reflow overflow/a @ 320px, text 125%",
        "error anchor anchor/a @ desktop",
        "error anchor anchor/a @ desktop [stress",
        "warn void void/a @ desktop",
    ] {
        assert!(
            found.iter().any(|f| f == expected),
            "{expected}: {found:#?}"
        );
    }
    assert!(!root.join(rel::join(rel::DFW, file::LAYOUT_CACHE)).exists());
    let (code, stdout, _) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::SCREEN, VOID], "");
    assert_eq!(code, 0);
    assert!(
        stdout.starts_with("Layout: 5 render(s), 0 must, "),
        "{stdout}"
    );
    assert!(stdout.contains("- [SHOULD] (void) void/a @ mobile: content ends early: 784px empty at the bottom of the first screen"), "{stdout}");
    assert!(root.join(rel::join(rel::DFW, file::LAYOUT_CACHE)).exists());
    // Only the clean screen is recorded: the three others are still to be checked.
    assert!(dfw(&sb, &[command::LAYOUT, sub::CHECK, "--changed"], "")
        .1
        .starts_with("Layout: 15 render(s), "));
    assert_no_browser_left(&sb);
}

/// What lies over the page on purpose is no overlap: a dialog that asks again, a message, a bar at
/// the bottom. A bar at the top that covers the page is one, and so are two things in one dialog.
#[test]
#[ignore = "needs Chrome"]
fn layout_check_compares_what_lies_in_one_layer() {
    const LIST: &str = "<main><div style=\"height:880px;background:#eee\"><h1 data-dfw-id=\"list.title\" style=\"margin:0\">Orders of this week</h1><p data-dfw-id=\"list.row\" style=\"margin:0;padding-top:300px\">A row of the list that is as wide as the page and lies under the dialog, with more words so that it fills some lines</p></div></main>";
    /// The two screens whose overlap is a fault.
    const COVERED: &str = "covered";
    const INSIDE: &str = "inside";
    let over = |name: &str, parts: &str| {
        let body = LIST.replace("</main>", &format!("</main>{parts}"));
        (name.to_string(), page(&body))
    };
    let asks = "<h2 data-dfw-id=\"ask.title\" style=\"margin:0\">Remove this order for good?</h2><button data-dfw-id=\"ask.yes\" data-dfw-component=\"button\" style=\"height:48px\">Remove</button>";
    let screens = [
        over("wrapped", &format!("<div style=\"position:fixed;inset:0;display:grid;place-items:center\"><section style=\"width:300px;background:#fff\">{asks}</section></div>")),
        over("modal", &format!("<section role=\"alertdialog\" aria-modal=\"true\" style=\"position:absolute;top:280px;left:20px;width:320px;background:#fff\">{asks}</section>")),
        over("saved", "<div style=\"position:fixed;bottom:0;left:0;right:0;height:64px;background:#fff\"><p style=\"margin:0\">Saved</p></div>"),
        over(COVERED, "<header style=\"position:fixed;top:0;left:0;right:0;height:64px;background:#fff\"><p data-dfw-id=\"bar\" style=\"margin:0\">The name of the shop</p></header>"),
        over(INSIDE, "<div style=\"position:fixed;inset:0\"><p data-dfw-id=\"one\" style=\"position:absolute;top:500px;left:20px;margin:0\">First text</p><p data-dfw-id=\"two\" style=\"position:absolute;top:505px;left:24px;margin:0\">Second text</p></div>"),
    ];
    let sb = sandbox("layers");
    let screens: Vec<(&str, &str)> = screens
        .iter()
        .map(|(name, html)| (name.as_str(), html.as_str()))
        .collect();
    design(&sb.join("project"), &screens);
    let (_, stdout, stderr) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::JSON], "");
    let mut found: Vec<String> = findings(&stdout)
        .iter()
        .filter(|f| f["rule"] == "overlap")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .map(|message| message.split('/').next().unwrap().to_string())
        .collect();
    found.dedup();
    assert_eq!(found, [COVERED, INSIDE], "{stdout}{stderr}");
    assert_no_browser_left(&sb);
}

/// What a fixed box is decides which layer it lies in, not where it starts: a header, a side bar
/// and what is no dialog are compared with the page, a message is not, and two bars with each other.
/// A bar at the bottom is measured with the page at its end, where nothing can be scrolled from
/// under it.
#[test]
#[ignore = "needs Chrome"]
fn layout_check_tells_the_layers_by_what_they_are() {
    const LIST: &str = "<main><div style=\"height:880px;background:#eee\"><h1 data-dfw-id=\"list.title\" style=\"margin:0\">Orders of this week</h1><p data-dfw-id=\"list.row\" style=\"margin:0;padding-top:300px\">A row of the list that is as wide as the page, with more words so that it fills some lines</p></div></main>";
    const ROWS: &str = "<div style=\"height:1400px;background:#eee\">Rows</div>";
    const PAY: &str =
        "<button data-dfw-id=\"pay\" style=\"height:48px;width:320px\">Pay now</button>";
    const BAR: &str = "<div style=\"position:fixed;bottom:0;left:0;right:0;height:64px;background:#fff\"><p data-dfw-id=\"bar\" style=\"margin:0\">We use cookies on this page</p></div>";
    const ASKS: &str =
        "<h2 data-dfw-id=\"ask\" style=\"margin:0\">Remove this order for good?</h2>";
    let list = |parts: &str| format!("{LIST}{parts}");
    let screens = [
        ("bad-header", list("<header style=\"position:fixed;top:8px;left:8px;right:8px;height:56px;background:#fff\"><p style=\"margin:0\">The shop</p></header>")),
        ("bad-side", list("<div style=\"position:fixed;top:64px;left:0;bottom:0;width:240px;background:#fff\"><p style=\"margin:0\">Orders and customers</p></div>")),
        ("bad-pay", format!("<main>{ROWS}{PAY}</main>{BAR}")),
        ("bad-pay-inner", format!("<main style=\"height:100vh;overflow:auto\">{ROWS}{PAY}</main>{BAR}")),
        ("bad-bars", list(&format!("{BAR}<div role=\"status\" style=\"position:fixed;bottom:0;left:0;right:0;height:64px;background:#fff\"><p style=\"margin:0\">Saved</p></div>"))),
        ("bad-under", list(&format!("<section role=\"dialog\" style=\"position:fixed;z-index:-1;top:280px;left:20px;width:320px\">{ASKS}</section>"))),
        ("bad-flow", list(&format!("<section role=\"dialog\" style=\"margin-top:-700px\">{ASKS}</section>"))),
        ("good-message", list("<div role=\"status\" style=\"position:fixed;top:0;left:0;right:0;background:#fff\"><p style=\"margin:0\">Saved</p></div>")),
        ("good-wrapped", list(&format!("<div style=\"position:absolute;top:280px;left:20px;width:320px;background:#fff\"><section role=\"dialog\">{ASKS}</section></div>"))),
        ("good-asks", list(&format!("{BAR}<section role=\"dialog\" style=\"position:fixed;bottom:0;left:20px;width:320px;background:#fff\">{ASKS}</section>"))),
        ("good-tabs", list("<nav style=\"position:fixed;bottom:0;left:0;right:0;height:64px;background:#fff\"><p style=\"margin:0\">Home</p></nav>")),
        ("good-logout", "<main style=\"padding-left:240px\"><p style=\"margin:0;height:880px\">Orders</p></main><aside style=\"position:fixed;z-index:20;top:0;left:0;bottom:0;width:240px;background:#eee\"><button data-dfw-id=\"logout\" style=\"position:absolute;bottom:0;left:0;height:48px;width:200px\">Log out</button></aside><div style=\"position:fixed;z-index:10;left:0;right:0;bottom:0;height:64px;padding-left:240px;background:#fff\"><p style=\"margin:0\">Two orders chosen</p></div>".to_string()),
        ("good-strip", format!("<main style=\"position:relative;z-index:1\">{ROWS}{PAY}</main><div style=\"position:fixed;z-index:0;left:0;right:0;bottom:0;height:64px;background:#dde\"><p style=\"margin:0\">Since 1998</p></div>")),
        ("good-pay", format!("<main style=\"padding-bottom:80px\">{ROWS}{PAY}</main>{BAR}")),
    ];
    let sb = sandbox("layer-kinds");
    let screens = screens.map(|(name, body)| (name, page(&body)));
    let pages: Vec<(&str, &str)> = screens
        .iter()
        .map(|(name, html)| (*name, html.as_str()))
        .collect();
    design(&sb.join("project"), &pages);
    let (_, stdout, stderr) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::JSON], "");
    let found: std::collections::BTreeSet<String> = findings(&stdout)
        .iter()
        .filter(|f| f["rule"] == "overlap")
        .map(|f| {
            f["message"]
                .as_str()
                .unwrap()
                .split('/')
                .next()
                .unwrap()
                .to_string()
        })
        .collect();
    let mut want: Vec<&str> = pages.iter().map(|(name, _)| *name).collect();
    want.retain(|name| name.starts_with("bad"));
    want.sort_unstable();
    assert_eq!(found.iter().collect::<Vec<_>>(), want, "{stdout}{stderr}");
    assert_no_browser_left(&sb);
}

/// The clean and the broken screen of the tests of what a run records.
const ONE: &str = "one";
const TWO: &str = "two";
const CLEAN: &str = "<main><div style=\"height:900px;background:#eee\">Fine</div></main>";
const TOO_WIDE: &str = "<main><div data-dfw-id=\"wide\" style=\"width:2000px;height:900px;background:#ccd\">Wide</div></main>";
/// The flag that adds the states to a run.
const STATES: &str = "--states";
/// The flag that checks what changed since the last check.
const CHANGED: &str = "--changed";
/// The flag that names the breakpoints, and the first one of [`design`].
const BP: &str = "--bp";
const MOBILE: &str = "mobile";
const NOTHING_CHANGED: &str = "Layout: nothing changed since the last check.\n";

/// `dfw layout check <args>`: its exit code and its first line.
fn check(sb: &Path, args: &[&str]) -> (i32, String) {
    let (code, stdout, stderr) = dfw(sb, &[&[command::LAYOUT, sub::CHECK], args].concat(), "");
    let first = stdout.lines().next().unwrap_or(&stderr).to_string();
    (code, format!("{first}\n"))
}

/// A screen checked alone is the only one recorded: `--changed` and the Stop hook still find the
/// other one. A run that rendered nothing records nothing.
#[test]
#[ignore = "needs Chrome"]
fn one_checked_screen_does_not_hide_the_other() {
    let sb = sandbox("one-checked");
    let root = sb.join("project");
    write(
        &root,
        rel::STATE,
        r#"{"schema":1,"phase":"concepts","active":true}"#,
    );
    design(&root, &[(ONE, &page(CLEAN)), (TWO, &page(TOO_WIDE))]);
    let (code, line) = check(&sb, &[flag::SCREEN, "nope"]);
    assert_eq!(
        (code, line.as_str()),
        (0, "Layout: 0 render(s), 0 must, 0 should.\n")
    );
    assert!(check(&sb, &[CHANGED])
        .1
        .starts_with("Layout: 10 render(s), "));
    let (code, line) = check(&sb, &[flag::SCREEN, ONE]);
    assert_eq!(code, 0, "{line}");
    let (code, stdout, _) = dfw(&sb, &[command::LAYOUT, sub::CHECK, CHANGED], "");
    assert_eq!(code, 2, "{stdout}");
    assert!(
        stdout.starts_with("Layout: 5 render(s), ")
            && stdout.contains("- [MUST] (h-overflow) two/a @ "),
        "{stdout}"
    );
    let payload = json!({ "hook_event_name": event::STOP, "cwd": root }).to_string();
    let (_, stdout, stderr) = dfw(&sb, &[command::HOOK, hook_name::STOP], &payload);
    assert!(
        stdout.contains("(1 screen(s)):") && stdout.contains("(h-overflow) two/a @ "),
        "{stdout} {stderr}"
    );
    assert_no_browser_left(&sb);
}

/// A run with fewer breakpoints, states or modes than the Stop hook's check records no screen
/// that has more; the full run does.
#[test]
#[ignore = "needs Chrome"]
fn a_narrowed_run_does_not_count_as_a_full_check() {
    let sb = sandbox("narrowed");
    let root = sb.join("project");
    design(&root, &[(ONE, &page(CLEAN))]);
    let manifest = fs::read_to_string(root.join(rel::MANIFEST)).unwrap();
    let mut manifest: Value = serde_json::from_str(&manifest).unwrap();
    manifest["states"] = json!(["empty"]);
    write(&root, rel::MANIFEST, &manifest.to_string());
    let full = "Layout: 7 render(s), 0 must, 0 should.\n";
    for narrowed in [&[STATES, BP, MOBILE][..], &[STATES, "--no-stress"], &[]] {
        assert_eq!(check(&sb, narrowed).0, 0);
        let again = check(&sb, &[CHANGED, BP, MOBILE]).1;
        assert_ne!(again, NOTHING_CHANGED, "{narrowed:?}");
    }
    assert_eq!(check(&sb, &[CHANGED, STATES]), (0, full.into()));
    assert_eq!(check(&sb, &[CHANGED, STATES]), (0, NOTHING_CHANGED.into()));
    assert_no_browser_left(&sb);
}

/// A Design System page that cannot be built does not hide the screens from the Stop hook.
#[test]
#[ignore = "needs Chrome"]
fn a_page_that_cannot_be_built_hides_no_screen() {
    let sb = sandbox("page-broken");
    let root = sb.join("project");
    write(
        &root,
        rel::STATE,
        r#"{"schema":1,"phase":"concepts","active":true}"#,
    );
    design(&root, &[(ONE, &page(TOO_WIDE))]);
    write(
        &root,
        &rel::component(fixture::BUTTON_MASTER),
        "<dfw-component name=\"button\"><template><b></b></template></dfw-component>",
    );
    write(&root, rel::STYLE, "{ nope");
    let payload = json!({ "hook_event_name": event::STOP, "cwd": root }).to_string();
    let (code, stdout, stderr) = dfw(&sb, &[command::HOOK, hook_name::STOP], &payload);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("(h-overflow) one/a @ "),
        "{stdout} {stderr}"
    );
    assert!(stderr.contains(file::STYLE), "{stderr}");
    assert_no_browser_left(&sb);
}

/// An edit made while the pages render is still to be checked: the hashes are read before the
/// browser starts.
#[test]
#[ignore = "needs Chrome"]
fn an_edit_while_the_pages_render_is_still_to_be_checked() {
    let sb = sandbox("edited-meanwhile");
    let root = sb.join("project");
    design(&root, &[(ONE, &page(CLEAN))]);
    let edited = std::thread::scope(|scope| {
        let run = scope.spawn(|| check(&sb, &[]));
        // The browser's profile folder says it has started; the run's renders come after.
        while !run.is_finished() && fs::read_dir(sb.join("tmp")).unwrap().next().is_none() {
            std::thread::yield_now();
        }
        let edited = !run.is_finished();
        write(
            &root,
            &rel::screen(&screen_page(ONE)),
            &page(&format!("{CLEAN}<!-- edited -->")),
        );
        assert_eq!(run.join().unwrap().0, 0);
        edited
    });
    assert!(edited, "the edit came after the run");
    assert_ne!(check(&sb, &[CHANGED]).1, NOTHING_CHANGED);
    assert_eq!(check(&sb, &[CHANGED]).1, NOTHING_CHANGED);
    assert_no_browser_left(&sb);
}

/// The Design System page is checked again after the tokens changed: by `--changed`, and later
/// when a run left it out.
#[test]
#[ignore = "needs Chrome"]
fn changed_tokens_check_the_design_system_page_too() {
    /// Every render of the screen and the page.
    const ALL: &str = "Layout: 6";
    let sb = sandbox("tokens-changed");
    let root = sb.join("project");
    design(&root, &[(ONE, &page(CLEAN))]);
    write(&root, &rel::component(fixture::BUTTON_MASTER), "<dfw-component name=\"button\"><template><button style=\"height:48px\"><dfw-slot></dfw-slot></button></template></dfw-component>");
    write(&root, rel::TOKENS_JSON, "{}");
    let renders = |args: &[&str]| {
        let (code, line) = check(&sb, args);
        assert_eq!(code, 0, "{line}");
        line.split(" render(s)").next().unwrap().to_string()
    };
    assert_eq!(renders(&[]), ALL);
    assert_eq!(check(&sb, &[CHANGED]).1, NOTHING_CHANGED);
    write(&root, rel::TOKENS_JSON, "{ }");
    assert_eq!(renders(&[CHANGED]), ALL, "with the page");
    assert_eq!(check(&sb, &[CHANGED]).1, NOTHING_CHANGED);
    write(&root, rel::TOKENS_JSON, "{  }");
    assert_eq!(renders(&["--no-system"]), "Layout: 5");
    assert_eq!(renders(&[CHANGED]), "Layout: 1", "the page was left");
    assert_eq!(check(&sb, &[CHANGED]).1, NOTHING_CHANGED);
    assert_no_browser_left(&sb);
}

/// A screen that cannot be rendered stays to be checked and does not repeat the findings of the
/// others at the next stop. While only some of its renders fail, its own findings come back: it
/// was never checked in full.
#[test]
#[ignore = "needs Chrome"]
fn a_failed_render_is_not_recorded_and_repeats_no_other_finding() {
    let sb = sandbox("failed-render");
    let root = sb.join("project");
    write(
        &root,
        rel::STATE,
        r#"{"schema":1,"phase":"concepts","active":true}"#,
    );
    // The measuring script calls querySelectorAll: without it every render of the screen fails.
    let broken = page("<main>x</main><script>document.querySelectorAll = null</script>");
    design(&root, &[(ONE, &broken), (TWO, &page(TOO_WIDE))]);
    let payload = json!({ "hook_event_name": event::STOP, "cwd": root }).to_string();
    let stop = || dfw(&sb, &[command::HOOK, hook_name::STOP], &payload).1;
    let first = stop();
    assert!(first.contains("(h-overflow) two/a @ "), "{first}");
    assert_eq!(stop(), "", "two was reported once");
    let (code, stdout, _) = dfw(&sb, &[command::LAYOUT, sub::CHECK, CHANGED], "");
    assert_eq!(code, 0);
    assert!(
        stdout.starts_with("Layout: 5 render(s), 0 must, 5 should.\n- [SHOULD] (render) one/a @ "),
        "{stdout}"
    );
    // Wider than any viewport, and the script fails on the desktop only.
    let half = format!(
        "{TOO_WIDE}<script>if (innerWidth > 1000) document.querySelectorAll = null</script>"
    );
    write(&root, &rel::screen(&screen_page(ONE)), &page(&half));
    for _ in 0..2 {
        let again = stop();
        assert!(again.contains("(h-overflow) one/a @ mobile"), "{again}");
    }
    assert_no_browser_left(&sb);
}

/// A decorative layer (aria-hidden) drawn over a headline is not an overlap; two visible blocks
/// that overlap on the same screen still are (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn layout_check_ignores_decorative_layers_but_not_visible_overlaps() {
    /// The screen and the sandbox label.
    const DECOR: &str = "decor";
    let sb = sandbox(DECOR);
    let root = sb.join("project");
    design(&root, &[(
        DECOR,
        &page("<main style=\"position:relative;height:880px\"><h1 data-dfw-id=\"headline\" style=\"position:absolute;left:20px;top:20px;width:400px;height:60px;margin:0\">Moonlit headline</h1><div aria-hidden=\"true\" style=\"position:absolute;left:40px;top:30px\"><svg width=\"40\" height=\"40\"><circle cx=\"20\" cy=\"20\" r=\"18\"/></svg><span style=\"position:absolute;left:80px;top:10px\">petal</span></div><p data-dfw-id=\"first\" style=\"position:absolute;left:20px;top:200px;width:200px;height:40px;margin:0\">First block of text</p><p data-dfw-id=\"second\" style=\"position:absolute;left:60px;top:210px;width:200px;height:40px;margin:0\">Second block of text</p></main>"),
    )]);
    let (code, stdout, stderr) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::JSON], "");
    assert_eq!(code, 2, "{stderr}");
    let overlaps: Vec<String> = findings(&stdout)
        .iter()
        .filter(|f| f["rule"] == "overlap")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    assert!(
        overlaps
            .iter()
            .any(|m| m.contains("\"first\" overlaps \"second\"")),
        "{overlaps:#?}"
    );
    assert!(
        overlaps.iter().all(|m| !m.contains("headline")),
        "{overlaps:#?}"
    );
    assert_no_browser_left(&sb);
}

/// The content of a closed `<details>` is not painted, so it overlaps nothing; the content of an
/// open one is still measured (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn layout_check_ignores_closed_details_content_but_not_open() {
    /// The screen and the sandbox label.
    const ACCORDION: &str = "accordion";
    let sb = sandbox(ACCORDION);
    let root = sb.join("project");
    design(&root, &[(
        ACCORDION,
        &page("<main style=\"height:880px\"><details data-dfw-id=\"item-one\"><summary>First question</summary><p data-dfw-id=\"answer-one\" style=\"margin:0;position:relative;top:-10px\">Hidden answer one</p></details><details data-dfw-id=\"item-two\"><summary>Second question</summary><p data-dfw-id=\"answer-two\" style=\"margin:0;position:relative;top:-10px\">Hidden answer two</p></details><details open data-dfw-id=\"item-open\"><summary>Open question</summary><p data-dfw-id=\"answer-open\" style=\"margin:0;position:relative;top:24px\">Shown answer</p></details><p data-dfw-id=\"after\" style=\"margin:0\">Text after the list</p></main>"),
    )]);
    let (code, stdout, stderr) = dfw(&sb, &[command::LAYOUT, sub::CHECK, flag::JSON], "");
    assert_eq!(code, 2, "{stderr}");
    let overlaps: Vec<String> = findings(&stdout)
        .iter()
        .filter(|f| f["rule"] == "overlap")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    assert!(
        overlaps
            .iter()
            .any(|m| m.contains("\"answer-open\" overlaps \"after\"")),
        "{overlaps:#?}"
    );
    assert!(
        overlaps
            .iter()
            .all(|m| !m.contains("answer-one") && !m.contains("answer-two")),
        "{overlaps:#?}"
    );
    assert_no_browser_left(&sb);
}

/// hooks: stop re-renders what changed, blocks once on a MUST finding and reports each state of
/// the design once.
#[test]
#[ignore = "needs Chrome"]
fn stop_hook_blocks_once_on_a_layout_must_finding() {
    /// The screen wider than any viewport.
    const WIDE: &str = "wide";
    let sb = sandbox(hook_name::STOP);
    let root = sb.join("project");
    write(
        &root,
        rel::STATE,
        r#"{"schema":1,"phase":"concepts","active":true}"#,
    );
    design(&root, &[(WIDE, &page("<main><div data-dfw-id=\"wide\" style=\"width:2000px;height:880px;background:#ccd\">Wider than any screen</div></main>"))]);
    let payload = json!({ "hook_event_name": event::STOP, "cwd": root }).to_string();
    let (code, stdout, stderr) = dfw(&sb, &[command::HOOK, hook_name::STOP], &payload);
    assert_eq!(code, 0, "{stderr}");
    let out: Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}: {stdout} {stderr}"));
    assert_eq!(out["decision"], "block");
    let reason = out["reason"].as_str().unwrap();
    assert!(
        reason.starts_with(
            "dfw layout check after your edits (1 screen(s)):\n- [MUST] (h-overflow) wide/a @ "
        ),
        "{reason}"
    );
    assert!(reason.ends_with("\nFix these in the design system (masters, page layout) where possible, re-run \"dfw layout check --changed\", then finish. See references/layout-patterns.md."));
    assert!(reason.lines().count() <= 17);
    // Reported once: the same design does not block the next stop.
    assert_eq!(
        dfw(&sb, &[command::HOOK, hook_name::STOP], &payload),
        (0, String::new(), String::new())
    );
    // Switched off: an edit is not checked, and stays unchecked.
    write(&root, rel::CONFIG, r#"{"checks":{"layoutOnStop":false}}"#);
    fs::write(
        root.join(rel::screen(&screen_page(WIDE))),
        page("<main>changed</main>"),
    )
    .unwrap();
    assert_eq!(dfw(&sb, &[command::HOOK, hook_name::STOP], &payload).1, "");
    assert_eq!(
        dfw(
            &sb,
            &[command::LAYOUT, sub::CHECK, "--changed", "--no-stress"],
            ""
        )
        .1
        .lines()
        .next(),
        Some("Layout: 2 render(s), 0 must, 2 should.")
    );
    assert_no_browser_left(&sb);
}

/// `tokens extract --url` on a local page.
#[test]
#[ignore = "needs Chrome"]
fn tokens_extract_writes_a_seed_from_a_local_page() {
    /// The keys of a DTCG token file: a description and a token's value.
    const DESCRIPTION: &str = "$description";
    const VALUE: &str = "$value";
    /// The token groups the seed has.
    const COLOR: &str = "color";
    const RADIUS: &str = "radius";
    /// A seed file that is never written.
    const UNWRITTEN: &str = "x.json";
    let sb = sandbox("extract");
    let root = sb.join("project");
    write(&root, "site/index.html", &page("<header style=\"background:#0d6b78;color:#fff;padding:16px 24px\"><h1 style=\"font:600 24px Georgia,serif;margin:0\">Shop</h1></header><main style=\"padding:24px\"><button style=\"border:1px solid #cbd5e1;border-radius:6px;padding:8px 12px;background:#f8fafc\">Buy</button></main>"));
    let url = format!("file://{}/site/index.html", root.display());
    let (code, stdout, stderr) = dfw(&sb, &[command::TOKENS, sub::EXTRACT, flag::URL, &url], "");
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.starts_with(&format!("Wrote {}: ", rel::EXTRACTED_TOKENS)),
        "{stdout}"
    );
    assert!(stdout.ends_with(
        " spacing values. It is a seed: review it with the user before using any of it.\n"
    ));
    let text = fs::read_to_string(root.join(rel::EXTRACTED_TOKENS)).unwrap();
    assert!(text.ends_with("}\n"));
    let seed: Value = serde_json::from_str(&text).unwrap();
    assert!(seed[DESCRIPTION].as_str().unwrap().starts_with(&format!(
        "Extracted from {url} on 2026-01-02 by \"dfw tokens extract\"."
    )));
    let keys: Vec<&String> = seed.as_object().unwrap().keys().collect();
    assert_eq!(keys, [DESCRIPTION, COLOR, "font", RADIUS, "space"]);
    let teal = seed[COLOR]
        .as_object()
        .unwrap()
        .values()
        .find(|c| c[VALUE]["hex"] == "#0d6b78")
        .unwrap();
    assert_eq!(teal[VALUE]["components"], json!([0.051, 0.4196, 0.4706]));
    assert_eq!(
        teal["$extensions"]["dfw.extracted"]["roles"],
        json!(["background"])
    );
    assert_eq!(
        seed[RADIUS]["r1"][VALUE],
        json!({ "value": 6, "unit": "px" })
    );
    // A page that cannot be opened is an error, and the browser is closed all the same.
    let (code, _, stderr) = dfw(
        &sb,
        &[
            command::TOKENS,
            sub::EXTRACT,
            flag::URL,
            "http://127.0.0.1:9/",
            flag::OUT,
            UNWRITTEN,
        ],
        "",
    );
    assert_eq!(code, 1);
    assert!(
        stderr.starts_with("Error: cannot open http://127.0.0.1:9/: net::ERR_"),
        "{stderr}"
    );
    assert!(!root.join(UNWRITTEN).exists());
    assert_no_browser_left(&sb);
}

/// axe on a page with known violations, and the dead-control probe. Runs the check only when
/// axe-core is on this machine.
#[test]
#[ignore = "needs Chrome"]
fn a11y_check_reports_known_violations_and_dead_controls() {
    /// The source axe-core's findings carry.
    const AXE: &str = "axe";
    let sb = sandbox(AXE);
    if !copy_axe(&sb) {
        eprintln!("skipped: axe-core 4.14.0 is not in ~/.config/dfw (dfw setup --a11y)");
        return;
    }
    let root = sb.join("project");
    write(&root, "bad.html", &page("<main><h1>Orders</h1><img src=\"data:image/gif;base64,R0lGODlhAQABAAAAACw=\" width=\"40\" height=\"40\"><form><input type=\"text\" name=\"q\"></form><p style=\"color:#bbb;background:#fff\">Hard to read</p><button aria-pressed=\"false\">Dead toggle</button></main>"));
    let url = format!("file://{}/bad.html", root.display());
    let (code, stdout, stderr) = dfw(&sb, &[command::DEBUG, "a11y", flag::URL, &url], "");
    assert_eq!(code, 0, "{stderr}");
    let all = findings(&stdout);
    let rules: Vec<String> = all
        .iter()
        .map(|f| {
            format!(
                "{} {}",
                f["level"].as_str().unwrap(),
                f["rule"].as_str().unwrap()
            )
        })
        .collect();
    for expected in [
        "error axe-image-alt",
        "error axe-label",
        "error axe-color-contrast",
        "warn dead-control",
    ] {
        assert!(rules.iter().any(|r| r == expected), "{expected}: {rules:?}");
    }
    let first = &all[0];
    assert_eq!(
        (&first["file"], &first["line"], &first["source"]),
        (&json!(url), &json!(1), &json!(AXE))
    );
    assert!(first["message"]
        .as_str()
        .unwrap()
        .starts_with(&format!("{url}: ")));
    // `setup --a11y` with axe in place answers without a download.
    let (code, stdout, _) = dfw(&sb, &[command::SETUP, "--a11y"], "");
    let status: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(
        (code, &status["installed"], &status["version"]),
        (0, &json!(true), &json!("4.14.0"))
    );
    assert_no_browser_left(&sb);
}

const LAYOUT_MANIFEST: &str = r##"{
  "schema": 1,
  "product": "Shop",
  "surface": "product",
  "lang": "en",
  "breakpoints": [
    { "id": "desktop", "label": "Desktop", "width": 1440, "height": 900 }
  ],
  "states": [],
  "pages": [{ "id": "shop", "title": "Shop", "screens": ["grid", "short", "list", "task"] }],
  "screens": [
    { "id": "grid", "title": "Card grid", "variants": [{ "id": "a", "file": "screens/grid/a.html" }] },
    { "id": "short", "title": "A short page", "variants": [{ "id": "a", "file": "screens/short/a.html" }] },
    { "id": "list", "title": "A list with short states", "states": ["loading", "empty", "error"], "variants": [{ "id": "a", "file": "screens/list/a.html" }] },
    { "id": "task", "title": "A task page", "variants": [{ "id": "a", "file": "screens/task/a.html" }] }
  ],
  "flows": [],
  "components": []
}
"##;
const LAYOUT_GRID_SCREEN: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Card grid</title>
  <link rel="stylesheet" href="../../system/components.css">
  <style>body { margin: 0; font: 16px / 1.5 sans-serif; } .grid { display: grid; grid-template-columns: repeat(3, 240px); gap: 20px; }</style>
</head>
<body>
  <dfw-use c="app-shell" id="shell">
    <dfw-use c="page" variant="flow" id="g.page">
      <h1 data-dfw-id="g.title">All teas</h1>
      <div class="grid" data-dfw-id="g.grid">
        <dfw-use c="product-card" name="Sencha" origin="Kagoshima Prefecture, Japan" price="16.00 EUR" id="g.c1"></dfw-use>
        <dfw-use c="product-card" name="Gyokuro" origin="Yame, Fukuoka Prefecture" price="18.00 EUR" id="g.c2"></dfw-use>
        <dfw-use c="product-card" name="Oolong" origin="Taiwan" price="9.50 EUR" id="g.c3"></dfw-use>
      </div>
    </dfw-use>
  </dfw-use>
</body>
</html>
"##;
const LAYOUT_LIST_SCREEN: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Orders</title>
  <link rel="stylesheet" href="../../system/components.css">
  <style>
    body { margin: 0; font: 16px / 1.5 sans-serif; }
    .row { height: 112px; margin: 0 0 8px; background: #ffffff; border: 1px solid #d8d8d2; }
    html:not([data-state="empty"]) .when-empty, html:not([data-state="loading"]) .when-loading, html:not([data-state="error"]) .when-error,
    html[data-state="empty"] .unless-empty, html[data-state="loading"] .unless-loading, html[data-state="error"] .unless-error { display: none !important; }
  </style>
</head>
<body>
  <dfw-use c="app-shell" id="shell">
    <dfw-use c="page" variant="flow" id="l.page">
      <h1 data-dfw-id="l.title">Your orders</h1>
      <div class="unless-loading unless-empty unless-error" data-dfw-id="l.rows">
        <p class="row">Order 1</p><p class="row">Order 2</p><p class="row">Order 3</p><p class="row">Order 4</p><p class="row">Order 5</p><p class="row">Order 6</p>
      </div>
      <p class="when-loading" data-dfw-id="l.loading">Loading your orders…</p>
      <p class="when-empty" data-dfw-id="l.empty">No orders yet.</p>
      <p class="when-error" data-dfw-id="l.error">We could not load your orders.</p>
    </dfw-use>
  </dfw-use>
</body>
</html>
"##;
const LAYOUT_SHORT_SCREEN: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Search</title>
  <link rel="stylesheet" href="../../system/components.css">
  <style>body { margin: 0; font: 16px / 1.5 sans-serif; }</style>
</head>
<body>
  <dfw-use c="app-shell" id="shell">
    <dfw-use c="page" variant="flow" id="s.page">
      <h1 data-dfw-id="s.title">Search teas</h1>
      <p data-dfw-id="s.hint">Type a name, a place or a taste to find a tea.</p>
    </dfw-use>
  </dfw-use>
</body>
</html>
"##;
const LAYOUT_TASK_SCREEN: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Scan</title>
  <link rel="stylesheet" href="../../system/components.css">
  <style>body { margin: 0; font: 16px / 1.5 sans-serif; }</style>
</head>
<body>
  <dfw-use c="app-shell" id="shell">
    <dfw-use c="page" variant="task" id="t.page">
      <h1 data-dfw-id="t.title">Scan the next item</h1>
    </dfw-use>
  </dfw-use>
</body>
</html>
"##;
const LAYOUT_MASTERS: &str = r##"<dfw-component name="app-shell" group="Frame" description="The frame of every screen: a bar, the main region and a footer kept at the bottom of the window (sticky footer).">
<style>
.shell { min-height: 100vh; display: grid; grid-template-rows: auto minmax(0, 1fr) auto; background: #f4f4f2; }
.shell__bar { padding: 16px 32px; background: #ffffff; border-bottom: 1px solid #d8d8d2; }
.shell__foot { padding: 24px 32px; border-top: 1px solid #d8d8d2; }
</style>
<template>
<div class="shell"><header class="shell__bar">Shop</header><main><dfw-slot></dfw-slot></main><footer class="shell__foot">Free shipping from 40 EUR</footer></div>
</template>
</dfw-component>
<dfw-component name="page" group="Frame" variants="flow task" description="The layout of a screen: flow pages scroll, a task page fits the window and gives its spare height a job.">
<style>
.page { display: grid; gap: 24px; padding: 32px; max-width: 1280px; margin: 0 auto; align-content: start; }
.page--task { height: 100%; }
</style>
<template>
<div class="page page--{{variant}}"><dfw-slot></dfw-slot></div>
</template>
</dfw-component>
<dfw-component name="product-card" group="Shop" props="name, origin, price" description="A product in a grid. Its grid has no minmax(0, 1fr) track and its meta line does not wrap, so a long origin and price push the image and the price past the card's border.">
<style>
.pc { display: grid; gap: 8px; padding: 12px; background: #ffffff; border: 1px solid #d8d8d2; border-radius: 12px; color: #25231d; text-decoration: none; }
.pc__img { aspect-ratio: 4 / 3; border-radius: 8px; background: #dfe6dc; }
.pc__name { font: 400 19px / 1.25 serif; }
.pc__meta { display: flex; justify-content: space-between; gap: 8px; white-space: nowrap; font: 400 13px / 1.4 sans-serif; }
</style>
<template>
<a class="pc" href="#"><div class="pc__img"></div><span class="pc__name">{{name}}</span><span class="pc__meta"><span>{{origin}}</span><span class="pc__price">from {{price}}</span></span></a>
</template>
</dfw-component>
"##;

/// The project of the spill and short-page test: a sticky-footer shell, a page and a card
/// master whose grid track grows past the card (one file of masters), a short page, a list with
/// short states and a task page.
fn layout_project() -> Vec<(String, &'static str)> {
    vec![
        (rel::MANIFEST.to_string(), LAYOUT_MANIFEST),
        (rel::screen(&screen_page("grid")), LAYOUT_GRID_SCREEN),
        (rel::screen(&screen_page("list")), LAYOUT_LIST_SCREEN),
        (rel::screen(&screen_page("short")), LAYOUT_SHORT_SCREEN),
        (rel::screen(&screen_page("task")), LAYOUT_TASK_SCREEN),
        (rel::component(fixture::APP_SHELL_MASTER), LAYOUT_MASTERS),
    ]
}

/// layout: a part that sticks out of its card is an `overflow` finding, once per master; a
/// short page under a sticky footer and the loading, empty and error states are no voids; a
/// task page that ends early still is one (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn layout_check_finds_spill_and_spares_short_pages_and_states() {
    let sb = sandbox("spill");
    let root = sb.join("project");
    for (file, text) in layout_project() {
        write(&root, &file, text);
    }
    let args = [
        command::LAYOUT,
        sub::CHECK,
        "--states",
        "--no-system",
        "--no-stress",
        flag::JSON,
    ];
    let (_, stdout, stderr) = dfw(&sb, &args, "");
    /// The key of a finding's text, and the task page's two voids (a band and a sparse screen).
    const MESSAGE: &str = "message";
    const TASK_VOID: &str = "void task/a @ desktop";
    let all = findings(&stdout);
    let found: Vec<String> = all
        .iter()
        .map(|f| {
            let at = f[MESSAGE].as_str().unwrap().split(':').next().unwrap();
            format!("{} {at}", f["rule"].as_str().unwrap())
        })
        .collect();
    assert_eq!(
        found,
        ["overflow grid/a @ desktop", TASK_VOID, TASK_VOID],
        "{all:#?} {stderr}"
    );
    let spill = all[0][MESSAGE].as_str().unwrap();
    assert!(
        spill.contains("\"div.pc__img\" sticks out of \"g.c1\" by ")
            && spill.contains("(and in 2 more instance(s) of its master)"),
        "{spill}"
    );
    assert_no_browser_left(&sb);
}

/// A wall with a picture as its background and a note on it, the note under a picture, a picture
/// over the note of somebody else, a component as wide as the window (and one that says so), and a
/// panel that shows nothing.
const EXAMPLE_MASTERS: &str = r##"<dfw-component name="wall" variants="under over flow window screen" fullscreen="screen" description="A wall with a picture.">
<style>
.wall { position: relative; width: 480px; padding: 20px; }
.wall__pic { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
.wall--over .wall__pic { z-index: 1; }
.wall--flow .wall__pic { position: static; height: 60px; }
.wall--window, .wall--screen { width: 100vw; height: calc(100dvh - 64px); margin-inline: calc(50% - 50vw); padding: 0; }
</style>
<template><section class="wall wall--{{variant}}"><img class="wall__pic" alt="" src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' height='10'%3E%3Crect width='10' height='10' fill='teal'/%3E%3C/svg%3E"><dfw-slot></dfw-slot></section></template>
<dfw-examples>
<dfw-use c="wall" variant="under"><dfw-use c="note">On the wall</dfw-use></dfw-use>
<dfw-use c="wall" variant="window"></dfw-use>
<dfw-use c="wall" variant="screen"></dfw-use>
</dfw-examples>
</dfw-component>
<dfw-component name="note" description="A note.">
<style>.note { position: relative; width: 230px; height: 112px; background: #fe9; }</style>
<template><div class="note"><dfw-slot></dfw-slot></div></template>
<dfw-examples><dfw-use c="note">A note</dfw-use></dfw-examples>
</dfw-component>
<dfw-component name="panel" description="A panel.">
<style>.panel:not([open]) { display: none; }</style>
<template><div class="panel"><dfw-slot></dfw-slot></div></template>
<dfw-examples><dfw-use c="panel">Closed</dfw-use></dfw-examples>
</dfw-component>"##;

/// A picture under what its own component holds is that component's background, wherever on the
/// page it lies; one that covers it, and a picture of another component, are overlaps (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn a_picture_under_what_its_component_holds_is_no_overlap() {
    const WALL: &str = "wall";
    let sb = sandbox("background");
    let root = sb.join("project");
    let note = |text: &str| format!("<dfw-use c=\"note\">{text}</dfw-use>");
    let body = [
        "<head><meta charset=\"utf-8\"><dfw-head></dfw-head></head><body><main>".to_string(),
        format!("<dfw-use c=\"wall\" variant=\"under\" id=\"first\">{}</dfw-use>", note("First")),
        "<div style=\"height:2400px\"></div>".to_string(),
        format!("<dfw-use c=\"wall\" variant=\"under\" id=\"far\">{}</dfw-use>", note("Far")),
        format!("<dfw-use c=\"wall\" variant=\"over\" id=\"cover\">{}</dfw-use>", note("Covered")),
        format!("<dfw-use c=\"wall\" variant=\"flow\" id=\"pushed\"><div style=\"margin-top:-40px\">{}</div></dfw-use>", note("Pushed")),
        "<dfw-use c=\"wall\" variant=\"under\" id=\"alone\"><div style=\"height:112px\"></div></dfw-use>".to_string(),
        format!("<div style=\"margin-top:-130px;padding-left:20px\">{}</div></main></body>", note("Beside")),
    ];
    design(
        &root,
        &[(
            WALL,
            &format!("<!doctype html><html lang=\"en\">{}</html>", body.concat()),
        )],
    );
    write(
        &root,
        &rel::component(fixture::APP_SHELL_MASTER),
        EXAMPLE_MASTERS,
    );
    let args = [
        command::LAYOUT,
        sub::CHECK,
        "--no-system",
        "--no-stress",
        "--bp",
        "desktop",
        flag::JSON,
    ];
    let (_, stdout, stderr) = dfw(&sb, &args, "");
    let overlaps: Vec<String> = findings(&stdout)
        .iter()
        .filter(|f| f["rule"] == "overlap")
        .map(|f| f["message"].as_str().unwrap().to_string())
        .collect();
    let of = |id: &str| {
        overlaps
            .iter()
            .filter(|m| m.contains(&format!("\"{id}\"")))
            .count()
    };
    assert_eq!([of("first"), of("far")], [0, 0], "{overlaps:#?} {stderr}");
    assert!(of("cover") > 0 && of("alone") > 0, "{overlaps:#?}");
    assert!(of("pushed") > 0, "{overlaps:#?}");
    assert_no_browser_left(&sb);
}

/// Masters whose parts lie out of their own box on purpose, and one that is closed.
const LAID_MASTERS: &str = r##"<dfw-component name="tip" description="A button with its tip.">
<style>.tip { position: relative; display: inline-block; width: 60px; } .tip__text { position: absolute; bottom: calc(100% + 8px); left: 50%; width: 260px; height: 90px; transform: translateX(-50%); background: #222; color: #fff; }</style>
<template><span class="tip">Save<span class="tip__text" role="tooltip">Saves the work</span></span></template>
<dfw-examples><dfw-use c="tip"></dfw-use></dfw-examples>
</dfw-component>
<dfw-component name="ask" description="A question over the page.">
<style>.ask { position: fixed; top: 50%; left: 50%; width: 480px; height: 640px; transform: translate(-50%, -50%); background: #fff; border: 1px solid #333; }</style>
<template><div class="ask" role="dialog" aria-label="Question">Really?</div></template>
<dfw-examples><dfw-use c="ask"></dfw-use></dfw-examples>
</dfw-component>
<dfw-component name="drawer" description="A drawer at the side.">
<style>.drawer { position: fixed; top: 0; left: 0; width: 280px; height: 300px; transform: translateX(-110%); background: #eee; }</style>
<template><div class="drawer">Menu</div></template>
<dfw-examples><dfw-use c="drawer"></dfw-use></dfw-examples>
</dfw-component>
<dfw-component name="spoken" description="A sign with a text for screen readers.">
<style>.spoken { position: relative; width: 120px; } .spoken__text { position: absolute; left: -9999px; width: 200px; }</style>
<template><div class="spoken">Sign<span class="spoken__text">What the sign means</span></div></template>
<dfw-examples><dfw-use c="spoken"></dfw-use></dfw-examples>
</dfw-component>
<dfw-component name="prized" description="A card with a badge at its upper edge.">
<style>.prized { position: relative; width: 220px; height: 90px; padding-top: 40px; background: #eee; } .prized__badge { position: absolute; top: -50px; left: 10px; width: 90px; height: 60px; background: #a33; color: #fff; }</style>
<template><div class="prized"><span class="prized__badge">New</span>Card</div></template>
<dfw-examples><dfw-use c="prized"></dfw-use></dfw-examples>
</dfw-component>"##;

/// A tip over its button, a dialog in the middle, a badge at the upper edge get the room they need
/// on the Design System page; what lies wholly beside the frame is not in the example, and an
/// example with nothing else shows nothing (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn parts_laid_out_of_their_box_are_no_overflow_of_the_example() {
    let sb = sandbox("laid");
    let root = sb.join("project");
    design(&root, &[]);
    write(
        &root,
        &rel::component(fixture::APP_SHELL_MASTER),
        LAID_MASTERS,
    );
    let args = [command::LAYOUT, sub::CHECK, "--no-stress", flag::JSON];
    let (_, stdout, stderr) = dfw(&sb, &args, "");
    let found: Vec<String> = findings(&stdout)
        .iter()
        .map(|f| format!("{}: {}", f["rule"], f["message"]))
        .filter(|f| f.contains("example"))
        .collect();
    assert_eq!(found.len(), 1, "{found:#?} {stderr}");
    assert!(
        found[0].contains("example-empty")
            && found[0].contains("1 example(s)")
            && found[0].contains("drawer"),
        "{found:#?}"
    );
    assert_no_browser_left(&sb);
}

/// On the Design System page an example wider than its frame is a MUST with the way out, one that
/// shows nothing a SHOULD; a variant declared as a whole screen is drawn as one (needs Chrome).
#[test]
#[ignore = "needs Chrome"]
fn layout_check_looks_at_the_examples_of_the_design_system_page() {
    let sb = sandbox("examples");
    let root = sb.join("project");
    design(&root, &[]);
    write(
        &root,
        &rel::component(fixture::APP_SHELL_MASTER),
        EXAMPLE_MASTERS,
    );
    let args = [command::LAYOUT, sub::CHECK, "--no-stress", flag::JSON];
    let (code, stdout, stderr) = dfw(&sb, &args, "");
    let found: Vec<(String, String)> = findings(&stdout)
        .iter()
        .map(|f| {
            ["rule", "message"]
                .map(|k| f[k].as_str().unwrap().to_string())
                .into()
        })
        .collect();
    let rules: Vec<&str> = found.iter().map(|(rule, _)| rule.as_str()).collect();
    assert_eq!(
        rules,
        ["example-overflow", "example-empty"],
        "{found:#?} {stderr}"
    );
    assert_eq!(code, 2);
    assert!(
        found[0]
            .1
            .contains("the example \"window\" of \"wall\" sticks out of its frame by "),
        "{found:#?}"
    );
    assert!(
        found[0]
            .1
            .contains("<dfw-component fullscreen=\"<variant>\">"),
        "{found:#?}"
    );
    assert!(
        found[1].1.contains("\"default\" of \"panel\""),
        "{found:#?}"
    );
    assert_no_browser_left(&sb);
}
