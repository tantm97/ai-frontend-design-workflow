//! What a page of an app is opened with, and what is done in it, before it is looked at: the
//! session of somebody who is signed in, answers in the place of the server's, and a few steps.
//!
//! No error repeats a value of the session, or the text a step types: both can be a secret.

use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cdp::{key, lock, method, serves_font, Context, Incoming, ListenerGuard, Page, Wire};
use crate::core::encoding::base64_encode;
use crate::core::error::DfwError;

/// How long a step waits for its element: an app that asks again after an error takes seconds.
const STEP_WAITS: Duration = Duration::from_secs(15);
const STEP_LOOKS_AGAIN: Duration = Duration::from_millis(100);

/// What a page is opened with. The default is a page as anybody sees it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Visit {
    pub session: Option<Arc<Session>>,
    pub answers: Vec<Answer>,
    /// Done one after the other once the page is quiet.
    pub steps: Vec<Step>,
}

impl Visit {
    /// The page shares nothing with the other pages of the run: neither the session, nor what a
    /// step leaves behind.
    pub fn is_apart(&self) -> bool {
        *self != Visit::default()
    }
}

/// The cookies and the local storage of a browser that is signed in.
#[derive(Clone, PartialEq)]
pub struct Session {
    /// As `Network.setCookies` takes them.
    pub cookies: Vec<Value>,
    pub storage: Vec<Storage>,
}

/// The local storage of one origin.
#[derive(Clone, PartialEq)]
pub struct Storage {
    pub origin: String,
    pub items: Vec<(String, String)>,
}

impl Session {
    /// Whether anything in it is for the host of `url`: a cookie, or the storage of its origin.
    pub fn is_for(&self, url: &str) -> bool {
        let (origin, host) = origin_and_host(url);
        let own = |cookie: &Value| {
            let domain = cookie.get(key::DOMAIN).and_then(Value::as_str);
            let domain = domain.unwrap_or_default().trim_start_matches('.');
            let domain = domain.to_ascii_lowercase();
            let below = host.strip_suffix(&domain);
            !domain.is_empty() && below.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        };
        let stored = |one: &Storage| origin_and_host(&one.origin).0 == origin;
        self.cookies.iter().any(own) || self.storage.iter().any(stored)
    }
}

/// The origin of an address and its host without the port, in small letters.
pub fn origin_and_host(url: &str) -> (String, String) {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let place = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let place = place.to_ascii_lowercase();
    // The port follows the last colon, which an address in brackets has inside too.
    let host = match place.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => host.to_string(),
        _ => place.clone(),
    };
    (format!("{}://{place}", scheme.to_ascii_lowercase()), host)
}

/// The values never reach a message, not even one of a test.
impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(..)")
    }
}

/// The answer to the requests of a page that it fits. Of those that fit and are not used up, the one
/// of the latest step is taken, and of these the first. The page itself is never answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// Any method when there is none.
    pub method: Option<String>,
    /// The path of the address, on any host; `*` stands for any text. The query counts only when
    /// there is a `?`.
    pub path: String,
    pub reply: Reply,
    /// How many requests it answers; every one without it. The next that fits follows, and after
    /// the last one the server.
    pub times: Option<u32>,
    /// The number of the step it begins with, counted from 1; 0 from the start. How often a page
    /// reads a list before a step does not matter then.
    pub from_step: usize,
}

/// What became of an answer: which requests got it, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    /// Its place in the list, from 0.
    pub index: usize,
    /// [`Answer::shown`].
    pub answer: String,
    pub times: Option<u32>,
    /// For each request, the number of the step that was under way; 0 before the first.
    pub during: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Json {
        status: u16,
        body: String,
    },
    /// The request stays open: the page goes on loading.
    Never,
    /// As without a network.
    Fails,
}

impl Answer {
    pub fn fits(&self, method: &str, url: &str) -> bool {
        let url = url.split('#').next().unwrap_or_default();
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        let target = rest.find('/').map_or("/", |at| &rest[at..]);
        let target = if self.path.contains('?') {
            target
        } else {
            target.split('?').next().unwrap_or_default()
        };
        let same = |own: &String| own.eq_ignore_ascii_case(method);
        self.method.as_ref().is_none_or(same) && like(&self.path, target)
    }

