//! The shape of `.dfw/state.json` that more than the workflow module reads: its keys, and the
//! two gate facts every writer of design files asks (AGENTS.md rule 1). The state machine itself
//! is `workflow::state`, which re-exports these.

use std::path::Path;

use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::project_paths;
use crate::core::util::read_json;

/// The keys of `.dfw/state.json`, of its gate records (`gates.G1`, ...), of the entries of
/// `design.approved` and of the history entries. The other workflow files name their own keys:
/// `decisions::field`, `stack::field`, `lock::field`, `server::field`.
pub mod field {
    /* ------------------------------------------------------------------------ the state */

    /// The format of the file (`1`).
    pub const SCHEMA: &str = "schema";
    /// The product name `dfw init --product` gave.
    pub const PRODUCT: &str = "product";
    /// The workflow mode (`workflow::names::mode`).
    pub const MODE: &str = "mode";
    pub const PHASE: &str = "phase";
    /// `false` while the workflow is paused (`dfw pause`): gates and hooks are off.
    pub const ACTIVE: &str = "active";
    pub const CREATED_AT: &str = "createdAt";
    /// Stamped by every save.
    pub const UPDATED_AT: &str = "updatedAt";
    /// `{ version, status, locked, approved }`.
    pub const DESIGN: &str = "design";
    /// The approval record of each gate, `null` while it is open.
    pub const GATES: &str = "gates";
    /// The gates the mode waives, each with why.
    pub const WAIVED: &str = "waived";
    pub const HISTORY: &str = "history";

    /* ---------------------------------------------------------------------- the design */

    /// `design.version`: the design version being worked on; in an entry of `design.approved`
    /// and in the G2 record, the snapshot name (`v1`).
    pub const VERSION: &str = "version";
    /// `design.status`: `draft` or `approved`.
    pub const STATUS: &str = "status";
    /// `design.locked`: the design is approved and frozen (G2).
    pub const LOCKED: &str = "locked";
    /// `design.approved`: the list of approved versions, `{ version, hash, at, note? }`.
    pub const APPROVED: &str = "approved";
    /// The hash of a frozen design (an entry of `design.approved`, the G2 record).
    pub const HASH: &str = "hash";

    /* ------------------------------------------------- gate records and history entries */

    /// When a gate was approved (a gate record).
    pub const APPROVED_AT: &str = "approvedAt";
    /// When it happened (a history entry, an entry of `design.approved`).
    pub const AT: &str = "at";
    /// What the user approved, or why (a gate record, an entry, a history entry).
    pub const NOTE: &str = "note";
    /// What a history entry records: `init`, `phase`, `mode`, `approve`, `reopen`, ...
    pub const EVENT: &str = "event";
    /// The gate a history entry approves.
    pub const GATE: &str = "gate";
    /// The value before and after a history entry's change.
    pub const FROM: &str = "from";
    pub const TO: &str = "to";
    /// The blockers `dfw phase --force` overrode.
    pub const FORCED: &str = "forced";
    pub const REASON: &str = "reason";
    /// A reopen: why git does not hold the version the user gave up.
    pub const LOST: &str = "lost";
}

/// The design version, as a refusal prints it (`String(design.version)`: `undefined` when
/// missing), when the design is locked (approved and frozen, G2): `design.locked` read by
/// JavaScript truthiness (`"0"` and `[]` lock, `0` and `""` do not). The one test every writer
/// of design files uses: the write gate, Studio edits, Penpot token import, and dfw's own commands
/// through [`refuse_locked_design`] (AGENTS.md rule 1).
pub fn design_lock(state: &Value) -> Option<String> {
    let design = state.get(field::DESIGN)?;
    js::truthy(design.get(field::LOCKED)).then(|| js::to_string(design.get(field::VERSION)))
}

/// The locked version of the project at `root` for a command the user runs, `None` when the design
/// is open. A paused workflow does not lock a command: gates are off, and the user typed it.
pub fn locked_for_command(root: &Path) -> Result<Option<String>, DfwError> {
    let state = read_json(&project_paths(root).state, Some(Value::Null))?;
    if state.get(field::ACTIVE) == Some(&Value::Bool(false)) {
        return Ok(None);
    }
    Ok(design_lock(&state))
}

/// The refusal of dfw's own writers of design files (tokens, styles, icons, ...) while the design
/// is approved and locked: every one asks before its first write.
pub fn refuse_locked_design(root: &Path) -> Result<(), DfwError> {
    match locked_for_command(root)? {
        None => Ok(()),
        Some(version) => Err(DfwError::new(format!(
            "Design v{version} is approved and locked (G2); this command would change the approved design. It needs the user's approval and \"dfw reopen --reason <why>\" first."
        ))),
    }
}

/// Whether what dfw generates on the way of another command stays as it was approved: the design
/// is locked, paused or not, because nobody asked for that write.
pub fn generated_files_are_frozen(root: &Path) -> Result<bool, DfwError> {
    let state = read_json(&project_paths(root).state, Some(Value::Null))?;
    Ok(design_lock(&state).is_some())
}

/// `design.approved` as found: callers check its type with their own error.
pub fn approved_versions(state: &Value) -> Option<&Value> {
    state.get(field::DESIGN)?.get(field::APPROVED)
}

/// Whether gate `gate` (`G1`, `DS`, ...) holds an approval record: an object with a text
/// `approvedAt`, what `dfw approve` writes (`{}` or `true` is no approval).
pub fn gate_approved(state: &Value, gate: &str) -> bool {
    state
        .get(field::GATES)
        .and_then(|g| g.get(gate))
        .and_then(|g| g.get(field::APPROVED_AT))
        .is_some_and(Value::is_string)
}
