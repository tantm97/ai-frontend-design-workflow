//! `design/tracking.json`: per screen its links (requirements, tickets, changes) and where the
//! implementation stands. It lies beside the approved design and is no part of it, so it changes
//! while the design is locked. dfw writes it, nobody else: `dfw approve G4` stands on it.
//!
//! Whether a mark is stale is worked out from the files each time ([`Row::stale`]), never stored.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::LazyLock;

use serde_json::{json, Map, Value};

use crate::browser::layout_check::states_of;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::lock;
use crate::core::paths::{file, in_design, project_paths, rel, Places, Project};
use crate::core::shown::is_unseen;
use crate::core::state::{approved_versions, design_lock, OpenPart};
use crate::core::util::{now_iso, read_json, write_json_inside, RESERVED_KEYS};
use crate::design::malformed;
use crate::design::manifest::Screen;
use crate::design::pages::Apps;
use crate::design::screen_files::{is_shared, Design, ScreenFiles};
use crate::workflow::approved_tree::ignore_cache;
use crate::workflow::lock::{
    content_hash, differences, hash_of, lock_of, Difference, Found, LockedFile,
};
use crate::workflow::state::{field as state_key, require_state};

/// The keys of the file, and of a screen as the commands print it.
pub mod field {
    pub const SCHEMA: &str = "schema";
    pub const SCREENS: &str = "screens";
    pub const LINKS: &str = "links";
    pub const REQUIREMENTS: &str = "requirements";
    pub const TICKETS: &str = "tickets";
    pub const CHANGES: &str = "changes";
    pub const IMPLEMENTATION: &str = "implementation";
    pub const STATUS: &str = "status";
    pub const ROUTE: &str = "route";
    /// The approved version the mark was made for.
    pub const VERSION: &str = "version";
    pub const AT: &str = "at";
    pub const DESIGN_HASH: &str = "designHash";
    /// The same over what the screen shares with no other: its entry and its page.
    pub const OWN_HASH: &str = "ownHash";
    /// The last comparison of the app with the approved design (`dfw verify`).
    pub const CHECK: &str = "check";
    /// The largest share of pixels that differed over the breakpoints, 0 to 1.
    pub const DIFFERS: &str = "differs";
    /// The states compared beside the default one, each with its share; only when there were any.
    pub const STATES: &str = "states";
    /// When a state was compared that was not in the last run; only when there is one.
    pub const STATES_AT: &str = "statesAt";
    /// When the app was last tried again and its page not seen or not recorded: the shares are then
    /// those of an earlier run. Only until the next comparison.
    pub const NOT_SEEN_AT: &str = "notSeenAt";
    /// Printed only: the screen, and whether its design has changed since the mark.
    pub const ID: &str = "id";
    pub const STALE: &str = "stale";
    /// Printed only: the change is one of a shared part; only when it is.
    pub const STALE_SHARED: &str = "staleShared";
    /// Printed only: the states of the design that have no share; only when there are any, of a
    /// screen that was compared or is `verified`.
    pub const NOT_COMPARED: &str = "statesNotCompared";
}

mod once;

/// The number of the file's form.
const SCHEMA: u64 = 1;
/// The longest value of a link or a route.
const MAX_TEXT: usize = 200;
/// The kinds of links, in the order they are written and printed.
pub const LINKS: [&str; 3] = [field::REQUIREMENTS, field::TICKETS, field::CHANGES];

/// Where the implementation of a screen stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Started,
    Implemented,
    /// Compared with the approved design.
    Verified,
}

impl Progress {
    pub const ALL: [Progress; 3] = [Self::Started, Self::Implemented, Self::Verified];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Started => "in-progress",
            Self::Implemented => "implemented",
            Self::Verified => "verified",
        }
    }

    pub fn parse(name: &str) -> Option<Progress> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    /// It says that the app was built from the approved design.
    fn needs_approval(self) -> bool {
        self != Self::Started
    }
}

