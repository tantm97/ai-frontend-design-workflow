//! A list of screenshots in one browser run, a few pages at a time.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

use super::cdp::{lock, Page, ShotOptions};
use super::launch::{fonts_ready, images_ready, open_renderer_with, LaunchOptions, Renderer};
use super::settle::{at_rest, Busy, Traffic};
use super::visit::{self, Answering, Given, Held, Step, Visit, Watch};
use crate::core::error::DfwError;
use crate::core::util::ensure_inside;

/// Pages rendered at the same time unless the caller says otherwise.
pub const CONCURRENCY: usize = 6;

/// One screenshot to take (`{ url, width, height, out, fullPage, selector, scale }`).
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// The PNG file to write (folders are created).
    pub out: PathBuf,
    /// The whole document (true) or only the viewport.
    pub full_page: bool,
    /// Only this element.
    pub selector: Option<String>,
    /// Device scale factor (1 = CSS pixels).
    pub scale: f64,
    /// The project `out` belongs to: then the PNG is never written through a link that leaves
    /// it (`write_atomic_inside`). `None` for a file the user named (`dfw shoot --url --out`).
    pub inside: Option<PathBuf>,
    /// The page has to be the one that was asked for: an answer of 400 and above, and a page that
    /// ended at another address (a sign-in page), are failures.
    pub stays: bool,
    /// How long to wait at most until the page is quiet (`browser::settle`): an app goes on
    /// loading after its load event. `None` for a page dfw draws, which is complete then.
    pub settles: Option<Duration>,
    /// What the page is opened with, and the steps in it.
    pub visit: Visit,
    /// Also read the text the page shows ([`ShotResult::texts`]).
    pub reads: bool,
}

/// The outcome of one job (`{ out, ok, error }`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShotResult {
    pub out: PathBuf,
    pub ok: bool,
    pub error: Option<String>,
    /// What the page was still doing when the wait ended (`Job::settles`): it may show an
    /// unfinished page.
    pub busy: Option<Busy>,
    /// The pieces of text the page shows, in their order (`Job::reads`). Of an app it can be
    /// somebody's data: compare it, and never print or store it.
    pub texts: Option<Vec<String>>,
    /// Where the steps led (`Visit::steps`), when that is another page than the one they began on.
    pub led_to: Option<String>,
    /// The page opened another window or tab, which is not in the picture.
    pub other_window: bool,
    /// Which answers went out in the place of the server's (`Visit::answers`), and when.
    pub given: Vec<Given>,
    /// The job failed at a step, and `out` shows the page as it was then.
    pub pictured: bool,
}

/// Results in the order of the jobs. A job that fails is reported in its result; only a browser
/// that cannot start is an error.
pub fn screenshot(jobs: &[Job], concurrency: usize) -> Result<Vec<ShotResult>, DfwError> {
    screenshot_with(jobs, concurrency, &LaunchOptions::default())
}

/// [`screenshot`] with launch options.
pub fn screenshot_with(
    jobs: &[Job],
    concurrency: usize,
    launch: &LaunchOptions,
) -> Result<Vec<ShotResult>, DfwError> {
    let renderer = open_renderer_with(launch)?;
    let results: Mutex<Vec<Option<ShotResult>>> = Mutex::new(vec![None; jobs.len()]);
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..concurrency.min(jobs.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(job) = jobs.get(i) else {
                    break;
                };
                let mut result = ShotResult {
                    out: job.out.clone(),
                    ..ShotResult::default()
                };
                match shoot(&renderer, job, &mut result) {
                    Ok(()) => result.ok = true,
                    Err(e) => {
                        result.error = Some(e.message().to_string());
                        forget(job);
                    }
                }
                lock(&results)[i] = Some(result);
            });
        }
    });
    renderer.close();
    let results = results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Ok(results
        .into_iter()
        .zip(jobs)
        // A worker that panicked left its job without a result.
        .map(|(result, job)| {
            result.unwrap_or_else(|| ShotResult {
                out: job.out.clone(),
                error: Some("screenshot worker stopped".to_string()),
                ..ShotResult::default()
            })
        })
        .collect())
}

