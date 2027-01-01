//! When the page of an app is ready to be looked at. An app goes on after its load event: it loads
//! a route with `import()`, asks for data, draws. It is ready when for a short time no request is
//! under way and nothing in the document changes. "Network idle" alone would not do: a dev server
//! keeps a socket or an event stream open for as long as the page lives. And how a page comes to
//! rest before it is measured: its transitions and animations at their end.

use std::collections::HashMap;
use std::fmt;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cdp::{key, lock, method, Incoming, ListenerGuard, Page};
use super::visit::Held;
use crate::core::error::DfwError;

/// How long the page of an app may go on loading before it is shot all the same: a dev server
/// builds a page when it is asked for the first time.
pub const APP_SETTLES: Duration = Duration::from_secs(10);
/// How long nothing may happen. It bridges a short timer in the app, and is what the wait costs a
/// page that is complete with its load event.
const QUIET: Duration = Duration::from_millis(600);
/// How soon a request that is held after it was told is seen to be one.
const LOOKS_AGAIN: Duration = Duration::from_millis(100);
/// The pause before a page that has just changed is watched again.
const PAUSE: Duration = Duration::from_millis(20);
/// Requests that stay open or that no picture waits for, by the type the browser gives them. A
/// WebSocket is no request at all in the protocol.
const LASTING: [&str; 6] = [
    "EventSource",
    "Manifest",
    "Media",
    "Ping",
    "Prefetch",
    "CSPViolationReport",
];
/// The type of what has none of its own, and what started it when that was no part of the page: the
/// icon of the tab, which a browser asks for after the load event. An SVG sprite and a preload are
/// `Other` too, started by the page.
const OTHER: (&str, &str) = ("Other", "other");
/// The reason of a detached frame that lives on.
const SWAP: &str = "swap";
/// The answer to a `fetch` that is an event stream too.
const EVENT_STREAM: &str = "text/event-stream";

/// Resolves to true after `ms` without a change of the document or an open shadow root in it, and
/// to false at the first change.
const STILL: &str = "(ms) => new Promise((done) => {
  const end = (still) => { seen.disconnect(); clearTimeout(timer); done(still); };
  const seen = new MutationObserver(() => end(false));
  const timer = setTimeout(() => end(true), ms);
  const watch = (root) => {
    seen.observe(root, { subtree: true, childList: true, characterData: true, attributes: true });
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) watch(el.shadowRoot);
  };
  watch(document);
})";

/// Brings what moves to its end: a transition has its last value, an animation that ends has ended
/// (with what it leaves on the element), one that never ends is taken off. The end of one can start
/// the next, at once (an inherited colour) or in a handler, so it looks again after the next frame.
/// What the author paused stays.
const AT_REST: &str = "async () => {
  const end = () => {
    for (let round = 0; round < 50; round++) {
      const moving = document.getAnimations().filter((a) => a.playState === 'running');
      if (!moving.length) return round > 0;
      for (const a of moving) {
        const ends = a.effect ? a.effect.getComputedTiming().endTime : 0;
        try {
          if (Number.isFinite(ends)) a.finish();
          else a.cancel();
        } catch {
          a.cancel();
        }
      }
    }
    return false;
  };
  const frame = () => new Promise((done) => { requestAnimationFrame(done); setTimeout(done, 100); });
  for (let i = 0; i < 5 && end(); i++) await frame();
}";

/// Sound and film at their start, a film with its poster, and what moves inside an `<svg>` of the page
/// or an SVG file at its end. Other animated picture files stand still by a switch of the browser
/// (`launch.rs`). The bundle of `core/studio/rest/`, whose value is `dfwRest`.
const MEDIA_AT_REST: &str = "rest.js";

/// Bring the page to the state a person sees once nothing moves any more. Before anything is measured
/// or pictured, after the last change of its theme or state: a colour read in the middle of a
/// transition is none the design has.
pub fn at_rest(page: &Page) -> Result<(), DfwError> {
    page.evaluate(AT_REST, None)?;
    let rest = crate::assets::studio_text(MEDIA_AT_REST)
        .ok_or_else(|| DfwError::internal(format!("core/studio/{MEDIA_AT_REST} is missing")))?;
    let rest = format!("async () => {{ {rest}\nawait dfwRest.atRest(); }}");
    page.evaluate(&rest, None).map(|_| ())
}

/// How many open requests a message names.
const NAMED: usize = 3;