/// What a command does to the screens it names.
#[derive(Debug, Clone)]
pub enum Edit {
    /// Values per kind of link ([`LINKS`]).
    Link(Vec<(&'static str, Vec<String>)>),
    Unlink(Vec<(&'static str, Vec<String>)>),
    /// `None` removes the mark.
    Mark {
        progress: Option<Progress>,
        route: Option<String>,
    },
}

/// A comparison to keep ([`record_check`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The approved design the app was compared with.
    pub stamp: Stamp,
    /// The path of the page, without host, query and fragment.
    pub route: String,
    pub differs: f64,
    /// The states that were compared too, each with its share.
    pub states: Vec<(String, f64)>,
    /// The states that were tried and not reached: a share from before is no longer true.
    pub lost: Vec<String>,
}

/// The last comparison of a screen as the commands print it. It is no mark: nobody has to have
/// looked at the images.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub version: String,
    pub at: String,
    pub route: String,
    pub differs: f64,
    pub states: Vec<(String, f64)>,
    /// The states that were compared before `at`, each with its time.
    pub states_at: Vec<(String, String)>,
    /// The last try after `at`, when it did not see or record the page.
    pub not_seen_at: Option<String>,
    /// The design of the screen is another one than when it was compared.
    pub stale: bool,
}

/// One screen as the commands print it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub progress: Option<Progress>,
    pub version: Option<String>,
    pub at: Option<String>,
    pub route: Option<String>,
    /// The design of the screen is another one than when it was marked.
    pub stale: bool,
    /// It is `stale` by a part it shares with other screens alone; its own page is as it was.
    pub stale_shared: bool,
    /// The states nobody compared, of a screen that was compared or is `verified`.
    pub not_compared: Vec<String>,
    /// Values per kind of link ([`LINKS`]), each kind there.
    pub links: Vec<(&'static str, Vec<String>)>,
    pub check: Option<Check>,
}

impl Row {
    /// The app was compared with the design as it is.
    pub fn is_checked(&self) -> bool {
        self.progress == Some(Progress::Verified) && !self.stale
    }

    pub fn to_json(&self) -> Value {
        let mut links = Map::new();
        for (kind, values) in &self.links {
            links.insert(kind.to_string(), json!(values));
        }
        let mut row = json!({
            (field::ID): self.id,
            (field::STATUS): self.progress.map(Progress::name),
            (field::VERSION): self.version,
            (field::AT): self.at,
            (field::STALE): self.stale,
            (field::ROUTE): self.route,
            (field::LINKS): links,
            (field::CHECK): self.check.as_ref().map(|check| {
                let mut one = json!({
                    (field::VERSION): check.version,
                    (field::AT): check.at,
                    (field::ROUTE): check.route,
                    (field::DIFFERS): check.differs,
                    (field::STALE): check.stale,
                });
                // Those of another design are in `statesNotCompared`.
                let at = if check.stale { &[] } else { &check.states_at[..] };
                add_states(&mut one, &check.states, at);
                if let Some(at) = &check.not_seen_at {
                    one[field::NOT_SEEN_AT] = json!(at);
                }
                one
            }),
        });
        if self.stale_shared {
            row[field::STALE_SHARED] = json!(true);
        }
        if !self.not_compared.is_empty() {
            row[field::NOT_COMPARED] = json!(self.not_compared);
        }
        row
    }
}

/// The states of a comparison, when it has any, and when the older ones were compared.
fn add_states(check: &mut Value, states: &[(String, f64)], at: &[(String, String)]) {
    if !states.is_empty() {
        let states = states
            .iter()
            .map(|(name, share)| (name.clone(), json!(share)));
        check[field::STATES] = Value::Object(states.collect());
    }
    if !at.is_empty() {
        let at = at.iter().map(|(name, at)| (name.clone(), json!(at)));
        check[field::STATES_AT] = Value::Object(at.collect());
    }
}

/// The comparison `block` of the file; `stale` is not in it.
fn check_of(block: &Value) -> Check {
    let given = |key: &str| Some(block.get(key)?.as_str()?.to_string());
    let text = |key: &str| given(key).unwrap_or_default();
    let of_states = |key: &str| {
        let all = block.get(key).and_then(Value::as_object);
        all.into_iter().flatten()
    };
    Check {
        version: text(field::VERSION),
        at: text(field::AT),
        route: text(field::ROUTE),
        differs: block
            .get(field::DIFFERS)
            .and_then(Value::as_f64)
            .unwrap_or_default(),
        states: of_states(field::STATES)
            .filter_map(|(name, share)| Some((name.clone(), share.as_f64()?)))
            .collect(),
        states_at: of_states(field::STATES_AT)
            .filter_map(|(name, at)| Some((name.clone(), at.as_str()?.to_string())))
            .collect(),
        not_seen_at: given(field::NOT_SEEN_AT),
        stale: false,
    }
}

/// The comparison of `entry` with the design `stamp` names, when there is one.
fn check_with(entry: Option<&Value>, stamp: &Stamp) -> Option<Check> {
    let block = entry?.get(field::CHECK)?;
    let hash = block.get(field::DESIGN_HASH).and_then(Value::as_str);
    (hash == Some(stamp.design_hash.as_str())).then(|| check_of(block))
}

/// The comparison of the screen `id` that was made with the design `stamp` names.
pub fn last_check(root: &Project, id: &str, stamp: &Stamp) -> Result<Option<Check>, DfwError> {
    Ok(check_with(read(root)?.get(id), stamp))
}

/// The states of the screen `id` whose shares were made with the design `stamp` names.
pub fn compared_states(root: &Project, id: &str, stamp: &Stamp) -> Result<Vec<String>, DfwError> {
    let states = last_check(root, id, stamp)?.map_or_else(Vec::new, |check| check.states);
    Ok(states.into_iter().map(|(name, _)| name).collect())
}

/// Every screen of the design that is neither an exploration nor archived, in the order of the
/// manifest, and the screens of the tracking file the manifest does not have.
pub struct Overview {
    pub rows: Vec<Row>,
    pub unknown: Vec<String>,
    /// Set when `rows` are the screens of one app only.
    pub app: Option<OfApp>,
}

/// The app an [`Overview`] is of.
pub struct OfApp {
    pub name: String,
    /// The screens on no page that names an app: they are in no app's overview.
    pub without: Vec<String>,
}

/// Read the design and the tracking file of the project `root`; nothing is written.
pub fn overview(root: &Project) -> Result<Overview, DfwError> {
    overview_of(root, None)
}

/// [`overview`] of the screens of the app `app`, or of all of them.
pub fn overview_of(root: &Project, app: Option<&str>) -> Result<Overview, DfwError> {
    let design = Design::read(root)?;
    let (of_app, app) = match app {
        Some(name) => {
            let apps = Apps::read(&root.places, design.manifest())?;
            let screens = apps.screens_of(name)?.to_vec();
            let name = name.trim().to_string();
            let without = apps.without;
            (Some(screens), Some(OfApp { name, without }))
        }
        None => (None, None),
    };
    let wanted = |id: &str| {
        let ids = of_app.as_ref();
        ids.is_none_or(|ids| ids.iter().any(|of| of == id))
    };
    let tracked = read(root)?;
    let mut hashes = Hashes::new(&design);
    let mut rows = Vec::new();
    for (id, screen) in design.screens() {
        if !screen.is_left_out() && wanted(id) {
            rows.push(row(&mut hashes, id, Some(screen), tracked.get(id))?);
        }
    }
    let known: BTreeSet<&str> = design.screens().map(|(id, _)| id).collect();
    let unknown = tracked.keys().filter(|id| !known.contains(id.as_str()));
    Ok(Overview {
        rows,
        unknown: unknown.cloned().collect(),
        app,
    })
}

/// Where a screen stands, in words: `verified at v1, and its design has changed since`.
pub fn standing(row: &Row) -> String {
    let status = row.progress.map_or("not started", Progress::name);
    let version = row.version.as_ref();
    let at = version.map_or(String::new(), |v| format!(" at {v}"));
    let stale = match (row.stale, row.stale_shared) {
        (false, _) => "",
        (true, false) => ", and its design has changed since",
        (true, true) => ", and a part it shares with other screens (a component, a token or a style) has changed since",
    };
    format!("{status}{at}{stale}")
}

/// The routes of the marks, by screen.
pub fn routes(root: &Project) -> Result<BTreeMap<String, String>, DfwError> {
    let route = |entry: &Value| {
        let mark = entry.get(field::IMPLEMENTATION)?;
        Some(mark.get(field::ROUTE)?.as_str()?.to_string())
    };
    let tracked = read(root)?.into_iter();
    Ok(tracked
        .filter_map(|(id, entry)| Some((id, route(&entry)?)))
        .collect())
}

/// Say in the comparison of the screen `id` with the design `stamp` names and the page `route` that
/// the app was tried again there and not seen, or not recorded: its shares stay, those of the states
/// too, and are told as of an earlier run until the next comparison takes their place.
pub fn note_not_seen(root: &Project, id: &str, stamp: &Stamp, route: &str) -> Result<(), DfwError> {
    let holds =
        |entry: Option<&Value>| check_with(entry, stamp).is_some_and(|check| check.route == route);
    // Without one nothing is written, and no lock is taken.
    if !holds(read(root)?.get(id)) {
        return Ok(());
    }
    let _held = hold(root)?;
    let mut tracked = read(root)?;
    if !holds(tracked.get(id)) {
        return Ok(());
    }
    if let Some(entry) = tracked.get_mut(id) {
        entry[field::CHECK][field::NOT_SEEN_AT] = now_iso().into();
    }
    write(root, &tracked)
}

/// Keep the comparison of the screen `id` in place of the one before; its links and its mark
/// stay, and so do the shares of the states that were not in this run, as long as the design, its
/// states and the page are those they were compared with. `false` when the design of the screen is no longer the one it was
/// compared with, and nothing is written then.
pub fn record_check(root: &Project, id: &str, checked: &Checked) -> Result<bool, DfwError> {
    ignore_cache(root)?;
    let _held = hold(root)?;
    let mut tracked = read(root)?;
    let design = Design::read(root)?;
    let ids = [id.to_string()];
    let now = approved_screens(root, &design, &ids, &MARK);
    if !can_be_key(id) {
        return Err(no_key(&root.places, id));
    }
    if now.is_ok_and(|now| now.get(id) == Some(&checked.stamp)) {
        let mut check = json!({
            (field::VERSION): checked.stamp.version,
            (field::AT): now_iso(),
            (field::DESIGN_HASH): checked.stamp.design_hash,
            (field::ROUTE): checked.route,
            (field::DIFFERS): checked.differs,
        });
        let (mut states, mut at) = (checked.states.clone(), Vec::new());
        let before = check_with(tracked.get(id), &checked.stamp);
        // Another page (another order, say) is another comparison.
        if let Some(before) = before.filter(|before| before.route == checked.route) {
            let screen = design.screens().find(|(of, _)| *of == id);
            let known = screen.map_or_else(Vec::new, |(_, screen)| {
                states_of(screen.value(), design.manifest())
            });
            for (name, share) in before.states {
                let now = states.iter().map(|(name, _)| name).chain(&checked.lost);
                if now.into_iter().any(|now| *now == name) || !known.contains(&name) {
                    continue;
                }
                let own = before.states_at.iter().find(|(of, _)| *of == name);
                at.push((name.clone(), own.map_or(&before.at, |(_, at)| at).clone()));
                states.push((name, share));
            }
        }
        // One order whatever the runs were, so the file changes only where a share does.
        states.sort_by(|(a, _), (b, _)| a.cmp(b));
        at.sort();
        add_states(&mut check, &states, &at);
        // What `read` refuses is never written: the file would be of no use from then on.
        checked_shape(&root.places, &check, field::CHECK).map_err(|_| {
            DfwError::new("the comparison holds a text that cannot be kept (a control or an invisible character)")
        })?;
        let entry = tracked.entry(ids[0].clone()).or_insert_with(|| json!({}));
        entry[field::CHECK] = check;
        write(root, &tracked)?;
        return Ok(true);
    }
    Ok(false)
}

/// The lock of the file, for a change that reads it first.
fn hold(root: &Path) -> Result<lock::Lock, DfwError> {
    lock::acquire(
        &root.join(rel::CACHE).join("tracking.lock"),
        &lock::STANDARD,
    )
}

/// Change the screens `ids`, all of them or none, and give them as they are then.
pub fn edit(root: &Project, ids: &[String], edit: &Edit) -> Result<Vec<Row>, DfwError> {
    check_values(edit)?;
    ignore_cache(root)?;
    let _held = hold(root)?;
    let design = Design::read(root)?;
    let before = read(root)?;
    let screens: BTreeMap<&str, Screen> = design.screens().collect();
    // What is left of a screen that is no longer in the design can still be cleared away.
    let clears = matches!(edit, Edit::Unlink(_) | Edit::Mark { progress: None, .. });
    let bad = |id: &&String| screens.contains_key(id.as_str()) && !can_be_key(id);
    if let Some(id) = ids.iter().find(bad) {
        return Err(no_key(&root.places, id));
    }
    let known = |id: &String| {
        !RESERVED_KEYS.contains(&id.as_str())
            && (screens.contains_key(id.as_str()) || (clears && before.contains_key(id)))
    };
    if let Some(id) = ids.iter().find(|id| !known(id)) {
        return Err(no_screen(&root.places, &design, id));
    }
    let mut hashes = Hashes::new(&design);
    let stamps = match edit {
        Edit::Mark {
            progress: Some(progress),
            ..
        } if progress.needs_approval() => stamps(root, &mut hashes, ids, &MARK)?,
        _ => BTreeMap::new(),
    };
    let mut after = before.clone();
    for id in ids {
        let entry = after.entry(id.clone()).or_insert_with(|| json!({}));
        change(entry, edit, stamps.get(id.as_str()));
        if entry.as_object().is_some_and(Map::is_empty) {
            after.remove(id);
        }
    }
    if after != before {
        write(root, &after)?;
    }
    let mut rows = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if !ids[..i].contains(id) {
            let screen = screens.get(id.as_str()).copied();
            rows.push(row(&mut hashes, id, screen, after.get(id))?);
        }
    }
    Ok(rows)
}

fn no_key(places: &Places, id: &str) -> DfwError {
    DfwError::new(format!(
        "The screen {id:?} cannot be tracked under this id. Give it a plain one in {} (small letters, digits, \"-\").",
        places.design(in_design::MANIFEST)
    ))
}

fn no_screen(places: &Places, design: &Design, id: &str) -> DfwError {
    let names: Vec<&str> = design.screens().map(|(id, _)| id).collect();
    DfwError::new(format!(
        "No screen \"{id}\" in {}. Screens: {}.",
        places.design(in_design::MANIFEST),
        names.join(", ")
    ))
}

/// The approved design a screen is as: its last version, and the hash of the screen's own files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub version: String,
    pub design_hash: String,
    /// The hash of what it shares with no other screen.
    pub own_hash: String,
}