/// Take the picture; `seen` gets what there is to say about it.
fn shoot(renderer: &Renderer, job: &Job, seen: &mut ShotResult) -> Result<(), DfwError> {
    let Visit {
        session,
        answers,
        steps,
    } = &job.visit;
    let page = if job.visit.is_apart() {
        let context = renderer.context_apart(job.scale)?;
        if let Some(session) = session {
            visit::sign_in(&context, session)?;
        }
        let mut page = context.new_page()?;
        page.set_viewport_size(job.width, job.height)?;
        page
    } else {
        renderer.page(job.width, job.height, job.scale)?
    };
    let shot = (|| {
        let watch = Watch::of(&page)?;
        // A page that opened a dialog fails for that, whatever came of it.
        let or_dialog = |why: DfwError| watch.check().err().unwrap_or(why);
        // "load" + fonts, not "network idle": the studio keeps a live-reload connection open.
        let held = Held::default();
        let traffic = job
            .settles
            .map(|limit| Traffic::of(&page, &held).map(|t| (t, limit)));
        let mut traffic = traffic.transpose()?;
        let answering = (!answers.is_empty()).then(|| Answering::of(&page, answers, &held));
        let answering = answering.transpose()?;
        page.goto(&job.url, 30_000).map_err(or_dialog)?;
        // The page of an app is not there yet: its route and its data come after "load".
        let mut settle = || {
            let (traffic, limit) = traffic.as_mut()?;
            traffic.settle(&page, *limit)
        };
        seen.busy = settle();
        let ended = || page.evaluate(WHERE, Some(&json!(job.url)));
        watch.check()?;
        // The steps begin on the page that was asked for.
        if job.stays && !steps.is_empty() {
            stayed(&ended()?)?;
        }
        // Another tab that was opened lies before the page.
        let shows = || match watch.saw_window() {
            true => page.to_front(),
            false => Ok(()),
        };
        for (i, step) in steps.iter().enumerate() {
            if let Some(answering) = &answering {
                answering.begin(i + 1);
            }
            let done = shows().and_then(|()| visit::take(&page, step, &watch));
            let done = done.and_then(|()| {
                seen.busy = settle();
                watch.check()
            });
            if let Err(why) = done {
                let place = ended().ok().and_then(|found| elsewhere(&found));
                // Of somebody who is signed in, nothing is kept that was not asked for.
                seen.pictured =
                    session.is_none() && shows().and_then(|()| capture(&page, job)).is_ok();
                let mut why = format!("step {} ({step}): {}", i + 1, why.message());
                if let Some(place) = place {
                    why.push_str(&format!("; the page is at {place} now"));
                }
                if watch.saw_window() {
                    why.push_str(
                        "; another window or tab was opened, and the steps stay in the first",
                    );
                }
                return Err(DfwError::new(why));
            }
        }
        if !steps.is_empty() {
            page.evaluate(TO_THE_TOP, None)?;
        }
        if job.settles.is_some() && page.evaluate(LOAD_ALL, None)? == Value::Bool(true) {
            seen.busy = settle();
        }
        shows()?;
        fonts_ready(&page, 3000)?;
        images_ready(&page, 3000)?;
        page.wait_for_timeout(60);
        capture(&page, job).map_err(or_dialog)?;
        watch.check()?;
        seen.other_window = watch.saw_window();
        // After the shot: a page can lead on by a script.
        if job.stays {
            let ended = ended()?;
            // A click may lead to another page of the app; nothing else does.
            if steps.iter().any(|step| matches!(step, Step::Click(_))) {
                seen.led_to = led_to(&ended)?;
            } else {
                stayed(&ended)?;
            }
        }
        if let Some(answering) = answering {
            answering.check()?;
            seen.given = answering.given();
        }
        // Only a hint is made of it, so a page that cannot be read is no failure.
        let texts = job.reads.then(|| page.evaluate(TEXTS, None).ok()).flatten();
        seen.texts = texts.and_then(|texts| serde_json::from_value(texts).ok());
        Ok(())
    })();
    page.close();
    shot
}

/// Of somebody who is signed in, no image of a page stays that was not the one asked for: whether it
/// was is known after the shot.
fn forget(job: &Job) {
    let inside = job.inside.as_deref();
    let is_ours = inside.is_none_or(|root| ensure_inside(root, &job.out).is_ok());
    if job.visit.session.is_some() && is_ours {
        let _ = fs::remove_file(&job.out);
    }
}

fn capture(page: &Page, job: &Job) -> Result<(), DfwError> {
    at_rest(page)?;
    let options = ShotOptions {
        path: Some(&job.out),
        inside: job.inside.as_deref(),
        full_page: job.full_page,
        selector: job.selector.as_deref(),
    };
    page.screenshot(&options).map(|_| ())
}

