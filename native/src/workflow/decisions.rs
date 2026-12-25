//! The decision log (`.dfw/decisions.jsonl`): entries written by `approveGate` in `core/lib/state.mjs`
//! and by `dfw decide`, and the listing of `dfw decisions`, in `core/lib/cli.mjs`; and the entry
//! of every override a gate or a phase move let through ([`record_override`]) and of a pause, a
//! resume, a mode change and a reopen ([`record_change`]).
//!
//! `by` says only what dfw knows: a level 1 entry names the way the command ran ([`actor`]),
//! because dfw cannot tell who typed or allowed it. Lines of earlier versions may say `user`.

use std::path::Path;

use serde_json::{json, Value};

use crate::core::error::DfwError;
use crate::core::host::id;
use crate::core::js;
use crate::core::paths::{env_nonempty, project_paths, rel};
use crate::core::state::field as state_field;
use crate::core::util::{append_jsonl_inside, now_iso, read_jsonl};

/// The keys of an entry of `.dfw/decisions.jsonl`:
/// `{ at, level, topic, decision, by, overrides? }`, and what an override adds
/// ([`acceptance_entry`]).
pub mod field {
    pub const AT: &str = "at";
    /// Who decided: 1 the user .. 5 an external skill's recommendation.
    pub const LEVEL: &str = "level";
    pub const TOPIC: &str = "topic";
    /// The decision's text.
    pub const DECISION: &str = "decision";
    /// [`super::by`].
    pub const BY: &str = "by";
    /// The earlier decision this one overrides.
    pub const OVERRIDES: &str = "overrides";
    /// The MUST findings the user accepted at G2.
    pub const FINDINGS: &str = "findings";
    /// The checks that did not run when the user accepted freezing at G2.
    pub const UNVERIFIED: &str = "unverified";
    /// The screens nobody compared with the design when the user accepted G4.
    pub const SCREENS: &str = "screens";
    /// The ids of the review comments still open when the user accepted them at G2.
    pub const COMMENTS: &str = "comments";
    /// The preset option theme files still active when the user accepted them at DS.
    pub const OPTIONS: &str = "options";
    /// The reasons a phase move was refused when the user forced it.
    pub const BLOCKERS: &str = "blockers";
    /// The flag of an override, as typed (`--accept-findings`).
    pub const FLAG: &str = "flag";
    /// How many items an override accepted (findings are kept up to [`super::MAX_FINDINGS`]).
    pub const COUNT: &str = "count";
    /// The user's words with an override: the `--note` of `approve`, the `--reason` of `phase`.
    pub const NOTE: &str = "note";
    /// The mode before and after a mode change, and the gates the new one waives.
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
    pub const WAIVED: &str = "waived";
    /// The approved version a reopen opened again.
    pub const VERSION: &str = "version";
    /// Its hash, and why git does not hold it, when the user gave it up.
    pub const HASH: &str = "hash";
    pub const WHY: &str = "why";
    /// The files of it that differ or are missing.
    pub const FILES: &str = "files";
}

/// The values of [`field::BY`].
pub mod by {
    /// A command from a shell: the agent's or the user's own terminal, dfw cannot tell which.
    pub const CLI: &str = "cli";
    /// A command through dfw's MCP server.
    pub const AGENT: &str = "agent";
    /// `dfw decide` with a level under the user's.
    pub const ORCHESTRATOR: &str = "orchestrator";
}

/// What `by` says for a level 1 entry: how the command ran. The MCP server names itself in
/// `DFW_HOST` for the commands it runs.
pub fn actor() -> &'static str {
    actor_of(env_nonempty("DFW_HOST").as_deref())
}

fn actor_of(host: Option<&str>) -> &'static str {
    if host == Some(id::MCP) {
        by::AGENT
    } else {
        by::CLI
    }
}

