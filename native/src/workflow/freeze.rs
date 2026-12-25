//! Ports `core/lib/freeze.mjs`: design freeze (G2), snapshot verification and re-open for a new version.

use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::core::config::key;
use crate::core::error::DfwError;
use crate::core::git::Git;
use crate::core::js;
use crate::core::lock::{self, Lock as Alone};
use crate::core::paths::{doc, file, in_design, project_paths, rel, Places, Project, Recorded};
use crate::core::state::{catching_up, recorded_places, screen_names};
use crate::core::util::{design_files, design_links, now_iso, write_json_inside};

use super::approved_tree::ignore_cache;
use super::changelog::{
    add_approval, add_reopening, approved_in, catch_up, caught_up_in, refuse_foreign, REOPEN_EVENT,
    WIDEN_EVENT,
};
use super::committed::{listed, standing, Loss, Standing};
use super::decisions::{
    field as decision, record_change, record_override, topic, Accepted, Change, Override, Place,
    MAX_FINDINGS,
};
use super::lock::{
    check_snapshot_name, content_hash, differences, field, hash_of, lock_named, lock_of,
    locked_doc, own_lock, Difference, Found, Lock, LockedFile, SCHEMA,
};
use super::state::field as state_key;
use super::state::phase::{CONCEPTS, DONE, VERIFY};
use super::state::{
    approve_gate, approved_versions, current_approval, gate, load_state, push_history, save_state,
    state_field_error, OpenPart,
};

/// Refuse to approve a design that no commit could hold, before anything is checked or written:
/// without git or a repository, with a file git does not take, with a name its line-based input
/// cannot carry, or with two files for one place in the lock.
pub fn require_git_takes_design(root: &Project) -> Result<(), DfwError> {
    refuse_foreign(root)?;
    taken_by_git(&Git::open(root)?, root).map(|_| ())
}

/// A file of the design, with the name git has or will have for it.
struct Taken {
    /// Relative to the project, as the disk spells it.
    place: String,
    name: String,
    /// Its path in the lock.
    path: String,
    /// Whether it is a root document.
    is_doc: bool,
}

/// git's name for a file of the design, as the design folder and the name below it.
fn parted<'a>(places: &Places, name: &'a str) -> Option<(&'a str, &'a str)> {
    let depth = places.folder().split('/').count();
    let (end, _) = name.match_indices('/').nth(depth - 1)?;
    Some((&name[..end], &name[end + 1..]))
}

/// The path in the lock of the design file git has as `name`. A folder git names in another way
/// than the config, but for letter case (`Design/`), is refused: no search in the commits would
/// find the approved version.
fn path_in_lock(places: &Places, name: &str) -> Result<String, DfwError> {
    let same = |own: &str| own.to_lowercase() == places.folder().to_lowercase();
    match parted(places, name) {
        Some((own, below)) if same(own) => Ok(below.to_string()),
        other => {
            let own = other.map_or(name, |(own, _)| own);
            Err(DfwError::new(format!(
                "The project names its design folder \"{}\", and git has it as \"{}\": the names look alike, but a commit could not be found by the first. Rename the folder to a name without special characters, set {}.{} to it with \"dfw config set\", and run the command again.",
                escaped(places.folder()),
                escaped(own),
                key::PATHS,
                key::PATHS_DESIGN
            )))
        }
    }
}

/// A name with its characters outside ASCII as numbers: two names can look the same.
fn escaped(name: &str) -> String {
    let as_number = |c: char| match c.is_ascii() {
        true => c.to_string(),
        false => c.escape_unicode().to_string(),
    };
    name.chars().map(as_number).collect()
}

/// Refuse a design that is a link, or has one in it or for a document: the lock would not have what
/// it leads to, and git keeps only where it leads.
fn refuse_links(root: &Project) -> Result<(), DfwError> {
    let is_link =
        |place: &String| fs::symlink_metadata(root.join(place)).is_ok_and(|m| m.is_symlink());
    let places = std::iter::once(root.places.folder().to_string()).chain(root.places.docs());
    let mut links: Vec<String> = places.filter(is_link).collect();
    let inside = design_links(&project_paths(root).design)?;
    links.extend(inside.iter().map(|link| root.design(link)));
    if links.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(format!(
        "These are links, and an approval covers only files that are in the design itself:\n{}\nPut a copy of the file or folder in the place of each link, or remove the link, and run the command again.",
        listed(&links)
    )))
}

/// The files of the design with git's names, or the refusal of [`require_git_takes_design`].
fn taken_by_git(git: &Git, root: &Project) -> Result<Vec<Taken>, DfwError> {
    let p = project_paths(root);
    refuse_links(root)?;
    let mut files: Vec<String> = design_files(&p.design)?
        .iter()
        .map(|f| root.design(f))
        .collect();
    let docs = doc::ALL.map(|name| (root.places.doc(name), name));
    for (doc, name) in docs.iter().filter(|(doc, _)| root.join(doc).exists()) {
        let twin = root.design(&locked_doc(name));
        if files.contains(&twin) {
            return Err(DfwError::new(format!(
                "{doc} and {twin} would have the same place in the approved version. Rename {twin} and run the command again."
            )));
        }
        files.push(doc.clone());
    }
    if let Some(odd) = files.iter().find(|f| f.contains(char::is_control)) {
        return Err(DfwError::new(format!(
            "The name of {odd:?} holds a control character. Rename the file and run the command again."
        )));
    }
    let names = git.names(&files)?;
    let mut left_out = Vec::new();
    let mut taken = Vec::new();
    for (place, name) in files.into_iter().zip(names) {
        match name {
            Some(name) => {
                let doc = docs
                    .iter()
                    .find(|(doc, _)| *doc == place)
                    .map(|(_, doc)| *doc);
                let path = match doc {
                    Some(name) => locked_doc(name),
                    None => path_in_lock(&root.places, &name)?,
                };
                taken.push(Taken {
                    place,
                    name,
                    path,
                    is_doc: doc.is_some(),
                });
            }
            None => left_out.push(place),
        }
    }
    // They need not exist yet, and they are no design content.
    let records = in_design::RECORDS.map(|record| root.design(record));
    left_out.extend(git.ignored(&records.each_ref().map(String::as_str))?);
    if left_out.is_empty() {
        return Ok(taken);
    }
    Err(DfwError::new(format!(
        "git does not take these files, so no commit could hold the approved version:\n{}\n\"git check-ignore -v <file>\" prints the rule that ignores a file: change it, or move the file out of {}/. A file it says nothing about is in another repository or behind a link: put the file itself there.",
        listed(&left_out),
        root.places.folder()
    )))
}

