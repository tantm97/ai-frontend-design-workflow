//! `dfw idea`: the ideas of a screen and what the user decided about them (`design::ideas`).

use serde_json::{json, Map, Value};

use super::word::{command, sub};
use super::{flag_key, Ctx, Handler};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::util::{out, to_json_pretty};
use crate::design::ideas::{
    add_idea, decide_ideas, links_to_aside, list_ideas, out_key, Added, Decided, Decision, NewIdea,
};
use crate::design::manifest::{idea, key as manifest_key};
use crate::workflow::decisions::{decide, field};

const USAGE: &str = "Usage: dfw idea add <id> ... | list | choose <id> | drop <id>... | open <id>... (\"dfw help idea\")";

/// The flags of `dfw idea`, by key.
mod key {
    pub const NAME: &str = "name";
    pub const SENTENCE: &str = "sentence";
    pub const SPECIAL: &str = "special";
    pub const COST: &str = "cost";
    pub const FITS: &str = "fits";
    pub const KIND: &str = "kind";
    pub const RECOMMENDED: &str = "recommended";
    pub const SCREEN: &str = "screen";
    pub const NOTE: &str = "note";
    pub const JSON: &str = "json";
    pub const ROOT: &str = "root";
}

pub(super) const FLAGS_OF_ADD: [&str; 10] = [
    key::NAME,
    key::SENTENCE,
    key::SPECIAL,
    key::COST,
    key::FITS,
    key::KIND,
    key::RECOMMENDED,
    key::SCREEN,
    key::JSON,
    key::ROOT,
];
pub(super) const FLAGS_OF_DECISION: [&str; 3] = [key::NOTE, key::JSON, key::ROOT];

/// The topic of what `dfw idea` records.
const TOPIC: &str = "idea";
/// The level of these entries. The user's word at level 1 is what the user confirms on the host
/// (`dfw decide --level 1`, `dfw approve G1`); this is the agent's note of a choice on the way there.
const LEVEL: f64 = 4.0;

pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![(command::IDEA, run as Handler)]
}

fn run(ctx: &Ctx) -> Result<i32, DfwError> {
    match ctx.args.pos(1) {
        Some(sub::ADD) => add(ctx),
        None | Some(sub::LIST) => list(ctx),
        Some(sub::CHOOSE) => record(ctx, Decision::Choose),
        Some(sub::DROP) => record(ctx, Decision::Drop),
        Some(sub::OPEN) => record(ctx, Decision::Open),
        _ => Err(DfwError::new(USAGE)),
    }
}

/// A value flag's text, `None` when missing or empty.
fn text(ctx: &Ctx, key: &str) -> Option<String> {
    ctx.args
        .text(key)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

fn add(ctx: &Ctx) -> Result<i32, DfwError> {
    let Some(id) = ctx.args.pos(2) else {
        return Err(DfwError::new(USAGE));
    };
    let flags = [
        (idea::SENTENCE, text(ctx, key::SENTENCE)),
        (idea::SPECIAL, text(ctx, key::SPECIAL)),
        (idea::COST, text(ctx, key::COST)),
        (idea::FITS, text(ctx, key::FITS)),
        (idea::KIND, text(ctx, key::KIND)),
    ];
    let new = NewIdea {
        id: id.to_string(),
        screen: text(ctx, key::SCREEN),
        name: text(ctx, key::NAME),
        texts: flags
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k, v)))
            .collect(),
        recommended: ctx.args.truthy(key::RECOMMENDED),
    };
    let added = add_idea(&ctx.project()?, &new)?;
    if ctx.args.truthy(flag_key::JSON) {
        let Added {
            screen,
            id,
            file,
            skeleton,
        } = added;
        out(&to_json_pretty(
            &json!({ (out_key::SCREEN): screen, (manifest_key::ID): id, (manifest_key::FILE): file, (out_key::SKELETON): skeleton }),
        ));
        return Ok(0);
    }
    out(&format!(
        "Idea {}/{}: {}",
        added.screen, added.id, added.file
    ));
    if added.skeleton {
        out("The file is a skeleton: draw the screen with its real content, so that it can be tried on desktop and phone. Ideas differ in structure and main interaction; colours and type are themes, after the choice.");
    }
    Ok(0)
}