/// What a page was still doing when the wait for it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    /// Something the page asked for had not come: the picture may show an unfinished page. `open`
    /// has the addresses, without query.
    Loading { open: Vec<String>, after: Duration },
    /// Everything had come, and the page goes on: it animates by script, or asks again and again.
    Changing { after: Duration },
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Busy::Loading { open, after } => {
                let named = open[..open.len().min(NAMED)].join(", ");
                let more = match open.len().saturating_sub(NAMED) {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                write!(
                    f,
                    "still loading after {} s ({named}{more})",
                    after.as_secs()
                )
            }
            Busy::Changing { after } => write!(f, "still changing after {} s", after.as_secs()),
        }
    }
}

/// One request, and the document it belongs to.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    /// [`plain_address`].
    address: String,
    frame: String,
    loader: String,
}

/// `url` without user, password, query and fragment, which can hold what nobody should read. Of an
/// address that is its own content only the scheme.
fn plain_address(url: &str) -> String {
    const DATA: &str = "data:";
    if url
        .get(..DATA.len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(DATA))
    {
        return DATA.to_string();
    }
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = host.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{host}{path}")
}

fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

/// The requests of a page under way, by id.
#[derive(Debug, Default)]
struct Requests {
    open: HashMap<String, Request>,
}

impl Requests {
    /// Take in one event of the page; whether it is about a request a picture waits for.
    fn take(&mut self, event: &str, params: &Value) -> bool {
        let of = |name: &str| text(params.get(name));
        let id = of(key::REQUEST_ID);
        match event {
            method::NETWORK_REQUEST_WILL_BE_SENT => self.begin(params),
            method::NETWORK_RESPONSE_RECEIVED => {
                let response = params.get(key::RESPONSE);
                let kind = text(response.and_then(|r| r.get(key::MIME_TYPE)));
                kind == EVENT_STREAM && self.open.remove(id).is_some()
            }
            method::NETWORK_LOADING_FINISHED | method::NETWORK_LOADING_FAILED => {
                self.open.remove(id).is_some()
            }
            // The end of a request is not told when its document is gone.
            method::PAGE_FRAME_NAVIGATED => {
                let frame = |name: &str| text(params.get(key::FRAME).and_then(|f| f.get(name)));
                let (own, loader) = (frame(key::ID), frame(key::LOADER_ID));
                let whole_page = frame(key::PARENT_ID).is_empty();
                self.keep(|r| r.loader == loader || !(whole_page || r.frame == own))
            }
            method::PAGE_FRAME_DETACHED if of(key::REASON) != SWAP => {
                self.keep(|request| request.frame != of(key::FRAME_ID))
            }
            _ => false,
        }
    }

    fn begin(&mut self, params: &Value) -> bool {
        let of = |name: &str| text(params.get(name));
        let (kind, loader) = (of(key::TYPE), of(key::LOADER_ID));
        let started = text(params.get(key::INITIATOR).and_then(|i| i.get(key::TYPE)));
        // The script of a worker belongs to no document, and its end is told to the worker alone.
        let counts = !LASTING.contains(&kind) && (kind, started) != OTHER && !loader.is_empty();
        let url = text(params.get(key::REQUEST).and_then(|r| r.get(key::URL)));
        if counts {
            let request = Request {
                address: plain_address(url),
                frame: of(key::FRAME_ID).to_string(),
                loader: loader.to_string(),
            };
            self.open.insert(of(key::REQUEST_ID).to_string(), request);
        }
        counts
    }

    /// Forget the requests `stays` refuses; whether there were any.
    fn keep(&mut self, stays: impl Fn(&Request) -> bool) -> bool {
        let before = self.open.len();
        self.open.retain(|_, request| stays(request));
        self.open.len() != before
    }
}

/// The traffic of one page from the moment it was made: before the page is opened.
pub struct Traffic {
    events: Receiver<Incoming>,
    _listener: ListenerGuard,
    requests: Requests,
    held: Held,
}

impl Traffic {
    /// `held`: the requests nobody will answer, which are not waited for.
    pub fn of(page: &Page, held: &Held) -> Result<Traffic, DfwError> {
        let (tx, events) = mpsc::channel();
        let listener = page.listen(tx);
        page.send(method::NETWORK_ENABLE, json!({}))?;
        Ok(Traffic {
            events,
            _listener: listener,
            requests: Requests::default(),
            held: Arc::clone(held),
        })
    }