/// The files of an approval as its lock lists them: the design in sorted order, then the documents
/// of the root.
fn measured(root: &Project) -> Result<Vec<LockedFile>, DfwError> {
    let git = Git::open(root)?;
    let taken = taken_by_git(&git, root)?;
    let names: Vec<String> = taken.iter().map(|f| f.name.clone()).collect();
    let blobs = git.ids(&names)?;
    let mut design = Vec::new();
    let mut docs = Vec::new();
    for (file, blob) in taken.iter().zip(blobs) {
        let list = match file.is_doc {
            true => &mut docs,
            false => &mut design,
        };
        list.push(LockedFile {
            path: file.path.clone(),
            sha256: content_hash(&fs::read(root.join(&file.place))?),
            blob: Some(blob),
        });
    }
    design.sort_by(|a, b| a.path.encode_utf16().cmp(b.path.encode_utf16()));
    design.extend(docs);
    Ok(design)
}

/// The approval before the one that is made.
enum Before {
    First,
    /// Its version; its lock is gone or cannot be read.
    Unknown(String),
    Lock(Box<Lock>),
}

/// The lock's `changes`: the version approved before and what was added, changed and removed since.
fn changes(root: &Project, files: &[LockedFile], before: &Before) -> Result<Value, DfwError> {
    let lock = match before {
        Before::First => return Ok(json!({ (field::SINCE): null })),
        Before::Unknown(version) => return Ok(json!({ (field::SINCE): version })),
        Before::Lock(lock) => lock,
    };
    let (mut added, mut changed, mut removed) = (Vec::new(), Vec::new(), Vec::new());
    for difference in differences(root, lock)? {
        match difference {
            Difference::Added(path) => added.push(path),
            // The lock itself is listed when its hash is not that of its files.
            Difference::Modified(path) if path != file::APPROVAL_LOCK => changed.push(path),
            Difference::Missing(path) => removed.push(path),
            Difference::Modified(_) | Difference::NoLock(_) | Difference::Link(_) => {}
        }
    }
    // The name of a new file is the disk's; the lock has git's.
    let known = |path: &String| files.iter().any(|f| f.path == *path);
    let spelled = |path: String| {
        let same = |f: &&LockedFile| f.path.to_lowercase() == path.to_lowercase();
        match known(&path) {
            true => path,
            false => files
                .iter()
                .find(same)
                .map_or(path.clone(), |f| f.path.clone()),
        }
    };
    let added: Vec<String> = added.into_iter().map(spelled).collect();
    Ok(json!({
        (field::SINCE): lock.version,
        (field::ADDED): added,
        (field::CHANGED): changed,
        (field::REMOVED): removed,
    }))
}

/// The number in a version name (`v3`).
fn number_of(version: &str) -> Option<u64> {
    check_snapshot_name(version).ok()?;
    version[1..].parse().ok()
}

