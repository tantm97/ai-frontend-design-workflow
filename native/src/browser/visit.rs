//! What a page of an app is opened with, and what is done in it, before it is looked at: the
//! session of somebody who is signed in, answers in the place of the server's, and a few steps.
//!
//! No error repeats a value of the session, or the text a step types: both can be a secret.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cdp::{key, method, serves_font, Incoming, ListenerGuard, Page, Wire};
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

/// The values never reach a message, not even one of a test.
impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(..)")
    }
}

/// The answer to every request of a page that it fits; the first that fits is taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// Any method when there is none.
    pub method: Option<String>,
    /// The path of the address, on any host; `*` stands for any text. The query counts only when
    /// there is a `?`.
    pub path: String,
    pub reply: Reply,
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
        format!("{}{}", method.unwrap_or_default(), self.path)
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

/// Fills the storage of an origin once: what the app wrote there since then stays.
const STORE: &str = "((all) => {
  const own = all.find((one) => one.origin === location.origin);
  if (!own) return;
  try {
    for (const [name, value] of own.items) if (localStorage.getItem(name) === null) localStorage.setItem(name, value);
  } catch { /* a page without storage */ }
})";

/// Give the page the session, before it is opened.
pub fn sign_in(page: &Page, session: &Session) -> Result<(), DfwError> {
    if !session.cookies.is_empty() {
        // The browser's own words could hold the cookie.
        page.send(
            method::NETWORK_SET_COOKIES,
            json!({ (key::COOKIES): session.cookies }),
        )
        .map_err(|_| DfwError::new("the browser refuses a cookie of the session file"))?;
    }
    if !session.storage.is_empty() {
        let all: Vec<Value> = session
            .storage
            .iter()
            .map(|one| json!({ (key::ORIGIN): one.origin, (key::ITEMS): one.items }))
            .collect();
        let source = format!("{STORE}({});", Value::Array(all));
        page.send(method::PAGE_ADD_SCRIPT, json!({ (key::SOURCE): source }))
            .map_err(|_| {
                DfwError::new("the browser refuses the local storage of the session file")
            })?;
    }
    Ok(())
}

/* ---------------------------------------------------------------- answers */

/// Answers the requests of a page until it is dropped.
pub struct Answering {
    _listener: ListenerGuard,
    used: Arc<Vec<AtomicBool>>,
    answers: Vec<Answer>,
}

impl Answering {
    /// Before the page is opened.
    pub fn of(page: &Page, answers: &[Answer]) -> Result<Answering, DfwError> {
        let (tx, events) = mpsc::channel();
        let listener = page.listen(tx);
        let used: Vec<AtomicBool> = answers.iter().map(|_| AtomicBool::new(false)).collect();
        let used = Arc::new(used);
        let wire = page.wire();
        let (own, seen) = (answers.to_vec(), Arc::clone(&used));
        thread::Builder::new()
            .name("dfw-cdp-answers".into())
            .spawn(move || {
                for event in events {
                    if let Incoming::Event { method, params } = event {
                        if method == method::FETCH_REQUEST_PAUSED {
                            answer(&wire, &own, &seen, &params);
                        }
                    }
                }
            })?;
        page.pause_all()?;
        Ok(Answering {
            _listener: listener,
            used,
            answers: answers.to_vec(),
        })
    }

    /// The answers nothing asked for: the page is then not in the state they were to give it.
    pub fn check(&self) -> Result<(), DfwError> {
        let left = self.answers.iter().zip(self.used.iter());
        let left: Vec<String> = left
            .filter(|(_, used)| !used.load(Ordering::SeqCst))
            .map(|(answer, _)| answer.shown())
            .collect();
        if left.is_empty() {
            return Ok(());
        }
        Err(DfwError::new(format!(
            "it never asked for {}, or a service worker of the app answered",
            left.join(", ")
        )))
    }
}

/// A request a page of another origin asks permission with, before the one it is about.
const PREFLIGHT: &str = "OPTIONS";
const ASKED_METHOD: &str = "Access-Control-Request-Method";
const ASKED_HEADERS: &str = "Access-Control-Request-Headers";

/// Answer one paused request, or let it go on to the server.
fn answer(wire: &Wire, answers: &[Answer], used: &[AtomicBool], params: &Value) {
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
    let fits = |answer: &Answer| answer.fits(asked.unwrap_or(own_method), url);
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
        let all: Vec<Value> = all
            .iter()
            .map(|(name, value)| json!({ (key::NAME): name, (key::VALUE): value }))
            .collect();
        let answer = json!({
            (key::REQUEST_ID): id,
            (key::RESPONSE_CODE): status,
            (key::RESPONSE_HEADERS): all,
            (key::BODY): base64_encode(body.as_bytes()),
        });
        (method::FETCH_FULFILL_REQUEST, answer)
    };
    let (command, params) = match answers.iter().position(fits) {
        None => (
            method::FETCH_CONTINUE_REQUEST,
            json!({ (key::REQUEST_ID): id }),
        ),
        Some(_) if asked.is_some() => fulfill(204, ""),
        Some(at) => {
            used[at].store(true, Ordering::SeqCst);
            match &answers[at].reply {
                Reply::Never => return,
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

/// Do one step, the `number`th.
pub fn take(page: &Page, number: usize, step: &Step) -> Result<(), DfwError> {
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
        let why = match found.as_ref().map(|found| found.get(found::WHY)) {
            Some(None) => break found.unwrap_or_default(),
            Some(Some(why)) => why.as_str().unwrap_or_default().to_string(),
            None => "the page does not answer".to_string(),
        };
        if Instant::now() >= end {
            return Err(DfwError::new(format!(
                "step {number} ({step}): {why}, after {} s",
                STEP_WAITS.as_secs()
            )));
        }
        thread::sleep(STEP_LOOKS_AGAIN);
    };
    if !click {
        return Ok(());
    }
    let at = |name: &str| place.get(name).and_then(Value::as_f64).unwrap_or_default();
    page.click(at(key::X), at(key::Y))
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
        }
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