/// A step brings its element into view; a design is drawn from its top.
const TO_THE_TOP: &str = "() => scrollTo({ top: 0, left: 0, behavior: 'instant' })";

/// Ask now for the images and frames the page keeps for later (`loading="lazy"`): nobody scrolls to
/// them, and the picture shows the whole page. Whether there were any that had not come.
const LOAD_ALL: &str = r#"() => {
  let any = false;
  const ask = (root) => {
    for (const el of root.querySelectorAll('*')) {
      if (el.shadowRoot) ask(el.shadowRoot);
      if (el.loading !== 'lazy' || !el.getClientRects().length || (el.localName === 'img' && el.complete)) continue;
      el.loading = 'eager';
      any = true;
    }
  };
  ask(document);
  return any;
}"#;

/// The text nodes a page shows, those of open shadow roots too.
const TEXTS: &str = r"() => {
  const out = [];
  const read = (node) => {
    for (const child of node.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        const text = child.data.normalize('NFC').replace(/\s+/g, ' ').trim();
        const box = child.parentElement;
        if (text && !(box && getComputedStyle(box).visibility === 'hidden')) out.push(text);
      } else if (child.nodeType === Node.ELEMENT_NODE && !/^(script|style|noscript|template)$/i.test(child.tagName)) {
        if (getComputedStyle(child).display === 'none') continue;
        if (child.shadowRoot) read(child.shadowRoot);
        read(child);
      }
    }
  };
  if (document.body) read(document.body);
  return out;
}";

/// Where the page `asked` ended: its status, and `origin`, `path` and `hash`, each with the one
/// asked for. The browser reads both addresses, so another spelling of one path is no other path.
/// Of a fragment only a route counts (`#/cart`), and never what follows it: that can be a secret.
const WHERE: &str = r#"(asked) => {
  const nav = performance.getEntriesByType('navigation')[0];
  const want = new URL(asked);
  const routed = (hash) => (/^#!?\//.test(hash) ? hash.split(/[?&=]/)[0] : '');
  return {
    status: (nav && nav.responseStatus) || 0,
    origin: [location.origin, want.origin],
    path: [location.pathname, want.pathname],
    hash: [routed(location.hash), routed(want.hash)],
  };
}"#;

/// How the reason starts when a page ended at another address.
pub const ENDED_AT: &str = "ended at ";

/// Whether the page is the one that was asked for, by what [`WHERE`] says.
fn stayed(found: &Value) -> Result<(), DfwError> {
    match other_page(found)? {
        Some(place) => Err(DfwError::new(format!("{ENDED_AT}{place}"))),
        None => answered(found),
    }
}

/// The page of the app a click led to, when it is another one. A page of another origin and one the
/// server refused are no page of the app.
fn led_to(found: &Value) -> Result<Option<String>, DfwError> {
    let place = other_page(found)?;
    answered(found).map(|()| place)
}

/// Where the page is when that is not where it began, without the query.
fn elsewhere(found: &Value) -> Option<String> {
    other_page(found).unwrap_or_else(|out| {
        let place = out.message().trim_start_matches(ENDED_AT);
        Some(place.to_string())
    })
}

/// The path of the page when it is not the one that was asked for; another origin is an error.
fn other_page(found: &Value) -> Result<Option<String>, DfwError> {
    let pair = |key: &str| {
        let text = |i: usize| found[key][i].as_str().unwrap_or_default();
        (text(0), text(1))
    };
    let (origin, want_origin) = pair("origin");
    let ((path, want_path), (hash, want_hash)) = (pair("path"), pair("hash"));
    if origin != want_origin {
        return Err(DfwError::new(format!("{ENDED_AT}{origin}{path}{hash}")));
    }
    // An app that starts at `/` may add `#/` by itself.
    let same_path = path.trim_end_matches('/') == want_path.trim_end_matches('/');
    let bare = |hash: &str| hash.trim_end_matches(['/', '!', '#']).to_string();
    let same = same_path && bare(hash) == bare(want_hash);
    Ok((!same).then(|| format!("{path}{hash}")))
}