/// What a command says when a screen is not as it was approved: the ends of the sentences that
/// differ from one command to the next.
pub struct Refusal {
    /// After "No design is approved yet (G2), so ".
    pub unapproved: &'static str,
    /// After "These screens are not as design v1 was approved, so ".
    pub changed: &'static str,
    /// The last sentence.
    pub end: &'static str,
}

const MARK: Refusal = Refusal {
    unapproved: "no screen can be built from it. Until then: --status in-progress.",
    changed: "a mark would not say what they were built from",
    end: "Nothing was recorded.",
};

/// The stamps of the screens `ids`, which are all in the design and as they were approved; else
/// the refusal that names each one that is not, with the files.
pub fn approved_screens(
    root: &Project,
    design: &Design,
    ids: &[String],
    refusal: &Refusal,
) -> Result<BTreeMap<String, Stamp>, DfwError> {
    let known: BTreeSet<&str> = design.screens().map(|(id, _)| id).collect();
    if let Some(id) = ids.iter().find(|id| !known.contains(id.as_str())) {
        return Err(no_screen(&root.places, design, id));
    }
    stamps(root, &mut Hashes::new(design), ids, refusal)
}

/// [`approved_screens`] with the hashes the caller has; a screen the design does not have is
/// passed over.
fn stamps(
    root: &Project,
    hashes: &mut Hashes,
    ids: &[String],
    refusal: &Refusal,
) -> Result<BTreeMap<String, Stamp>, DfwError> {
    let screens: BTreeMap<&str, Screen> = hashes.design.screens().collect();
    let state = require_state(root)?;
    let last = approved_versions(&state)
        .and_then(Value::as_array)
        .and_then(|all| all.last())
        .ok_or_else(|| {
            DfwError::new(format!(
                "No design is approved yet (G2), so {}",
                refusal.unapproved
            ))
        })?;
    let version = js::to_string(last.get(state_key::VERSION));
    let Found::Lock(lock) = lock_of(&project_paths(root), last)? else {
        return Err(DfwError::new(format!(
            "The lock of design {version} is missing, cannot be read or is of another design, so dfw cannot tell what was approved. \"dfw verify-snapshot\" says what is wrong; \"git checkout -- {}\" brings the committed one back.",
            root.design(in_design::APPROVAL_LOCK)
        )));
    };
    let changed = differences(root, &lock)?;
    let of_all = |d: &&Difference| concerns_all(d, &changed, hashes.design);
    let of_all: Vec<String> = changed
        .iter()
        .filter(of_all)
        .map(|d| d.file(root))
        .collect();
    let mut stamps = BTreeMap::new();
    let mut refused = Vec::new();
    for id in ids {
        let Some(screen) = screens.get(id.as_str()) else {
            continue;
        };
        let files = hashes.design.files_of(*screen)?;
        let touching = changed.iter().filter(|d| concerns(d, &files));
        let mut touching: Vec<String> = touching.map(|d| d.file(root)).collect();
        touching.extend(of_all.iter().cloned());
        if touching.is_empty() {
            let design_hash = hashes.of(*screen, &files)?;
            let own_hash = hashes.own(*screen, &files)?;
            let version = version.clone();
            stamps.insert(
                id.clone(),
                Stamp {
                    version,
                    design_hash,
                    own_hash,
                },
            );
        } else {
            refused.push(format!("  {id}: {}", touching.join(", ")));
        }
    }
    if refused.is_empty() {
        return Ok(stamps);
    }
    // A design that is open in part is a draft too.
    let way = if design_lock(&state).is_some() && OpenPart::of(&state).is_none() {
        "Put the approved files back (\"git checkout -- <file>\"), or, when the user wants the change, run \"dfw reopen --reason <why>\" and approve it."
    } else {
        "Approve the change first (\"dfw approve G2\"), or put the approved files back."
    };
    Err(DfwError::new(format!(
        "These screens are not as design {version} was approved, so {}:\n{}\n{way} {}",
        refusal.changed,
        refused.join("\n"),
        refusal.end
    )))
}

