//! `--steps <file>`: how the app gets into the states of a screen, so that they can be compared
//! too. By screen and state: the page, the answers in the place of the server's, and the steps.
//!
//! ```json
//! { "schema": 1, "screens": { "orders": {
//!   "empty": { "answers": [{ "url": "/api/orders", "json": [] }] },
//!   "loading": { "answers": [{ "url": "/api/orders", "never": true }] },
//!   "cancel": { "route": "/orders/42", "steps": [{ "click": "button", "text": "Cancel" }] },
//!   "offline": { "drawn": false, "answers": [{ "url": "/api/*", "fails": true }] }
//! } } }
//! ```
//!
//! A key that is not known is refused: a misspelt one would compare another page than was meant.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value};

use crate::browser::visit::{Answer, Reply, Step, Target};
use crate::core::error::DfwError;
use crate::core::util::{read_json, require_regular, to_json_compact};

/// The keys of the file.
mod field {
    pub const SCHEMA: &str = "schema";
    pub const SCREENS: &str = "screens";
    pub const ROUTE: &str = "route";
    pub const ANSWERS: &str = "answers";
    pub const STEPS: &str = "steps";
    pub const DRAWN: &str = "drawn";
    /* An answer: a request, and one of `json` (with `status`), `never` and `fails`. */
    pub const URL: &str = "url";
    pub const METHOD: &str = "method";
    pub const STATUS: &str = "status";
    pub const JSON: &str = "json";
    pub const NEVER: &str = "never";
    pub const FAILS: &str = "fails";
    pub const TIMES: &str = "times";
    pub const FROM_STEP: &str = "fromStep";
    /* A step: one of the first three. */
    pub const CLICK: &str = "click";
    pub const FILL: &str = "fill";
    pub const WAIT: &str = "wait";
    pub const TEXT: &str = "text";
    pub const WITH: &str = "with";
}

const SCHEMA: u64 = 1;

/// How the app gets into one state of a screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub state: String,
    /// Another page than that of the screen.
    pub route: Option<String>,
    pub answers: Vec<Answer>,
    pub steps: Vec<Step>,
    /// The design has a drawing of it. Without one the app is pictured and compared with nothing.
    pub drawn: bool,
}

/// The states of the file, by screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Script(pub BTreeMap<String, Vec<Way>>);

/// Read the file `--steps` names.
pub fn read(file: &Path) -> Result<Script, DfwError> {
    require_regular(file)?;
    parse(&read_json(file, None).map_err(|err| wrong(file, err.message()))?)
        .map_err(|why| wrong(file, &why))
}

fn wrong(file: &Path, why: &str) -> DfwError {
    DfwError::new(format!("The file of --steps, {}: {why}", file.display()))
}

fn parse(all: &Value) -> Result<Script, String> {
    let all = object(all, "the file", &[field::SCHEMA, field::SCREENS])?;
    if all.get(field::SCHEMA).and_then(Value::as_u64) != Some(SCHEMA) {
        return Err(format!("\"{}\" must be {SCHEMA}", field::SCHEMA));
    }
    let screens = all.get(field::SCREENS).and_then(Value::as_object);
    let screens = screens.ok_or(format!("\"{}\" must be an object", field::SCREENS))?;
    let mut script = Script::default();
    for (id, states) in screens {
        let states = states.as_object();
        let states = states.ok_or(format!("\"{id}\" must be an object of its states"))?;
        let ways = states.iter().map(|(state, own)| way(id, state, own));
        script.0.insert(id.clone(), ways.collect::<Result<_, _>>()?);
    }
    Ok(script)
}

fn way(id: &str, state: &str, own: &Value) -> Result<Way, String> {
    let at = format!("{id}.{state}");
    let own = object(
        own,
        &at,
        &[field::ROUTE, field::ANSWERS, field::STEPS, field::DRAWN],
    )?;
    let drawn = own.get(field::DRAWN).map(|drawn| {
        let drawn = drawn.as_bool();
        drawn.ok_or_else(|| format!("{at}.{} must be true or false", field::DRAWN))
    });
    let list = |name: &str| match own.get(name) {
        None => Ok(&[][..]),
        Some(Value::Array(list)) => Ok(list.as_slice()),
        Some(_) => Err(format!("{at}.{name} must be a list")),
    };
    let steps = list(field::STEPS)?;
    let answers = list(field::ANSWERS)?.iter().enumerate();
    let answers = answers.map(|(i, own)| answer(own, steps.len(), &format!("{at}.answers[{i}]")));
    let steps = steps.iter().enumerate();
    let steps = steps.map(|(i, own)| step(own, &format!("{at}.steps[{i}]")));
    let way = Way {
        state: state.to_string(),
        route: text(own, field::ROUTE, &at)?,
        answers: answers.collect::<Result<_, _>>()?,
        steps: steps.collect::<Result<_, _>>()?,
        drawn: drawn.transpose()?.unwrap_or(true),
    };
    if way.route.is_none() && way.answers.is_empty() && way.steps.is_empty() {
        return Err(format!(
            "{at} says nothing: give it a route, answers or steps"
        ));
    }
    Ok(way)
}