fn answered(found: &Value) -> Result<(), DfwError> {
    match found["status"].as_u64().unwrap_or(0) {
        0 => Err(DfwError::new(
            "the browser does not say how the server answered; update Chrome",
        )),
        status if status >= 400 => Err(DfwError::new(format!("answered {status}"))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::pixeldiff::decode_rgba;
    use crate::core::util::test_dir;
    use std::path::Path;
    use std::process::Command;
    use std::time::Instant;

    #[test]
    fn a_page_that_was_not_seen_is_named() {
        const HOST: &str = "http://localhost:3000";
        const PAGE: &str = "/cart";
        const CART: &str = "#/cart";
        const LOGIN: &str = "#/login";
        let at = |status: u64, origin: &str, path: &str, hash: [&str; 2]| {
            let found = json!({ "status": status, "origin": [origin, HOST], "path": [path, PAGE], "hash": hash });
            stayed(&found).map_err(|err| err.message().to_string())
        };
        let told = |status, origin: &str, path: &str| at(status, origin, path, ["", ""]);
        assert_eq!(told(200, HOST, PAGE), Ok(()));
        assert_eq!(told(304, HOST, "/cart/"), Ok(()));
        let login = told(200, HOST, "/login");
        assert_eq!(login.unwrap_err(), "ended at /login");
        for origin in [
            "http://id.example:3000",
            "http://localhost:4000",
            "https://localhost:3000",
        ] {
            let other = told(200, origin, PAGE);
            assert_eq!(other.unwrap_err(), format!("ended at {origin}/cart"));
        }
        let routed = |hash: [&str; 2]| at(200, HOST, PAGE, hash);
        for same in [[CART, CART], ["#/cart/", CART], ["#/", ""], ["#!/", ""]] {
            assert_eq!(routed(same), Ok(()), "{same:?}");
        }
        for other in [[LOGIN, CART], [LOGIN, ""], ["", CART]] {
            let want = format!("ended at /cart{}", other[0]);
            assert_eq!(routed(other).unwrap_err(), want);
        }
        assert_eq!(told(404, HOST, PAGE).unwrap_err(), "answered 404");
        assert!(told(0, HOST, PAGE).is_err());
        assert!(stayed(&Value::Null).is_err());
    }

    /// A click may lead to another page of the app, but not out of it.
    #[test]
    fn where_a_click_led_is_told_or_refused() {
        const LOGIN: &str = "/login";
        const HOST: &str = "http://localhost:3000";
        const PAGE: &str = "/cart";
        let at = |status: u64, origin: &str, path: &str| {
            let found = json!({ "status": status, "origin": [origin, HOST], "path": [path, PAGE], "hash": ["", ""] });
            led_to(&found).map_err(|err| err.message().to_string())
        };
        assert_eq!(at(200, HOST, PAGE), Ok(None));
        assert_eq!(at(200, HOST, LOGIN), Ok(Some(LOGIN.into())));
        assert_eq!(at(404, HOST, "/gone").unwrap_err(), "answered 404");
        let out = at(200, "http://id.example", PAGE).unwrap_err();
        assert_eq!(out, "ended at http://id.example/cart");
        let now = |origin: &str, path: &str| {
            elsewhere(&json!({ "origin": [origin, HOST], "path": [path, PAGE], "hash": ["", ""] }))
        };
        assert_eq!(now(HOST, PAGE), None);
        assert_eq!(now(HOST, LOGIN).as_deref(), Some(LOGIN));
        let out = now("http://id.example:81", LOGIN);
        assert_eq!(out.as_deref(), Some("http://id.example:81/login"));
    }

    fn job(url: &str, out: PathBuf) -> Job {
        Job {
            url: url.to_string(),
            width: 320,
            height: 200,
            out,
            full_page: true,
            selector: None,
            scale: 1.0,
            inside: None,
            stays: false,
            settles: None,
            visit: Visit::default(),
            reads: false,
        }
    }

    /// A small app: `/<name>` shows a white placeholder and loads its page, which is green, with
    /// `import()`. `/events` never ends.
    fn app() -> String {
        const LATE: &str = "import('/late.js');";
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                std::thread::spawn(move || answer(stream));
            }
        });
        fn answer(mut stream: std::net::TcpStream) {
            use std::io::{BufRead, BufReader, Write};
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().and_then(Result::ok).unwrap_or_default();
            while lines
                .next()
                .and_then(Result::ok)
                .is_some_and(|l| !l.is_empty())
            {}
            let path = first.split(' ').nth(1).unwrap_or_default().to_string();
            let script = match path.as_str() {
                "/module" => LATE.to_string(),
                "/timer" => "setTimeout(() => import('/now.js'), 450);".to_string(),
                "/stream" => format!("new EventSource('/events');{LATE}"),
                "/fetched-stream" => format!("fetch('/events');{LATE}"),
                "/polls" => format!("setInterval(() => fetch('/poll'), 100);{LATE}"),
                "/worker" => format!("new Worker('/late.js');new SharedWorker('/late.js');{LATE}"),
                "/leads-on" => {
                    "fetch('/events-later');setTimeout(() => location.href = '/module', 100);".to_string()
                }
                "/sprite" => {
                    "setTimeout(() => document.body.innerHTML = '<svg width=\"100%\" height=\"200\"><use href=\"/late.svg#a\"/></svg>', 100);".to_string()
                }
                "/hangs" => "fetch('/events-later');".to_string(),
                "/animates" => format!(
                    "let i = 0; setInterval(() => (document.body.dataset.at = i++), 50);{LATE}"
                ),
                "/lazy" => {
                    "document.body.innerHTML = '<p style=\"height:5000px\"></p><img loading=\"lazy\" src=\"/late.svg\" width=\"320\" height=\"200\">';".to_string()
                }
                _ => String::new(),
            };
            if path == "/events-later" {
                std::thread::sleep(Duration::from_secs(60));
            }
            let (kind, body) = match path.as_str() {
                "/late.js" | "/now.js" => {
                    if path == "/late.js" {
                        std::thread::sleep(Duration::from_millis(400));
                    }
                    let page = "document.body.innerHTML = '<div style=\"height:200px;background:#00c800\"></div>';";
                    ("text/javascript", page.to_string())
                }
                "/late.svg" => {
                    std::thread::sleep(Duration::from_millis(1500));
                    let green = "<rect id='a' width='9999' height='200' fill='#00c800'/>";
                    ("image/svg+xml", format!("<svg xmlns='http://www.w3.org/2000/svg'>{green}</svg>"))
                }
                "/events" => ("text/event-stream", ": open\n\n".to_string()),
                "/poll" => ("text/plain", "nothing new".to_string()),
                _ => ("text/html", format!("<body style='margin:0;background:#fff'>Loading<script type=module>{script}</script>")),
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\nconnection: close\r\n\r\n{body}"
            );
            let _ = stream.write_all(head.as_bytes());
            if path == "/events" {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
        address
    }

    /// The page of an app is shot when it is there, not its placeholder; one that never comes to
    /// rest is shot at the limit and says so.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_page_that_loads_after_its_load_event_is_waited_for() {
        const LIMIT: Duration = Duration::from_secs(6);
        const STILL: &str = "still";
        const GREEN: [u8; 3] = [0, 200, 0];
        let dir = test_dir("settle");
        let app = app();
        let shoot = |names: &[&str], settles: Option<Duration>| {
            let jobs: Vec<Job> = names
                .iter()
                .map(|name| Job {
                    settles,
                    ..job(&format!("{app}/{name}"), dir.join(format!("{name}.png")))
                })
                .collect();
            let started = Instant::now();
            let results = screenshot(&jobs, CONCURRENCY).unwrap();
            (results, started.elapsed())
        };
        let loaded = |name: &str, result: &ShotResult| {
            assert!(result.ok, "{result:?}");
            let image = decode_rgba(&result.out).unwrap();
            let middle = (image.w * 100 + image.w / 2) as usize * 4;
            let shown = [0, 1, 2].map(|i| image.rgba[middle + i]);
            assert_eq!(shown, GREEN, "{name}: the placeholder was shot");
        };
        let quiet = [
            "module",
            "timer",
            "stream",
            "fetched-stream",
            "worker",
            "leads-on",
            "sprite",
        ];
        // An image far below, which the page keeps for whoever scrolls there.
        let (results, _) = shoot(&["lazy"], Some(LIMIT));
        let image = decode_rgba(&results[0].out).unwrap();
        let below = (image.w * (image.h - 100) + image.w / 2) as usize * 4;
        assert_eq!(image.rgba[below..below + 3], GREEN, "the image is there");
        let (results, _) = shoot(&quiet, Some(LIMIT));
        for (name, result) in quiet.iter().zip(&results) {
            loaded(name, result);
            assert_eq!(result.busy, None, "{name}");
        }
        let restless = ["polls", "animates"];
        let (results, took) = shoot(&restless, Some(LIMIT));
        for (name, result) in restless.iter().zip(&results) {
            loaded(name, result);
            let changing = matches!(result.busy, Some(Busy::Changing { .. }));
            assert!(changing, "{name}: {:?}", result.busy);
        }
        // An answer that never comes.
        let (results, _) = shoot(&["hangs"], Some(LIMIT));
        let busy = results[0].busy.as_ref();
        let hangs =
            matches!(busy, Some(Busy::Loading { open, .. }) if open[0].ends_with("/events-later"));
        assert!(hangs, "{busy:?}");
        assert!(took < LIMIT * 5, "{took:?}");
        // The price for a page that is complete with its load event; the best of three, since a
        // browser starts for each.
        let price = |settles| {
            let once = |_| {
                let (results, took) = shoot(&[STILL], settles);
                assert_eq!(results[0].busy, None);
                took
            };
            (0..3).map(once).min().unwrap()
        };
        let (plain, waited) = (price(None), price(Some(LIMIT)));
        println!("a page at rest: {plain:?} without the wait, {waited:?} with it");
        assert!(waited < plain + LIMIT / 2, "{plain:?} {waited:?}");
    }

    /// The processes of the browser with its profile in `tmp` that stay. A killed process is still
    /// listed for a moment: wait for the end.
    fn left(tmp: &Path) -> String {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !listed(tmp).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        listed(tmp)
    }

    fn assert_nothing_left(tmp: &Path) {
        assert_eq!(left(tmp), "", "browser processes left behind");
        assert_eq!(std::fs::read_dir(tmp).unwrap().count(), 0, "profile left");
    }

    /// The process ids whose command line names `what`.
    fn listed(what: &Path) -> String {
        let mut pgrep = Command::new("pgrep");
        let found = pgrep.args(["-f", &what.display().to_string()]).output();
        String::from_utf8_lossy(&found.unwrap().stdout).into_owned()
    }

    /// The network service is stopped, so it cannot end by itself: only dfw ends it.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_helper_that_hangs_ends_with_a_real_browser() {
        let dir = test_dir("hang");
        let tmp = dir.join("tmp");
        std::fs::create_dir(&tmp).unwrap();
        let renderer = open_renderer_with(&LaunchOptions {
            temp_dir: Some(tmp.clone()),
            ..LaunchOptions::default()
        })
        .unwrap();
        let service = || {
            let helpers = listed(Path::new("utility-sub-type=network"));
            let ours = listed(&tmp);
            let found = helpers.lines().find(|pid| ours.lines().any(|p| p == *pid));
            found.map(str::to_string)
        };
        let deadline = Instant::now() + Duration::from_secs(15);
        while service().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let pid = service().expect("the network service of the browser");
        let signal = |name: &str| Command::new("kill").args([name, &pid]).status();
        assert!(signal("-STOP").unwrap().success());
        renderer.close();
        let stays = left(&tmp);
        if !stays.is_empty() {
            let _ = signal("-KILL");
        }
        assert_eq!(stays, "", "a helper outlives the browser");
        assert_nothing_left(&tmp);
    }

    /// A page goes on being drawn while later ones are open. Before, as a tab that they covered, it
    /// was hidden, and its picture could be an old frame in the size of the browser window, repeated
    /// over the whole picture.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_page_is_drawn_while_later_ones_are_open() {
        let renderer = open_renderer_with(&LaunchOptions::default()).unwrap();
        let pages = [390, 834, 1440].map(|width| renderer.page(width, 844, 1.0).unwrap());
        let seen = pages.each_ref().map(|page| {
            page.goto("data:text/html,<p>drawn", 10_000).unwrap();
            page.evaluate("() => document.visibilityState", None)
                .unwrap()
        });
        renderer.close();
        assert_eq!(seen, ["visible"; 3]);
    }

    /// The picture itself: the band at the top of a page is there once. The old frame was a matter
    /// of time, in about one of five browsers: twelve of them.
    #[test]
    #[ignore = "needs Chrome"]
    fn the_top_of_a_page_is_not_repeated_in_its_picture() {
        let dir = test_dir("shots-repeated");
        let page = "data:text/html,<body style='margin:0;background:%23fff'><div style='height:100px;background:%23d03030'></div><div style='height:972px'></div></body>";
        let wrong = (0..12).filter(|round| {
            let jobs = [390, 834].map(|width| Job {
                width,
                height: 844,
                ..job(page, dir.join(format!("{round}-{width}.png")))
            });
            let results = screenshot(&jobs, CONCURRENCY).unwrap();
            assert!(results.iter().all(|r| r.ok), "{results:?}");
            jobs.iter().any(|job| {
                let image = decode_rgba(&job.out).unwrap();
                let below = (image.w * 100 * 4) as usize;
                image.rgba[below..].iter().any(|part| *part != 0xff)
            })
        });
        assert_eq!(wrong.count(), 0, "browsers with a repeated picture");
    }

    /// A page taller than one picture of the browser can be is whole: its end is its end, and not
    /// its top once more.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_very_tall_page_is_not_repeated_from_its_top() {
        let dir = test_dir("tall");
        let tmp = dir.join("tmp");
        std::fs::create_dir(&tmp).unwrap();
        let file = dir.join("tall.png");
        let page = "data:text/html,<body style='margin:0;background:%23fff'><div style='height:100px;background:%23d03030'></div><div style='height:19800px'></div><div style='height:100px;background:%230000ff'></div></body>";
        let launch = LaunchOptions {
            temp_dir: Some(tmp),
            ..LaunchOptions::default()
        };
        let results = screenshot_with(&[job(page, file.clone())], 1, &launch).unwrap();
        assert!(results[0].ok, "{results:?}");
        let image = decode_rgba(&file).unwrap();
        assert_eq!((image.w, image.h), (320, 20_000));
        let at = |y: usize| &image.rgba[y * 320 * 4..][..3];
        let white = [255, 255, 255];
        assert_eq!([at(50), at(16_434)], [&[208, 48, 48], &white]);
        assert_eq!([at(19_899), at(19_950)], [&white, &[0, 0, 255]]);
    }

    /// Real browser: viewport, full page, element and scale screenshots, a failing job, and
    /// no browser or profile left behind.
    #[test]
    #[ignore = "needs Chrome"]
    fn screenshots_in_a_real_browser() {
        let dir = test_dir("shots");
        let tmp = dir.join("tmp");
        std::fs::create_dir(&tmp).unwrap();
        // The shot of each job, by what it shows.
        const FULL: &str = "full.png";
        const VIEWPORT: &str = "deep/er/viewport.png";
        const BOX: &str = "box.png";
        const MISSING: &str = "missing.png";
        const RETINA: &str = "retina.png";
        let page = "data:text/html,<body style='margin:0;background:%23fff'><div id='box' style='width:100px;height:50px;background:%23d03030'></div><div style='height:900px'></div></body>";
        let jobs = vec![
            job(page, dir.join(FULL)),
            Job {
                full_page: false,
                ..job(page, dir.join(VIEWPORT))
            },
            Job {
                selector: Some("#box".into()),
                ..job(page, dir.join(BOX))
            },
            Job {
                selector: Some("#missing".into()),
                ..job(page, dir.join(MISSING))
            },
            Job {
                full_page: false,
                scale: 2.0,
                inside: None,
                ..job(page, dir.join(RETINA))
            },
            job("http://127.0.0.1:9/refused", dir.join("refused.png")),
        ];
        let launch = LaunchOptions {
            temp_dir: Some(tmp.clone()),
            ..LaunchOptions::default()
        };
        let results = screenshot_with(&jobs, 3, &launch).unwrap();
        let ok: Vec<bool> = results.iter().map(|r| r.ok).collect();
        assert_eq!(ok, [true, true, true, false, true, false], "{results:?}");
        assert_eq!(
            results[3].error.as_deref(),
            Some("selector not found: #missing")
        );
        assert!(
            results[5]
                .error
                .as_deref()
                .unwrap()
                .starts_with("cannot open http://127.0.0.1:9/refused: net::ERR_"),
            "{results:?}"
        );
        let size = |name: &str| {
            let image = decode_rgba(&dir.join(name)).unwrap();
            (image.w, image.h)
        };
        assert_eq!(size(FULL), (320, 950));
        assert_eq!(size(VIEWPORT), (320, 200));
        assert_eq!(size(BOX), (100, 50));
        assert_eq!(size(RETINA), (640, 400));
        let red = decode_rgba(&dir.join(BOX)).unwrap();
        assert_eq!(&red.rgba[..4], [0xd0, 0x30, 0x30, 0xff]);
        assert!(!dir.join(MISSING).exists());
        assert_eq!(
            std::fs::read_dir(&tmp).unwrap().count(),
            0,
            "profile removed"
        );
        assert_nothing_left(&tmp);
    }
}