/// The highest version number an approval has: in the lock, in the change log, in the state, or in the name of a
/// copy of 0.6 (a state that came back older does not know it); 0 when there is none.
fn highest_taken(root: &Project, state: &Value) -> Result<u64, DfwError> {
    let p = project_paths(root);
    let mut versions = approved_in(root)?;
    versions.extend(own_lock(&p)?.map(|lock| lock.version));
    let approved = approved_versions(state).and_then(Value::as_array);
    versions.extend(
        approved
            .into_iter()
            .flatten()
            .map(|a| js::to_string(a.get(state_key::VERSION))),
    );
    if p.approved.is_dir() {
        for entry in fs::read_dir(&p.approved)? {
            versions.push(entry?.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(versions
        .iter()
        .filter_map(|v| number_of(v))
        .max()
        .unwrap_or(0))
}

/// An approval that was recorded.
pub struct Frozen {
    pub version: String,
    pub hash: String,
    /// What the user should know about its number.
    pub said: Option<String>,
    /// The screens that followed the app and of which something changed.
    pub caught_up: Vec<String>,
}

fn design_of(state: &mut Value) -> Result<&mut Map<String, Value>, DfwError> {
    match state.get_mut(state_key::DESIGN) {
        Some(Value::Object(design)) => Ok(design),
        _ => Err(state_field_error(state_key::DESIGN, "an object")),
    }
}

/// Approve or reopen alone: another dfw that does the same at this moment is waited for, and the
/// state is read again after it.
fn alone(root: &Path, state: &mut Value) -> Result<Alone, DfwError> {
    let held = lock::acquire(
        &root.join(rel::CACHE).join("approval.lock"),
        &lock::STANDARD,
    )?;
    if let Some(now) = load_state(root)? {
        *state = now;
    }
    Ok(held)
}

/// [`freeze_design`] for `dfw approve G2`, one at a time. `prune` deletes files for this approval
/// and gives their paths; it runs only when the design is still a draft. `follow`: the screens that
/// follow the app, each with all it shows ([`caught_up`]).
pub fn approve_design(
    root: &Project,
    state: &mut Value,
    note: Option<Value>,
    follow: &[OpenPart],
    prune: impl FnOnce() -> Result<Vec<String>, DfwError>,
) -> Result<Frozen, DfwError> {
    ignore_cache(root)?;
    let _held = alone(root, state)?;
    // An approval that stopped after the state was written is approved, without its entry.
    catch_up(root, state)?;
    drafted(root, state)?;
    freeze_design(root, state, note, follow, &prune()?)
}

/// The version number of the draft that is approved, or why the design cannot be.
pub fn drafted(root: &Project, state: &mut Value) -> Result<u64, DfwError> {
    if !project_paths(root).manifest.exists() {
        return Err(DfwError::new(format!(
            "Cannot freeze: {} does not exist.",
            root.design(in_design::MANIFEST)
        )));
    }
    let design = design_of(state)?;
    let version = format!("v{}", js::to_string(design.get(state_key::VERSION)));
    let Some(drafted) = number_of(&version) else {
        return Err(DfwError::new(format!(
            "Cannot freeze: design.version in {} is {}, not a whole number. Set it to the number of this design version (1, 2, ...) and run the command again.",
            rel::STATE,
            js::to_string(design.get(state_key::VERSION))
        )));
    };
    if design.get(state_key::STATUS).and_then(Value::as_str) == Some("approved") {
        return Err(DfwError::new(format!(
            "Version {version} is already approved. Use \"dfw reopen\" to start a new version."
        )));
    }
    Ok(drafted)
}

/// `freezeDesign(root, state, { note })`: write the lock of the design, lock it and record G2.
///
/// The lock is written first, so a stop in between leaves a draft whose lock is there: the next
/// approval then records it, or takes the next number when the design is another one by now. No
/// number is ever given to two designs. `pruned`: the files that were deleted for this approval.
fn freeze_design(
    root: &Project,
    state: &mut Value,
    note: Option<Value>,
    follow: &[OpenPart],
    pruned: &[String],
) -> Result<Frozen, DfwError> {
    let p = project_paths(root);
    let note = note.filter(|v| js::truthy(v));
    let drafted = drafted(root, state)?;
    catch_up(root, state)?;
    let taken = highest_taken(root, state)?;
    let latest = format!("v{taken}");
    let before = match taken {
        0 => Before::First,
        _ => lock_named(&p, &latest)?.map_or(Before::Unknown(latest.clone()), |lock| {
            Before::Lock(Box::new(lock))
        }),
    };
    if let Before::Lock(lock) = &before {
        if drafted <= taken && differences(root, lock)?.is_empty() {
            let at = lock.approved_at.clone().unwrap_or_else(now_iso);
            record_approval(root, state, taken, &lock.hash, at, lock.note.clone())?;
            add_approval(root)?;
            return Ok(Frozen {
                caught_up: caught_up_in(lock),
                version: latest.clone(),
                hash: lock.hash.clone(),
                said: Some(format!("The approval of {latest} was made before and not recorded; it is recorded now.")),
            });
        }
    }
    let files = measured(root)?;
    let mut changes = changes(root, &files, &before)?;
    if !pruned.is_empty() {
        changes[field::PRUNED] = json!(pruned);
    }
    let caught_up = caught_up(&changes, follow);
    if !caught_up.is_empty() {
        changes[field::CAUGHT_UP] = json!(caught_up);
    }
    let hash = hash_of(&files);
    let number = drafted.max(taken + 1);
    let version = format!("v{number}");
    let at = now_iso();
    let listed: Vec<Value> = files
        .iter()
        .map(|f| json!({ (field::PATH): f.path, (field::SHA256): f.sha256, (field::BLOB): f.blob }))
        .collect();
    let lock = js::object(vec![
        (field::SCHEMA, Some(SCHEMA.into())),
        (field::VERSION, Some(version.clone().into())),
        (field::APPROVED_AT, Some(at.clone().into())),
        (field::HASH, Some(hash.clone().into())),
        (field::NOTE, note.clone()),
        (field::FILES, Some(Value::Array(listed))),
        (field::CHANGES, Some(changes)),
    ]);
    write_json_inside(root, &p.design.join(file::APPROVAL_LOCK), &lock)?;
    let renumbered = number != drafted;
    if renumbered {
        push_history(
            state,
            json!({
                (state_key::AT): at,
                (state_key::EVENT): "renumber",
                (state_key::FROM): format!("v{drafted}"),
                (state_key::TO): version,
            }),
        )?;
    }
    record_approval(root, state, number, &hash, at, note)?;
    add_approval(root)?;
    Ok(Frozen {
        said: renumbered.then(|| {
            format!("The state said v{drafted}, but {latest} is taken by another design, so this one is {version}.")
        }),
        version,
        hash,
        caught_up,
    })
}

/// The screens of `follow` of which a file is in the lock's `changes`: only these caught up with
/// the app. A file that `--prune` deleted says nothing about the app.
fn caught_up(changes: &Value, follow: &[OpenPart]) -> Vec<String> {
    let kinds = [field::ADDED, field::CHANGED, field::REMOVED];
    let pruned = changes.get(field::PRUNED).and_then(Value::as_array);
    let lists = kinds
        .iter()
        .filter_map(|kind| changes.get(kind)?.as_array());
    let files: Vec<Recorded> = lists
        .flatten()
        .filter(|path| pruned.is_none_or(|list| !list.contains(path)))
        .filter_map(|path| Some(Recorded::design(path.as_str()?)))
        .collect();
    let changed = follow
        .iter()
        .filter(|look| files.iter().any(|file| look.holds(file)));
    changed.flat_map(|look| look.screens.clone()).collect()
}

/// Record an approval whose lock is written: the version, the lock on the design, and G2.
fn record_approval(
    root: &Project,
    state: &mut Value,
    number: u64,
    hash: &str,
    at: String,
    note: Option<Value>,
) -> Result<(), DfwError> {
    let version = format!("v{number}");
    let entry = js::object(vec![
        (state_key::VERSION, Some(version.clone().into())),
        (state_key::HASH, Some(hash.into())),
        (state_key::AT, Some(at.into())),
        (state_key::NOTE, note.clone()),
        (state_key::PATHS, recorded_places(&root.places)),
    ]);
    let design = design_of(state)?;
    design.insert(state_key::VERSION.into(), number.into());
    design.insert(state_key::STATUS.into(), "approved".into());
    design.insert(state_key::LOCKED.into(), true.into());
    design.shift_remove(state_key::OPEN);
    let Some(Value::Array(approved)) = design.get_mut(state_key::APPROVED) else {
        return Err(state_field_error("design.approved", "a list"));
    };
    let same = |a: &Value| {
        a.get(state_key::VERSION) == entry.get(state_key::VERSION)
            && a.get(state_key::HASH) == entry.get(state_key::HASH)
    };
    // The last entry is the current approval.
    approved.retain(|a| !same(a));
    approved.push(entry);
    let mut extra = Map::new();
    extra.insert(state_key::VERSION.into(), version.into());
    extra.insert(state_key::HASH.into(), hash.into());
    approve_gate(root, state, gate::G2, note, extra)
}

fn given_reason(reason: Option<Value>) -> Result<Value, DfwError> {
    reason.filter(|v| js::truthy(v)).ok_or_else(|| {
        DfwError::new(
            "Re-opening an approved design needs --reason (it is recorded as a change proposal).",
        )
    })
}

/// The reason of a reopen, when the current version is approved and one is given.
fn reopen_reason(state: &mut Value, reason: Option<Value>) -> Result<Value, DfwError> {
    let reason = given_reason(reason)?;
    let design = design_of(state)?;
    if design.get(state_key::STATUS).and_then(Value::as_str) != Some("approved") {
        return Err(DfwError::new(
            "The current design version is not approved; nothing to re-open.",
        ));
    }
    Ok(reason)
}

/// `dfw reopen`: open the approved version again when git (or a copy of 0.6) holds it, or when the
/// user gives it up (`accept_lost`), which is recorded. `part`: only this part of it, worked out from
/// the state as it is when nobody else changes it. A design that is open in part already is opened
/// further, as the same version.
pub fn reopen_approved(
    root: &Project,
    state: &mut Value,
    reason: Option<Value>,
    accept_lost: bool,
    follow: &[String],
    part: impl FnOnce(&Value) -> Result<Option<OpenPart>, DfwError>,
) -> Result<(), DfwError> {
    let _held = alone(root, state)?;
    let part = part(state)?;
    if let Some(before) = OpenPart::of(state) {
        if accept_lost {
            return Err(DfwError::new("--accept-lost gives up an approved version, and this design is a draft already. Run the command without it."));
        }
        return widen(root, state, &given_reason(reason)?, follow, before, part);
    }
    let reason = reopen_reason(state, reason)?;
    refuse_foreign(root)?;
    if let Some(part) = &part {
        refuse_unapproved_start(root, state, part)?;
    }
    let loss = match current_approval(state)? {
        None => None,
        Some(approval) => match standing(root, state, &approval)? {
            Standing::Held => None,
            Standing::Lost(loss) if accept_lost => Some(loss),
            Standing::Unfinished(message) | Standing::Lost(Loss { message, .. }) => {
                return Err(DfwError::new(message))
            }
        },
    };
    catch_up(root, state)?;
    reopen_design(
        root,
        state,
        Some(reason.clone()),
        follow,
        loss.as_ref(),
        part.as_ref(),
    )?;
    if let Some(loss) = loss {
        record_loss(root, &loss, &reason)?;
    }
    add_reopening(root, state)
}

/// What the decision log adds when the design of `screens` follows the app.
fn to_catch_up(screens: &[String]) -> String {
    match screens {
        [] => String::new(),
        _ => format!(
            ", to catch up with the implementation: {}",
            screen_names(screens)
        ),
    }
}

/// Add `more` to the open part of a design, or open all of it, and to the screens that follow the
/// app. The version stays.
fn widen(
    root: &Project,
    state: &mut Value,
    reason: &Value,
    follow: &[String],
    before: OpenPart,
    more: Option<OpenPart>,
) -> Result<(), DfwError> {
    let version = js::to_string(design_of(state)?.get(state_key::VERSION));
    let part = more.map(|more| before.clone().with(more));
    let known = catching_up(state);
    let mut follow = follow.to_vec();
    follow.retain(|id| !known.contains(id));
    let same = part.as_ref() == Some(&before);
    if same && follow.is_empty() {
        return Ok(());
    }
    let opened = part
        .as_ref()
        .map_or("the whole design".into(), OpenPart::names);
    if part.is_none() {
        back_to_concepts(state);
    }
    open(design_of(state)?, part.as_ref());
    push_history(
        state,
        js::object(vec![
            (state_key::AT, Some(now_iso().into())),
            (state_key::EVENT, Some(WIDEN_EVENT.into())),
            (state_key::TO, Some(opened.clone().into())),
            (state_key::REASON, Some(reason.clone())),
            (state_key::CATCH_UP, named(&follow)),
        ]),
    )?;
    save_state(root, state)?;
    record_change(
        root,
        Change {
            topic: topic::REOPEN,
            text: match same {
                true => format!(
                    "Draft v{version} is open for {opened}{}",
                    to_catch_up(&follow)
                ),
                false => format!(
                    "Draft v{version} opened further, for {opened}{}",
                    to_catch_up(&follow)
                ),
            },
            reason: Some(reason),
            details: vec![(decision::VERSION, Some(format!("v{version}").into()))],
        },
    )
}

/// The screens for a history event, which has no key when there is none.
fn named(screens: &[String]) -> Option<Value> {
    (!screens.is_empty()).then(|| json!(screens))
}

/// Open the design: `part` of it, which leaves it locked, or all.
fn open(design: &mut Map<String, Value>, part: Option<&OpenPart>) {
    design.insert(state_key::LOCKED.into(), part.is_some().into());
    match part {
        Some(part) => design.insert(state_key::OPEN.into(), part.to_json()),
        None => design.shift_remove(state_key::OPEN),
    };
}

/// A phase after the design goes back to the one where all of it can change.
fn back_to_concepts(state: &mut Value) {
    let late = matches!(
        state.get(state_key::PHASE).and_then(Value::as_str),
        Some(VERIFY | DONE)
    );
    if late {
        state[state_key::PHASE] = CONCEPTS.into();
    }
}

/// The files that are not as they were approved last.
fn changed(root: &Project, state: &Value) -> Result<Vec<String>, DfwError> {
    let last = approved_versions(state).and_then(Value::as_array);
    let last = last.and_then(|all| all.last()).unwrap_or(&Value::Null);
    let Found::Lock(lock) = lock_of(&project_paths(root), last)? else {
        return Err(DfwError::new(format!(
            "The lock of the last approval is missing, cannot be read or is of another design, so dfw cannot tell what changed outside the opened screens. \"git checkout -- {}\" brings the committed one back; \"dfw reopen --reason <why>\" opens the whole design.",
            root.design(in_design::APPROVAL_LOCK)
        )));
    };
    let found = differences(root, &lock)?;
    Ok(found.iter().map(|d| d.file(root)).collect())
}

/// Opening a part starts from the approved design: what is not opened, and the manifest, whose
/// other entries are compared from now on, must be as approved.
fn refuse_unapproved_start(root: &Project, state: &Value, part: &OpenPart) -> Result<(), DfwError> {
    let mut odd = changed(root, state)?;
    odd.retain(|file| !part.lets(&root.places, file) || file == &root.design(in_design::MANIFEST));
    if odd.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(format!(
        "These files are not as they were approved, so the design cannot be opened for {} alone:\n{}\nPut them back (\"git checkout -- <file>\"), or open the whole design: \"dfw reopen --reason <why>\". Nothing was changed.",
        part.names(),
        listed(&odd)
    )))
}

/// Whether the lock beside the design fits it: an approval of this draft wrote it, after all its
/// checks, and stopped before it was recorded (or nothing changed since the last one).
fn is_locked_already(root: &Project) -> Result<bool, DfwError> {
    Ok(match own_lock(&project_paths(root))? {
        Some(lock) => differences(root, &lock)?.is_empty(),
        None => false,
    })
}

/// Refuse to approve a design that is open in part when something else changed too. `manifest` is
/// the hash of the manifest as it is now, without the entries of the opened screens.
pub fn refuse_outside_changes(
    root: &Project,
    state: &Value,
    manifest: impl FnOnce(&OpenPart) -> Result<String, DfwError>,
) -> Result<(), DfwError> {
    let Some(part) = OpenPart::of(state) else {
        return Ok(());
    };
    if is_locked_already(root)? {
        return Ok(());
    }
    let mut odd = changed(root, state)?;
    odd.retain(|file| !part.lets(&root.places, file));
    let mut ways = Vec::new();
    if !odd.is_empty() {
        ways.push("Put the files back (\"git checkout -- <file>\"), or, when the user wants the change, open more: \"dfw reopen --screens <id> --reason <why>\" for the files of a screen, \"--shared\" for tokens, styles, components and documents, neither for the whole design.".to_string());
    }
    if manifest(&part)? != part.manifest {
        odd.push(format!(
            "{} (outside the entries of {})",
            root.design(in_design::MANIFEST),
            part.screens.join(", ")
        ));
        ways.push(format!(
            "Put the other entries of {} back by hand, or, when the user wants that change, open the whole design: \"dfw reopen --reason <why>\".",
            root.design(in_design::MANIFEST)
        ));
    }
    if odd.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(format!(
        "G2 blocked: the design is open only for {}, and this changed too:\n{}\n{} The version stays the same.",
        part.names(),
        listed(&odd),
        ways.join("\n")
    )))
}

/// The decision to give up a version git does not hold.
fn record_loss(root: &Path, loss: &Loss, reason: &Value) -> Result<(), DfwError> {
    let files = loss.files.iter().take(MAX_FINDINGS);
    record_override(
        root,
        &Accepted {
            kind: Override::Lost,
            place: Place::Reopen(&loss.version),
            count: loss.files.len(),
            items: files.map(|f| f.as_str().into()).collect(),
            note: Some(reason),
            details: vec![
                (decision::VERSION, loss.version.as_str().into()),
                (decision::HASH, loss.hash.as_str().into()),
                (decision::WHY, loss.why.as_str().into()),
            ],
        },
    )
}

/// `reopenDesign(root, state, { reason })`: start the next design version as a draft. G2 and G4
/// are cleared; a phase after the design goes back to `concepts`, but for a `part`. `loss`: git does not hold the
/// version, and the user gave it up.
fn reopen_design(
    root: &Project,
    state: &mut Value,
    reason: Option<Value>,
    follow: &[String],
    loss: Option<&Loss>,
    part: Option<&OpenPart>,
) -> Result<(), DfwError> {
    let reason = reopen_reason(state, reason)?;
    let design = design_of(state)?;
    let from = design.get(state_key::VERSION).cloned();
    // `from + 1` of JavaScript: a number is added to, text is appended to.
    let next = match &from {
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => Value::from(i + 1),
            None => Value::from(n.as_f64().unwrap_or(f64::NAN) + 1.0),
        },
        other => Value::String(format!("{}1", js::to_string(other.as_ref()))),
    };
    design.insert(state_key::VERSION.into(), next.clone());
    design.insert(state_key::STATUS.into(), "draft".into());
    open(design, part);
    match state.get_mut(state_key::GATES) {
        Some(Value::Object(gates)) => {
            gates.insert(gate::G2.into(), Value::Null);
            gates.insert(gate::G4.into(), Value::Null);
        }
        _ => return Err(state_field_error(state_key::GATES, "an object")),
    }
    if part.is_none() {
        back_to_concepts(state);
    }
    push_history(
        state,
        js::object(vec![
            (state_key::AT, Some(now_iso().into())),
            (state_key::EVENT, Some(REOPEN_EVENT.into())),
            (
                state_key::FROM,
                Some(format!("v{}", js::to_string(from.as_ref())).into()),
            ),
            (
                state_key::TO,
                Some(format!("v{}", js::to_string(Some(&next))).into()),
            ),
            (state_key::REASON, Some(reason.clone())),
            (state_key::SCREENS, part.map(|part| json!(part.screens))),
            (state_key::SHARED, part.map(|part| part.shared.into())),
            (state_key::CATCH_UP, named(follow)),
            (state_key::LOST, loss.map(|loss| loss.why.as_str().into())),
            (state_key::HASH, loss.map(|loss| loss.hash.as_str().into())),
        ]),
    )?;
    save_state(root, state)?;
    let version = format!("v{}", js::to_string(from.as_ref()));
    record_change(
        root,
        Change {
            topic: topic::REOPEN,
            text: match part {
                Some(part) => format!(
                    "Design {version} re-opened for {}{}",
                    part.names(),
                    to_catch_up(follow)
                ),
                None => format!("Design {version} re-opened"),
            },
            reason: Some(&reason),
            details: vec![(decision::VERSION, Some(version.into()))],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{SCREEN, SCREEN_PAGE, SCREEN_PAGE_B};
    use crate::core::git::tests::repository;
    use crate::core::paths::Recorded;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{read_json, sha256, test_dir, to_json_compact, write_json};
    use crate::workflow::decisions::read_decisions;
    use crate::workflow::lock::{approved_differences, verify_snapshot};
    use crate::workflow::state::mode_name::DESIGN;
    use crate::workflow::state::new_state;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// git takes no file behind a link, so `design/` itself may not be one either.
    #[cfg(unix)]
    #[test]
    fn a_design_folder_that_is_a_link_is_not_approved() {
        const LOOK: &str = "look";
        let root = test_dir("freeze-linked-design");
        std::fs::create_dir_all(root.join(LOOK)).unwrap();
        std::os::unix::fs::symlink(LOOK, root.join(rel::DESIGN)).unwrap();
        let err = refuse_links(&root).unwrap_err().report();
        assert!(err.contains(&format!("\n  {}\n", rel::DESIGN)), "{err}");
    }

    /// e: a comment file or snapshot version from input never leaves design/
    /// (tests/unit/node-stable.test.mjs; the snapshot part)
    #[test]
    fn a_snapshot_version_from_input_never_leaves_design() {
        let root = test_dir("freeze-name");
        std::fs::create_dir_all(root.join("snap")).unwrap();
        std::fs::write(root.join("snap/approval.lock.json"), r#"{"files":[]}"#).unwrap();
        for bad in ["../../snap", "v", "v1/../../x", "1", "V1", "v1\n", ""] {
            let err = verify_snapshot(&root, bad).unwrap_err();
            assert_eq!(
                err.report(),
                format!(
                    "Unknown snapshot \"{bad}\". A snapshot is named v<number>, for example v1."
                )
            );
        }
        assert!(verify_snapshot(&root, "v12")
            .unwrap_err()
            .message()
            .starts_with("No approval.lock.json in "));
    }

    /// git can have the folder in another letter case or, on macOS, in another Unicode form.
    #[test]
    fn a_file_has_its_name_below_the_folder_or_none() {
        const PAGE: &str = "screens/a.html";
        const ACCENTS: &str = "thi\u{1ebf}t/ui";
        const APART: &str = "thie\u{302}\u{301}t/ui";
        let path = |config: &str, git: &str| {
            let name = format!("{git}/{PAGE}");
            path_in_lock(&Places::in_folder(config), &name)
        };
        for (config, git) in [
            (rel::DESIGN, "Design"),
            (ACCENTS, ACCENTS),
            (ACCENTS, "Thi\u{1ebe}t/UI"),
        ] {
            assert_eq!(path(config, git).unwrap(), PAGE, "{git}");
        }
        for (config, git) in [(APART, ACCENTS), (ACCENTS, APART)] {
            let refused = path(config, git).unwrap_err();
            let said = refused.message();
            assert!(
                said.contains("u{1ebf}") && said.contains("u{301}"),
                "{said}"
            );
        }
    }

    /// A project in a repository, its design a page and a document.
    fn draft(label: &str) -> (TestDir, Value) {
        let root = repository(label);
        fs::create_dir_all(root.join(rel::screen(SCREEN))).unwrap();
        fs::write(root.join(rel::MANIFEST), "{}").unwrap();
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<p>\n").unwrap();
        fs::write(root.join(rel::PRODUCT_DOC), "# Product").unwrap();
        let mut state = new_state(DESIGN, "".into()).unwrap();
        state[state_key::PHASE] = CONCEPTS.into();
        save_state(&root, &mut state).unwrap();
        (root, state)
    }

    /// The manifest of the open [`part`]s, as the hash of what lies outside their entries.
    const AS_OPENED: &str = "as opened";

    /// The part of the [`draft`] that is open for `screens`: its page and the manifest.
    fn part(screens: &[&str]) -> OpenPart {
        OpenPart {
            screens: screens.iter().map(|id| id.to_string()).collect(),
            shared: false,
            files: vec![
                Recorded::read(&rel::screen(SCREEN_PAGE)),
                Recorded::read(rel::MANIFEST),
            ],
            folders: Vec::new(),
            manifest: AS_OPENED.into(),
        }
    }

    /// Open the [`draft`] for its screen. No commit holds its approval, so that is given up.
    fn open_home(root: &Project, state: &mut Value) -> Result<(), DfwError> {
        let approved = OpenPart::of(state).is_none();
        reopen_approved(root, state, Some("r".into()), approved, &[], |_| {
            Ok(Some(part(&[SCREEN])))
        })
    }

    /// The [`draft`], approved in the last phase and then open for its screen.
    fn opened(label: &str) -> (TestDir, Value) {
        let (root, mut state) = draft(label);
        state[state_key::PHASE] = DONE.into();
        save_state(&root, &mut state).unwrap();
        approve_design(&root, &mut state, None, &[], || Ok(Vec::new())).unwrap();
        open_home(&root, &mut state).unwrap();
        (root, state)
    }

    fn told(root: &Project, state: &Value) -> Vec<String> {
        let found = approved_differences(root, state).unwrap().unwrap();
        found.iter().map(ToString::to_string).collect()
    }

    /// RV-1: a version in the state that is not a number never names a file or a version.
    #[test]
    fn a_version_from_the_state_is_a_whole_number() {
        let (root, mut state) = draft("freeze-escape");
        state[state_key::DESIGN][state_key::VERSION] = "1/../../../outside".into();
        let err = freeze_design(&root, &mut state, None, &[], &[])
            .err()
            .unwrap();
        assert!(
            err.message().contains("not a whole number"),
            "{}",
            err.message()
        );
        assert!(!root.join(rel::APPROVAL_LOCK).exists());
    }

    /// The hash is the one 0.6 gave the same design (computed as it did, outside this program), so
    /// an update does not make an approved design another one.
    #[test]
    fn the_lock_has_the_hash_of_0_6_and_the_design_is_not_copied() {
        const HASH_0_6: &str = "e01a967a2a329ce5f591e9f41b873bc03aa5e800e94f285e273ab4bcc26819d1";
        let (root, mut state) = draft("freeze-lock");
        fs::write(root.join(rel::design(crate::core::paths::OS_FILES[0])), "x").unwrap();
        let frozen = freeze_design(&root, &mut state, Some("ok".into()), &[], &[]).unwrap();
        assert_eq!((frozen.version.as_str(), frozen.said), ("v1", None));
        assert_eq!(frozen.hash, HASH_0_6);
        assert!(!root.join(rel::APPROVED).exists());
        let lock = read_json(&root.join(rel::APPROVAL_LOCK), None).unwrap();
        assert_eq!(lock[field::SCHEMA], SCHEMA);
        assert_eq!(lock[field::CHANGES], json!({ (field::SINCE): null }));
        let paths: Vec<&str> = lock[field::FILES]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f[field::PATH].as_str().unwrap())
            .collect();
        let page = rel::join(file::SCREENS, SCREEN_PAGE);
        assert_eq!(paths, [file::MANIFEST, &page, "docs/PRODUCT.md"]);
        assert_eq!(state[state_key::GATES]["G2"][state_key::HASH], HASH_0_6);
        assert!(told(&root, &state).is_empty());
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<b>\n").unwrap();
        assert_eq!(told(&root, &state), [format!("modified: {page}")]);
        let err = freeze_design(&root, &mut state, None, &[], &[])
            .err()
            .unwrap();
        assert!(err.message().contains("already approved"));
    }

    /// Several `dfw approve G2` at one moment each read the state before one of them wrote it.
    #[test]
    fn a_second_approval_at_the_same_moment_is_refused() {
        let (root, state) = draft("freeze-twice");
        let pruned = AtomicUsize::new(0);
        let results: Vec<_> = std::thread::scope(|all| {
            let runs: Vec<_> = (0..4)
                .map(|_| {
                    let mut old = state.clone();
                    let (root, pruned) = (&root, &pruned);
                    std::thread::Builder::new()
                        .spawn_scoped(all, move || {
                            let prune = || {
                                pruned.fetch_add(1, Ordering::SeqCst);
                                Ok(Vec::new())
                            };
                            approve_design(root, &mut old, None, &[], prune).is_ok()
                        })
                        .unwrap()
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        assert_eq!(results.iter().filter(|ok| **ok).count(), 1);
        assert_eq!(pruned.into_inner(), 1, "a refused approval deletes nothing");
        assert_eq!(approved_in(&root).unwrap(), ["v1"]);
        // A reopening that read the state before another one does not open the next version.
        let mut state = load_state(&root).unwrap().unwrap();
        let mut old = state.clone();
        let why = || Some("r".into());
        reopen_approved(&root, &mut state, why(), true, &[], |_| Ok(None)).unwrap();
        let err = reopen_approved(&root, &mut old, why(), true, &[], |_| Ok(None)).unwrap_err();
        assert!(err.message().contains("nothing to re-open"));
    }

    /// Two `dfw reopen --screens` at one moment: the second one works out its part from what the
    /// first one opened, although it read the state before.
    #[test]
    fn a_second_partial_reopening_at_the_same_moment_adds_to_the_first() {
        let (root, mut state) = draft("freeze-open-twice");
        approve_design(&root, &mut state, None, &[], || Ok(Vec::new())).unwrap();
        let mut old = state.clone();
        let why = || Some("r".into());
        let first = part(&[SCREEN]);
        reopen_approved(&root, &mut state, why(), true, &[], |_| {
            Ok(Some(first.clone()))
        })
        .unwrap();
        let mut seen = None;
        reopen_approved(&root, &mut old, why(), false, &[], |now| {
            seen = OpenPart::of(now);
            Ok(Some(part(&[SCREEN, "two"])))
        })
        .unwrap();
        assert_eq!(seen, Some(first));
        assert_eq!(OpenPart::of(&old).unwrap().screens.len(), 2);
    }

    /// What is not opened, and the manifest, must be as approved before a part is opened.
    #[test]
    fn a_partial_reopening_starts_from_the_approved_design() {
        let (root, mut state) = draft("freeze-open-start");
        approve_design(&root, &mut state, None, &[], || Ok(Vec::new())).unwrap();
        for path in [rel::PRODUCT_DOC, rel::MANIFEST] {
            let approved = fs::read(root.join(path)).unwrap();
            fs::write(root.join(path), "{ }").unwrap();
            let err = open_home(&root, &mut state).unwrap_err();
            let says = err.message();
            assert!(says.contains("not as they were approved"), "{says}");
            assert!(says.contains(path), "{says}");
            fs::write(root.join(path), approved).unwrap();
        }
        // The page that is opened may be another one already.
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<b>\n").unwrap();
        open_home(&root, &mut state).unwrap();
        assert_eq!(OpenPart::of(&state), Some(part(&[SCREEN])));
    }

    #[test]
    fn a_partial_reopening_keeps_the_phase_and_the_same_again_records_nothing() {
        let (root, mut state) = opened("freeze-open-again");
        assert_eq!(state[state_key::PHASE], DONE);
        let on_disk = || fs::read(root.join(rel::STATE)).unwrap();
        let (before, written) = (state.clone(), on_disk());
        open_home(&root, &mut state).unwrap();
        assert_eq!(state, before);
        assert_eq!(on_disk(), written);
    }

    /// The screens that follow the app: recorded with the reopening or added later, once, and kept
    /// when the whole design is opened.
    #[test]
    fn what_follows_the_app_is_recorded_once_and_kept() {
        let (root, mut state) = opened("freeze-follow");
        const OTHER: &str = "cart";
        let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|id| id.to_string()).collect() };
        let again = |state: &mut Value, follow: &[&str], more: Option<OpenPart>| {
            let why = Some("r".into());
            reopen_approved(&root, state, why, false, &ids(follow), |_| Ok(more)).unwrap();
        };
        let decided = || {
            let last = read_decisions(&root).unwrap().pop().unwrap();
            last[decision::DECISION].as_str().unwrap().to_string()
        };
        assert!(catching_up(&state).is_empty());
        assert!(!state.to_string().contains(state_key::CATCH_UP));
        // Nothing more is opened: only the record is new.
        let open = OpenPart::of(&state);
        again(&mut state, &[SCREEN], Some(part(&[SCREEN])));
        assert_eq!(catching_up(&state), [SCREEN]);
        assert_eq!(OpenPart::of(&state), open);
        let says =
            format!("Draft v2 is open for {SCREEN}, to catch up with the implementation: {SCREEN}");
        assert!(decided().starts_with(&says), "{}", decided());
        let before = state.clone();
        again(&mut state, &[SCREEN], Some(part(&[SCREEN])));
        assert_eq!(state, before);
        // More is opened, without the flag and with it.
        again(&mut state, &[], Some(part(&[SCREEN, OTHER])));
        assert_eq!(catching_up(&state), [SCREEN]);
        assert!(!decided().contains("catch up"), "{}", decided());
        again(&mut state, &[SCREEN, OTHER], Some(part(&[SCREEN, OTHER])));
        assert_eq!(catching_up(&state), [SCREEN, OTHER]);
        again(&mut state, &[], None);
        assert_eq!(OpenPart::of(&state), None);
        assert_eq!(catching_up(&state), [SCREEN, OTHER]);
    }

    #[test]
    fn a_pruned_variant_is_no_catching_up() {
        // As the lock writes it: without the folder of the design.
        let page = |name: &str| rel::screen(name).split_once('/').unwrap().1.to_string();
        let (gone, kept) = (page(SCREEN_PAGE_B), page(SCREEN_PAGE));
        let mut look = part(&[SCREEN]);
        look.files = [&gone, &kept].map(|file| Recorded::design(file)).to_vec();
        let looks = [look];
        let mut changes = json!({ (field::REMOVED): [gone] });
        assert_eq!(caught_up(&changes, &looks), [SCREEN]);
        changes[field::PRUNED] = json!([gone]);
        assert!(caught_up(&changes, &looks).is_empty());
        changes[field::CHANGED] = json!([kept]);
        assert_eq!(caught_up(&changes, &looks), [SCREEN]);
    }

    /// The lock and the log name a screen that followed the app only when something of it changed,
    /// the hash is the one of the files alone, and a stop does not lose the name.
    #[test]
    fn an_approval_names_the_screens_that_caught_up() {
        let (root, mut state) = draft("freeze-caught-up");
        let none = || Ok(Vec::new());
        approve_design(&root, &mut state, None, &[], none).unwrap();
        let ids = [SCREEN.to_string()];
        let why = Some("r".into());
        reopen_approved(&root, &mut state, why, true, &ids, |_| {
            Ok(Some(part(&[SCREEN])))
        })
        .unwrap();
        let log = || fs::read_to_string(root.join(rel::CHANGELOG)).unwrap();
        let first = format!("The app was changed first; the design is to follow it for: {SCREEN}.");
        assert!(log().contains(&first), "{}", log());
        let decided = read_decisions(&root).unwrap();
        assert!(decided
            .iter()
            .any(|entry| entry.to_string().contains(&format!(
                "re-opened for {SCREEN}, to catch up with the implementation: {SCREEN}"
            ))));
        let looks = [part(&[SCREEN])];
        const DOCUMENT: &str = "# Other";
        let reopened = fs::read(root.join(rel::STATE)).unwrap();
        let before = log();
        let lock_now = || read_json(&root.join(rel::APPROVAL_LOCK), None).unwrap();
        let first_lock = fs::read(root.join(rel::APPROVAL_LOCK)).unwrap();
        // Only a document changed.
        fs::write(root.join(rel::PRODUCT_DOC), DOCUMENT).unwrap();
        let frozen = approve_design(&root, &mut state, None, &looks, none).unwrap();
        assert!(frozen.caught_up.is_empty());
        assert!(lock_now()[field::CHANGES].get(field::CAUGHT_UP).is_none());
        assert!(!log().contains("Caught up"));
        // The page changed.
        let back = |state: &mut Value| {
            fs::write(root.join(rel::STATE), &reopened).unwrap();
            fs::write(root.join(rel::APPROVAL_LOCK), &first_lock).unwrap();
            fs::write(root.join(rel::CHANGELOG), &before).unwrap();
            *state = load_state(&root).unwrap().unwrap();
        };
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<b>\n").unwrap();
        back(&mut state);
        let plain = approve_design(&root, &mut state, None, &[], none).unwrap();
        assert!(plain.caught_up.is_empty());
        back(&mut state);
        let frozen = approve_design(&root, &mut state, None, &looks, none).unwrap();
        assert_eq!(frozen.caught_up, ids);
        assert_eq!(frozen.hash, plain.hash);
        assert_eq!(lock_now()[field::CHANGES][field::CAUGHT_UP], json!(ids));
        let line = format!("Caught up with the implementation: {SCREEN}.");
        assert_eq!(log().matches(&line).count(), 1);
        assert!(catching_up(&state).is_empty());
        // Stopped after the lock: the next run finishes it and says the same.
        fs::write(root.join(rel::STATE), &reopened).unwrap();
        fs::write(root.join(rel::CHANGELOG), &before).unwrap();
        let again = approve_design(&root, &mut state, None, &[], none).unwrap();
        assert_eq!(again.caught_up, ids);
        assert_eq!(log().matches(&line).count(), 1);
    }

    /// The lock of the last approval lies beside the design all the time: it is no approval of
    /// this draft.
    #[test]
    fn a_change_outside_the_open_part_is_refused() {
        let (root, state) = opened("freeze-open-outside");
        let asked = |now: &str| refuse_outside_changes(&root, &state, |_| Ok(now.into()));
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<b>\n").unwrap();
        asked(AS_OPENED).unwrap();
        let err = asked("another").unwrap_err();
        let entries = format!("{} (outside the entries of {SCREEN})", rel::MANIFEST);
        assert!(err.message().contains(&entries), "{}", err.message());
        fs::write(root.join(rel::PRODUCT_DOC), "# Other").unwrap();
        let err = asked(AS_OPENED).unwrap_err();
        assert!(
            err.message().contains(rel::PRODUCT_DOC),
            "{}",
            err.message()
        );
    }

    /// An approval writes the lock, the state and the log; the next one finishes what a stop
    /// after the first or the second of them left out.
    #[test]
    fn a_stopped_approval_of_an_open_part_is_finished() {
        let (root, mut state) = opened("freeze-open-stopped");
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<b>\n").unwrap();
        let read = |path: &str| fs::read(root.join(path)).unwrap();
        let (draft, log) = (read(rel::STATE), read(rel::CHANGELOG));
        let approve =
            |state: &mut Value| approve_design(&root, state, None, &[], || Ok(Vec::new()));
        let before = state.clone();
        approve(&mut state).unwrap();
        let versions = ["v1", "v2"];
        assert_eq!(approved_in(&root).unwrap(), versions);

        fs::write(root.join(rel::STATE), draft).unwrap();
        fs::write(root.join(rel::CHANGELOG), &log).unwrap();
        refuse_outside_changes(&root, &before, |_| Ok("another".into())).unwrap();
        let frozen = approve(&mut state).unwrap();
        assert_eq!(frozen.version, versions[1]);
        assert!(frozen.said.unwrap().contains("recorded now"));
        assert_eq!(state[state_key::DESIGN].get(state_key::OPEN), None);
        assert_eq!(approved_in(&root).unwrap(), versions);

        fs::write(root.join(rel::CHANGELOG), &log).unwrap();
        let err = approve(&mut state).err().unwrap();
        assert!(
            err.message().contains("already approved"),
            "{}",
            err.message()
        );
        assert_eq!(approved_in(&root).unwrap(), versions);
    }

    #[test]
    fn a_reopen_starts_the_next_version_and_is_recorded() {
        let (root, mut state) = draft("freeze-reopen");
        let log = || read_decisions(&root).unwrap();
        let refused = |state: &mut Value, reason: Option<Value>, says: &str| {
            let err = reopen_design(&root, state, reason, &[], None, None).unwrap_err();
            assert!(err.message().contains(says), "{}", err.message());
        };
        const REASON: &str = "why";
        const NO_REASON: &str = "needs --reason";
        refused(&mut state, None, NO_REASON);
        refused(&mut state, Some(REASON.into()), "nothing to re-open");
        freeze_design(&root, &mut state, None, &[], &[]).unwrap();
        state[state_key::PHASE] = VERIFY.into();
        let before = log().len();
        refused(&mut state, None, NO_REASON);
        assert_eq!(log().len(), before, "a refused reopen records nothing");
        reopen_design(&root, &mut state, Some(REASON.into()), &[], None, None).unwrap();
        let last = log().pop().unwrap();
        assert_eq!(last[decision::TOPIC], topic::REOPEN);
        assert_eq!(
            last[decision::DECISION],
            format!("Design v1 re-opened - {REASON}")
        );
        assert_eq!(last[decision::VERSION], "v1");
        assert_eq!(state[state_key::PHASE], CONCEPTS);
        assert_eq!(state[state_key::GATES]["G2"], Value::Null);
        let design = &state[state_key::DESIGN];
        assert_eq!(design[state_key::VERSION], 2);
        assert_eq!(design[state_key::LOCKED], false);
        let last = state[state_key::HISTORY]
            .as_array()
            .unwrap()
            .last()
            .unwrap();
        assert_eq!(
            (last["from"].as_str(), last["to"].as_str()),
            (Some("v1"), Some("v2"))
        );
        // The next approval says what changed since.
        fs::write(root.join(rel::DESIGN_DOC), "x").unwrap();
        fs::remove_file(root.join(rel::PRODUCT_DOC)).unwrap();
        freeze_design(&root, &mut state, None, &[], &[]).unwrap();
        let lock = read_json(&root.join(rel::APPROVAL_LOCK), None).unwrap();
        assert_eq!(
            to_json_compact(&lock[field::CHANGES]),
            r#"{"since":"v1","added":["docs/DESIGN.md"],"changed":[],"removed":["docs/PRODUCT.md"]}"#
        );
    }

    /// Every place that can name a version is asked, and none that is no version name counts.
    #[test]
    fn the_highest_number_is_the_one_no_other_design_may_have() {
        let (root, mut state) = draft("freeze-taken");
        let highest_taken = |state: &Value| highest_taken(&root, state).unwrap();
        let p = project_paths(&root);
        assert_eq!(highest_taken(&state), 0);
        fs::create_dir_all(p.approved.join("v2")).unwrap();
        fs::create_dir_all(p.approved.join("v9-notes")).unwrap();
        assert_eq!(highest_taken(&state), 2);
        state[state_key::DESIGN][state_key::APPROVED] =
            json!([{ (state_key::VERSION): "v3" }, { (state_key::VERSION): 7 }]);
        assert_eq!(highest_taken(&state), 3);
        fs::write(
            root.join(rel::APPROVAL_LOCK),
            json!({ (field::VERSION): "v4", (field::HASH): "h", (field::FILES): [] }).to_string(),
        )
        .unwrap();
        assert_eq!(highest_taken(&state), 4);
        // None of the locks is this design: it gets the next number.
        let frozen = freeze_design(&root, &mut state, None, &[], &[]).unwrap();
        assert_eq!(frozen.version, "v5");
        assert!(frozen.said.unwrap().contains("v4 is taken"));
    }

    /// Moved from cli/tools (doctor's copy of verifySnapshot).
    #[test]
    fn snapshot_problems_are_missing_modified_and_added() {
        let root = test_dir("doctor-snapshot");
        let dir = project_paths(&root).approved.join("v1");
        fs::create_dir_all(dir.join(file::SCREENS)).unwrap();
        /// A file whose content is what the lock says.
        const KEPT: &str = "kept.html";
        const KEPT_TEXT: &str = "kept";
        /// A file whose content changed since the lock.
        const CHANGED: &str = "screens/changed.html";
        fs::write(dir.join(KEPT), KEPT_TEXT).unwrap();
        fs::write(dir.join(CHANGED), "now").unwrap();
        fs::write(dir.join("extra.css"), "x").unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap_err().message(),
            format!("No approval.lock.json in {}", dir.display())
        );
        write_json(
            &dir.join("approval.lock.json"),
            &json!({ "files": [
                { "path": KEPT, "sha256": sha256(KEPT_TEXT) },
                { "path": CHANGED, "sha256": sha256("before") },
                { "path": "gone.html", "sha256": sha256("gone") },
            ] }),
        )
        .unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap(),
            [
                format!("modified: {CHANGED}").as_str(),
                "missing: gone.html",
                "added: extra.css"
            ]
        );
    }
}