fn list(ctx: &Ctx) -> Result<i32, DfwError> {
    let ideas = list_ideas(&ctx.project()?)?;
    if ctx.args.truthy(flag_key::JSON) {
        let mut all = Map::new();
        all.insert(out_key::IDEAS.into(), Value::Array(ideas));
        out(&to_json_pretty(&Value::Object(all)));
        return Ok(0);
    }
    if ideas.is_empty() {
        ctx.say("No ideas yet (\"dfw help idea\").");
        return Ok(0);
    }
    let lines: Vec<String> = ideas.iter().map(line).collect();
    out(&lines.join("\n"));
    Ok(0)
}

/// An idea in the list of `dfw idea list`.
fn line(one: &Value) -> String {
    let of = |k: &str| js::truthy_value(one.get(k)).map(|v| js::to_string(Some(v)));
    let shown = |k: &str| of(k).unwrap_or_else(|| "-".into());
    let mut marks = vec![shown(idea::STATUS).replace('-', " ")];
    marks.extend(of(idea::KIND));
    if js::truthy(one.get(manifest_key::RECOMMENDED)) {
        marks.push(manifest_key::RECOMMENDED.into());
    }
    let head = format!(
        "{}/{} \"{}\" [{}]",
        shown(out_key::SCREEN),
        shown(manifest_key::ID),
        shown(out_key::NAME),
        marks.join(", ")
    );
    if of(idea::STATUS).as_deref() == Some(idea::SET_ASIDE) {
        return format!("{head}\n  {}", shown(idea::SENTENCE));
    }
    format!(
        "{head}\n  {}\n  special: {}\n  cost: {}\n  fits: {}\n  file: {}",
        shown(idea::SENTENCE),
        shown(idea::SPECIAL),
        shown(idea::COST),
        shown(idea::FITS),
        shown(manifest_key::FILE)
    )
}

/// The answer of a command, with the links that still lead to an idea set aside when there are any.
fn with_links(mut answer: Value, left: &[(String, String)]) -> Value {
    if !left.is_empty() {
        let list = left
            .iter()
            .map(|(from, to)| json!({ (manifest_key::FROM): from, (manifest_key::TO): to }));
        answer[out_key::LINKS_TO_ASIDE] = list.collect();
    }
    answer
}

fn say_links(left: &[(String, String)]) {
    for (from, to) in left {
        out(&format!("{from} links to {to}, which is set aside."));
    }
    if !left.is_empty() {
        out("Let such a link name the screen alone (data-dfw-goto=\"<screen>\") or the file of the chosen idea.");
    }
}

fn record(ctx: &Ctx, decision: Decision) -> Result<i32, DfwError> {
    let ids = ctx.args.positionals.get(2..).unwrap_or_default();
    if ids.is_empty() {
        return Err(DfwError::new(USAGE));
    }
    let root = ctx.project()?;
    let Decided { mut said, changed } = decide_ideas(&root, decision, ids)?;
    // The choice stands also when a page cannot be read; "dfw lint" says what is wrong with it.
    let left = links_to_aside(&root).unwrap_or_default();
    if !changed {
        if ctx.args.truthy(flag_key::JSON) {
            let answer = json!({ (field::DECISION): said, (out_key::UNCHANGED): true });
            out(&to_json_pretty(&with_links(answer, &left)));
        } else {
            out(&format!("{said} It was so before: nothing was written."));
            say_links(&left);
        }
        return Ok(0);
    }
    if let Some(note) = text(ctx, key::NOTE) {
        said.push_str(&format!(" In the user's words: \"{note}\""));
    }
    let entry = decide(&root, LEVEL, Some(TOPIC.into()), Some(said.into()), None)?;
    if ctx.args.truthy(flag_key::JSON) {
        out(&to_json_pretty(&with_links(entry, &left)));
        return Ok(0);
    }
    out(&js::to_string(entry.get(field::DECISION)));
    out("Recorded as a decision; nothing is approved.");
    say_links(&left);
    // Themes follow on an exploration; the look of a screen people build is approved already.
    let in_directions = |one: &Value| {
        let screen = js::to_string(one.get(out_key::SCREEN));
        let id = js::to_string(one.get(manifest_key::ID));
        screen.starts_with('_') && (ids[0] == id || ids[0] == format!("{screen}/{id}"))
    };
    if decision == Decision::Choose && list_ideas(&root)?.iter().any(in_directions) {
        ctx.say("Next in the direction phase: looks for this idea with \"dfw system options <a> <b> <c>\", then G1 with the user's words.");
    }
    Ok(0)
}