/// The level of a decision the user made (`dfw decide --level 1`, every gate and override).
pub const USER_LEVEL: u8 = 1;
/// The MUST findings an override entry keeps; `count` has them all.
pub const MAX_FINDINGS: usize = 50;
/// What a command line flag starts with.
const FLAG_PREFIX: &str = "--";

/// A check that a flag lets a gate or a phase move pass. Each one is recorded as a
/// decision by [`record_override`], never let through silently (AGENTS.md rule 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Override {
    /// MUST findings at DS or G2 (`--accept-findings`).
    Findings,
    /// Configured checks that did not run at G2 (`--accept-unverified`).
    Unverified,
    /// Screens nobody compared with the approved design at G4 (`--accept-unverified`).
    Unchecked,
    /// Review comments not resolved or dismissed at G2 (`--accept-open-comments`).
    OpenComments,
    /// Preset option themes still active at DS (`--force`).
    Options,
    /// The blockers of a phase move (`dfw phase --force`).
    Blockers,
    /// An approved version git does not hold, at a reopen (`--accept-lost`).
    Lost,
}

impl Override {
    /// Every override.
    #[cfg(test)]
    pub const ALL: [Override; 7] = [
        Self::Findings,
        Self::Unverified,
        Self::Unchecked,
        Self::OpenComments,
        Self::Options,
        Self::Blockers,
        Self::Lost,
    ];

    /// The flag's name as `Args` reads it (without the dashes).
    pub const fn flag(self) -> &'static str {
        match self {
            Self::Findings => "accept-findings",
            Self::Unverified | Self::Unchecked => "accept-unverified",
            Self::OpenComments => "accept-open-comments",
            Self::Options | Self::Blockers => "force",
            Self::Lost => "accept-lost",
        }
    }

    /// The last part of the entry's topic: `gate:G2:<this>`, `phase:<to>:<this>`.
    const fn topic(self) -> &'static str {
        match self {
            Self::Findings => "accepted-findings",
            Self::Unverified | Self::Unchecked => "accepted-unverified",
            Self::OpenComments => "accepted-open-comments",
            Self::Options => "accepted-options",
            Self::Blockers => "forced",
            Self::Lost => "accepted-lost",
        }
    }

    /// The key that holds what was accepted.
    const fn items_key(self) -> &'static str {
        match self {
            Self::Findings => field::FINDINGS,
            Self::Unverified => field::UNVERIFIED,
            Self::Unchecked => field::SCREENS,
            Self::OpenComments => field::COMMENTS,
            Self::Options => field::OPTIONS,
            Self::Blockers => field::BLOCKERS,
            Self::Lost => field::FILES,
        }
    }

    /// The sentence lists the items: names do, findings (objects) and blockers (sentences) do not.
    const fn lists_items(self) -> bool {
        matches!(
            self,
            Self::Unverified | Self::Unchecked | Self::OpenComments | Self::Options
        )
    }

    /// What the decision's sentence calls the items.
    const fn noun(self) -> &'static str {
        match self {
            Self::Findings => "MUST finding(s)",
            Self::Unverified => "check(s) not run",
            Self::Unchecked => "screen(s) not verified",
            Self::OpenComments => "open review comment(s)",
            Self::Options => "active preset option theme(s)",
            Self::Blockers => "phase blocker(s)",
            Self::Lost => "file(s) of the approved design that git does not hold",
        }
    }
}

