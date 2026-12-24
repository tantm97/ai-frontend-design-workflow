//! Ports `core/lib/state.mjs`: workflow state machine, phases, modes and approval gates (`.dfw/state.json`).
//!
//! The state is a `serde_json::Value` (the user owns the file; key order is kept). A state that
//! lacks a field or holds one of the wrong type is an error that names the field
//! ([`state_field_error`]): a command exits with 1, a hook fails open.

use std::path::Path;

use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{project_paths, rel};
use crate::core::util::{
    append_jsonl_inside, now_iso, read_json, write_json_inside, ArgValue, Args,
};

use super::decisions::{
    field as decision, gate_entry, record_change, record_override, topic, Accepted, Change,
    Override, Place,
};

/// The names of the phases and of the modes (their home is `workflow::names`, which the binary
/// tests include).
pub use super::names::{mode as mode_name, phase};

/// The keys of `.dfw/state.json` and the two gate facts read from it live in `core::state`, so
/// `design` (Studio edits, layer 1) asks the same function as the write gate.
pub use crate::core::state::{approved_versions, design_lock, field};

/// The gates, as `gates` and `waived` name them.
pub mod gate {
    pub const G1: &str = "G1";
    pub const DS: &str = "DS";
    pub const G2: &str = "G2";
    pub const G3: &str = "G3";
    pub const G4: &str = "G4";
}

use self::mode_name::*;
use self::phase::*;

/// Phases in workflow order.
pub const PHASES: [&str; 9] = phase::ALL;

/// Approval gates and what each one records.
pub const GATES: [(&str, &str); 5] = [
    (gate::G1, "Design direction approved"),
    (
        gate::DS,
        "Design system (foundations + components) approved",
    ),
    (gate::G2, "Design frozen (approved version)"),
    (gate::G3, "Technology stack and major dependencies approved"),
    (gate::G4, "Implementation verified; deviations accepted"),
];

/// A workflow mode: where it starts, which gates it waives and whether it reaches code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub name: &'static str,
    pub entry: &'static str,
    pub waive: &'static [&'static str],
    pub writes_code: bool,
    pub requires_approved_design: bool,
}

const fn mode(
    name: &'static str,
    entry: &'static str,
    waive: &'static [&'static str],
    writes_code: bool,
) -> Mode {
    Mode {
        name,
        entry,
        waive,
        writes_code,
        requires_approved_design: false,
    }
}

/// `MODES`, in the order of the Node table.
pub const MODES: [Mode; 7] = [
    mode(NEW_PRODUCT, DISCOVERY, &[], true),
    mode(EXISTING_PROJECT, DISCOVERY, &[], true),
    mode(DESIGN_ONLY, DISCOVERY, &[], false),
    Mode {
        name: IMPLEMENT_APPROVED,
        entry: STACK,
        waive: &[],
        writes_code: true,
        requires_approved_design: true,
    },
    mode(UI_REFINEMENT, CONCEPTS, &[gate::G1, gate::DS], true),
    mode(QUICK_CHANGE, CONCEPTS, &[gate::G1, gate::DS], true),
    mode(REVIEW_ONLY, AUDIT, &[], false),
];

/// Short names of the modes.
pub const MODE_ALIASES: [(&str, &str); 8] = [
    ("new", NEW_PRODUCT),
    ("existing", EXISTING_PROJECT),
    ("design", DESIGN_ONLY),
    ("implement", IMPLEMENT_APPROVED),
    ("refine", UI_REFINEMENT),
    ("refinement", UI_REFINEMENT),
    ("quick", QUICK_CHANGE),
    ("review", REVIEW_ONLY),
];

/// `normalizeMode(mode)`: an alias becomes the full name.
pub fn normalize_mode(mode: &str) -> &str {
    MODE_ALIASES
        .iter()
        .find(|(alias, _)| *alias == mode)
        .map_or(mode, |(_, full)| full)
}

/// `MODES[name]`.
pub fn mode_info(name: &str) -> Option<&'static Mode> {
    MODES.iter().find(|m| m.name == name)
}

/// `GATES[gate]`: what the gate records.
pub fn gate_title(gate: &str) -> Option<&'static str> {
    GATES.iter().find(|(g, _)| *g == gate).map(|(_, t)| *t)
}

// ---------------------------------------------------------------------------------------------
// JavaScript value rules the state, comment and command code depend on
// ---------------------------------------------------------------------------------------------

/// A flag as the JavaScript value `parseArgs` gives it: `true` alone, else its text.
pub fn arg_raw(args: &Args, key: &str) -> Option<Value> {
    match args.get(key) {
        Some(ArgValue::Flag) => Some(Value::Bool(true)),
        Some(ArgValue::Text(t)) => Some(Value::String(t.clone())),
        None => None,
    }
}

/// A flag when it is truthy (`a.key || undefined`): given alone, or with a non-empty text.
pub fn arg_truthy(args: &Args, key: &str) -> Option<Value> {
    arg_raw(args, key).filter(|v| js::truthy(v))
}

/// The `TypeError` JavaScript throws when a property is read from `undefined`.
pub fn type_error(property: &str) -> DfwError {
    DfwError::internal(format!(
        "Cannot read properties of undefined (reading '{property}')"
    ))
}

