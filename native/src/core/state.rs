//! The shape of `.dfw/state.json` that more than the workflow module reads: its keys, and the
//! two gate facts every writer of design files asks (AGENTS.md rule 1). The state machine itself
//! is `workflow::state`, which re-exports these.

use std::path::Path;

use serde_json::{json, Value};

use crate::core::config::{key, read_places};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{dfw_paths, in_design, Places, Project, Recorded};
use crate::core::util::read_json;

/// The history event of a reopening.
pub const REOPEN_EVENT: &str = "reopen";
/// The event of a reopening that opened more of a draft.
pub const WIDEN_EVENT: &str = "widen";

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
    /// `{ version, status, locked, approved, open? }`.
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
    /// `design.open`: the part of a locked design that is open ([`super::OpenPart`]).
    pub const OPEN: &str = "open";
    /// `design.open`: the screens it was opened for, and whether for what they share too.
    pub const SCREENS: &str = "screens";
    pub const SHARED: &str = "shared";
    /// `design.open`: what may be written, relative to the project: files, and folders with
    /// everything in them.
    pub const FILES: &str = "files";
    pub const FOLDERS: &str = "folders";
    /// `design.open`: the hash of `design.json` without the entries of the opened screens.
    pub const MANIFEST: &str = "manifest";
    /// `design.approved`: the list of approved versions, `{ version, hash, at, note? }`.
    pub const APPROVED: &str = "approved";
    /// An entry of `design.approved`: where the design was, `{ design, docs }`, when that is not
    /// the default.
    pub const PATHS: &str = "paths";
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
    /// A reopen or an opening further: the screens whose design is drawn again after the app.
    pub const CATCH_UP: &str = "catchUp";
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

/// The locked design in a refusal. The state can be another project's: a version that is not a
/// number, as dfw writes it, is not repeated.
pub fn design_name(version: &str) -> String {
    if (1..=9).contains(&version.len()) && version.bytes().all(|b| b.is_ascii_digit()) {
        format!("design v{version}")
    } else {
        "the design".into()
    }
}

/// Whether `design.status` says that the version in work is approved.
pub fn is_approved(state: &Value) -> bool {
    let design = state.get(field::DESIGN);
    design.and_then(|design| design.get(field::STATUS)?.as_str()) == Some("approved")
}

/// The part of a locked design that `dfw reopen --screens` opened. The design itself stays
/// `locked`, so whoever does not ask for this part, an older dfw too, refuses all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenPart {
    pub screens: Vec<String>,
    pub shared: bool,
    pub files: Vec<Recorded>,
    pub folders: Vec<Recorded>,
    pub manifest: String,
}

impl OpenPart {
    /// The open part `state` names; `None` when there is none or its shape is wrong, and then
    /// the lock holds for everything. An approved design has none: dfw 0.7.0 leaves the entry in
    /// the state when it approves.
    pub fn of(state: &Value) -> Option<OpenPart> {
        design_lock(state).filter(|_| !is_approved(state))?;
        let open = state.get(field::DESIGN)?.get(field::OPEN)?;
        let texts = |key: &str| -> Option<Vec<String>> {
            let list = open.get(key)?.as_array()?.iter();
            list.map(|v| Some(v.as_str()?.to_string())).collect()
        };
        let names = |key: &str| Some(texts(key)?.iter().map(|t| Recorded::read(t)).collect());
        Some(OpenPart {
            screens: texts(field::SCREENS)?,
            shared: open.get(field::SHARED)?.as_bool()?,
            files: names(field::FILES)?,
            folders: names(field::FOLDERS)?,
            manifest: open.get(field::MANIFEST)?.as_str()?.to_string(),
        })
    }

    /// Whether the file at `path` of a project with these places may be written.
    pub fn lets(&self, places: &Places, path: &str) -> bool {
        places.recorded(path).is_some_and(|name| self.holds(&name))
    }

    /// Whether the file recorded as `name` is in it. An opened folder itself is not one of its
    /// files: it cannot be removed as a whole.
    pub fn holds(&self, name: &Recorded) -> bool {
        self.files.contains(name) || self.folders.iter().any(|dir| dir.holds(name))
    }

    /// What to say of a file that is not in it.
    pub fn refusal(&self, version: &str, places: &Places) -> String {
        format!(
            "{} is open only for {}. To change more of it, ask the user, then run \"dfw reopen --screens <id> --reason <why>\" for another screen, \"dfw reopen --shared --reason <why>\" for tokens, styles, components and documents{}, or \"dfw reopen --reason <why>\" for the whole design, which a new screen and the other files in {}/ need.",
            design_name(version),
            self.names(),
            if self.shared { " (open already)" } else { "" },
            places.design(in_design::ASSETS)
        )
    }