/// Where an override was given: at a gate (`approve`), or on a move to a phase (`phase`).
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    Gate(&'a str),
    Phase(&'a str),
    /// The approved version that is opened again.
    Reopen(&'a str),
}

/// One override the user gave: what it let through, where, and the user's note.
#[derive(Debug)]
pub struct Accepted<'a> {
    pub kind: Override,
    pub place: Place<'a>,
    /// How many items were accepted (more than `items` holds for findings).
    pub count: usize,
    pub items: Vec<Value>,
    pub note: Option<&'a Value>,
    /// What the entry holds besides.
    pub details: Vec<(&'static str, Value)>,
}

/// The entry of one override: `{ at, level, topic, decision, flag, count, <items>, note?, by }`,
/// the same for every flag and gate.
pub fn acceptance_entry(at: &str, accepted: &Accepted) -> Value {
    let kind = accepted.kind;
    let (topic, place) = match accepted.place {
        Place::Gate(gate) => (format!("gate:{gate}:{}", kind.topic()), gate.to_string()),
        Place::Phase(to) => (
            format!("{}:{to}:{}", state_field::PHASE, kind.topic()),
            format!("{} {to}", state_field::PHASE),
        ),
        Place::Reopen(version) => (
            format!("{}:{}", topic::REOPEN, kind.topic()),
            format!("the reopening of {version}"),
        ),
    };
    let names: Vec<String> = accepted
        .items
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let list = if names.is_empty() || !kind.lists_items() {
        String::new()
    } else {
        format!(": {}", names.join(", "))
    };
    let mut entry = vec![
        (field::AT, Some(at.into())),
        (field::LEVEL, Some(USER_LEVEL.into())),
        (field::TOPIC, Some(topic.into())),
        (
            field::DECISION,
            Some(
                format!(
                    "Accepted {} {} at {place}{list}.",
                    accepted.count,
                    kind.noun()
                )
                .into(),
            ),
        ),
        (
            field::FLAG,
            Some(format!("{FLAG_PREFIX}{}", kind.flag()).into()),
        ),
        (field::COUNT, Some(accepted.count.into())),
        (kind.items_key(), Some(Value::Array(accepted.items.clone()))),
    ];
    let details = accepted.details.iter().cloned();
    entry.extend(details.map(|(key, value)| (key, Some(value))));
    entry.extend([
        (
            field::NOTE,
            accepted.note.filter(|v| js::truthy(v)).cloned(),
        ),
        (field::BY, Some(actor().into())),
    ]);
    js::object(entry)
}

/// Append the override to the decision log; an override that accepted nothing records nothing.
/// The caller records it only after the gate or the phase move it belongs to (`errors.md` E6).
pub fn record_override(root: &Path, accepted: &Accepted) -> Result<(), DfwError> {
    // A version can be lost with no file to name: its lock is gone too.
    if accepted.count == 0 && accepted.kind != Override::Lost {
        return Ok(());
    }
    append_jsonl_inside(
        root,
        &project_paths(root).decisions,
        &acceptance_entry(&now_iso(), accepted),
    )
}

/// A change to the workflow that is a decision of its own: a pause, a resume, a mode change or a
/// reopen.
#[derive(Debug)]
pub struct Change<'a> {
    /// [`topic`].
    pub topic: &'static str,
    pub text: String,
    /// The `--reason` given with the command.
    pub reason: Option<&'a Value>,
    /// What the entry holds besides the text.
    pub details: Vec<(&'static str, Option<Value>)>,
}

/// The topics of a [`Change`].
pub mod topic {
    pub const PAUSE: &str = "gate:pause";
    pub const RESUME: &str = "gate:resume";
    pub const MODE: &str = "mode";
    pub const REOPEN: &str = "design:reopen";
}

/// Append a change to the decision log, once the change itself is saved (`errors.md` E6).
pub fn record_change(root: &Path, change: Change) -> Result<(), DfwError> {
    let reason = js::truthy_value(change.reason)
        .map_or(String::new(), |r| format!(" - {}", js::to_string(Some(r))));
    let mut entry = vec![
        (field::AT, Some(now_iso().into())),
        (field::LEVEL, Some(USER_LEVEL.into())),
        (field::TOPIC, Some(change.topic.into())),
        (
            field::DECISION,
            Some(format!("{}{reason}", change.text).into()),
        ),
    ];
    entry.extend(change.details);
    entry.push((field::BY, Some(actor().into())));
    append_jsonl_inside(root, &project_paths(root).decisions, &js::object(entry))
}

/// The entry `approveGate` appends: a level 1 (user) decision named after the gate.
pub fn gate_entry(at: &str, gate: &str, title: &str, note: Option<&Value>) -> Value {
    let note = note.map_or(String::new(), |n| format!(" - {}", js::to_string(Some(n))));
    json!({
        (field::AT): at,
        (field::LEVEL): USER_LEVEL,
        (field::TOPIC): format!("gate:{gate}"),
        (field::DECISION): format!("{title}{note}"),
        (field::BY): actor(),
    })
}

/// `dfw decide`: validate and append one decision; returns the entry written.
/// `level` is `Number(--level)`, a whole number; 1 is the user, 5 an external skill's
/// recommendation.
pub fn decide(
    root: &Path,
    level: f64,
    topic: Option<Value>,
    text: Option<Value>,
    overrides: Option<Value>,
) -> Result<Value, DfwError> {
    // A whole level only: 1.5 is no level of the table.
    if !(1.0..=5.0).contains(&level) || level.fract() != 0.0 {
        return Err(DfwError::new(
            "--level must be 1 (user) .. 5 (external skill recommendation).",
        ));
    }
    let Some(text) = text else {
        return Err(DfwError::new("Decision text is required."));
    };
    let entry = js::object(vec![
        (field::AT, Some(Value::String(now_iso()))),
        (field::LEVEL, Some(Value::from(level))),
        (
            field::TOPIC,
            Some(topic.unwrap_or_else(|| "general".into())),
        ),
        (field::DECISION, Some(text)),
        (
            field::BY,
            Some(
                if level == f64::from(USER_LEVEL) {
                    actor()
                } else {
                    by::ORCHESTRATOR
                }
                .into(),
            ),
        ),
        (field::OVERRIDES, overrides),
    ]);
    append_jsonl_inside(root, &project_paths(root).decisions, &entry)?;
    Ok(entry)
}

/// Every recorded decision, oldest first.
pub fn read_decisions(root: &Path) -> Result<Vec<Value>, DfwError> {
    read_jsonl(&project_paths(root).decisions)
}

/// The text of `dfw decisions`: one line per decision, with who it names as stored.
pub fn format_decisions(list: &[Value]) -> Result<String, DfwError> {
    if list.is_empty() {
        return Ok("No decisions recorded.".into());
    }
    let lines: Result<Vec<String>, DfwError> = list
        .iter()
        .map(|d| {
            let at = d.get(field::AT).and_then(Value::as_str).ok_or_else(|| {
                DfwError::new(format!(
                    "{}: a decision has no \"at\" time. Fix or remove that line.",
                    rel::DECISIONS
                ))
            })?;
            // slice(0, 16) counts UTF-16 units; a timestamp is ASCII.
            let units: Vec<u16> = at.encode_utf16().take(16).collect();
            let by = js::truthy_value(d.get(field::BY)).map_or(String::new(), |by| {
                format!(" (by {})", js::to_string(Some(by)))
            });
            Ok(format!(
                "{} L{} [{}] {}{by}",
                String::from_utf16_lossy(&units),
                js::to_string(d.get(field::LEVEL)),
                js::to_string(d.get(field::TOPIC)),
                js::to_string(d.get(field::DECISION))
            ))
        })
        .collect();
    Ok(lines?.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::{test_dir, to_json_compact};
    use crate::core::word::flag;

    /// The review comment the override tests accept.
    const COMMENT_ID: &str = "fb_001";

    /// The flags the gates read are the flags the help and the tests type.
    #[test]
    fn override_flags_are_the_typed_flags() {
        let typed = [
            (Override::Findings, flag::ACCEPT_FINDINGS),
            (Override::Unverified, flag::ACCEPT_UNVERIFIED),
            (Override::Unchecked, flag::ACCEPT_UNVERIFIED),
            (Override::OpenComments, flag::ACCEPT_OPEN_COMMENTS),
            (Override::Options, flag::FORCE),
            (Override::Blockers, flag::FORCE),
            (Override::Lost, "--accept-lost"),
        ];
        assert_eq!(typed.len(), Override::ALL.len());
        for (kind, typed) in typed {
            assert_eq!(format!("{FLAG_PREFIX}{}", kind.flag()), typed);
        }
    }

    #[test]
    fn decide_validates_and_appends() {
        let root = test_dir("decisions");
        assert!(decide(&root, f64::NAN, None, Some("x".into()), None).is_err());
        assert!(decide(&root, 6.0, None, Some("x".into()), None).is_err());
        // CO-13: only whole levels.
        for odd in [1.5, 0.5, 4.999, f64::INFINITY] {
            assert!(
                decide(&root, odd, None, Some("x".into()), None).is_err(),
                "{odd}"
            );
        }
        assert_eq!(
            decide(&root, 2.0, None, None, None).unwrap_err().message(),
            "Decision text is required."
        );
        assert!(read_decisions(&root).unwrap().is_empty());
        assert_eq!(format_decisions(&[]).unwrap(), "No decisions recorded.");
        let user = decide(&root, 1.0, None, Some("Blue accent".into()), None).unwrap();
        assert_eq!(user["by"], by::CLI);
        assert_eq!(user["topic"], "general");
        let other = decide(
            &root,
            3.0,
            Some("type".into()),
            Some("Inter".into()),
            Some("d1".into()),
        )
        .unwrap();
        let text = to_json_compact(&other);
        assert!(
            text.contains("\"level\":3,\"topic\":\"type\",\"decision\":\"Inter\",\"by\":\"orchestrator\",\"overrides\":\"d1\""),
            "{text}"
        );
        let list = read_decisions(&root).unwrap();
        assert_eq!(list.len(), 2);
        let at = &list[0]["at"].as_str().unwrap()[..16];
        assert_eq!(
            format_decisions(&list).unwrap(),
            format!(
                "{at} L1 [general] Blue accent (by cli)\n{at} L3 [type] Inter (by orchestrator)"
            )
        );
    }

    #[test]
    fn the_actor_is_agent_through_mcp_and_cli_otherwise() {
        assert_eq!(actor_of(Some(id::MCP)), by::AGENT);
        for host in [None, Some(id::CLAUDE), Some(id::COPILOT)] {
            assert_eq!(actor_of(host), by::CLI);
        }
    }

    /// A line of an earlier dfw may name the user: it is printed as it is stored.
    #[test]
    fn old_lines_keep_their_text_and_print_their_actor() {
        let old = json!({ "at": r#"2026-01-02T03:04:05.678Z"#, "level": 1, "topic": r#"gate:G1"#, "decision": r#"User accepted it"#, "by": "user" });
        let mut bare = old.clone();
        bare.as_object_mut().unwrap().shift_remove(field::BY);
        assert_eq!(
            format_decisions(&[old, bare]).unwrap(),
            "2026-01-02T03:04 L1 [gate:G1] User accepted it (by user)\n2026-01-02T03:04 L1 [gate:G1] User accepted it"
        );
    }

    /// Every override is written the same way: flag, count, items under its key, the note
    /// only when given, at level 1.
    #[test]
    fn every_override_is_written_the_same_way() {
        let note: Value = "as is".into();
        let cases = [
            (
                Override::Findings,
                Place::Gate("DS"),
                vec![json!({ "rule": "rationale" })],
                3,
                r#"{"at":"t","level":1,"topic":"gate:DS:accepted-findings","decision":"Accepted 3 MUST finding(s) at DS.","flag":"--accept-findings","count":3,"findings":[{"rule":"rationale"}],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::Unverified,
                Place::Gate("G2"),
                vec![json!("impeccable"), json!("axe")],
                2,
                r#"{"at":"t","level":1,"topic":"gate:G2:accepted-unverified","decision":"Accepted 2 check(s) not run at G2: impeccable, axe.","flag":"--accept-unverified","count":2,"unverified":["impeccable","axe"],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::Unchecked,
                Place::Gate("G4"),
                vec![json!("cart")],
                1,
                r#"{"at":"t","level":1,"topic":"gate:G4:accepted-unverified","decision":"Accepted 1 screen(s) not verified at G4: cart.","flag":"--accept-unverified","count":1,"screens":["cart"],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::OpenComments,
                Place::Gate("G2"),
                vec![json!(COMMENT_ID)],
                1,
                r#"{"at":"t","level":1,"topic":"gate:G2:accepted-open-comments","decision":"Accepted 1 open review comment(s) at G2: fb_001.","flag":"--accept-open-comments","count":1,"comments":["fb_001"],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::Options,
                Place::Gate("DS"),
                vec![json!("opt-soft.json")],
                1,
                r#"{"at":"t","level":1,"topic":"gate:DS:accepted-options","decision":"Accepted 1 active preset option theme(s) at DS: opt-soft.json.","flag":"--force","count":1,"options":["opt-soft.json"],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::Blockers,
                Place::Phase("system"),
                vec![json!("G1 is not approved yet.")],
                1,
                r#"{"at":"t","level":1,"topic":"phase:system:forced","decision":"Accepted 1 phase blocker(s) at phase system.","flag":"--force","count":1,"blockers":["G1 is not approved yet."],"note":"as is","by":"cli"}"#,
            ),
            (
                Override::Lost,
                Place::Reopen("v1"),
                vec![json!("a.html")],
                1,
                r#"{"at":"t","level":1,"topic":"design:reopen:accepted-lost","decision":"Accepted 1 file(s) of the approved design that git does not hold at the reopening of v1.","flag":"--accept-lost","count":1,"files":["a.html"],"note":"as is","by":"cli"}"#,
            ),
        ];
        assert_eq!(cases.len(), Override::ALL.len(), "a case per override");
        for (kind, place, items, count, want) in cases {
            let accepted = Accepted {
                kind,
                place,
                count,
                items,
                note: Some(&note),
                details: Vec::new(),
            };
            assert_eq!(to_json_compact(&acceptance_entry("t", &accepted)), want);
        }
        // No note, or an empty one: no key.
        let empty = Value::from("");
        for note in [None, Some(&empty)] {
            let accepted = Accepted {
                kind: Override::OpenComments,
                place: Place::Gate("G2"),
                count: 1,
                items: vec![json!(COMMENT_ID)],
                note,
                details: Vec::new(),
            };
            assert!(acceptance_entry("t", &accepted).get(field::NOTE).is_none());
        }
    }

    /// An override is appended to the log; one that accepted nothing is not.
    #[test]
    fn an_override_that_accepted_nothing_records_nothing() {
        let root = test_dir("decisions-override");
        let none = Accepted {
            kind: Override::Findings,
            place: Place::Gate("DS"),
            count: 0,
            items: Vec::new(),
            note: None,
            details: Vec::new(),
        };
        record_override(&root, &none).unwrap();
        assert!(read_decisions(&root).unwrap().is_empty());
        let one = Accepted {
            count: 1,
            items: vec![json!(COMMENT_ID)],
            kind: Override::OpenComments,
            ..none
        };
        record_override(&root, &one).unwrap();
        let list = read_decisions(&root).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0][field::TOPIC], "gate:DS:accepted-open-comments");
        assert!(format_decisions(&list)
            .unwrap()
            .ends_with("L1 [gate:DS:accepted-open-comments] Accepted 1 open review comment(s) at DS: fb_001. (by cli)"));
    }

    #[test]
    fn gate_entry_names_the_gate_and_the_note() {
        let e = gate_entry("t", "G1", "Design direction approved", Some(&"A".into()));
        assert_eq!(
            to_json_compact(&e),
            r#"{"at":"t","level":1,"topic":"gate:G1","decision":"Design direction approved - A","by":"cli"}"#
        );
        assert_eq!(gate_entry("t", "G1", "T", None)["decision"], "T");
    }
}