/// One answer of a state with `steps` steps.
fn answer(own: &Value, steps: usize, at: &str) -> Result<Answer, String> {
    let own = object(
        own,
        at,
        &[
            field::URL,
            field::METHOD,
            field::STATUS,
            field::JSON,
            field::NEVER,
            field::FAILS,
            field::TIMES,
            field::FROM_STEP,
        ],
    )?;
    let path = text(own, field::URL, at)?.unwrap_or_default();
    if !path.starts_with(['/', '*']) {
        return Err(format!(
            "{at}.url must be the path of the request, like /api/orders or /api/*"
        ));
    }
    let on = |name: &str| match own.get(name) {
        None => Ok(false),
        Some(Value::Bool(true)) => Ok(true),
        Some(_) => Err(format!("{at}.{name} can only be true")),
    };
    let status = match own.get(field::STATUS) {
        None => None,
        Some(status) => {
            let status = status
                .as_u64()
                .filter(|status| (200..=599).contains(status));
            let status = status.and_then(|status| u16::try_from(status).ok());
            Some(status.ok_or(format!("{at}.status must be a number from 200 to 599"))?)
        }
    };
    let body = own.get(field::JSON);
    let reply = match (
        status.is_some() || body.is_some(),
        on(field::NEVER)?,
        on(field::FAILS)?,
    ) {
        (true, false, false) => Reply::Json {
            status: status.unwrap_or(200),
            body: body.map(to_json_compact).unwrap_or_default(),
        },
        (false, true, false) => Reply::Never,
        (false, false, true) => Reply::Fails,
        _ => {
            return Err(format!(
                "{at} needs one of: json and status, \"never\": true, \"fails\": true"
            ))
        }
    };
    let times = own.get(field::TIMES).map(|times| {
        let times = times.as_u64().filter(|times| *times > 0);
        let times = times.and_then(|times| u32::try_from(times).ok());
        times.ok_or(format!("{at}.times must be a number from 1"))
    });
    let from = own.get(field::FROM_STEP).map(|from| {
        let from = from.as_u64().and_then(|from| usize::try_from(from).ok());
        let from = from.filter(|from| (1..=steps).contains(from));
        from.ok_or_else(|| match steps {
            0 => format!("{at}.fromStep needs steps, and this state has none"),
            _ => format!("{at}.fromStep must be the number of a step of this state, 1 to {steps}"),
        })
    });
    Ok(Answer {
        method: text(own, field::METHOD, at)?,
        path,
        reply,
        times: times.transpose()?,
        from_step: from.transpose()?.unwrap_or_default(),
    })
}

fn step(own: &Value, at: &str) -> Result<Step, String> {
    let words = [field::CLICK, field::FILL, field::WAIT];
    let own = object(
        own,
        at,
        &[words[0], words[1], words[2], field::TEXT, field::WITH],
    )?;
    let mut given = words.iter().filter(|word| own.contains_key(**word));
    let (Some(word), None) = (given.next(), given.next()) else {
        return Err(format!("{at} needs one of: {}", words.join(", ")));
    };
    let target = Target {
        css: text(own, word, at)?.unwrap_or_default(),
        text: text(own, field::TEXT, at)?,
    };
    if target.css.trim().is_empty() {
        return Err(format!("{at}.{word} must be a CSS selector"));
    }
    match (*word, text(own, field::WITH, at)?) {
        (field::FILL, Some(with)) => Ok(Step::Fill { target, with }),
        (field::FILL, None) => Err(format!("{at}: \"fill\" needs the text in \"with\"")),
        (_, Some(_)) => Err(format!("{at}: \"with\" belongs to \"fill\"")),
        (field::CLICK, None) => Ok(Step::Click(target)),
        _ => Ok(Step::Wait(target)),
    }
}