    /// How a message names it.
    pub fn shown(&self) -> String {
        let method = self.method.as_ref().map(|method| format!("{method} "));
        let from = match self.from_step {
            0 => String::new(),
            step => format!(" from step {step}"),
        };
        format!("{}{}{from}", method.unwrap_or_default(), self.path)
    }
}

/// Whether `text` is `pattern`, in which `*` stands for any text.
fn like(pattern: &str, text: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut left) = text.strip_prefix(start) else {
        return false;
    };
    let (middle, end) = rest.rsplit_once('*').unwrap_or(("", rest));
    for part in middle.split('*') {
        match left.find(part) {
            Some(at) => left = &left[at + part.len()..],
            None => return false,
        }
    }
    left.ends_with(end)
}

/// One step in the page. `css` with `text` is the first element to be seen that has the text.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Click(Target),
    Fill { target: Target, with: String },
    Wait(Target),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub css: String,
    pub text: Option<String>,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (word, target) = match self {
            Step::Click(target) => ("click", target),
            Step::Fill { target, .. } => ("fill", target),
            Step::Wait(target) => ("wait", target),
        };
        write!(f, "{word} {:?}", target.css)?;
        match &target.text {
            Some(text) => write!(f, " with the text {text:?}"),
            None => Ok(()),
        }
    }
}

/* ---------------------------------------------------------------- session */

/// What stands in the place of every page while the storage is filled.
const EMPTY_PAGE: &str = "<!doctype html><title></title>";
const STORE: &str =
    "(items) => { for (const [name, value] of items) localStorage.setItem(name, value); }";

/// Give the pages of `context` the session. The storage is filled once, in a page of its own that no
/// server sees: what the app removes or renews later stays as the app left it.
pub fn sign_in(context: &Context, session: &Session) -> Result<(), DfwError> {
    let page = context.new_page()?;
    let done = set_cookies(&page, &session.cookies).and_then(|()| store(&page, &session.storage));
    page.close();
    done
}

/// No message has the browser's own words: they could hold the cookie.
fn set_cookies(page: &Page, cookies: &[Value]) -> Result<(), DfwError> {
    let set = |cookies: &[Value]| {
        let all = json!({ (key::COOKIES): cookies });
        page.send(method::NETWORK_SET_COOKIES, all)
    };
    if cookies.is_empty() || set(cookies).is_ok() {
        return Ok(());
    }
    // One of them spoils all: which?
    let bad = cookies
        .iter()
        .position(|one| set(std::slice::from_ref(one)).is_err());
    bad.map_or(Ok(()), |at| {
        Err(DfwError::new(format!(
            "the browser refuses cookies[{at}] of the session file"
        )))
    })
}

fn store(page: &Page, storage: &[Storage]) -> Result<(), DfwError> {
    if storage.iter().all(|one| one.items.is_empty()) {
        return Ok(());
    }
    let _empty = on_paused(page, |wire, params| {
        let id = params.get(key::REQUEST_ID).cloned().unwrap_or(Value::Null);
        let html = [("Content-Type", "text/html")];
        let _ = wire.send(
            method::FETCH_FULFILL_REQUEST,
            content(&id, 200, &html, EMPTY_PAGE),
        );
    })?;
    for (at, one) in storage.iter().enumerate() {
        if one.items.is_empty() {
            continue;
        }
        let filled = page
            .goto(
                &format!("{}/", one.origin.trim_end_matches('/')),
                EMPTY_PAGE_LOADS_MS,
            )
            .and_then(|()| page.evaluate(STORE, Some(&json!(one.items))));
        filled.map_err(|_| {
            DfwError::new(format!(
                "the browser refuses origins[{at}] of the session file"
            ))
        })?;
    }
    Ok(())
}

const EMPTY_PAGE_LOADS_MS: u64 = 10_000;