/// Whether a difference from the lock can change any screen: a lock that was edited says nothing of
/// what was approved, the manifest says what each one is,
/// and a generated file is in every page. One whose sources changed too was written again from
/// them, and the sources say which screens that touches.
fn concerns_all(difference: &Difference, changed: &[Difference], design: &Design) -> bool {
    let path_of = |d: &Difference| match d {
        Difference::Modified(path) | Difference::Added(path) | Difference::Missing(path) => {
            Some(path.clone())
        }
        Difference::Link(_) | Difference::NoLock(_) => None,
    };
    let Some(path) = path_of(difference) else {
        return false;
    };
    if [file::MANIFEST, file::APPROVAL_LOCK].contains(&path.as_str()) {
        return true;
    }
    design.source_of(&path).is_some_and(|folder| {
        let mut others = changed.iter().filter_map(path_of).filter(|p| *p != path);
        !others.any(|p| rel::under(&folder, &p))
    })
}

/// Whether a difference from the lock changes a screen with these files. A link among them is
/// covered by no approval, whatever it leads to.
fn concerns(difference: &Difference, files: &ScreenFiles) -> bool {
    match difference {
        Difference::Modified(path) | Difference::Added(path) => files.files.contains(path),
        Difference::Missing(path) => files.misses(path),
        Difference::Link(_) | Difference::NoLock(_) => true,
    }
}

