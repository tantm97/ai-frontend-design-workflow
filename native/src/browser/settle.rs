//! When the page of an app is ready to be looked at. An app goes on after its load event: it loads
//! a route with `import()`, asks for data, draws. It is ready when for a short time no request is
//! under way and nothing in the document changes. "Network idle" alone would not do: a dev server
//! keeps a socket or an event stream open for as long as the page lives.

use std::collections::HashSet;
use std::fmt;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::cdp::{key, method, Incoming, ListenerGuard, Page};
use crate::core::error::DfwError;

/// How long nothing may happen. It bridges a short timer in the app, and is what the wait costs a
/// page that is complete with its load event.
const QUIET: Duration = Duration::from_millis(600);
/// The pause before a page that has just changed is watched again.
const PAUSE: Duration = Duration::from_millis(20);
/// Requests that stay open or that no picture waits for, by the type the browser gives them. A
/// WebSocket is no request at all in the protocol.
const LASTING: [&str; 7] = [
    "EventSource",
    "Manifest",
    "Media",
    "Ping",
    "Prefetch",
    "CSPViolationReport",
    // The icon of the tab, which a browser asks for after the load event.
    "Other",
];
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

/// What a page was still doing when the wait for it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    /// Something the page asked for had not come: the picture may show an unfinished page.
    Loading { requests: usize, after: Duration },
    /// Everything had come, and the page goes on: it animates by script, or asks again and again.
    Changing { after: Duration },
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Busy::Loading { requests, after } => {
                let s = if *requests == 1 { "" } else { "s" };
                let after = after.as_secs();
                write!(f, "still loading after {after} s ({requests} request{s})")
            }
            Busy::Changing { after } => write!(f, "still changing after {} s", after.as_secs()),
        }
    }
}

/// The requests of a page under way.
#[derive(Debug, Default)]
struct Requests(HashSet<String>);

impl Requests {
    /// Take in one event of the page; whether it is about a request a picture waits for.
    fn take(&mut self, event: &str, params: &Value) -> bool {
        fn text(value: Option<&Value>) -> &str {
            value.and_then(Value::as_str).unwrap_or_default()
        }
        let id = text(params.get(key::REQUEST_ID));
        match event {
            method::NETWORK_REQUEST_WILL_BE_SENT => {
                let counts = !LASTING.contains(&text(params.get(key::TYPE)));
                if counts {
                    self.0.insert(id.to_string());
                }
                counts
            }
            method::NETWORK_RESPONSE_RECEIVED => {
                let response = params.get(key::RESPONSE);
                let kind = text(response.and_then(|r| r.get(key::MIME_TYPE)));
                kind == EVENT_STREAM && self.0.remove(id)
            }
            method::NETWORK_LOADING_FINISHED | method::NETWORK_LOADING_FAILED => self.0.remove(id),
            _ => false,
        }
    }
}

/// The traffic of one page from the moment it was made: before the page is opened.
pub struct Traffic {
    events: Receiver<Incoming>,
    _listener: ListenerGuard,
    requests: Requests,
}

impl Traffic {
    pub fn of(page: &Page) -> Result<Traffic, DfwError> {
        let (tx, events) = mpsc::channel();
        let listener = page.listen(tx);
        page.send(method::NETWORK_ENABLE, json!({}))?;
        Ok(Traffic {
            events,
            _listener: listener,
            requests: Requests::default(),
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

    /// Wait until the page is quiet, `limit` at most. What it was still doing at the limit; `None`
    /// when it came to rest.
    pub fn settle(&mut self, page: &Page, limit: Duration) -> Option<Busy> {
        let end = Instant::now() + limit;
        loop {
            // Without a browser the next command says so.
            self.arrived()?;
            let left = end.saturating_duration_since(Instant::now());
            let requests = self.requests.0.len();
            // Before the limit is looked at: a short request of a page that polls, open by chance
            // at the end, gets the time to finish.
            if requests > 0 {
                if left.is_zero() {
                    return Some(Busy::Loading {
                        requests,
                        after: limit,
                    });
                }
                if let Ok(Incoming::Event { method, params }) = self.events.recv_timeout(left) {
                    self.requests.take(&method, &params);
                }
                continue;
            }
            if left < QUIET {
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

    #[test]
    fn a_request_counts_until_it_ends_and_a_stream_never() {
        const PAGE: &str = "1";
        const STREAM: &str = "2";
        const SCRIPT: &str = "Script";
        let mut requests = Requests::default();
        let sent = |id: &str, kind: &str| json!({ (key::REQUEST_ID): id, (key::TYPE): kind });
        let ended = |id: &str| json!({ (key::REQUEST_ID): id });
        let start = method::NETWORK_REQUEST_WILL_BE_SENT;
        assert!(requests.take(start, &sent(PAGE, SCRIPT)));
        // Led on by the server: the same request.
        assert!(requests.take(start, &sent(PAGE, SCRIPT)));
        for lasting in LASTING {
            assert!(!requests.take(start, &sent(STREAM, lasting)), "{lasting}");
        }
        assert_eq!(requests.0.len(), 1);
        assert!(requests.take(method::NETWORK_LOADING_FAILED, &ended(PAGE)));
        assert!(!requests.take(method::NETWORK_LOADING_FINISHED, &ended(PAGE)));
        // A stream that is read with `fetch` is known by its answer.
        assert!(requests.take(start, &sent(STREAM, "Fetch")));
        let answer = |kind: &str| json!({ (key::REQUEST_ID): STREAM, (key::RESPONSE): { (key::MIME_TYPE): kind } });
        assert!(!requests.take(method::NETWORK_RESPONSE_RECEIVED, &answer("text/html")));
        assert!(requests.take(method::NETWORK_RESPONSE_RECEIVED, &answer(EVENT_STREAM)));
        assert!(requests.0.is_empty());
        assert!(!requests.take("Network.dataReceived", &ended(PAGE)));
    }
}