/* ---------------------------------------------------------------- answers */

/// Pause every request of the page and hand it to `take`, one after the other, until the guard is
/// dropped. Before the page is opened.
fn on_paused(
    page: &Page,
    mut take: impl FnMut(&Wire, &Value) + Send + 'static,
) -> Result<ListenerGuard, DfwError> {
    let listener = on_events(page, "dfw-cdp-answers", move |wire, event, params| {
        if event == method::FETCH_REQUEST_PAUSED {
            take(wire, params);
        }
    })?;
    page.pause_all()?;
    Ok(listener)
}

/// Hand the events of the page to `take` on a thread of its own until the guard is dropped.
fn on_events(
    page: &Page,
    name: &str,
    mut take: impl FnMut(&Wire, &str, &Value) + Send + 'static,
) -> Result<ListenerGuard, DfwError> {
    let (tx, events) = mpsc::channel();
    let listener = page.listen(tx);
    let wire = page.wire();
    thread::Builder::new().name(name.into()).spawn(move || {
        for event in events {
            if let Incoming::Event { method, params } = event {
                take(&wire, &method, &params);
            }
        }
    })?;
    Ok(listener)
}

/// The requests that are kept open on purpose, by the id the network events give them: nothing
/// waits for these.
pub type Held = Arc<Mutex<HashSet<String>>>;

/// What became of one answer.
#[derive(Default)]
struct Use {
    /// The step under way at each request that got it.
    during: Mutex<Vec<usize>>,
    /// It fitted the address of a page too, and a page is never answered.
    fits_page: AtomicBool,
}

/// Answers the requests of a page until it is dropped.
pub struct Answering {
    _listener: ListenerGuard,
    used: Arc<Vec<Use>>,
    answers: Vec<Answer>,
    /// The number of the step under way.
    step: Arc<AtomicUsize>,
}

impl Use {
    fn count(&self) -> usize {
        lock(&self.during).len()
    }
}

impl Answering {
    /// Before the page is opened.
    pub fn of(page: &Page, answers: &[Answer], held: &Held) -> Result<Answering, DfwError> {
        let used: Vec<Use> = answers.iter().map(|_| Use::default()).collect();
        let used = Arc::new(used);
        let step = Arc::new(AtomicUsize::new(0));
        let (own, seen, held) = (answers.to_vec(), Arc::clone(&used), Arc::clone(held));
        let now = Arc::clone(&step);
        let listener = on_paused(page, move |wire, params| {
            let now = now.load(Ordering::SeqCst);
            answer(wire, &own, &seen, now, &held, params);
        })?;
        Ok(Answering {
            _listener: listener,
            used,
            answers: answers.to_vec(),
            step,
        })
    }

    /// The step `number`, counted from 1, begins: what it asks for gets the answers from then on.
    pub fn begin(&self, number: usize) {
        self.step.store(number, Ordering::SeqCst);
    }

    /// The answers that went out.
    pub fn given(&self) -> Vec<Given> {
        let all = self.answers.iter().zip(&*self.used).enumerate();
        let all = all.map(|(index, (answer, used))| Given {
            index,
            answer: answer.shown(),
            times: answer.times,
            during: lock(&used.during).clone(),
        });
        all.filter(|one| !one.during.is_empty()).collect()
    }

    /// The answers nothing asked for: the page is then not in the state they were to give it.
    pub fn check(&self) -> Result<(), DfwError> {
        unused(&self.answers, &self.used)
    }
}

fn unused(answers: &[Answer], used: &[Use]) -> Result<(), DfwError> {
    let left = |of_page: bool| {
        let left = answers
            .iter()
            .zip(used)
            .filter(|(_, one)| one.count() == 0 && one.fits_page.load(Ordering::SeqCst) == of_page);
        let left: Vec<String> = left.map(|(answer, _)| answer.shown()).collect();
        (!left.is_empty()).then(|| left.join(", "))
    };
    let mut why = Vec::new();
    if let Some(left) = left(false) {
        why.push(format!(
            "it never asked for {left}, or a service worker of the app answered"
        ));
    }
    if let Some(left) = left(true) {
        why.push(format!(
            "only a page was opened at {left}, and the page itself is never answered: name the requests it makes"
        ));
    }
    if why.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(why.join("; ")))
}

