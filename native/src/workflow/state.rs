//! Workflow state machine, phases, modes and approval gates (`.dfw/state.json`).
//!
//! The state is a `serde_json::Value` (the user owns the file; key order is kept). A state that
//! lacks a field or holds one of the wrong type is an error that names the field
//! ([`state_field_error`]): a command exits with 1, a hook fails open.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{dfw_paths, rel, Project};
use crate::core::process::typed;
use crate::core::project::has_other_places;
use crate::core::util::{
    append_jsonl_inside, now_iso, read_json, require_regular, write_json_inside, ArgValue, Args,
};

use super::decisions::{
    field as decision, gate_entry, record_change, record_override, topic, Accepted, Change,
    Override, Place,
};

/// The names of the phases and of the modes (their home is `workflow::names`, which the binary
/// tests include).
pub use super::names::{mode as mode_name, phase};

use super::names::{old, removed, word_kind};

/// The keys of `.dfw/state.json` and the two gate facts read from it live in `core::state`, so
/// `design` (Studio edits, layer 1) asks the same function as the write gate.
use super::short_history::shorten;
pub use crate::core::state::{
    approved_versions, design_lock, field, is_approved, shared_lock, OpenPart,
};

/// The gates, as `gates` and `waived` name them.
pub mod gate {
    pub const G1: &str = "G1";
    pub const DS: &str = "DS";
    pub const G2: &str = "G2";
    pub const G4: &str = "G4";
}

use self::mode_name::*;
use self::phase::*;

/// Phases in workflow order.
pub const PHASES: [&str; 7] = phase::ALL;

/// Approval gates and what each one records.
pub const GATES: [(&str, &str); 4] = [
    (gate::G1, "Design direction approved"),
    (
        gate::DS,
        "Design system (foundations + components) approved",
    ),
    (gate::G2, "Design frozen (approved version)"),
    (
        gate::G4,
        "App checked against the design; deviations accepted",
    ),
];

/// The version of the state's shape this dfw writes. An older one is converted when it is read
/// ([`upgrade`]); a later one is refused.
pub const SCHEMA: u64 = 2;
/// The number of a state whose project has the design or the documents at other places: an older dfw
/// would work on the default ones, so it has to refuse it.
pub const SCHEMA_OF_PLACES: u64 = 3;

/// A workflow mode: where it starts and which gates it waives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub name: &'static str,
    pub entry: &'static str,
    pub waive: &'static [&'static str],
}

const fn mode(name: &'static str, entry: &'static str, waive: &'static [&'static str]) -> Mode {
    Mode { name, entry, waive }
}

/// The modes, the default of `dfw init` first.
pub const MODES: [Mode; 5] = [
    mode(DESIGN, DISCOVERY, &[]),
    mode(EXISTING_PROJECT, DISCOVERY, &[]),
    mode(UI_REFINEMENT, CONCEPTS, &[gate::G1, gate::DS]),
    mode(QUICK_CHANGE, CONCEPTS, &[gate::G1, gate::DS]),
    mode(REVIEW_ONLY, AUDIT, &[]),
];

/// Short names of the modes, and the names of 0.6 that mean `design` now.
pub const MODE_ALIASES: [(&str, &str); 8] = [
    ("new", DESIGN),
    (old::NEW_PRODUCT, DESIGN),
    (old::DESIGN_ONLY, DESIGN),
    ("existing", EXISTING_PROJECT),
    ("refine", UI_REFINEMENT),
    ("refinement", UI_REFINEMENT),
    ("quick", QUICK_CHANGE),
    ("review", REVIEW_ONLY),
];

/// An alias becomes the full name.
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

/// A flag as a JSON value: `true` alone, else its text.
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