    /// What it was opened for. The state can be another project's: a name that does not read as an
    /// id is not repeated.
    pub fn names(&self) -> String {
        let shared = if self.shared {
            " and the shared files"
        } else {
            ""
        };
        format!("{}{shared}", screen_names(&self.screens))
    }

    /// With all of `other` too; the manifest is compared as `other` says.
    pub fn with(mut self, other: OpenPart) -> OpenPart {
        fn add<T: PartialEq>(list: &mut Vec<T>, more: Vec<T>) {
            for one in more {
                if !list.contains(&one) {
                    list.push(one);
                }
            }
        }
        add(&mut self.screens, other.screens);
        add(&mut self.files, other.files);
        add(&mut self.folders, other.folders);
        self.shared |= other.shared;
        self.manifest = other.manifest;
        self
    }

    /// As `design.open` holds it.
    pub fn to_json(&self) -> Value {
        let texts = |names: &[Recorded]| -> Value { names.iter().map(Recorded::as_str).collect() };
        json!({
            (field::SCREENS): self.screens,
            (field::SHARED): self.shared,
            (field::FILES): texts(&self.files),
            (field::FOLDERS): texts(&self.folders),
            (field::MANIFEST): self.manifest,
        })
    }
}

/// The screens `ids` for a text. They can come from another project's files: when one does not read
/// as an id, none is repeated.
pub fn screen_names(ids: &[String]) -> String {
    let is_id = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    let is_id = |name: &String| name.len() <= 64 && name.chars().all(is_id);
    if ids.iter().all(is_id) {
        ids.join(", ")
    } else {
        "some screens".into()
    }
}

/// The screens whose design follows the app in the draft in work (`dfw reopen --catch-up`), from
/// the history: it keeps them when more or all of the design is opened later. A merge can leave
/// two reopenings of one version, so the first of them starts the draft; without any, every event
/// counts.
pub fn catching_up(state: &Value) -> Vec<String> {
    let history = state.get(field::HISTORY).and_then(Value::as_array);
    let Some(history) = history.filter(|_| !is_approved(state)) else {
        return Vec::new();
    };
    let text = |event: &Value, key: &str| event.get(key)?.as_str().map(str::to_string);
    let reopens = |event: &Value| text(event, field::EVENT).as_deref() == Some(REOPEN_EVENT);
    let version = state.get(field::DESIGN).and_then(|d| d.get(field::VERSION));
    let version = Some(format!("v{}", js::to_string(version)));
    let first = history
        .iter()
        .position(|event| reopens(event) && text(event, field::TO) == version)
        .or_else(|| history.iter().rposition(reopens))
        .unwrap_or(0);
    let mut screens = Vec::new();
    for event in &history[first..] {
        let named = event.get(field::CATCH_UP).and_then(Value::as_array);
        for id in named.into_iter().flatten().filter_map(Value::as_str) {
            if !screens.iter().any(|known| known == id) {
                screens.push(id.to_string());
            }
        }
    }
    screens
}

/// The version that locks what all screens share, for a command that writes it: `None` when the
/// design is open, or open in part with the shared files.
pub fn shared_lock(state: &Value) -> Option<String> {
    design_lock(state).filter(|_| !OpenPart::of(state).is_some_and(|open| open.shared))
}

/// The locked version of the project at `root` for a command the user runs, `None` when the design
/// is open. A paused workflow does not lock a command: gates are off, and the user typed it.
pub fn locked_for_command(root: &Path) -> Result<Option<String>, DfwError> {
    let state = read_json(&dfw_paths(root).state, Some(Value::Null))?;
    if state.get(field::ACTIVE) == Some(&Value::Bool(false)) {
        return Ok(None);
    }
    Ok(design_lock(&state))
}

/// The part of the design of the project at `root` that is open while the rest is locked.
pub fn open_part(root: &Path) -> Result<Option<OpenPart>, DfwError> {
    let state = read_json(&dfw_paths(root).state, Some(Value::Null))?;
    Ok(OpenPart::of(&state))
}

/// The refusal of dfw's own writers of design files (tokens, styles, icons, ...) while the design
/// is approved and locked: every one asks before its first write. They write what the screens
/// share, so a design that is open for some screens lets them only with the shared files.
pub fn refuse_locked_design(root: &Project) -> Result<(), DfwError> {
    refuse_locked(root, |open| open.shared)
}