/// The parameters of `Fetch.fulfillRequest`.
fn content(id: &Value, status: u16, headers: &[(&str, &str)], body: &str) -> Value {
    let headers = headers.iter();
    let headers = headers.map(|(name, value)| json!({ (key::NAME): name, (key::VALUE): value }));
    json!({
        (key::REQUEST_ID): id,
        (key::RESPONSE_CODE): status,
        (key::RESPONSE_HEADERS): headers.collect::<Vec<_>>(),
        (key::BODY): base64_encode(body.as_bytes()),
    })
}

/// A request a page of another origin asks permission with, before the one it is about.
const PREFLIGHT: &str = "OPTIONS";
const ASKED_METHOD: &str = "Access-Control-Request-Method";
const ASKED_HEADERS: &str = "Access-Control-Request-Headers";
/// The type of a request for a page or the page of a frame.
const DOCUMENT: &str = "Document";
/// The methods that open a page. A form that is sent asks for a page too, with another method, and
/// must not reach the server when there is an answer for it.
const OPENS: [&str; 2] = ["GET", "HEAD"];

/// Which answer a request gets while the step `now` is under way: of those that have begun, fit and
/// are not used up, the first of the latest step.
fn next(answers: &[Answer], used: &[Use], now: usize, method: &str, url: &str) -> Option<usize> {
    let all = answers.iter().zip(used).enumerate();
    let fitting = all.filter(|(_, (answer, used))| {
        let left = |times: u32| used.count() < times as usize;
        answer.from_step <= now && answer.times.is_none_or(left) && answer.fits(method, url)
    });
    // `min_by_key` takes the first of equals.
    let best = fitting.min_by_key(|(_, (answer, _))| std::cmp::Reverse(answer.from_step));
    best.map(|(at, _)| at)
}

/// Answer one paused request, or let it go on to the server.
fn answer(wire: &Wire, answers: &[Answer], used: &[Use], now: usize, held: &Held, params: &Value) {
    let request = params.get(key::REQUEST).unwrap_or(&Value::Null);
    let text = |name: &str| request.get(name).and_then(Value::as_str);
    let url = text(key::URL).unwrap_or_default();
    if serves_font(url) {
        return;
    }
    let headers = request.get(key::HEADERS).and_then(Value::as_object);
    let header = |name: &str| {
        let mut all = headers.into_iter().flatten();
        let found = all.find(|(own, _)| own.eq_ignore_ascii_case(name))?;
        found.1.as_str()
    };
    let own_method = text(key::METHOD).unwrap_or_default();
    let asked = header(ASKED_METHOD).filter(|_| own_method == PREFLIGHT);
    let id = params.get(key::REQUEST_ID).cloned().unwrap_or(Value::Null);
    let origin = header("Origin").unwrap_or("*");
    let fulfill = |status: u16, body: &str| {
        let mut all = vec![
            ("Access-Control-Allow-Origin", origin),
            ("Access-Control-Allow-Credentials", "true"),
            ("Content-Type", "application/json"),
            ("Cache-Control", "no-store"),
        ];
        if let Some(asked) = asked {
            all.push(("Access-Control-Allow-Methods", asked));
            all.push((
                "Access-Control-Allow-Headers",
                header(ASKED_HEADERS).unwrap_or("*"),
            ));
        }
        (
            method::FETCH_FULFILL_REQUEST,
            content(&id, status, &all, body),
        )
    };
    let is_page = params.get(key::RESOURCE_TYPE).and_then(Value::as_str) == Some(DOCUMENT)
        && OPENS.contains(&own_method);
    let found = if is_page {
        let fitting = answers.iter().zip(used);
        for (_, one) in fitting.filter(|(answer, _)| answer.fits(own_method, url)) {
            one.fits_page.store(true, Ordering::SeqCst);
        }
        None
    } else {
        next(answers, used, now, asked.unwrap_or(own_method), url)
    };
    let (command, params) = match found {
        None => (
            method::FETCH_CONTINUE_REQUEST,
            json!({ (key::REQUEST_ID): id }),
        ),
        Some(_) if asked.is_some() => fulfill(204, ""),
        Some(at) => {
            lock(&used[at].during).push(now);
            match &answers[at].reply {
                Reply::Never => {
                    if let Some(id) = params.get(key::NETWORK_ID).and_then(Value::as_str) {
                        lock(held).insert(id.to_string());
                    }
                    return;
                }
                Reply::Fails => (
                    method::FETCH_FAIL_REQUEST,
                    json!({ (key::REQUEST_ID): id, (key::ERROR_REASON): "InternetDisconnected" }),
                ),
                Reply::Json { status, body } => fulfill(*status, body),
            }
        }
    };
    // A page that has gone on has no such request any more.
    let _ = wire.send(command, params);
}