/// `state.history.push(entry)`, and the older events nothing reads are dropped ([`shorten`]).
pub fn push_history(state: &mut Value, entry: Value) -> Result<(), DfwError> {
    match state.get_mut(field::HISTORY) {
        Some(Value::Array(history)) => {
            history.push(entry);
            shorten(state);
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

/// The state in this version's shape, or `None` when the project has no workflow. Reading converts
/// ([`upgrade`]) and never writes: the next command that saves the state writes the new shape.
pub fn load_state(root: &Path) -> Result<Option<Value>, DfwError> {
    let state = read_state(root)?;
    Some(state)
        .filter(|v| js::truthy(v))
        .map(upgrade)
        .transpose()
}

/// The state as the write gate reads it.
pub struct GateState {
    pub state: Value,
    /// Why a command would refuse this state: a later dfw wrote it. The files it protects stay
    /// protected by what this version knows of it.
    pub later: Option<DfwError>,
}

/// [`load_state`] for the write gate: a state of a later dfw is given as it is, with its refusal.
pub fn load_gate_state(root: &Path) -> Result<Option<GateState>, DfwError> {
    let raw = read_state(root)?;
    if !js::truthy(&raw) {
        return Ok(None);
    }
    Ok(Some(match later_schema(&raw) {
        Some(later) => GateState {
            state: raw,
            later: Some(later),
        },
        None => GateState {
            state: upgrade(raw)?,
            later: None,
        },
    }))
}

/// The state file as it is. One with the conflict markers of a merge is named as such.
fn read_state(root: &Path) -> Result<Value, DfwError> {
    let path = dfw_paths(root).state;
    require_regular(&path)?;
    read_json(&path, Some(Value::Null)).map_err(|err| {
        let merged = fs::read_to_string(&path).is_ok_and(|text| {
            text.lines().any(|line| line.starts_with("<<<<<<< "))
        });
        if !merged {
            return err;
        }
        DfwError::new(format!(
            "{0} has the conflict markers of a merge. Take one side whole: \"git checkout --ours {0}\" (this branch) or \"git checkout --theirs {0}\" (the merged one), then run the command again.",
            rel::STATE
        ))
    })
}

/// The refusal of a state with a schema later than [`SCHEMA_OF_PLACES`].
fn later_schema(state: &Value) -> Option<DfwError> {
    let schema = state.get(field::SCHEMA);
    let later = schema
        .and_then(Value::as_f64)
        .is_some_and(|n| n > SCHEMA_OF_PLACES as f64);
    later.then(|| {
        DfwError::new(format!(
            "{} was written by a later dfw (schema {}; this dfw reads up to {SCHEMA_OF_PLACES}). Update the dfw plugin in your AI tool, then run \"dfw setup --binary\".",
            rel::STATE,
            js::to_string(schema)
        ))
    })
}

/// The mode of this version for a mode of 0.6.
fn upgraded_mode(mode: &str) -> Option<&'static str> {
    [old::NEW_PRODUCT, old::DESIGN_ONLY, old::IMPLEMENT_APPROVED]
        .contains(&mode)
        .then_some(DESIGN)
}

/// The phase of this version for a coding phase of 0.6: a review goes back to its one phase, an
/// approved design is past the work, and without one the work is at the earliest open gate.
fn upgraded_phase(state: &Value) -> Option<&'static str> {
    let done = match state.get(field::PHASE)?.as_str()? {
        old::STACK => DONE,
        old::IMPLEMENT => VERIFY,
        _ => return None,
    };
    let review = state.get(field::MODE).and_then(Value::as_str) == Some(REVIEW_ONLY);
    Some(if review {
        AUDIT
    } else if matches!(current_approval(state), Ok(Some(_))) {
        done
    } else if !gate_passed(state, gate::G1) {
        DISCOVERY
    } else if !gate_passed(state, gate::DS) {
        SYSTEM
    } else {
        CONCEPTS
    })
}

/// A state of an earlier dfw in the shape of this one. The old names decide, not the number alone:
/// dfw 0.6 keeps the number it finds and can write its own names into a converted file. A field of
/// the wrong type stays as it is, so [`check_state`] still names it. A schema later than [`SCHEMA`]
/// is refused.
fn upgrade(mut state: Value) -> Result<Value, DfwError> {
    if let Some(later) = later_schema(&state) {
        return Err(later);
    }
    let Value::Object(map) = &state else {
        return Ok(state);
    };
    let schema = map.get(field::SCHEMA);
    let mode = map
        .get(field::MODE)
        .and_then(Value::as_str)
        .and_then(upgraded_mode);
    let phase = upgraded_phase(&state);
    let g3 = map
        .get(field::GATES)
        .and_then(Value::as_object)
        .is_some_and(|gates| gates.contains_key(old::G3));
    let current = schema.is_some_and(|n| n.as_u64() != Some(1));
    if current && mode.is_none() && phase.is_none() && !g3 {
        return Ok(state);
    }
    let names = |state: &Value| {
        js::object(vec![
            (field::MODE, state.get(field::MODE).cloned()),
            (field::PHASE, state.get(field::PHASE).cloned()),
        ])
    };
    let from = names(&state);
    let Value::Object(map) = &mut state else {
        return Ok(state);
    };
    match map.get_mut(field::SCHEMA) {
        Some(number) => *number = SCHEMA.into(),
        None => {
            map.shift_insert(0, field::SCHEMA.into(), SCHEMA.into());
        }
    }
    if let Some(mode) = mode {
        map.insert(field::MODE.into(), mode.into());
    }
    if let Some(phase) = phase {
        map.insert(field::PHASE.into(), phase.into());
    }
    if let Some(Value::Object(gates)) = map.get_mut(field::GATES) {
        gates.shift_remove(old::G3);
    }
    let to = names(&state);
    if let Some(Value::Array(history)) = state.get_mut(field::HISTORY) {
        history.push(json!({ (field::AT): now_iso(), (field::EVENT): "upgrade", (field::FROM): from, (field::TO): to }));
        shorten(&mut state);
    }
    Ok(state)
}

/// The error for a word 0.7.0 removed ([`removed`]); nothing for any other word.
pub fn refuse_removed(kind: &str, word: &str) -> Result<(), DfwError> {
    removed(kind, word).map_or(Ok(()), |text| Err(DfwError::new(text)))
}

/// The state, or the error that says to run `dfw init`.
pub fn require_state(root: &Path) -> Result<Value, DfwError> {
    load_state(root)?.ok_or_else(|| no_workflow(root))
}

/// The error of a command that needs the workflow in a folder without one: `dfw init`, or the
/// project below that the command was meant for.
pub fn no_workflow(root: &Path) -> DfwError {
    let next = below_hint(root).unwrap_or_else(|| "Run \"dfw init\" first.".into());
    DfwError::new(format!("No dfw workflow in {}. {next}", root.display()))
}

/// How many projects below a folder a hint names.
const NAMED_BELOW: usize = 5;

/// The projects directly below `root` and below the current folder, when that is in it: a command
/// without `--root` starts there and may have gone up to the repository.
pub fn projects_below(root: &Path) -> Vec<PathBuf> {
    let here = std::env::current_dir().unwrap_or_default();
    let mut found: Vec<PathBuf> = [root, &here]
        .into_iter()
        .filter(|dir| dir.starts_with(root))
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|dir| dir.join(rel::STATE).is_file())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// What to do in a folder above the projects; `None` when none is directly below.
fn below_hint(root: &Path) -> Option<String> {
    let found = projects_below(root);
    let roots: Vec<String> = found
        .iter()
        .take(NAMED_BELOW)
        .map(|dir| format!("--root {}", typed(&dir.to_string_lossy())))
        .collect();
    match roots.as_slice() {
        [] => None,
        [one] => Some(format!(
            "The folder below has one: run the command again with {one}"
        )),
        several => Some(format!(
            "Folders below have one: run the command again with one of\n  {}",
            several.join("\n  ")
        )),
    }
}

/// What `dfw status` adds in a folder without a workflow: the projects below it.
pub fn status_below(root: &Path) -> Option<String> {
    below_hint(root).map(|hint| format!("dfw: {hint}"))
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
/// objects with a text `approvedAt` (what `approve` writes; `{}` is not an approval), `design` an
/// object with a number `version` (freezing also needs a whole one), a text `status`, a boolean
/// `locked` and a list `approved`. `dfw status` is not a gate: it prints any shape as far as it can
/// be read. A wrong type is [`state_field_error`] naming the field, so a gate is never decided on a
/// value read by JavaScript truthiness (`errors.md` E7).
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
    // dfw 0.7.0 approves and reopens past the entry: it then says nothing.
    let counts = design_lock(state).is_some() && !is_approved(state);
    if counts && design.contains_key(field::OPEN) && OpenPart::of(state).is_none() {
        return Err(state_field_error(
            &at(field::OPEN),
            "what \"dfw reopen --screens\" writes, in a locked design",
        ));
    }
    Ok(())
}

/// [`require_state`], then [`check_state`]: the state a gate command works on.
pub fn require_checked_state(root: &Path) -> Result<Value, DfwError> {
    let state = require_state(root)?;
    check_state(&state)?;
    Ok(state)
}

/// Stamps `updatedAt` and writes `.dfw/state.json`.
pub fn save_state(root: &Project, state: &mut Value) -> Result<(), DfwError> {
    let other = has_other_places(&root.places, state);
    // A state of 0.6 keeps the number it was read with until it is converted.
    if other || state.get(field::SCHEMA).and_then(Value::as_u64) == Some(SCHEMA_OF_PLACES) {
        let number = if other { SCHEMA_OF_PLACES } else { SCHEMA };
        set_field(state, field::SCHEMA, Some(number.into()))?;
    }
    set_field(state, field::UPDATED_AT, Some(Value::String(now_iso())))?;
    write_json_inside(root, &dfw_paths(root).state, state)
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

/// The state `dfw init` writes.
pub fn new_state(mode: &str, product: Value) -> Result<Value, DfwError> {
    let mode = normalize_mode(mode);
    refuse_removed(word_kind::MODE, mode)?;
    let info = mode_info(mode).ok_or_else(|| unknown_mode(mode))?;
    let at = now_iso();
    use self::gate::{DS, G1, G2, G4};
    Ok(json!({
        (field::SCHEMA): SCHEMA,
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
        (field::GATES): { (G1): null, (DS): null, (G2): null, (G4): null },
        (field::WAIVED): waived_by(info),
        (field::HISTORY): [{ (field::AT): at, (field::EVENT): "init", (field::MODE): mode }],
    }))
}

/// Approved or waived.
pub fn gate_passed(state: &Value, gate: &str) -> bool {
    let has = |key: &str| js::truthy_value(state.get(key).and_then(|g| g.get(gate))).is_some();
    has(field::GATES) || has(field::WAIVED)
}

/// The current approved design (`None` while the latest version is still a draft).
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

/// Reasons the transition is not allowed (empty = allowed). `to` is `None` when the command line
/// named no phase.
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

/// Move the project to a phase. With `force` the phase is set whatever the blockers say (they are
/// recorded); an unnamed phase then removes the field.
pub fn set_phase(
    root: &Project,
    state: &mut Value,
    to: Option<&str>,
    force: bool,
    reason: Option<Value>,
) -> Result<(), DfwError> {
    refuse_removed(word_kind::PHASE, to.unwrap_or_default())?;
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
            details: Vec::new(),
            items: blockers,
            note: reason.as_ref(),
        },
    )
}