/// Apply `edit` to the entry of one screen; keys dfw does not know stay.
fn change(entry: &mut Value, edit: &Edit, stamp: Option<&Stamp>) {
    let Value::Object(entry) = entry else { return };
    let (values, add) = match edit {
        Edit::Link(values) => (values, true),
        Edit::Unlink(values) => (values, false),
        Edit::Mark { progress, route } => {
            mark(entry, *progress, route.as_deref(), stamp);
            return;
        }
    };
    let mut links = match entry.get(field::LINKS) {
        Some(Value::Object(links)) => links.clone(),
        _ => Map::new(),
    };
    for (kind, values) in values {
        let mut list = texts(links.get(*kind));
        if add {
            list.extend(values.iter().cloned());
        } else {
            list.retain(|value| !values.contains(value));
        }
        let mut once = BTreeSet::new();
        list.retain(|value| once.insert(value.clone()));
        if list.is_empty() {
            links.shift_remove(*kind);
        } else {
            links.insert(kind.to_string(), json!(list));
        }
    }
    if links.is_empty() {
        entry.shift_remove(field::LINKS);
    } else {
        entry.insert(field::LINKS.into(), Value::Object(links));
    }
}

/// Write a mark in place of the one before; its route stays until another one is given. Without a
/// mark the comparison goes too.
fn mark(
    entry: &mut Map<String, Value>,
    progress: Option<Progress>,
    route: Option<&str>,
    stamp: Option<&Stamp>,
) {
    let Some(progress) = progress else {
        entry.shift_remove(field::IMPLEMENTATION);
        entry.shift_remove(field::CHECK);
        return;
    };
    let mut mark = match entry.get(field::IMPLEMENTATION) {
        Some(Value::Object(mark)) => mark.clone(),
        _ => Map::new(),
    };
    for key in [field::VERSION, field::DESIGN_HASH, field::OWN_HASH] {
        mark.shift_remove(key);
    }
    mark.insert(field::STATUS.into(), progress.name().into());
    if let Some(route) = route {
        mark.insert(field::ROUTE.into(), route.into());
    }
    mark.insert(field::AT.into(), now_iso().into());
    if let Some(stamp) = stamp {
        mark.insert(field::VERSION.into(), stamp.version.clone().into());
        mark.insert(field::DESIGN_HASH.into(), stamp.design_hash.clone().into());
        mark.insert(field::OWN_HASH.into(), stamp.own_hash.clone().into());
    }
    entry.insert(field::IMPLEMENTATION.into(), Value::Object(mark));
}