/* ---------------------------------------------------------------- dialogs and windows */

/// The dialog that asks whether to leave a page.
const LEAVE: &str = "beforeunload";

/// Watches for what stops a page or leads out of it, until it is dropped: a dialog of the browser,
/// behind which the page answers nothing more, and another window.
pub struct Watch {
    _listener: ListenerGuard,
    dialog: Arc<Mutex<Option<String>>>,
    window: Arc<AtomicBool>,
}

impl Watch {
    /// Before the page is opened.
    pub fn of(page: &Page) -> Result<Watch, DfwError> {
        let dialog = Arc::new(Mutex::new(None));
        let window = Arc::new(AtomicBool::new(false));
        let (own_dialog, own_window) = (Arc::clone(&dialog), Arc::clone(&window));
        let listener = on_events(page, "dfw-cdp-dialogs", move |wire, event, params| {
            if event == method::PAGE_WINDOW_OPEN {
                own_window.store(true, Ordering::SeqCst);
            }
            if event != method::PAGE_DIALOG_OPENING {
                return;
            }
            let kind = params.get(key::TYPE).and_then(Value::as_str);
            let kind = kind.unwrap_or_default();
            if kind != LEAVE {
                // Before it is closed: the step goes on from then.
                lock(&own_dialog).get_or_insert_with(|| kind.to_string());
            }
            let close = json!({ (key::ACCEPT): kind == LEAVE });
            let _ = wire.send(method::PAGE_HANDLE_DIALOG, close);
        })?;
        Ok(Watch {
            _listener: listener,
            dialog,
            window,
        })
    }

    /// An error once the page has opened a dialog: it is in no picture, and what the app does after
    /// "Cancel" is not what was asked for.
    pub fn check(&self) -> Result<(), DfwError> {
        match lock(&self.dialog).as_ref() {
            Some(kind) => Err(DfwError::new(format!(
                "the page opened a dialog of the browser ({kind}), which no picture shows; dfw dismissed it"
            ))),
            None => Ok(()),
        }
    }

    /// Whether the page opened another window or tab.
    pub fn saw_window(&self) -> bool {
        self.window.load(Ordering::SeqCst)
    }
}

/* ---------------------------------------------------------------- steps */

/// What [`FIND`] says besides the place of the element.
mod found {
    pub const WHY: &str = "why";
}