/// G4 belongs to the verify phase of an approved design; else why it cannot be approved now.
pub fn g4_can_be_approved(state: &Value) -> Result<(), DfwError> {
    if state.get(field::PHASE).and_then(Value::as_str) != Some(VERIFY) {
        return Err(DfwError::new(
            "G4 is approved at the end of the verify phase.",
        ));
    }
    // `dfw phase verify --force` gets here with a draft: there is nothing to compare an app with.
    if current_approval(state)?.is_none() {
        return Err(DfwError::new(
            "G4 says that the app matches the approved design, and no design is approved (G2). Approve the design first: \"dfw phase concepts\", then \"dfw approve G2 --note ...\".",
        ));
    }
    Ok(())
}

/// Records the approval in the state, the history and the decision log. The caller has the user's
/// word for it (rule 1 of AGENTS.md).
pub fn approve_gate(
    root: &Project,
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
    let p = dfw_paths(root);
    let phase = state.get(field::PHASE).and_then(Value::as_str);
    if gate == gate::G1 && phase == Some(DISCOVERY) && note.is_none() {
        return Err(DfwError::new("G1 is normally approved during the direction phase. Pass --note to record what was approved."));
    }
    if gate == gate::G4 {
        g4_can_be_approved(state)?;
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

/// Change the mode; `mode` is `None` when the command line named none. The change and its `reason`
/// are recorded as a decision: a mode can waive gates.
pub fn set_mode(
    root: &Project,
    state: &mut Value,
    mode: Option<&str>,
    reason: Option<Value>,
) -> Result<(), DfwError> {
    let mode = normalize_mode(mode.unwrap_or("undefined"));
    refuse_removed(word_kind::MODE, mode)?;
    let info = mode_info(mode).ok_or_else(|| unknown_mode(mode))?;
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

/// Where a gate stands, as `dfw status` prints it.
pub mod gate_word {
    pub const APPROVED: &str = "approved";
    /// The mode does not ask for this gate.
    pub const WAIVED: &str = "waived";
    pub const OPEN: &str = "open";
}

/// Where each gate stands, the same words for the text and the JSON of `dfw status`. G2 is
/// approved only while the latest version is (`approved`, from [`current_approval`]).
pub fn gate_words(state: Option<&Value>, approved: bool) -> [(&'static str, &'static str); 4] {
    let holds = |list: &str, gate: &str| {
        let value = state.and_then(|s| s.get(list)?.get(gate));
        js::truthy_value(value).is_some()
    };
    GATES.map(|(gate, _)| {
        let approved = if gate == gate::G2 {
            approved
        } else {
            holds(field::GATES, gate)
        };
        let word = if approved {
            gate_word::APPROVED
        } else if gate != gate::G2 && holds(field::WAIVED, gate) {
            gate_word::WAIVED
        } else {
            gate_word::OPEN
        };
        (gate, word)
    })
}

/// The three status lines every command and the SessionStart hook print.
pub fn summarize(state: Option<&Value>) -> Result<String, DfwError> {
    let Some(state) = state else {
        return Ok("dfw: no workflow in this project (run /dfw to start).".into());
    };
    required(state, field::GATES)?;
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
            match OpenPart::of(state) {
                Some(open) => format!(" (open only for {})", open.names()),
                None if design_lock(state).is_some() => " (locked)".into(),
                None => String::new(),
            },
            appr.as_ref().map_or(String::new(), |a| format!(
                ", approved {}",
                js::to_string(a.get(field::VERSION))
            )),
        ),
        format!(
            "gates: {}",
            gate_words(Some(state), appr.is_some())
                .map(|(gate, word)| format!("{gate}={word}"))
                .join(" ")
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

    /// E2: a broken state names the field and the fix, never a JavaScript TypeError.
    #[test]
    fn a_broken_state_names_the_field() {
        let mut s = fresh(DESIGN);
        s.as_object_mut().unwrap().shift_remove(field::GATES);
        assert_eq!(
            summarize(Some(&s)).unwrap_err().report(),
            format!("{}: \"gates\" is missing or is not an object. Restore the file from version control, or fix that field by hand.", rel::STATE)
        );
        let mut s = fresh(DESIGN);
        s[field::DESIGN][field::APPROVED] = json!("v1");
        s[field::DESIGN]["status"] = "approved".into();
        assert!(current_approval(&s)
            .unwrap_err()
            .message()
            .contains("\"design.approved\" is missing or is not a list"));
        let mut s = fresh(DESIGN);
        s["mode"] = "nope".into();
        assert!(transition_blockers(&s, Some(CONCEPTS))
            .unwrap_err()
            .message()
            .contains("\"mode\" is missing or is not a known mode"));
        let mut s = fresh(DESIGN);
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
        assert!(check_state(&fresh(DESIGN)).is_ok());
        let mut approved = fresh(DESIGN);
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
                let mut s = fresh(DESIGN);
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
            let mut s = fresh(DESIGN);
            match path.split_once('.') {
                Some((a, b)) => s[a].as_object_mut().unwrap().shift_remove(b),
                None => s.as_object_mut().unwrap().shift_remove(path),
            };
            assert_eq!(check_state(&s).is_ok(), record(path), "{path}");
        }
        assert!(check_state(&json!([])).is_err());
    }

    /// `dfw status` is not a gate and prints any shape: it never panics.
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
                let mut s = fresh(DESIGN);
                s[key] = v.clone();
                let _ = summarize(Some(&s));
                for inner in [
                    field::VERSION,
                    field::STATUS,
                    field::LOCKED,
                    field::APPROVED,
                ] {
                    let mut s = fresh(DESIGN);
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

    /// Text and JSON of the status take the words from here.
    #[test]
    fn the_words_of_the_gates() {
        use gate_word::{APPROVED, OPEN, WAIVED};
        const WHY: &str = "waived by a mode";
        let words = |state: Value, approved| gate_words(Some(&state), approved).map(|(_, w)| w);
        let both = json!({
            (field::GATES): { "G1": { (field::APPROVED_AT): "x" }, "DS": null, "G4": 0 },
            (field::WAIVED): { "G1": WHY, "DS": WHY, "G2": WHY, "G4": "" },
        });
        assert_eq!(
            words(both.clone(), true),
            [APPROVED, WAIVED, APPROVED, OPEN]
        );
        assert_eq!(words(both, false), [APPROVED, WAIVED, OPEN, OPEN]);
        // The record of G2 stays in the state when the next version is a draft.
        let reopened = json!({ (field::GATES): { "G2": { (field::APPROVED_AT): "x" } } });
        assert_eq!(words(reopened, false), [OPEN; 4]);
        for odd in [
            json!({}),
            json!([]),
            json!({ (field::GATES): 3, (field::WAIVED): "DS" }),
        ] {
            assert_eq!(words(odd, false), [OPEN; 4]);
        }
        assert_eq!(
            gate_words(None, false).map(|(g, _)| g),
            GATES.map(|(g, _)| g)
        );
    }

    #[test]
    fn state_machine_system_needs_g1_concepts_needs_g1_ds() {
        let mut s = fresh(DESIGN);
        assert_eq!(
            transition_blockers(&s, Some("system")).unwrap(),
            ["G1 (design direction) is not approved yet."]
        );
        assert_eq!(transition_blockers(&s, Some(CONCEPTS)).unwrap().len(), 2);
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
    }

    /// Every mode and target phase, with a draft and with an approved design whose G4 is open:
    /// `verify` and `done` need the approved design, and nothing else needs it.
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
                        VERIFY => true,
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
        assert_eq!(err.message(), "Unknown mode \"nope\". Modes: design, existing-project, ui-refinement, quick-change, review-only");
    }

    #[test]
    fn phase_mode_and_gate_changes_are_recorded() {
        let root = test_dir("state");
        let mut s = fresh(DESIGN);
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
            .starts_with("Unknown gate \"G9\". Gates: G1, DS, G2, G4"));
        assert!(approve_gate(&root, &mut s, "G4", None, Map::new())
            .unwrap_err()
            .message()
            .starts_with("G4 is approved at the end"));
        // A forced move records what it skipped.
        const REASON: &str = "user said so";
        set_phase(&root, &mut s, Some(VERIFY), true, Some(REASON.into())).unwrap();
        let last = s[field::HISTORY]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(last["forced"].as_array().unwrap().len(), 1);
        assert_eq!(last["reason"], REASON);
        set_mode(&root, &mut s, Some("quick"), Some(REASON.into())).unwrap();
        assert_eq!(s[field::WAIVED]["DS"], "waived by mode quick-change");
        let saved = load_state(&root).unwrap().unwrap();
        assert_eq!(saved, s);
        let log = std::fs::read_to_string(root.join(rel::DECISIONS)).unwrap();
        assert!(log.contains("\"topic\":\"gate:G1\",\"decision\":\"Design direction approved - Direction A\",\"by\":\"cli\""));
        assert_eq!(
            summarize(Some(&s)).unwrap(),
            "dfw: product=\"(unnamed)\" mode=quick-change phase=verify\ndesign: v1 draft\ngates: G1=approved DS=waived G2=open G4=open"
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
        for (to, waived) in [(DESIGN, json!([])), (QUICK_CHANGE, json!(["G1", "DS"]))] {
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

    /// C: phase --force never writes a missing or unknown phase
    #[test]
    fn phase_force_never_writes_a_missing_or_unknown_phase() {
        let root = test_dir("state-force");
        let mut s = fresh(DESIGN);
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
        let mut s = fresh(DESIGN);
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

    /// J: names that are prototype keys are not ids
    #[test]
    fn prototype_names_are_not_modes_or_gates() {
        let root = test_dir("state-proto");
        let mut s = fresh(DESIGN);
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

    /// The gate record 0.6 wrote.
    fn record() -> Value {
        json!({ (field::APPROVED_AT): "x" })
    }

    /// A state as 0.6 wrote it: `schema` missing, 1 or (after a conversion) 2.
    fn state_of_0_6(mode: &str, phase: &str, approved: bool, schema: Option<u64>) -> Value {
        let mut s = fresh(DESIGN);
        s[field::MODE] = mode.into();
        s[field::PHASE] = phase.into();
        s[field::GATES] = json!({ "G1": null, "DS": null, "G2": null, "G3": record(), "G4": null });
        if approved {
            s[field::DESIGN] = json!({ (field::VERSION): 1, (field::STATUS): "approved", (field::LOCKED): true, (field::APPROVED): [{ (field::VERSION): "v1" }] });
        }
        set_field(&mut s, field::SCHEMA, schema.map(Value::from)).unwrap();
        s
    }

    /// Every mode and phase of 0.6, with an approved design or a draft, G1 and DS open, approved
    /// or waived, and each schema number: the whole table of the conversion.
    #[test]
    fn every_state_of_0_6_becomes_one_of_this_version() {
        const OLD_MODES: [&str; 7] = [
            old::NEW_PRODUCT,
            EXISTING_PROJECT,
            old::DESIGN_ONLY,
            old::IMPLEMENT_APPROVED,
            UI_REFINEMENT,
            QUICK_CHANGE,
            REVIEW_ONLY,
        ];
        const OLD_PHASES: [&str; 9] = [
            DISCOVERY,
            DIRECTION,
            SYSTEM,
            CONCEPTS,
            old::STACK,
            old::IMPLEMENT,
            VERIFY,
            AUDIT,
            DONE,
        ];
        /// How a gate stands: open, approved or waived.
        const STANDS: [Option<&str>; 3] = [None, Some(field::GATES), Some(field::WAIVED)];
        let mut seen = 0;
        for mode in OLD_MODES {
            for phase in OLD_PHASES {
                for approved in [true, false] {
                    for (g1, ds) in STANDS.iter().flat_map(|a| STANDS.map(|b| (*a, b))) {
                        for schema in [None, Some(1), Some(2)] {
                            let mut before = state_of_0_6(mode, phase, approved, schema);
                            for (id, stands) in [(gate::G1, g1), (gate::DS, ds)] {
                                if let Some(place) = stands {
                                    before[place][id] = record();
                                }
                            }
                            let after = upgrade(before.clone()).unwrap();
                            let case =
                                format!("{mode} {phase} {approved} {g1:?} {ds:?} {schema:?}");
                            let new_mode = match mode {
                                old::NEW_PRODUCT | old::DESIGN_ONLY | old::IMPLEMENT_APPROVED => {
                                    DESIGN
                                }
                                other => other,
                            };
                            let new_phase = match phase {
                                old::STACK | old::IMPLEMENT if mode == REVIEW_ONLY => AUDIT,
                                old::STACK if approved => DONE,
                                old::IMPLEMENT if approved => VERIFY,
                                old::STACK | old::IMPLEMENT if g1.is_none() => DISCOVERY,
                                old::STACK | old::IMPLEMENT if ds.is_none() => SYSTEM,
                                old::STACK | old::IMPLEMENT => CONCEPTS,
                                other => other,
                            };
                            assert_eq!(after[field::MODE], new_mode, "{case}");
                            assert_eq!(after[field::PHASE], new_phase, "{case}");
                            assert_eq!(after[field::SCHEMA], SCHEMA, "{case}");
                            assert_eq!(after[field::GATES].get(old::G3), None, "{case}");
                            check_state(&after).unwrap();
                            summarize(Some(&after)).unwrap();
                            // The rest is as it was, and the change is one event of the history.
                            for key in [field::PRODUCT, field::ACTIVE, field::DESIGN, field::WAIVED]
                            {
                                assert_eq!(after[key], before[key], "{case} {key}");
                            }
                            let events = after[field::HISTORY].as_array().unwrap();
                            assert_eq!(events.len(), 2, "{case}");
                            assert_eq!(events[1][field::EVENT], "upgrade");
                            assert_eq!(
                                events[1][field::FROM],
                                json!({ (field::MODE): mode, (field::PHASE): phase })
                            );
                            assert_eq!(
                                events[1][field::TO],
                                json!({ (field::MODE): new_mode, (field::PHASE): new_phase })
                            );
                            assert_eq!(upgrade(after.clone()).unwrap(), after, "{case}: twice");
                            seen += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(seen, 7 * 9 * 2 * 9 * 3);
    }

    /// What the four readers that go around `load_state` read is the same before and after.
    #[test]
    fn upgrade_leaves_what_the_direct_readers_read() {
        /// A key of the user's own.
        const MINE: &str = "mine";
        let mut before = state_of_0_6(REVIEW_ONLY, old::STACK, true, Some(1));
        before[field::ACTIVE] = false.into();
        before[MINE] = json!({ "b": 1, "a": 2 });
        let after = upgrade(before.clone()).unwrap();
        for key in [field::ACTIVE, field::DESIGN, field::MODE, MINE] {
            assert_eq!(after[key], before[key], "{key}");
        }
        let keys = |s: &Value| s.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&after), keys(&before));
    }

    /// Any JSON: a state of this version is left alone, a wrong type stays for `check_state` to
    /// name, and only a later schema is refused.
    #[test]
    fn upgrade_takes_any_json() {
        let now = fresh(DESIGN);
        assert_eq!(upgrade(now.clone()).unwrap(), now);
        for odd in [json!(5), json!("x"), json!([]), Value::Null] {
            assert_eq!(upgrade(odd.clone()).unwrap(), odd);
        }
        for key in [field::MODE, field::PHASE, field::GATES, field::DESIGN] {
            for v in [json!(5), Value::Null, json!([])] {
                let mut s = state_of_0_6(old::NEW_PRODUCT, old::STACK, false, Some(1));
                s[key] = v.clone();
                let after = upgrade(s).unwrap();
                assert_eq!(after[key], v, "{key}");
                let err = check_state(&after).unwrap_err();
                assert!(err.message().contains(&format!("\"{key}\"")), "{err}");
            }
        }
        let mut later = fresh(DESIGN);
        later[field::SCHEMA] = (SCHEMA_OF_PLACES + 1).into();
        let err = upgrade(later).unwrap_err();
        assert!(
            err.message().contains("written by a later dfw (schema 4;"),
            "{err}"
        );
    }

    /// A removed word says what replaced it, on every command that takes it, and changes nothing.
    #[test]
    fn removed_words_say_what_replaced_them() {
        let root = test_dir("state-removed");
        let mut s = fresh(DESIGN);
        let before = s.clone();
        let reason = || Some(Value::from("x"));
        for phase in [old::STACK, old::IMPLEMENT] {
            let err = set_phase(&root, &mut s, Some(phase), true, reason()).unwrap_err();
            assert_eq!(
                Some(err.message()),
                removed(word_kind::PHASE, phase).as_deref()
            );
        }
        for mode in [old::IMPLEMENT, old::IMPLEMENT_APPROVED] {
            let text = removed(word_kind::MODE, mode);
            let err = set_mode(&root, &mut s, Some(mode), reason()).unwrap_err();
            assert_eq!(Some(err.message()), text.as_deref());
            let err = new_state(mode, Value::Null).unwrap_err();
            assert_eq!(Some(err.message()), text.as_deref());
        }
        assert_eq!(s, before);
        assert!(!root.join(rel::STATE).exists() && !root.join(rel::DECISIONS).exists());
        for alias in ["new", old::NEW_PRODUCT, old::DESIGN_ONLY] {
            assert_eq!(fresh(alias)[field::MODE], DESIGN);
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