/// One screen of the tracking file (`entry`) as it is printed. `screen` is `None` for one the
/// design no longer has.
fn row(
    hashes: &mut Hashes,
    id: &str,
    screen: Option<Screen>,
    entry: Option<&Value>,
) -> Result<Row, DfwError> {
    let mark = entry.and_then(|entry| entry.get(field::IMPLEMENTATION));
    let check = entry.and_then(|entry| entry.get(field::CHECK));
    let text_of = |block: Option<&Value>, key: &str| Some(block?.get(key)?.as_str()?.to_string());
    let text = |key: &str| text_of(mark, key);
    let then = [mark, check].map(|block| text_of(block, field::DESIGN_HASH));
    let now = match screen {
        Some(screen) if then.iter().any(Option::is_some) => {
            let files = hashes.design.files_of(screen)?;
            Some(hashes.of(screen, &files)?)
        }
        _ => None,
    };
    let [stale, check_stale] = then.map(|then| then.is_some() && then != now);
    let stale_shared = match (screen, text(field::OWN_HASH)) {
        (Some(screen), Some(own)) if stale => {
            let files = hashes.design.files_of(screen)?;
            hashes.own(screen, &files)? == own
        }
        _ => false,
    };
    let check = check.map(|block| Check {
        stale: check_stale,
        ..check_of(block)
    });
    let links = entry.and_then(|entry| entry.get(field::LINKS));
    let progress = text(field::STATUS).as_deref().and_then(Progress::parse);
    let mut not_compared = match screen {
        Some(screen) if check.is_some() || progress == Some(Progress::Verified) => {
            states_of(screen.value(), hashes.design.manifest())
        }
        _ => Vec::new(),
    };
    // Shares of another drawing compare nothing.
    if let Some(check) = check.as_ref().filter(|check| !check.stale) {
        not_compared.retain(|state| !check.states.iter().any(|(name, _)| name == state));
    }
    Ok(Row {
        id: id.to_string(),
        progress,
        version: text(field::VERSION),
        at: text(field::AT),
        route: text(field::ROUTE),
        stale,
        stale_shared,
        not_compared,
        links: LINKS
            .map(|kind| (kind, texts(links.and_then(|links| links.get(kind)))))
            .to_vec(),
        check,
    })
}

fn texts(list: Option<&Value>) -> Vec<String> {
    let list = list.and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// The hash over a screen's files, each file read once for all screens.
struct Hashes<'a> {
    design: &'a Design,
    files: HashMap<String, String>,
}