/// The element of a step, brought into view: where it is, or why it cannot be used yet. For a step
/// that types, the text goes in as if somebody had typed it.
const FIND: &str = "({ css, text, click, with: typed }) => {
  let all;
  try { all = document.querySelectorAll(css); } catch { return { why: 'that is no CSS selector' }; }
  const shown = (el) => {
    const box = el.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(el).visibility === 'visible';
  };
  const plain = (words) => words.normalize('NFC').replace(/\\s+/g, ' ').trim();
  const named = (el) => text === null || plain(el.textContent).includes(plain(text));
  const el = [...all].find((one) => shown(one) && named(one));
  if (!el) return { why: 'no such element is to be seen' };
  if (!click && typed === null) return {};
  if (el.matches(':disabled')) return { why: 'the element is disabled' };
  el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
  if (typed !== null) {
    const own = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value');
    if (!own || !own.set) return { why: 'the element is no field' };
    el.focus();
    own.set.call(el, typed);
    for (const name of ['input', 'change']) el.dispatchEvent(new Event(name, { bubbles: true }));
    el.blur();
    return {};
  }
  const box = el.getBoundingClientRect();
  const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
  const top = document.elementFromPoint(x, y);
  if (!top || !(el.contains(top) || top.contains(el) || (el.getRootNode() !== document))) return { why: 'something lies over the element' };
  return { x, y };
}";

