//! The history of `.dfw/state.json` is kept short: two branches that both add an event conflict
//! in it, and a long list hides the rest of the state. What it drops is on record elsewhere:
//! approvals and reopenings in `design/CHANGELOG.md`, overrides and pauses in
//! `.dfw/decisions.jsonl`.

use serde_json::Value;

use crate::core::state::{approved_versions, field, is_approved, REOPEN_EVENT, WIDEN_EVENT};

/// The newest events that are kept whatever they are.
pub const KEPT: usize = 10;

/// Drop the older events of `history` that nothing reads. Kept besides the last [`KEPT`]: every
/// version the user gave up (`committed::given_up`), and the reopenings of the draft in work
/// (the change log makes up its entry from them, `state::catching_up` the screens that follow the
/// app).
pub fn shorten(state: &mut Value) {
    let draft = draft_start(state);
    let Some(Value::Array(history)) = state.get_mut(field::HISTORY) else {
        return;
    };
    let old = history.len().saturating_sub(KEPT);
    let mut at = 0;
    history.retain(|event| {
        let here = at;
        at += 1;
        here >= old
            || event.get(field::LOST).is_some()
            || draft.is_some_and(|start| here >= start && opens(event))
    });
}

/// The place of the reopening the draft in work began with; `None` when the design is approved.
/// Found by the version it reopened, not by the times, which two machines and a merge can put
/// out of order. A merge can leave two of them: the first counts. Without any, every reopening
/// may belong to the draft.
fn draft_start(state: &Value) -> Option<usize> {
    if is_approved(state) {
        return None;
    }
    let last = approved_versions(state).and_then(Value::as_array)?.last()?;
    let version = last.get(field::VERSION)?;
    let history = state.get(field::HISTORY)?.as_array()?;
    let start = history
        .iter()
        .position(|event| is(event, REOPEN_EVENT) && event.get(field::FROM) == Some(version));
    Some(start.unwrap_or(0))
}

fn is(event: &Value, name: &str) -> bool {
    event.get(field::EVENT).and_then(Value::as_str) == Some(name)
}

fn opens(event: &Value) -> bool {
    is(event, REOPEN_EVENT) || is(event, WIDEN_EVENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::state::catching_up;
    use serde_json::json;

    const PHASE: &str = "phase";

    fn state(approved: bool, history: Vec<Value>) -> Value {
        let status = if approved { "approved" } else { "draft" };
        json!({
            "design": { "version": 2, "status": status, "approved": [{ "version": "v1" }] },
            "history": history,
        })
    }

    fn phases(count: usize) -> impl Iterator<Item = Value> {
        (0..count).map(|n| json!({ "event": PHASE, "n": n }))
    }

    fn names(state: &Value) -> Vec<&str> {
        let events = state["history"].as_array().unwrap().iter();
        events.map(|e| e["event"].as_str().unwrap()).collect()
    }

    fn reopened(from: &str) -> Value {
        json!({ "event": REOPEN_EVENT, "from": from })
    }

    #[test]
    fn the_last_ten_stay_in_their_order() {
        let mut s = state(true, phases(KEPT + 3).collect());
        shorten(&mut s);
        let kept: Vec<_> = s["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["n"].clone())
            .collect();
        assert_eq!(kept, (3..KEPT + 3).map(Value::from).collect::<Vec<_>>());
        let before = s.clone();
        shorten(&mut s);
        assert_eq!(s, before);
    }

    #[test]
    fn a_version_the_user_gave_up_stays_for_good() {
        let lost = json!({ "event": REOPEN_EVENT, "from": "v0", "lost": "no-git" });
        let mut s = state(
            true,
            std::iter::once(lost.clone())
                .chain(phases(KEPT + 5))
                .collect(),
        );
        shorten(&mut s);
        assert_eq!(s["history"][0], lost);
        assert_eq!(names(&s).len(), KEPT + 1);
    }

    #[test]
    fn the_reopenings_of_the_draft_stay_until_it_is_approved() {
        let widened = json!({ "event": WIDEN_EVENT });
        let events = [reopened("v0"), reopened("v1"), widened];
        let history: Vec<Value> = events.into_iter().chain(phases(KEPT)).collect();
        let mut draft = state(false, history.clone());
        shorten(&mut draft);
        assert_eq!(names(&draft)[..3], [REOPEN_EVENT, WIDEN_EVENT, PHASE]);
        assert_eq!(draft["history"][0], reopened("v1"));
        let mut approved = state(true, history);
        shorten(&mut approved);
        assert_eq!(names(&approved), [PHASE; KEPT]);
    }

    #[test]
    fn two_reopenings_of_one_version_after_a_merge_both_stay() {
        let events = [reopened("v1"), reopened("v1")];
        let mut s = state(false, events.into_iter().chain(phases(KEPT)).collect());
        shorten(&mut s);
        assert_eq!(names(&s)[..2], [REOPEN_EVENT; 2]);
    }

    #[test]
    fn a_draft_without_its_reopening_keeps_every_one() {
        let events = [reopened("v0"), reopened("v3")];
        let mut s = state(false, events.into_iter().chain(phases(KEPT)).collect());
        shorten(&mut s);
        assert_eq!(names(&s).len(), KEPT + 2);
    }

    #[test]
    fn the_screens_that_follow_the_app_outlive_a_long_draft() {
        const FOLLOWING: [&str; 2] = ["items", "cart"];
        let event = |name: &str, from: u8, screen: &str| {
            let versions = [from, from + 1].map(|v| format!("v{v}"));
            json!({ "event": name, "from": versions[0], "to": versions[1], "catchUp": [screen] })
        };
        let [first, second] = FOLLOWING;
        let mut history = vec![event(REOPEN_EVENT, 0, "old"), event(REOPEN_EVENT, 1, first)];
        history.extend(phases(KEPT + 2));
        history.push(event(WIDEN_EVENT, 1, second));
        history.extend(phases(KEPT + 2));
        let mut draft = state(false, history);
        assert_eq!(catching_up(&draft), FOLLOWING);
        shorten(&mut draft);
        assert_eq!(names(&draft).len(), KEPT + 2, "really shortened");
        assert_eq!(catching_up(&draft), FOLLOWING);
    }
}