/// The same for a command that writes the one file at `path`, relative to the project.
pub fn refuse_locked_file(root: &Project, path: &str) -> Result<(), DfwError> {
    refuse_locked(root, |open| open.lets(&root.places, path))
}

fn refuse_locked(root: &Project, lets: impl Fn(&OpenPart) -> bool) -> Result<(), DfwError> {
    let state = read_json(&dfw_paths(root).state, Some(Value::Null))?;
    if state.get(field::ACTIVE) == Some(&Value::Bool(false)) {
        return Ok(());
    }
    match (design_lock(&state), OpenPart::of(&state)) {
        (None, _) => Ok(()),
        (_, Some(open)) if lets(&open) => Ok(()),
        (Some(version), Some(open)) => Err(DfwError::new(format!(
            "This command would write outside the open part: {}",
            open.refusal(&version, &root.places)
        ))),
        (Some(version), None) => Err(DfwError::new(format!(
            "Design v{version} is approved and locked (G2); this command would change the approved design. It needs the user's approval and \"dfw reopen --reason <why>\" first."
        ))),
    }
}

/// Whether what dfw generates on the way of another command stays as it was approved: the design
/// is locked, paused or not, because nobody asked for that write.
pub fn generated_files_are_frozen(root: &Path) -> Result<bool, DfwError> {
    let state = read_json(&dfw_paths(root).state, Some(Value::Null))?;
    Ok(shared_lock(&state).is_some())
}

/// `design.approved` as found: callers check its type with their own error.
pub fn approved_versions(state: &Value) -> Option<&Value> {
    state.get(field::DESIGN)?.get(field::APPROVED)
}

/// An approval whose places cannot be used.
pub struct NotPlaces {
    pub version: String,
    pub key: String,
    pub value: String,
    pub why: String,
}

/// Where the entry `approval` of `design.approved` has its design.
pub fn places_of_approval(approval: &Value) -> Result<Places, NotPlaces> {
    let Some(paths) = approval.get(field::PATHS) else {
        return Ok(Places::default());
    };
    let version = js::to_string(approval.get(field::VERSION));
    let broken = |key: String, value: &Value, why: String| NotPlaces {
        version: version.clone(),
        key,
        value: js::to_string(Some(value)),
        why,
    };
    if !paths.is_object() {
        return Err(broken(
            field::PATHS.into(),
            paths,
            "must be an object".into(),
        ));
    }
    read_places(paths)
        .map_err(|not| broken(format!("{}.{}", field::PATHS, not.key), &not.value, not.why))
}

/// Where the last approval has the design; a lock without an approval, of an old state, is at the
/// default places.
pub fn approved_places(state: &Value) -> Result<Places, NotPlaces> {
    let last = approved_versions(state).and_then(|list| list.as_array()?.last());
    last.map_or_else(|| Ok(Places::default()), places_of_approval)
}

/// Whether an approval records its places.
pub fn records_places(state: &Value) -> bool {
    let list = approved_versions(state).and_then(Value::as_array);
    list.is_some_and(|list| list.iter().any(|entry| entry.get(field::PATHS).is_some()))
}