impl<'a> Hashes<'a> {
    fn new(design: &'a Design) -> Self {
        Hashes {
            design,
            files: HashMap::new(),
        }
    }

    /// The hash the lock would have over these files alone, with what the manifest asks of the
    /// screen in the place of the manifest.
    fn of(&mut self, screen: Screen, files: &ScreenFiles) -> Result<String, DfwError> {
        self.over(screen, files.files.iter())
    }

    /// [`Hashes::of`] without the files other screens have too: tokens, styles and components.
    fn own(&mut self, screen: Screen, files: &ScreenFiles) -> Result<String, DfwError> {
        let masters = rel::join(file::SYSTEM, file::COMPONENTS);
        let own = files.files.iter();
        self.over(
            screen,
            own.filter(|path| !is_shared(path) && !rel::under(&masters, path)),
        )
    }

    fn over<'p>(
        &mut self,
        screen: Screen,
        files: impl Iterator<Item = &'p String>,
    ) -> Result<String, DfwError> {
        let mut listed = vec![LockedFile {
            path: file::MANIFEST.into(),
            sha256: self.design.entry_hash(screen),
            blob: None,
        }];
        for path in files {
            let sha256 = match self.files.get(path) {
                Some(known) => known.clone(),
                None => {
                    let file = self.design.folder().join(path);
                    let bytes = fs::read(&file).map_err(|err| DfwError::at(&file, &err))?;
                    let hash = content_hash(&bytes);
                    self.files.insert(path.clone(), hash.clone());
                    hash
                }
            };
            listed.push(LockedFile {
                path: path.clone(),
                sha256,
                blob: None,
            });
        }
        Ok(hash_of(&listed))
    }
}

/* ------------------------------------------------------------------ the file */

/// The screens of the file by id; none when there is no file.
fn read(root: &Project) -> Result<BTreeMap<String, Value>, DfwError> {
    let unread = |why: String, merged: bool| {
        let way = if merged {
            "It holds one block per screen: keep the blocks of both sides. When both changed the same screen, make one block of the two with the links of both, and mark the screen again."
        } else {
            "Correct it, or bring the last good one back from version control."
        };
        DfwError::new(format!(
            "{} cannot be read, and dfw does not write over it: {why}. {way}",
            root.design(in_design::TRACKING)
        ))
    };
    let place = root.join(root.design(in_design::TRACKING));
    // Reading a pipe or a device, also through a link, can last for ever.
    if fs::metadata(&place).is_ok_and(|found| !found.is_file()) {
        return Err(unread("it is not a file".into(), false));
    }
    let text = match fs::read_to_string(place) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(unread(err.to_string(), false)),
    };
    let conflict = text.lines().any(|line| line.starts_with("<<<<<<<"));
    let doc = once::parse(&text).map_err(|err| {
        let why = err.to_string();
        let merged = conflict || why.contains(once::TWICE);
        unread(why, merged)
    })?;
    let schema = doc.get(field::SCHEMA).and_then(Value::as_u64);
    if let Some(later) = schema.filter(|number| *number > SCHEMA) {
        return Err(DfwError::new(format!(
            "{} was written by a newer dfw (schema {later}; this dfw reads {SCHEMA}). Update the dfw plugin in your AI tool, then run \"dfw setup --binary\".",
            root.design(in_design::TRACKING)
        )));
    }
    if schema != Some(SCHEMA) {
        let what = format!("\"{}\" must be {SCHEMA}", field::SCHEMA);
        return Err(malformed(&root.design(in_design::TRACKING), &what));
    }
    let screens = object(&root.places, &doc, "", field::SCREENS)?;
    for (id, entry) in screens {
        let at = format!("{}.{id}", field::SCREENS);
        if !entry.is_object() || !plain(id) {
            return Err(must_be(&root.places, &at, "an object, under a plain name"));
        }
        for kind in LINKS {
            let links = object(&root.places, entry, &at, field::LINKS)?;
            let list = links.get(kind).map_or(Some(true), |list| {
                Some(list.as_array()?.iter().all(is_plain_text))
            });
            if list != Some(true) {
                return Err(must_be(
                    &root.places,
                    &format!("{at}.{}.{kind}", field::LINKS),
                    "a list of texts",
                ));
            }
        }
        if let Some(check) = entry.get(field::CHECK) {
            checked_shape(&root.places, check, &format!("{at}.{}", field::CHECK))?;
        }
        let mark = object(&root.places, entry, &at, field::IMPLEMENTATION)?;
        let at = format!("{at}.{}", field::IMPLEMENTATION);
        if mark.is_empty() {
            continue;
        }
        let progress = mark.get(field::STATUS).and_then(Value::as_str);
        let Some(progress) = progress.and_then(Progress::parse) else {
            let names = Progress::ALL.map(Progress::name).join(", ");
            return Err(must_be(
                &root.places,
                &format!("{at}.{}", field::STATUS),
                &format!("one of {names}"),
            ));
        };
        for key in [field::ROUTE, field::VERSION, field::AT, field::DESIGN_HASH] {
            let needed =
                progress.needs_approval() && [field::VERSION, field::DESIGN_HASH].contains(&key);
            if !mark.get(key).map_or(!needed, is_plain_text) {
                return Err(must_be(&root.places, &format!("{at}.{key}"), "a text"));
            }
        }
    }
    Ok(screens
        .iter()
        .map(|(id, entry)| (id.clone(), entry.clone()))
        .collect())
}