/// The object `value`, which has no other keys than `keys`.
fn object<'v>(value: &'v Value, at: &str, keys: &[&str]) -> Result<&'v Map<String, Value>, String> {
    let own = value.as_object().ok_or(format!("{at} must be an object"))?;
    match own.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(odd) => Err(format!(
            "{at} has the key {odd:?}; it can have {}",
            keys.join(", ")
        )),
        None => Ok(own),
    }
}

fn text(own: &Map<String, Value>, name: &str, at: &str) -> Result<Option<String>, String> {
    match own.get(name) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("{at}.{name} must be a text")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(state: Value) -> Result<Way, String> {
        let all = json!({ "schema": 1, "screens": { "cart": { "empty": state } } });
        parse(&all).map(|script| script.0["cart"][0].clone())
    }

    #[test]
    fn a_state_has_a_page_answers_and_steps() {
        const PAGE: &str = "/cart?x=1";
        const LIST: &str = "/api/items";
        let way = one(json!({
            "route": PAGE,
            "answers": [
                { "url": LIST, "json": [], "times": 2 },
                { "url": LIST, "method": "POST", "status": 500 },
                { "url": "*", "never": true },
                { "url": "/a", "fails": true, "fromStep": 3 },
            ],
            "steps": [{ "click": "button", "text": "Pay" }, { "fill": "#name", "with": "" }, { "wait": "h1" }],
        }))
        .unwrap();
        assert_eq!(way.route.as_deref(), Some(PAGE));
        let times: Vec<_> = way.answers.iter().map(|answer| answer.times).collect();
        assert_eq!(times, [Some(2), None, None, None]);
        let from: Vec<_> = way.answers.iter().map(|answer| answer.from_step).collect();
        assert_eq!(from, [0, 0, 0, 3]);
        let replies: Vec<Reply> = way.answers.into_iter().map(|answer| answer.reply).collect();
        let json = |status, body: &str| Reply::Json {
            status,
            body: body.into(),
        };
        let want = [json(200, "[]"), json(500, ""), Reply::Never, Reply::Fails];
        assert_eq!(replies, want);
        let steps: Vec<String> = way.steps.iter().map(Step::to_string).collect();
        let want = [
            "click \"button\" with the text \"Pay\"",
            "fill \"#name\"",
            "wait \"h1\"",
        ];
        assert_eq!(steps, want);
    }

    #[test]
    fn what_is_not_understood_is_refused_with_its_place() {
        const NOTHING: &str = "says nothing";
        const ONE_OF: &str = "needs one of";
        const ONE_STEP: &str = "steps[0] needs one of";
        let answers = |own: Value| json!({ "answers": [own] });
        let steps = |own: Value| json!({ "steps": [own] });
        for (state, place) in [
            (json!([]), "cart.empty must"),
            (json!({}), NOTHING),
            (json!({ "step": [] }), "\"step\""),
            (json!({ "route": 1 }), "cart.empty.route"),
            (json!({ "steps": {} }), "cart.empty.steps"),
            (json!({ "route": "/x", "drawn": "no" }), "cart.empty.drawn"),
            (json!({ "drawn": false }), NOTHING),
            (
                answers(json!({ "url": "http://a.example/x", "json": 1 })),
                "answers[0].url",
            ),
            (answers(json!({ "url": "/x" })), ONE_OF),
            (
                answers(json!({ "url": "/x", "json": 1, "never": true })),
                ONE_OF,
            ),
            (
                answers(json!({ "url": "/x", "never": false })),
                "only be true",
            ),
            (answers(json!({ "url": "/x", "status": 99 })), "status"),
            (
                answers(json!({ "url": "/x", "json": 1, "times": 0 })),
                "times must",
            ),
            (
                answers(json!({ "url": "/x", "json": 1, "fromStep": 1 })),
                "this state has none",
            ),
            (
                json!({ "answers": [{ "url": "/x", "json": 1, "fromStep": 2 }], "steps": [{ "wait": "h1" }] }),
                "1 to 1",
            ),
            (steps(json!({ "text": "Pay" })), ONE_STEP),
            (steps(json!({ "click": "a", "wait": "b" })), ONE_STEP),
            (steps(json!({ "click": " " })), "CSS selector"),
            (steps(json!({ "fill": "a" })), "\"with\""),
            (steps(json!({ "click": "a", "with": "b" })), "belongs to"),
        ] {
            let why = one(state).unwrap_err();
            assert!(why.contains(place), "{place}: {why}");
        }
        assert!(parse(&json!({ "screens": {} })).is_err());
        assert!(parse(&json!({ "schema": 1 })).is_err());
        assert!(parse(&json!({ "schema": 1, "screens": { "a": 1 } })).is_err());
    }
}