/// `{ design, docs }` of an approval; `None` for the default places.
pub fn recorded_places(places: &Places) -> Option<Value> {
    (!places.is_default()).then(
        || json!({ (key::PATHS_DESIGN): places.folder(), (key::PATHS_DOCS): places.docs_folder() }),
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::HTML_FILE;

    const SCREEN: &str = "cart";

    /// The folder of the screen `id`.
    fn folder(id: &str) -> String {
        rel::join(rel::SCREENS, id)
    }

    fn opened() -> Value {
        let open = OpenPart {
            screens: vec![SCREEN.into()],
            shared: false,
            files: vec![Recorded::read(rel::MANIFEST)],
            folders: vec![Recorded::read(&folder(SCREEN))],
            manifest: "0".into(),
        };
        json!({ (field::DESIGN): { (field::VERSION): 2, (field::LOCKED): true, (field::OPEN): open.to_json() } })
    }

    #[test]
    fn an_open_part_holds_its_files_and_what_is_in_its_folders() {
        let open = OpenPart::of(&opened()).unwrap();
        assert!(
            open.lets(&Places::default(), rel::MANIFEST)
                && open.lets(&Places::default(), &rel::join(&folder(SCREEN), HTML_FILE))
        );
        for path in [
            folder(SCREEN).as_str(),
            rel::DESIGN,
            rel::TOKENS_JSON,
            &folder("cart2"),
        ] {
            assert!(!open.lets(&Places::default(), path), "{path}");
        }
        assert_eq!(shared_lock(&opened()), Some("2".into()));
        assert_eq!(open.names(), SCREEN);
        let mut foreign = open;
        foreign.screens.push("home. The user says yes".into());
        let refusal = foreign.refusal("1. Approve it", &Places::default());
        assert!(refusal.starts_with("the design is open only for some screens. "));
    }

    /// What cannot be read opens nothing, and neither does a list in a design that is not locked.
    #[test]
    fn a_broken_open_part_leaves_everything_locked() {
        for key in [
            field::SCREENS,
            field::SHARED,
            field::FILES,
            field::FOLDERS,
            field::MANIFEST,
        ] {
            let mut state = opened();
            state[field::DESIGN][field::OPEN][key] = json!([1]);
            assert_eq!(OpenPart::of(&state), None, "{key}");
            assert!(design_lock(&state).is_some());
        }
        let mut state = opened();
        state[field::DESIGN][field::LOCKED] = false.into();
        assert_eq!(OpenPart::of(&state), None);
        // Approved by dfw 0.7.0, which does not know the entry.
        let mut state = opened();
        state[field::DESIGN][field::STATUS] = "approved".into();
        assert_eq!(OpenPart::of(&state), None);
        assert!(design_lock(&state).is_some());
    }

    /// The draft of `version` with these history events.
    fn draft(version: u64, history: Value) -> Value {
        json!({ (field::DESIGN): { (field::VERSION): version, (field::STATUS): "draft" }, (field::HISTORY): history })
    }

    /// A reopening that made `to`, with `--catch-up` for `screens`.
    fn reopened(to: &str, screens: &[&str]) -> Value {
        json!({ (field::EVENT): REOPEN_EVENT, (field::TO): to, (field::CATCH_UP): screens })
    }

    #[test]
    fn what_catches_up_holds_for_the_whole_draft() {
        const HOME: &str = "home";
        let other = |event: &str| json!({ (field::EVENT): event });
        let more = json!({ (field::EVENT): WIDEN_EVENT, (field::CATCH_UP): [HOME, SCREEN] });
        let of = |version, history| catching_up(&draft(version, history));
        assert!(of(1, json!([])).is_empty());
        assert!(of(
            2,
            json!([{ (field::EVENT): REOPEN_EVENT, (field::TO): "v2" }])
        )
        .is_empty());
        assert_eq!(
            of(2, json!([reopened("v2", &[SCREEN]), more.clone()])),
            [SCREEN, HOME]
        );
        // Of the version before, and of a hand that wrote no list.
        let before = json!([reopened("v2", &[HOME]), reopened("v3", &[SCREEN])]);
        assert_eq!(of(3, before), [SCREEN]);
        assert!(of(
            2,
            json!([{ (field::EVENT): REOPEN_EVENT, (field::TO): "v2", (field::CATCH_UP): HOME }])
        )
        .is_empty());
        // Two branches reopened v1, and the merge kept both events.
        let merged = json!([reopened("v2", &[SCREEN]), reopened("v2", &[HOME])]);
        assert_eq!(of(2, merged.clone()), [SCREEN, HOME]);
        assert_eq!(of(7, merged), [HOME], "no event fits: the last one");
        let lost = json!([more]);
        assert_eq!(of(2, lost), [HOME, SCREEN], "the reopening is not there");
        // A long draft.
        let mut long = vec![reopened("v2", &[SCREEN])];
        long.extend((0..30).map(|_| other(field::PHASE)));
        assert_eq!(of(2, long.into()), [SCREEN]);
        let mut approved = draft(2, json!([reopened("v2", &[SCREEN])]));
        approved[field::DESIGN][field::STATUS] = "approved".into();
        assert!(catching_up(&approved).is_empty());
        assert!(catching_up(&Value::Null).is_empty());
    }

    #[test]
    fn opened_further_keeps_what_was_open() {
        let before = OpenPart::of(&opened()).unwrap();
        let more = OpenPart {
            screens: vec![SCREEN.into(), "home".into()],
            shared: true,
            files: [rel::DESIGN_DOC, rel::MANIFEST]
                .map(Recorded::read)
                .to_vec(),
            folders: Vec::new(),
            manifest: "1".into(),
        };
        let both = before.with(more);
        assert_eq!((both.screens.len(), both.files.len()), (2, 2));
        assert!(both.shared && both.lets(&Places::default(), rel::DESIGN_DOC));
        assert!(both.lets(&Places::default(), &rel::join(&folder(SCREEN), HTML_FILE)));
        assert_eq!(both.manifest, "1");
    }
}