/// Refuse a comparison (`check`, at `at`) that is not as [`record_check`] writes it.
fn checked_shape(places: &Places, check: &Value, at: &str) -> Result<(), DfwError> {
    if !check.is_object() {
        return Err(must_be(places, at, "an object"));
    }
    for key in [field::VERSION, field::AT, field::DESIGN_HASH, field::ROUTE] {
        if !check.get(key).is_some_and(is_plain_text) {
            return Err(must_be(places, &format!("{at}.{key}"), "a text"));
        }
    }
    if !check.get(field::NOT_SEEN_AT).is_none_or(is_plain_text) {
        let at = format!("{at}.{}", field::NOT_SEEN_AT);
        return Err(must_be(places, &at, "a text"));
    }
    let is_share = |share: Option<&Value>| {
        let share = share.and_then(Value::as_f64);
        share.is_some_and(|share| (0.0..=1.0).contains(&share))
    };
    if !is_share(check.get(field::DIFFERS)) {
        let at = format!("{at}.{}", field::DIFFERS);
        return Err(must_be(places, &at, "a number from 0 to 1"));
    }
    for (name, share) in object(places, check, at, field::STATES)? {
        if !plain(name) || !is_share(Some(share)) {
            let at = format!("{at}.{}.{name}", field::STATES);
            return Err(must_be(places, &at, "a number from 0 to 1"));
        }
    }
    for (name, when) in object(places, check, at, field::STATES_AT)? {
        if !plain(name) || !is_plain_text(when) {
            let at = format!("{at}.{}.{name}", field::STATES_AT);
            return Err(must_be(places, &at, "a text"));
        }
    }
    Ok(())
}

/// The object at `key` of `value`; an empty one when it is not there.
fn object<'v>(
    places: &Places,
    value: &'v Value,
    at: &str,
    key: &str,
) -> Result<&'v Map<String, Value>, DfwError> {
    static NONE: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    match value.get(key) {
        None => Ok(&NONE),
        Some(Value::Object(map)) => Ok(map),
        Some(_) => {
            let at = [at, key].join(".");
            Err(must_be(places, at.trim_start_matches('.'), "an object"))
        }
    }
}

fn must_be(places: &Places, at: &str, what: &str) -> DfwError {
    malformed(
        &places.design(in_design::TRACKING),
        &format!("\"{}\" must be {what}", at.escape_debug()),
    )
}

/// Text a terminal shows as it is, with nothing in it that is not seen ([`is_unseen`]). This one
/// rule is for what the file holds and for what is asked to go into it.
pub fn plain(text: &str) -> bool {
    !text.contains(is_unseen)
}

/// Whether the file can hold a screen under this id.
fn can_be_key(id: &str) -> bool {
    plain(id) && !RESERVED_KEYS.contains(&id)
}

fn is_plain_text(value: &Value) -> bool {
    value.as_str().is_some_and(plain)
}

/// Refuse a link or a route that is no short line of text.
fn check_values(edit: &Edit) -> Result<(), DfwError> {
    let values: Vec<&String> = match edit {
        Edit::Link(values) | Edit::Unlink(values) => values.iter().flat_map(|(_, v)| v).collect(),
        Edit::Mark { route, .. } => route.iter().collect(),
    };
    let good = |v: &str| !v.trim().is_empty() && plain(v) && v.chars().count() <= MAX_TEXT;
    match values.into_iter().find(|v| !good(v)) {
        Some(odd) => Err(DfwError::new(format!(
            "{:?} is no link or route: give one line of at most {MAX_TEXT} characters.",
            odd.chars().take(MAX_TEXT).collect::<String>()
        ))),
        None => Ok(()),
    }
}

/// Write the file: screens by name, one value per line, so changes of two screens merge.
fn write(root: &Project, screens: &BTreeMap<String, Value>) -> Result<(), DfwError> {
    let file = root.join(root.design(in_design::TRACKING));
    let mut doc = match read_json(&file, Some(Value::Null))? {
        Value::Object(doc) => doc,
        _ => Map::new(),
    };
    let sorted: Map<String, Value> = screens.clone().into_iter().collect();
    doc.insert(field::SCHEMA.into(), SCHEMA.into());
    doc.insert(field::SCREENS.into(), Value::Object(sorted));
    write_json_inside(root, &file, &Value::Object(doc))
}

#[cfg(test)]
mod tests;