    /// Take in what has arrived; whether a request began or ended. `None`: the browser is gone.
    fn arrived(&mut self) -> Option<bool> {
        let mut any = false;
        loop {
            match self.events.try_recv() {
                Ok(Incoming::Event { method, params }) => {
                    any |= self.requests.take(&method, &params);
                }
                Ok(Incoming::Reply { .. }) => {}
                Err(TryRecvError::Empty) => return Some(any),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }

    /// Wait until the page is quiet. After `limit` it gives up, after a moment more when a request
    /// is open then. What the page was still doing; `None` when it came to rest.
    pub fn settle(&mut self, page: &Page, limit: Duration) -> Option<Busy> {
        let left_until = |end: Instant| end.saturating_duration_since(Instant::now());
        let end = Instant::now() + limit;
        loop {
            // Without a browser the next command says so.
            self.arrived()?;
            let held = lock(&self.held).clone();
            self.requests.open.retain(|id, _| !held.contains(id));
            if !self.requests.open.is_empty() {
                // A short request of a page that polls can be open at the limit by chance.
                let left = left_until(end + QUIET);
                if left.is_zero() {
                    let open = self.requests.open.values().map(|r| r.address.clone());
                    let mut open: Vec<String> = open.collect();
                    open.sort();
                    return Some(Busy::Loading { open, after: limit });
                }
                if let Ok(Incoming::Event { method, params }) =
                    self.events.recv_timeout(left.min(LOOKS_AGAIN))
                {
                    self.requests.take(&method, &params);
                }
                continue;
            }
            if left_until(end) < QUIET {
                return Some(Busy::Changing { after: limit });
            }
            // A page that leads on while it is watched ends the watch with an error.
            let still = page.evaluate(STILL, Some(&json!(QUIET.as_millis() as u64)));
            let still = still.is_ok_and(|still| still == Value::Bool(true));
            if !self.arrived()? && still {
                return None;
            }
            std::thread::sleep(PAUSE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A theme that changes a colour over ten seconds, an entrance from nothing that waits first, a
    /// pulse without end, and an entrance the author paused.
    const MOVING: &str = "<style>
        button { background: #ffffff; transition: background 10s }
        [data-theme=dark] button { background: #102030 }
        @keyframes enter { from { opacity: 0 } }
        @keyframes pulse { 50% { opacity: 0.25 } }
        #late { animation: enter 10s 5s both }
        #pulse { animation: pulse 2s infinite }
        #held { opacity: 0.5; animation: enter 1s paused both }
      </style><button>Save</button><p id=late>In</p><p id=pulse>Live</p><p id=held>Held</p>
      <p id=next>Next</p><script>
        late.addEventListener('animationend', () => next.animate({ opacity: [0, 1] }, 9000));
      </script>";

    /// A film that plays shows its poster again, a sound is at its start, a picture at its first frame
    /// and a drawing that moves for ever at one moment: two pictures of the page are the same.
    #[test]
    #[ignore = "needs Chrome"]
    fn media_at_rest_look_the_same_each_time() {
        let fixtures =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/media");
        let dir = crate::core::util::test_dir("media-at-rest");
        crate::core::util::copy_dir(&fixtures, &dir, &[]).unwrap();
        let file = dir.join("page.html");
        let html = r#"<video id=film autoplay muted loop poster=poster.png src=film.webm></video>
            <video id=bare autoplay muted src=film.webm></video>
            <video width=160 controls poster=poster.png src=film.webm></video><audio controls src=tone.mp3></audio><audio id=tone src=tone.mp3></audio>
            <img src=moving.gif><img src=moving.png><img src=moving.webp><img src=moving.svg>
            <div style="width:60px;height:40px;background:url(moving.gif)"></div>
            <svg width=60 height=20><rect width=9 height=20><animate attributeName=x values="0;50" dur="1s"
              repeatCount="indefinite"/></rect><rect id=in width=9 height=9 opacity=0><animate
              attributeName=opacity from=0 to=1 dur=1s begin=1s fill=freeze /></rect></svg>"#;
        std::fs::write(&file, html).unwrap();
        let renderer = crate::browser::launch::open_renderer().unwrap();
        let mut pictures = Vec::new();
        for wait in [300, 750] {
            let page = renderer.page(500, 400, 1.0).unwrap();
            page.goto(&crate::core::paths::file_url(&file), 10_000)
                .unwrap();
            let plays = "() => new Promise((done) => { const look = () =>
              bare.currentTime > 0 ? done(true) : setTimeout(look, 20); look(); })";
            let moved = page.evaluate(plays, None).unwrap();
            assert_eq!(moved, Value::Bool(true), "the film plays before");
            page.wait_for_timeout(wait);
            at_rest(&page).unwrap();
            let state =
                "() => JSON.stringify([[film, bare, tone].map((m) => m.paused && m.currentTime),
              film.played.length, getComputedStyle(window.in).opacity])";
            let at_start = json!("[[0,0,0],0,\"1\"]");
            assert_eq!(page.evaluate(state, None).unwrap(), at_start);
            let out = dir.join(format!("{wait}.png"));
            let options = super::super::cdp::ShotOptions {
                path: Some(&out),
                inside: None,
                full_page: false,
                selector: None,
            };
            page.screenshot(&options).unwrap();
            pictures.push(std::fs::read(&out).unwrap());
            page.close();
        }
        renderer.close();
        assert!(pictures[0] == pictures[1], "the two pictures differ");
    }

    /// An entrance in an SVG file has arrived in the picture, also as a background, and a page that
    /// then shows another file shows that one.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_drawing_that_enters_has_arrived() {
        const ARRIVED: &str = "arrived.svg";
        const SMIL: &str = "enter-smil.svg";
        const CSS: &str = "enter-css.svg";
        let fixtures =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/media");
        let dir = crate::core::util::test_dir("drawing-arrived");
        crate::core::util::copy_dir(&fixtures, &dir, &[]).unwrap();
        let renderer = crate::browser::launch::open_renderer().unwrap();
        let picture = |smil: &str, css: &str, then: &str| {
            let file = dir.join("page.html");
            let html = format!(
                "<style>div, p::before {{ display: block; width: 60px; height: 40px; content: ''; \
                 background: url({smil}) }}</style><img id=a src={smil}><img src={css}><div></div><p></p>"
            );
            std::fs::write(&file, html).unwrap();
            let page = renderer.page(300, 300, 1.0).unwrap();
            page.goto(&crate::core::paths::file_url(&file), 10_000)
                .unwrap();
            at_rest(&page).unwrap();
            if !then.is_empty() {
                page.evaluate(then, None).unwrap();
                at_rest(&page).unwrap();
            }
            let out = dir.join("out.png");
            let options = super::super::cdp::ShotOptions {
                path: Some(&out),
                inside: None,
                full_page: false,
                selector: None,
            };
            page.screenshot(&options).unwrap();
            page.close();
            std::fs::read(&out).unwrap()
        };
        let arrived = picture(ARRIVED, ARRIVED, "");
        let entered = picture(SMIL, CSS, "");
        let swap = "async () => { a.src = 'poster.png'; await a.decode(); }";
        let swapped = picture(SMIL, CSS, swap);
        let other = picture(ARRIVED, ARRIVED, swap);
        renderer.close();
        assert!(entered == arrived, "the drawing is not at its end");
        assert!(swapped == other, "the picture from before stayed");
    }

    /// What is measured is the state the page comes to, whatever moves when the theme changes.
    #[test]
    #[ignore = "needs Chrome"]
    fn a_page_at_rest_shows_its_last_state() {
        let dir = crate::core::util::test_dir("at-rest");
        let file = dir.join("moving.html");
        std::fs::write(&file, MOVING).unwrap();
        let renderer = crate::browser::launch::open_renderer().unwrap();
        let page = renderer.page(320, 200, 1.0).unwrap();
        page.goto(&crate::core::paths::file_url(&file), 10_000)
            .unwrap();
        let look = || {
            let looks = "() => [getComputedStyle(document.querySelector('button')).backgroundColor,
              ...['late', 'pulse', 'held', 'next'].map((id) => getComputedStyle(window[id]).opacity)].join(' | ')";
            let seen = page.evaluate(looks, None).unwrap();
            seen.as_str().unwrap_or_default().to_string()
        };
        let dark = "() => { document.documentElement.dataset.theme = 'dark' }";
        page.evaluate(dark, None).unwrap();
        assert!(
            look().starts_with("rgb(2"),
            "the change is under way: {}",
            look()
        );
        at_rest(&page).unwrap();
        assert_eq!(look(), "rgb(16, 32, 48) | 1 | 1 | 0 | 1");
        page.close();
        renderer.close();
    }

    const DOC: &str = "loader-1";
    const TOP: &str = "frame-1";
    const SCRIPT: &str = "Script";
    const START: &str = method::NETWORK_REQUEST_WILL_BE_SENT;

    fn sent(id: &str, kind: &str) -> Value {
        json!({ (key::REQUEST_ID): id, (key::TYPE): kind, (key::LOADER_ID): DOC, (key::FRAME_ID): TOP })
    }

    #[test]
    fn what_is_open_is_named_without_its_query() {
        const NEVER: &str = "http://localhost/never";
        let mut requests = Requests::default();
        let mut event = sent("1", SCRIPT);
        event[key::REQUEST] = json!({ (key::URL): format!("{NEVER}?token=x#top") });
        requests.take(START, &event);
        assert_eq!(requests.open["1"].address, NEVER);
        for (url, shown) in [
            ("http://user:pass@localhost/never", NEVER),
            ("https://u@host", "https://host"),
        ] {
            assert_eq!(plain_address(url), shown);
        }
        // Such an address holds the content itself.
        for data in ["data:text/html,<p>s3cret</p>", "data:,a://b/c", "DATA:,x"] {
            assert_eq!(plain_address(data), "data:");
        }
        for plain in ["https://host/@scope/x.js", "blob:x"] {
            assert_eq!(plain_address(plain), plain);
        }
        let after = Duration::from_secs(10);
        let loading = |n: usize| {
            let open = vec![NEVER.to_string(); n];
            Busy::Loading { open, after }.to_string()
        };
        assert_eq!(loading(1), format!("still loading after 10 s ({NEVER})"));
        assert!(loading(5).ends_with("/never and 2 more)"));
    }

    #[test]
    fn a_request_counts_until_it_ends_and_a_stream_never() {
        const PAGE: &str = "1";
        const STREAM: &str = "2";
        let mut requests = Requests::default();
        let ended = |id: &str| json!({ (key::REQUEST_ID): id });
        assert!(requests.take(START, &sent(PAGE, SCRIPT)));
        // Led on by the server: the same request.
        assert!(requests.take(START, &sent(PAGE, SCRIPT)));
        for lasting in LASTING {
            assert!(!requests.take(START, &sent(STREAM, lasting)), "{lasting}");
        }
        assert_eq!(requests.open.len(), 1);
        assert!(requests.take(method::NETWORK_LOADING_FAILED, &ended(PAGE)));
        assert!(!requests.take(method::NETWORK_LOADING_FINISHED, &ended(PAGE)));
        // A stream that is read with `fetch` is known by its answer.
        assert!(requests.take(START, &sent(STREAM, "Fetch")));
        let answer = |kind: &str| json!({ (key::REQUEST_ID): STREAM, (key::RESPONSE): { (key::MIME_TYPE): kind } });
        assert!(!requests.take(method::NETWORK_RESPONSE_RECEIVED, &answer("text/html")));
        assert!(requests.take(method::NETWORK_RESPONSE_RECEIVED, &answer(EVENT_STREAM)));
        assert!(requests.open.is_empty());
        assert!(!requests.take("Network.dataReceived", &ended(PAGE)));
    }

    #[test]
    fn a_request_whose_end_is_never_told_does_not_count() {
        const CHILD: &str = "frame-2";
        const NEXT: &str = "loader-2";
        const OWN: &str = "own";
        const NEW: &str = "new";
        let mut requests = Requests::default();
        let with = |id: &str, name: &str, value: Value| {
            let mut event = sent(id, SCRIPT);
            event[name] = value;
            event
        };
        let worker = with("w", key::LOADER_ID, "".into());
        assert!(!requests.take(START, &worker));
        let mut other = |started: &str| {
            let mut event = with("o", key::TYPE, OTHER.0.into());
            event[key::INITIATOR] = json!({ (key::TYPE): started });
            requests.take(START, &event)
        };
        assert!(!other(OTHER.1), "the icon of the tab");
        assert!(other("parser"), "an SVG sprite");
        requests.open.clear();

        let went = |frame: &str, parent: Option<&str>| json!({ (key::FRAME): { (key::ID): frame, (key::PARENT_ID): parent, (key::LOADER_ID): NEXT } });
        let navigated = method::PAGE_FRAME_NAVIGATED;
        let start = |requests: &mut Requests| {
            requests.take(START, &with(OWN, key::FRAME_ID, TOP.into()));
            requests.take(START, &with("child", key::FRAME_ID, CHILD.into()));
        };
        // A frame that leads on takes its own requests with it, the page all of them.
        start(&mut requests);
        assert!(requests.take(navigated, &went(CHILD, Some(TOP))));
        assert_eq!(requests.open.keys().collect::<Vec<_>>(), [OWN]);
        start(&mut requests);
        requests.take(START, &with(NEW, key::LOADER_ID, NEXT.into()));
        assert!(requests.take(navigated, &went(TOP, None)));
        assert_eq!(requests.open.keys().collect::<Vec<_>>(), [NEW]);
        requests.open.clear();
        start(&mut requests);
        let gone = |reason: &str| json!({ (key::FRAME_ID): CHILD, (key::REASON): reason });
        assert!(!requests.take(method::PAGE_FRAME_DETACHED, &gone(SWAP)));
        assert!(requests.take(method::PAGE_FRAME_DETACHED, &gone("remove")));
        assert_eq!(requests.open.len(), 1);
    }
}