/// Do one step; `watch` ends it at once when the app opens a dialog.
pub fn take(page: &Page, step: &Step, watch: &Watch) -> Result<(), DfwError> {
    let (target, typed) = match step {
        Step::Fill { target, with } => (target, Some(with)),
        Step::Click(target) | Step::Wait(target) => (target, None),
    };
    let click = matches!(step, Step::Click(_));
    let asked = json!({
        (key::CSS): target.css,
        (key::TEXT): target.text,
        (key::CLICK): click,
        (key::WITH): typed,
    });
    let end = Instant::now() + STEP_WAITS;
    let place = loop {
        // A page that leads on while it is asked answers with an error.
        let found = page.evaluate(FIND, Some(&asked)).ok();
        watch.check()?;
        let why = match found.as_ref().map(|found| found.get(found::WHY)) {
            Some(None) => break found.unwrap_or_default(),
            Some(Some(why)) => why.as_str().unwrap_or_default().to_string(),
            None => "the page does not answer".to_string(),
        };
        if Instant::now() >= end {
            return Err(DfwError::new(format!(
                "{why}, after {} s",
                STEP_WAITS.as_secs()
            )));
        }
        thread::sleep(STEP_LOOKS_AGAIN);
    };
    if !click {
        return Ok(());
    }
    let at = |name: &str| place.get(name).and_then(Value::as_f64).unwrap_or_default();
    page.click(at(key::X), at(key::Y))?;
    watch.check()
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "http://localhost:8080/api/orders?page=2#top";
    const GET: &str = "GET";

    fn answer(method: Option<&str>, path: &str) -> Answer {
        Answer {
            method: method.map(str::to_string),
            path: path.into(),
            reply: Reply::Never,
            times: None,
            from_step: 0,
        }
    }

    /// Why a state was not reached: what a page alone fitted is another mistake than what nothing
    /// asked for.
    #[test]
    fn an_answer_only_a_page_fitted_is_told_apart() {
        let answers = ["/api/used", "/orders", "/api/other"].map(|path| answer(None, path));
        let used = [(1, true), (0, true), (0, false)].map(|(times, page)| Use {
            during: Mutex::new(vec![0; times]),
            fits_page: AtomicBool::new(page),
        });
        let told = |n: usize| {
            let told = unused(&answers[..n], &used[..n]);
            told.map_err(|err| err.message().to_string())
        };
        assert_eq!(told(1), Ok(()));
        let page = told(2).unwrap_err();
        assert!(
            page.starts_with("only a page was opened at /orders,"),
            "{page}"
        );
        let both = told(3).unwrap_err();
        assert!(both.starts_with("it never asked for /api/other,"), "{both}");
        assert!(both.ends_with(&page), "{both}");
    }

    /// A list that is read again after a change has another content then.
    #[test]
    fn an_answer_that_is_used_up_leaves_the_place_to_the_next() {
        const LIST: &str = "/api/orders";
        let some = |times| Answer {
            times,
            ..answer(None, LIST)
        };
        let answers = [some(Some(2)), answer(None, "/other"), some(Some(1))];
        let used = [(); 3].map(|()| Use::default());
        let ask = || {
            let at = next(&answers, &used, 0, GET, URL)?;
            lock(&used[at].during).push(0);
            Some(at)
        };
        let taken: Vec<Option<usize>> = (0..4).map(|_| ask()).collect();
        assert_eq!(taken, [Some(0), Some(0), Some(2), None]);
    }

    /// A development build reads a list once or twice: what follows a step does not depend on it.
    #[test]
    fn an_answer_of_a_step_begins_with_it_and_goes_before_the_earlier_ones() {
        const LIST: &str = "/api/orders";
        let from = |from_step, times| Answer {
            times,
            from_step,
            ..answer(None, LIST)
        };
        let answers = [
            from(0, None),
            from(2, None),
            from(3, Some(1)),
            from(2, None),
        ];
        let used = [(); 4].map(|()| Use::default());
        let ask = |now| next(&answers, &used, now, GET, URL);
        assert_eq!([0, 0, 1, 2, 2, 3].map(ask), [0, 0, 0, 1, 1, 2].map(Some));
        lock(&used[2].during).push(3);
        assert_eq!(ask(3), Some(1), "the one of step 3 is used up");
        assert_eq!(answers[1].shown(), "/api/orders from step 2");
    }

    #[test]
    fn a_session_is_for_the_hosts_of_its_cookies_and_origins() {
        const STRANGER: &str = "other";
        const BRACKETS: &str = "[::1]";
        let session = |domain: &str, origin: &str| Session {
            cookies: vec![json!({ (key::DOMAIN): domain })],
            storage: vec![Storage {
                origin: origin.into(),
                items: Vec::new(),
            }],
        };
        const OTHER: &str = "https://id.example";
        for (domain, origin, is_for) in [
            ("localhost", OTHER, true),
            (STRANGER, "http://LOCALHOST:8080", true),
            (STRANGER, "http://localhost:3000", false),
            ("host", OTHER, false),
            ("", OTHER, false),
        ] {
            let own = session(domain, origin);
            assert_eq!(own.is_for(URL), is_for, "{domain} {origin}");
        }
        assert!(session(".shop.example", OTHER).is_for("https://www.shop.example/"));
        assert_eq!(origin_and_host("http://[::1]:80/x").1, BRACKETS);
        assert_eq!(origin_and_host("http://[::1]").1, BRACKETS);
    }

    #[test]
    fn an_answer_fits_by_path_and_method() {
        const LIST: &str = "/api/orders";
        for (path, fits) in [
            (LIST, true),
            ("/api/*", true),
            ("*", true),
            ("*/orders", true),
            ("/a*i/*s", true),
            ("/*/orders*", true),
            ("/api/orders?page=2", true),
            ("/api/orders?*", true),
            ("/api/orders?page=1", false),
            ("/api/order", false),
            ("/api/orders/*", false),
            ("orders", false),
            ("/api/orders*orders", false),
        ] {
            assert_eq!(answer(None, path).fits(GET, URL), fits, "{path}");
        }
        assert!(answer(Some("get"), LIST).fits(GET, URL));
        assert!(!answer(Some("POST"), LIST).fits(GET, URL));
        assert!(answer(None, "/").fits(GET, "http://localhost"));
    }

    /// A message is what an agent reads and repeats.
    #[test]
    fn what_can_be_a_secret_is_in_no_message() {
        const SECRET: &str = "s3cret";
        let session = Session {
            cookies: vec![json!(SECRET)],
            storage: vec![Storage {
                origin: URL.into(),
                items: vec![(SECRET.into(), SECRET.into())],
            }],
        };
        let visit = Visit {
            session: Some(Arc::new(session)),
            ..Visit::default()
        };
        assert!(visit.is_apart() && !Visit::default().is_apart());
        assert!(!format!("{visit:?}").contains(SECRET));
        let step = Step::Fill {
            target: Target {
                css: "#name".into(),
                text: None,
            },
            with: SECRET.into(),
        };
        assert_eq!(step.to_string(), "fill \"#name\"");
        let click = Step::Click(Target {
            css: "button".into(),
            text: Some("Pay".into()),
        });
        assert_eq!(click.to_string(), "click \"button\" with the text \"Pay\"");
    }
}