/// A field of `.dfw/state.json` that is missing or not of the `kind` the workflow needs ("an
/// object", "a list"): the user's file to fix.
pub fn state_field_error(field: &str, kind: &str) -> DfwError {
    DfwError::new(format!("{}: \"{field}\" is missing or is not {kind}. Restore the file from version control, or fix that field by hand.", rel::STATE))
}

/// `state.key` of something that must be there.
fn required<'a>(state: &'a Value, key: &str) -> Result<&'a Value, DfwError> {
    match state.get(key) {
        Some(v) if !v.is_null() => Ok(v),
        _ => Err(state_field_error(key, "an object")),
    }
}

fn object_mut<'a>(state: &'a mut Value, key: &str) -> Result<&'a mut Map<String, Value>, DfwError> {
    match state.get_mut(key) {
        Some(Value::Object(map)) => Ok(map),
        _ => Err(state_field_error(key, "an object")),
    }
}

/// `state.history.push(entry)`.
pub fn push_history(state: &mut Value, entry: Value) -> Result<(), DfwError> {
    match state.get_mut(field::HISTORY) {
        Some(Value::Array(history)) => {
            history.push(entry);
            Ok(())
        }
        _ => Err(state_field_error(field::HISTORY, "a list")),
    }
}

/// `state[key] = value`, or the key removed for `undefined`.
pub fn set_field(state: &mut Value, key: &str, value: Option<Value>) -> Result<(), DfwError> {
    let Value::Object(map) = state else {
        return Err(DfwError::new(format!(
            "{} does not hold an object. Restore the file from version control.",
            rel::STATE
        )));
    };
    match value {
        Some(value) => {
            map.insert(key.to_string(), value);
        }
        None => {
            map.shift_remove(key);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

/// `loadState(root)`: the state, or `None` when the project has no workflow.
pub fn load_state(root: &Path) -> Result<Option<Value>, DfwError> {
    let state = read_json(&project_paths(root).state, Some(Value::Null))?;
    Ok(Some(state).filter(|v| js::truthy(v)))
}

/// `requireState(root)`: the state, or the error that says to run `dfw init`.
pub fn require_state(root: &Path) -> Result<Value, DfwError> {
    load_state(root)?.ok_or_else(|| {
        DfwError::new(format!(
            "No dfw workflow in {}. Run \"dfw init\" first.",
            root.display()
        ))
    })
}

/// The kinds [`check_state`] names in its error.
mod kind {
    pub const TEXT: &str = "text";
    pub const OBJECT: &str = "an object";
    pub const RECORD: &str = "null or an approval record (an object with \"approvedAt\")";
    pub const LIST: &str = "a list";
    pub const FLAG: &str = "true or false";
    pub const NUMBER: &str = "a number";
}

/// Every field of the state a gate command (`approve`, `reopen`, `phase`, `mode`) reads has its
/// type: `mode`, `phase` and `product` text, `gates` an object whose gate records are `null` or
/// objects with a text `approvedAt` (what `approve` writes; `{}` is not an approval), `design` an object with a number `version` (freezing also needs a whole one), a text
/// `status`, a boolean `locked` and a list `approved`. `dfw status` is not a gate: it prints any
/// shape as Node did. A wrong type is [`state_field_error`] naming the
/// field, so a gate is never decided on a value read by JavaScript truthiness (`errors.md` E7).
pub fn check_state(state: &Value) -> Result<(), DfwError> {
    let Value::Object(map) = state else {
        return Err(DfwError::new(format!(
            "{} does not hold an object. Restore the file from version control.",
            rel::STATE
        )));
    };
    for key in [field::MODE, field::PHASE, field::PRODUCT] {
        if !map.get(key).is_some_and(Value::is_string) {
            return Err(state_field_error(key, kind::TEXT));
        }
    }
    let Some(Value::Object(gates)) = map.get(field::GATES) else {
        return Err(state_field_error(field::GATES, kind::OBJECT));
    };
    for (id, _) in GATES {
        let record = |g: &Value| g.get(field::APPROVED_AT).is_some_and(Value::is_string);
        if gates.get(id).is_some_and(|g| !g.is_null() && !record(g)) {
            return Err(state_field_error(
                &format!("{}.{id}", field::GATES),
                kind::RECORD,
            ));
        }
    }
    let Some(Value::Object(design)) = map.get(field::DESIGN) else {
        return Err(state_field_error(field::DESIGN, kind::OBJECT));
    };
    let at = |key: &str| format!("{}.{key}", field::DESIGN);
    /// A field of `design`, what it must be and the test of it.
    type Rule = (&'static str, &'static str, fn(&Value) -> bool);
    let checks: [Rule; 4] = [
        (field::VERSION, kind::NUMBER, Value::is_number),
        (field::STATUS, kind::TEXT, Value::is_string),
        (field::LOCKED, kind::FLAG, Value::is_boolean),
        (field::APPROVED, kind::LIST, Value::is_array),
    ];
    for (key, want, ok) in checks {
        if !design.get(key).is_some_and(ok) {
            return Err(state_field_error(&at(key), want));
        }
    }
    Ok(())
}

/// [`require_state`], then [`check_state`]: the state a gate command works on.
pub fn require_checked_state(root: &Path) -> Result<Value, DfwError> {
    let state = require_state(root)?;
    check_state(&state)?;
    Ok(state)
}

/// `saveState(root, state)`: stamps `updatedAt` and writes `.dfw/state.json`.
pub fn save_state(root: &Path, state: &mut Value) -> Result<(), DfwError> {
    set_field(state, field::UPDATED_AT, Some(Value::String(now_iso())))?;
    write_json_inside(root, &project_paths(root).state, state)
}

fn unknown_mode(mode: &str) -> DfwError {
    let names: Vec<&str> = MODES.iter().map(|m| m.name).collect();
    DfwError::new(format!(
        "Unknown mode \"{mode}\". Modes: {}",
        names.join(", ")
    ))
}

/// What the state records for a gate the mode `name` waives.
pub fn waived_note(name: &str) -> String {
    format!("waived by mode {name}")
}

fn waived_by(mode: &Mode) -> Value {
    let map: Map<String, Value> = mode
        .waive
        .iter()
        .map(|g| (g.to_string(), Value::String(waived_note(mode.name))))
        .collect();
    Value::Object(map)
}

/// `newState({ mode, product })`: the state `dfw init` writes.
pub fn new_state(mode: &str, product: Value) -> Result<Value, DfwError> {
    let mode = normalize_mode(mode);
    let info = mode_info(mode).ok_or_else(|| unknown_mode(mode))?;
    let at = now_iso();
    use self::gate::{DS, G1, G2, G3, G4};
    Ok(json!({
        (field::SCHEMA): 1,
        (field::PRODUCT): product,
        (field::MODE): mode,
        (field::PHASE): info.entry,
        (field::ACTIVE): true,
        (field::CREATED_AT): at,
        (field::UPDATED_AT): at,
        (field::DESIGN): {
            (field::VERSION): 1,
            (field::STATUS): "draft",
            (field::LOCKED): false,
            (field::APPROVED): [],
        },
        (field::GATES): { (G1): null, (DS): null, (G2): null, (G3): null, (G4): null },
        (field::WAIVED): waived_by(info),
        (field::HISTORY): [{ (field::AT): at, (field::EVENT): "init", (field::MODE): mode }],
    }))
}

/// `gatePassed(state, gate)`: approved or waived.
pub fn gate_passed(state: &Value, gate: &str) -> bool {
    let has = |key: &str| js::truthy_value(state.get(key).and_then(|g| g.get(gate))).is_some();
    has(field::GATES) || has(field::WAIVED)
}

/// `currentApproval(state)`: the current approved design (`None` while the latest version is
/// still a draft).
pub fn current_approval(state: &Value) -> Result<Option<Value>, DfwError> {
    let design = required(state, field::DESIGN)?;
    if design.get(field::STATUS).and_then(Value::as_str) != Some("approved") {
        return Ok(None);
    }
    let approved = design
        .get(field::APPROVED)
        .and_then(Value::as_array)
        .ok_or_else(|| state_field_error("design.approved", "a list"))?;
    Ok(js::truthy_value(approved.last()).cloned())
}

fn state_mode(state: &Value) -> Result<&'static Mode, DfwError> {
    state
        .get(field::MODE)
        .and_then(Value::as_str)
        .and_then(mode_info)
        .ok_or_else(|| {
            state_field_error(
                field::MODE,
                "a known mode (\"dfw mode <mode> --reason <text>\" sets one)",
            )
        })
}

/// `transitionBlockers(state, to)`: reasons the transition is not allowed (empty = allowed).
/// `to` is `None` when the command line named no phase.
pub fn transition_blockers(state: &Value, to: Option<&str>) -> Result<Vec<String>, DfwError> {
    let Some(to) = to.filter(|t| PHASES.contains(t)) else {
        return Ok(vec![format!(
            "Unknown phase \"{}\". Phases: {}",
            to.unwrap_or("undefined"),
            PHASES.join(", ")
        )]);
    };
    let mut reasons = Vec::new();
    let mode = state_mode(state)?;
    if [STACK, IMPLEMENT].contains(&to) && !mode.writes_code && mode.name != REVIEW_ONLY {
        reasons.push(format!(
            "Mode \"{}\" does not include implementation; switch mode first (dfw mode <mode> --reason \"<why>\").",
            mode.name
        ));
    }
    const NO_G1: &str = "G1 (design direction) is not approved yet.";
    const NO_G2: &str = "G2: there is no approved, frozen design for the current version.";
    match to {
        SYSTEM => {
            if !gate_passed(state, gate::G1) {
                reasons.push(NO_G1.into());
            }
        }
        CONCEPTS => {
            if !gate_passed(state, gate::G1) {
                reasons.push(NO_G1.into());
            }
            if !gate_passed(state, gate::DS) {
                reasons.push("DS (design system) is not approved yet: build foundations and components first (phase \"system\").".into());
            }
        }
        IMPLEMENT => {
            if current_approval(state)?.is_none() {
                reasons.push(NO_G2.into());
            }
            if !gate_passed(state, gate::G3) {
                reasons.push("G3: the technology stack is not approved yet.".into());
            }
        }
        // An app is compared with an approved design, whoever wrote it and whenever.
        VERIFY if current_approval(state)?.is_none() => reasons.push(NO_G2.into()),
        // The work of dfw ends with the approved design; a review ends without one.
        DONE if mode.name != REVIEW_ONLY && current_approval(state)?.is_none() => {
            reasons.push(NO_G2.into());
        }
        _ => {}
    }
    Ok(reasons)
}

/// `setPhase(root, state, to, { force, reason })`. With `force` the phase is set whatever the
/// blockers say (they are recorded); an unnamed phase then removes the field, as in Node.
pub fn set_phase(
    root: &Path,
    state: &mut Value,
    to: Option<&str>,
    force: bool,
    reason: Option<Value>,
) -> Result<(), DfwError> {
    let blockers = transition_blockers(state, to)?;
    // --force overrides gate blockers, never an unknown or missing phase.
    let known = to.is_some_and(|t| PHASES.contains(&t));
    if !blockers.is_empty() && (!force || !known) {
        return Err(DfwError::new(format!(
            "Cannot move to \"{}\":\n- {}",
            to.unwrap_or("undefined"),
            blockers.join("\n- ")
        )));
    }
    let from = state.get(field::PHASE).cloned();
    let to_name = to.unwrap_or_default();
    let to = to.map(|t| Value::String(t.to_string()));
    set_field(state, field::PHASE, to.clone())?;
    let reason = reason.filter(|v| js::truthy(v));
    let blockers: Vec<Value> = blockers.into_iter().map(Value::from).collect();
    let forced = (!blockers.is_empty()).then(|| Value::Array(blockers.clone()));
    push_history(
        state,
        js::object(vec![
            (field::AT, Some(Value::String(now_iso()))),
            (field::EVENT, Some(field::PHASE.into())),
            (field::FROM, from),
            (field::TO, to),
            (field::FORCED, forced),
            (field::REASON, reason.clone()),
        ]),
    )?;
    save_state(root, state)?;
    // Recorded once the move is saved; a move without blockers forced nothing.
    record_override(
        root,
        &Accepted {
            kind: Override::Blockers,
            place: Place::Phase(to_name),
            count: blockers.len(),
            items: blockers,
            note: reason.as_ref(),
        },
    )
}

/// `approveGate(root, state, gate, { note, extra })`: records the approval in the state, the
/// history and the decision log. The caller has the user's word for it (rule 1 of AGENTS.md).
pub fn approve_gate(
    root: &Path,
    state: &mut Value,
    gate: &str,
    note: Option<Value>,
    extra: Map<String, Value>,
) -> Result<(), DfwError> {
    let Some(title) = gate_title(gate) else {
        let names: Vec<&str> = GATES.iter().map(|(g, _)| *g).collect();
        return Err(DfwError::new(format!(
            "Unknown gate \"{gate}\". Gates: {}",
            names.join(", ")
        )));
    };
    let note = note.filter(|v| js::truthy(v));
    let p = project_paths(root);
    let phase = state.get(field::PHASE).and_then(Value::as_str);
    if gate == gate::G1 && phase == Some(DISCOVERY) && note.is_none() {
        return Err(DfwError::new("G1 is normally approved during the direction phase. Pass --note to record what was approved."));
    }
    if gate == gate::G3 && !p.stack.exists() {
        return Err(DfwError::new(format!(
            "G3 needs {} (run: dfw stack set ... or dfw stack detect --write).",
            rel::STACK
        )));
    }
    if gate == gate::G4 && phase != Some(VERIFY) {
        return Err(DfwError::new(
            "G4 is approved at the end of the verify phase.",
        ));
    }
    let at = now_iso();
    let mut record = Map::new();
    record.insert(field::APPROVED_AT.into(), Value::String(at.clone()));
    let mut event = Map::new();
    event.insert(field::AT.into(), Value::String(at.clone()));
    event.insert(field::EVENT.into(), "approve".into());
    event.insert(field::GATE.into(), gate.into());
    for target in [&mut record, &mut event] {
        if let Some(note) = &note {
            target.insert(field::NOTE.into(), note.clone());
        }
        target.extend(extra.clone());
    }
    object_mut(state, field::GATES)?.insert(gate.to_string(), Value::Object(record));
    push_history(state, Value::Object(event))?;
    append_jsonl_inside(
        root,
        &p.decisions,
        &gate_entry(&at, gate, title, note.as_ref()),
    )?;
    save_state(root, state)
}

/// `setMode(root, state, mode)`; `mode` is `None` when the command line named none. The change
/// and its `reason` are recorded as a decision: a mode can waive gates.
pub fn set_mode(
    root: &Path,
    state: &mut Value,
    mode: Option<&str>,
    reason: Option<Value>,
) -> Result<(), DfwError> {
    let mode = normalize_mode(mode.unwrap_or("undefined"));
    let info = mode_info(mode).ok_or_else(|| unknown_mode(mode))?;
    if info.requires_approved_design && current_approval(state)?.is_none() {
        return Err(DfwError::new(format!(
            "Mode \"{mode}\" needs an approved design (G2). None exists for the current version."
        )));
    }
    let Some(reason) = reason.filter(|v| js::truthy(v)) else {
        return Err(DfwError::new(
            "Changing the mode changes the gates that apply: pass --reason \"<why the mode changes>\" (it is recorded as a decision).",
        ));
    };
    let from = state.get(field::MODE).cloned();
    set_field(state, field::MODE, Some(mode.into()))?;
    set_field(state, field::WAIVED, Some(waived_by(info)))?;
    push_history(
        state,
        js::object(vec![
            (field::AT, Some(Value::String(now_iso()))),
            (field::EVENT, Some(field::MODE.into())),
            (field::FROM, from.clone()),
            (field::TO, Some(mode.into())),
        ]),
    )?;
    save_state(root, state)?;
    record_change(
        root,
        Change {
            topic: topic::MODE,
            text: format!(
                "Mode changed from {} to {mode}",
                js::to_string(from.as_ref())
            ),
            reason: Some(&reason),
            details: vec![
                (decision::FROM, from),
                (decision::TO, Some(mode.into())),
                (decision::WAIVED, Some(json!(info.waive))),
            ],
        },
    )
}

/// `summarize(state)`: the three status lines every command and the SessionStart hook print.
pub fn summarize(state: Option<&Value>) -> Result<String, DfwError> {
    let Some(state) = state else {
        return Ok("dfw: no workflow in this project (run /dfw to start).".into());
    };
    let gates = required(state, field::GATES)?;
    let g = |k: &str| {
        if js::truthy_value(gates.get(k)).is_some() {
            "approved"
        } else if js::truthy_value(state.get(field::WAIVED).and_then(|w| w.get(k))).is_some() {
            "waived"
        } else {
            "open"
        }
    };
    let design = required(state, field::DESIGN)?;
    let appr = current_approval(state)?;
    let product = js::truthy_value(state.get(field::PRODUCT))
        .map_or("(unnamed)".to_string(), |p| js::to_string(Some(p)));
    Ok([
        format!(
            "dfw: product=\"{product}\" mode={} phase={}",
            js::to_string(state.get(field::MODE)),
            js::to_string(state.get(field::PHASE))
        ),
        format!(
            "design: v{} {}{}{}",
            js::to_string(design.get(field::VERSION)),
            js::to_string(design.get(field::STATUS)),
            if js::truthy_value(design.get(field::LOCKED)).is_some() {
                " (locked)"
            } else {
                ""
            },
            appr.as_ref().map_or(String::new(), |a| format!(
                ", approved {}",
                js::to_string(a.get(field::VERSION))
            )),
        ),
        format!(
            "gates: G1={} DS={} G2={} G3={} G4={}",
            g(gate::G1),
            g(gate::DS),
            if appr.is_some() { "approved" } else { "open" },
            g(gate::G3),
            g(gate::G4)
        ),
    ]
    .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;

    /// `design.locked` is read as JavaScript reads it, the same for every writer (rule 1).
    #[test]
    fn design_lock_reads_locked_as_javascript_does() {
        let version = Some("3".to_string());
        let state = |locked: Option<Value>| {
            let mut design = json!({ (field::VERSION): 3 });
            if let Some(v) = locked {
                design[field::LOCKED] = v;
            }
            json!({ (field::DESIGN): design })
        };
        for locked in [json!(true), json!(1), json!("0"), json!([]), json!({})] {
            assert_eq!(
                design_lock(&state(Some(locked.clone()))),
                version,
                "{locked}"
            );
        }
        for open in [json!(false), json!(0), json!(""), Value::Null] {
            assert_eq!(design_lock(&state(Some(open.clone()))), None, "{open}");
        }
        assert_eq!(design_lock(&state(None)), None);
        assert_eq!(design_lock(&json!({})), None);
        let no_version = json!({ (field::DESIGN): { (field::LOCKED): true } });
        assert_eq!(
            design_lock(&no_version),
            Some(js::to_string(None::<&Value>))
        );
    }

    fn fresh(mode: &str) -> Value {
        new_state(mode, Value::String(String::new())).unwrap()
    }

    /// state machine: system needs G1, concepts needs G1+DS, implement needs G2+G3
    /// (tests/unit/dfw.test.mjs)
    /// E2: a broken state names the field and the fix, never a JavaScript TypeError.
    #[test]
    fn a_broken_state_names_the_field() {
        let mut s = fresh(NEW_PRODUCT);
        s.as_object_mut().unwrap().shift_remove(field::GATES);
        assert_eq!(
            summarize(Some(&s)).unwrap_err().report(),
            format!("{}: \"gates\" is missing or is not an object. Restore the file from version control, or fix that field by hand.", rel::STATE)
        );
        let mut s = fresh(NEW_PRODUCT);
        s[field::DESIGN][field::APPROVED] = json!("v1");
        s[field::DESIGN]["status"] = "approved".into();
        assert!(current_approval(&s)
            .unwrap_err()
            .message()
            .contains("\"design.approved\" is missing or is not a list"));
        let mut s = fresh(NEW_PRODUCT);
        s["mode"] = "nope".into();
        assert!(transition_blockers(&s, Some("stack"))
            .unwrap_err()
            .message()
            .contains("\"mode\" is missing or is not a known mode"));
        let mut s = fresh(NEW_PRODUCT);
        s[field::HISTORY] = json!({});
        assert!(push_history(&mut s, json!({}))
            .unwrap_err()
            .message()
            .contains("\"history\""));
    }

    /// E7: every field a gate command reads is type-checked, and the error names it; the values
    /// of the right type (a gate record `null` or an object) pass.
    #[test]
    fn check_state_names_each_field_of_the_wrong_type() {
        assert!(check_state(&fresh(NEW_PRODUCT)).is_ok());
        let mut approved = fresh(NEW_PRODUCT);
        approved[field::GATES][gate::G1] = json!({ (field::APPROVED_AT): "x" });
        approved[field::DESIGN][field::VERSION] = json!(2.5);
        assert!(check_state(&approved).is_ok());
        let fields = [
            field::MODE,
            field::PHASE,
            field::PRODUCT,
            field::GATES,
            "gates.G1",
            "gates.DS",
            "gates.G2",
            "gates.G3",
            "gates.G4",
            field::DESIGN,
            "design.version",
            "design.status",
            "design.locked",
            "design.approved",
        ];
        let set = |s: &mut Value, path: &str, v: Value| match path.split_once('.') {
            Some((a, b)) => s[a][b] = v,
            None => s[path] = v,
        };
        // The gate records, which may be `null` or missing (the gate is open).
        let record = |path: &str| path.starts_with(&format!("{}.", field::GATES));
        for path in fields {
            let mut kinds = vec![json!(5), json!("yes"), json!([]), json!({}), json!(true)];
            if !record(path) {
                kinds.push(Value::Null);
            }
            for wrong in kinds {
                let mut s = fresh(NEW_PRODUCT);
                let right = s.pointer(&format!("/{}", path.replace('.', "/"))).cloned();
                if right.as_ref().map(std::mem::discriminant)
                    == Some(std::mem::discriminant(&wrong))
                {
                    continue;
                }
                set(&mut s, path, wrong.clone());
                let err = check_state(&s).unwrap_err();
                assert!(
                    err.message()
                        .contains(&format!("\"{path}\" is missing or is not")),
                    "{path} = {wrong}: {err}"
                );
            }
            // A missing field fails too (a gate record may be missing: it is open).
            let mut s = fresh(NEW_PRODUCT);
            match path.split_once('.') {
                Some((a, b)) => s[a].as_object_mut().unwrap().shift_remove(b),
                None => s.as_object_mut().unwrap().shift_remove(path),
            };
            assert_eq!(check_state(&s).is_ok(), record(path), "{path}");
        }
        assert!(check_state(&json!([])).is_err());
    }

    /// `dfw status` is not a gate and prints any shape as Node did: it never panics.
    #[test]
    fn summarize_never_panics_on_any_shape() {
        let values = [
            Value::Null,
            json!(7),
            json!("x"),
            json!([]),
            json!({}),
            json!(true),
        ];
        for key in [
            field::MODE,
            field::PHASE,
            field::PRODUCT,
            field::GATES,
            field::DESIGN,
            field::WAIVED,
        ] {
            for v in &values {
                let mut s = fresh(NEW_PRODUCT);
                s[key] = v.clone();
                let _ = summarize(Some(&s));
                for inner in [
                    field::VERSION,
                    field::STATUS,
                    field::LOCKED,
                    field::APPROVED,
                ] {
                    let mut s = fresh(NEW_PRODUCT);
                    s[field::DESIGN][inner] = v.clone();
                    s[field::DESIGN][field::STATUS] = "approved".into();
                    let _ = summarize(Some(&s));
                }
            }
        }
        for v in &values {
            let _ = summarize(Some(v));
        }
    }

    /// The published schema names the phases, modes and gates of this file. That whole states fit
    /// it is tests/unit/state-schema.test.mjs.
    #[test]
    fn the_schema_lists_the_phases_modes_and_gates() {
        /// The JSON Schema words read here.
        const PROPERTIES: &str = "properties";
        const ENUM: &str = "enum";
        let schema: Value =
            serde_json::from_str(include_str!("../../../core/schemas/state.schema.json")).unwrap();
        let known = &schema[PROPERTIES];
        assert_eq!(known[field::PHASE][ENUM], json!(PHASES));
        assert_eq!(known[field::MODE][ENUM], json!(MODES.map(|m| m.name)));
        let gates: Vec<&String> = known[field::GATES][PROPERTIES]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(gates, GATES.map(|(g, _)| g));
    }

    #[test]
    fn state_machine_system_needs_g1_concepts_needs_g1_ds_implement_needs_g2_g3() {
        let mut s = fresh(NEW_PRODUCT);
        assert_eq!(
            transition_blockers(&s, Some("system")).unwrap(),
            ["G1 (design direction) is not approved yet."]
        );
        assert_eq!(transition_blockers(&s, Some(CONCEPTS)).unwrap().len(), 2);
        assert_eq!(transition_blockers(&s, Some(IMPLEMENT)).unwrap().len(), 2);
        s[field::GATES]["G1"] = json!({ "approvedAt": "x" });
        assert!(transition_blockers(&s, Some(CONCEPTS)).unwrap()[0].starts_with("DS"));
        s[field::GATES]["DS"] = json!({ "approvedAt": "x" });
        assert!(transition_blockers(&s, Some(CONCEPTS)).unwrap().is_empty());
        assert_eq!(fresh("quick")["mode"], QUICK_CHANGE, "mode aliases");
        let q = fresh(QUICK_CHANGE);
        assert!(
            transition_blockers(&q, Some(CONCEPTS)).unwrap().is_empty(),
            "quick-change waives G1 and DS"
        );
        let d = fresh(DESIGN_ONLY);
        assert!(transition_blockers(&d, Some(IMPLEMENT))
            .unwrap()
            .iter()
            .any(|r| r.contains("does not include implementation")));
    }

    /// Every mode and target phase, with a draft and with an approved design whose G4 is open:
    /// `verify` and `done` need the approved design, and nothing else needs it but `implement`.
    #[test]
    fn verify_and_done_need_an_approved_design_only() {
        for mode in MODES {
            for to in PHASES {
                for from in [CONCEPTS, VERIFY, DONE] {
                    let case = format!("{} {from} -> {to}", mode.name);
                    let mut s = fresh(mode.name);
                    s[field::PHASE] = from.into();
                    let g2 = |s: &Value| {
                        let blockers = transition_blockers(s, Some(to)).unwrap();
                        blockers.iter().any(|b| b.starts_with("G2"))
                    };
                    let needs = match to {
                        VERIFY | IMPLEMENT => true,
                        DONE => mode.name != REVIEW_ONLY,
                        _ => false,
                    };
                    assert_eq!(g2(&s), needs, "{case}");
                    s[field::DESIGN] = json!({ (field::VERSION): 1, (field::STATUS): "approved", (field::LOCKED): true, (field::APPROVED): [{ (field::VERSION): "v1" }] });
                    assert!(!g2(&s), "{case}, approved");
                    if [VERIFY, DONE].contains(&to) {
                        let left = transition_blockers(&s, Some(to)).unwrap();
                        assert!(left.is_empty(), "{case}: {left:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn new_state_has_the_node_shape_and_key_order() {
        let s = fresh("refine");
        let keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "schema",
                "product",
                "mode",
                field::PHASE,
                "active",
                "createdAt",
                "updatedAt",
                field::DESIGN,
                field::GATES,
                field::WAIVED,
                field::HISTORY
            ]
        );
        assert_eq!(s[field::PHASE], CONCEPTS);
        let note = waived_note(UI_REFINEMENT);
        assert_eq!(s[field::WAIVED], json!({ "G1": note, "DS": note }));
        assert_eq!(note, "waived by mode ui-refinement");
        let err = new_state("nope", Value::Null).unwrap_err();
        assert_eq!(err.message(), "Unknown mode \"nope\". Modes: new-product, existing-project, design-only, implement-approved, ui-refinement, quick-change, review-only");
    }

    #[test]
    fn phase_mode_and_gate_changes_are_recorded() {
        let root = test_dir("state");
        let mut s = fresh(NEW_PRODUCT);
        let err = set_phase(&root, &mut s, Some(CONCEPTS), false, None).unwrap_err();
        assert!(err
            .message()
            .starts_with("Cannot move to \"concepts\":\n- G1"));
        set_phase(&root, &mut s, Some("direction"), false, None).unwrap();
        const NOTE: &str = "Direction A";
        approve_gate(&root, &mut s, "G1", Some(NOTE.into()), Map::new()).unwrap();
        assert_eq!(s[field::GATES]["G1"]["note"], NOTE);
        assert!(approve_gate(&root, &mut s, "G9", None, Map::new())
            .unwrap_err()
            .message()
            .starts_with("Unknown gate \"G9\". Gates: G1, DS, G2, G3, G4"));
        assert!(approve_gate(&root, &mut s, "G3", None, Map::new())
            .unwrap_err()
            .message()
            .starts_with(&format!("G3 needs {}", rel::STACK)));
        assert!(approve_gate(&root, &mut s, "G4", None, Map::new())
            .unwrap_err()
            .message()
            .starts_with("G4 is approved at the end"));
        // A forced move records what it skipped.
        const REASON: &str = "user said so";
        set_phase(&root, &mut s, Some(IMPLEMENT), true, Some(REASON.into())).unwrap();
        let last = s[field::HISTORY]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(last["forced"].as_array().unwrap().len(), 2);
        assert_eq!(last["reason"], REASON);
        assert!(set_mode(&root, &mut s, Some("implement"), None)
            .unwrap_err()
            .message()
            .contains("needs an approved design"));
        set_mode(&root, &mut s, Some("quick"), Some(REASON.into())).unwrap();
        assert_eq!(s[field::WAIVED]["DS"], "waived by mode quick-change");
        let saved = load_state(&root).unwrap().unwrap();
        assert_eq!(saved, s);
        let log = std::fs::read_to_string(root.join(rel::DECISIONS)).unwrap();
        assert!(log.contains("\"topic\":\"gate:G1\",\"decision\":\"Design direction approved - Direction A\",\"by\":\"cli\""));
        assert_eq!(
            summarize(Some(&s)).unwrap(),
            "dfw: product=\"(unnamed)\" mode=quick-change phase=implement\ndesign: v1 draft\ngates: G1=approved DS=waived G2=open G3=open G4=open"
        );
        assert_eq!(
            summarize(None).unwrap(),
            "dfw: no workflow in this project (run /dfw to start)."
        );
    }

    /// A mode change can waive gates: it needs a reason and is recorded with the gates it waives.
    #[test]
    fn a_mode_change_is_recorded_with_its_reason_and_what_it_waives() {
        use crate::workflow::decisions::read_decisions;
        let root = test_dir("state-mode");
        let mut s = fresh(REVIEW_ONLY);
        save_state(&root, &mut s).unwrap();
        let before = s.clone();
        for reason in [None, Some("".into())] {
            let err = set_mode(&root, &mut s, Some(QUICK_CHANGE), reason).unwrap_err();
            assert!(err.message().contains("--reason"), "{err}");
        }
        // The name is checked first, so an unknown one keeps its message.
        let unknown = set_mode(&root, &mut s, Some(r#"nope"#), None).unwrap_err();
        assert!(unknown.message().starts_with("Unknown mode"), "{unknown}");
        assert_eq!(s, before);
        assert!(read_decisions(&root).unwrap().is_empty());
        for (to, waived) in [
            (DESIGN_ONLY, json!([])),
            (QUICK_CHANGE, json!(["G1", "DS"])),
        ] {
            let from = s[field::MODE].clone();
            set_mode(&root, &mut s, Some(to), Some(r#"one button"#.into())).unwrap();
            let last = read_decisions(&root).unwrap().pop().unwrap();
            assert_eq!(last[decision::TOPIC], topic::MODE);
            assert_eq!(
                last[decision::DECISION],
                format!(
                    "Mode changed from {} to {to} - one button",
                    from.as_str().unwrap()
                )
            );
            assert_eq!(
                (&last[decision::FROM], &last[decision::TO]),
                (&from, &json!(to))
            );
            assert_eq!(last[decision::WAIVED], waived);
        }
    }

    /// c: phase --force never writes a missing or unknown phase (tests/unit/node-stable.test.mjs)
    #[test]
    fn phase_force_never_writes_a_missing_or_unknown_phase() {
        let root = test_dir("state-force");
        let mut s = fresh(NEW_PRODUCT);
        for to in [None, Some("bogus")] {
            let err = set_phase(&root, &mut s, to, true, None).unwrap_err();
            assert!(
                err.message()
                    .contains(&format!("Unknown phase \"{}\"", to.unwrap_or("undefined"))),
                "{err}"
            );
        }
        assert_eq!(s[field::PHASE], DISCOVERY);
        set_phase(&root, &mut s, Some(CONCEPTS), true, Some("test".into())).unwrap();
        assert_eq!(
            s[field::PHASE],
            CONCEPTS,
            "--force still overrides gate blockers"
        );
    }

    /// A forced move is a decision: its blockers and reason are in the decision log,
    /// after the state is saved; a move without blockers and a refused move record nothing.
    #[test]
    fn a_forced_phase_move_is_recorded_as_a_decision() {
        use crate::workflow::decisions::{field as decision, read_decisions};
        let root = test_dir("state-forced");
        let mut s = fresh(NEW_PRODUCT);
        set_phase(&root, &mut s, Some(DIRECTION), true, None).unwrap();
        assert!(set_phase(&root, &mut s, Some("bogus"), true, None).is_err());
        assert!(
            read_decisions(&root).unwrap().is_empty(),
            "nothing was forced"
        );
        const REASON: &str = "the user said so";
        set_phase(&root, &mut s, Some(SYSTEM), true, Some(REASON.into())).unwrap();
        let log = read_decisions(&root).unwrap();
        assert_eq!(log.len(), 1);
        let e = &log[0];
        assert_eq!(e[decision::TOPIC], "phase:system:forced");
        assert_eq!(e[decision::FLAG], "--force");
        assert_eq!(e[decision::COUNT], 1);
        assert_eq!(
            e[decision::BLOCKERS],
            json!(["G1 (design direction) is not approved yet."])
        );
        assert_eq!(e[decision::NOTE], REASON);
        assert_eq!(e[decision::BY], "cli");
        assert_eq!(
            e[decision::DECISION],
            "Accepted 1 phase blocker(s) at phase system."
        );
        // The state history still holds the blockers.
        let last = s[field::HISTORY]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(last[field::FORCED], e[decision::BLOCKERS]);
    }

    /// j: names that are prototype keys are not ids (tests/unit/node-stable.test.mjs; modes and gates)
    #[test]
    fn prototype_names_are_not_modes_or_gates() {
        let root = test_dir("state-proto");
        let mut s = fresh(NEW_PRODUCT);
        for name in ["constructor", "toString", "__proto__", "hasOwnProperty"] {
            let unknown = format!("Unknown mode \"{name}\".");
            assert!(set_mode(&root, &mut s, Some(name), None)
                .unwrap_err()
                .message()
                .starts_with(&unknown));
            assert!(new_state(name, Value::Null)
                .unwrap_err()
                .message()
                .starts_with(&unknown));
            let gate = approve_gate(&root, &mut s, name, Some("x".into()), Map::new()).unwrap_err();
            assert!(gate
                .message()
                .starts_with(&format!("Unknown gate \"{name}\".")));
        }
    }

    #[test]
    fn a_state_without_its_fields_is_an_error_not_a_panic() {
        assert!(summarize(Some(&json!({}))).is_err());
        assert!(current_approval(&json!({ "design": { "status": "approved" } })).is_err());
        assert!(transition_blockers(&json!({ "mode": "x" }), Some("system")).is_err());
        assert!(!gate_passed(&json!([]), "G1"));
    }

    #[test]
    fn javascript_value_rules() {
        assert_eq!(js::to_string(None::<&Value>), "undefined");
        assert_eq!(js::to_string(Some(&json!(1.0))), "1");
        assert_eq!(js::to_string(Some(&json!([1, null, "a"]))), "1,,a");
        assert_eq!(js::trim("\u{FEFF} a\u{85} \n"), "a\u{85}");
        assert_eq!(js::str_to_number(" 12 "), 12.0);
        assert_eq!(js::str_to_number(""), 0.0);
        assert_eq!(js::str_to_number("0x10"), 16.0);
        assert_eq!(js::str_to_number("1e3"), 1000.0);
        assert_eq!(js::str_to_number("-Infinity"), f64::NEG_INFINITY);
        for bad in ["abc", "inf", "nan", "0x", "0x-1", "1 2", "--1"] {
            assert!(js::str_to_number(bad).is_nan(), "{bad}");
        }
    }
}
