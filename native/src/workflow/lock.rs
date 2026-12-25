//! The lock of the approved design: where it is read, and how the files on disk are compared with
//! it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::state::{current_approval, field as state_key};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{canonicalize, file, is_content, project_paths, rel, ProjectPaths};
use crate::core::util::{design_files, design_links, list_files, read_json, sha256};

/// The keys of the lock of an approved version (`design/approval.lock.json`; its shape is
/// `core/schemas/approval-lock.schema.json`). The one dfw wrote into a copy before 0.7.0 has no
/// `schema`, `blob` and `changes`.
pub mod field {
    pub const SCHEMA: &str = "schema";
    /// The snapshot name (`v1`).
    pub const VERSION: &str = "version";
    pub const APPROVED_AT: &str = "approvedAt";
    /// The hash over every file of the snapshot.
    pub const HASH: &str = "hash";
    /// What the user approved.
    pub const NOTE: &str = "note";
    /// One `{ path, sha256 }` per file of the snapshot.
    pub const FILES: &str = "files";
    /// A file of the snapshot, relative to its folder.
    pub const PATH: &str = "path";
    pub const SHA256: &str = "sha256";
    /// The id git gives the file.
    pub const BLOB: &str = "blob";
    /// What is different from the version approved before.
    pub const CHANGES: &str = "changes";
    /// That version; `null` for the first approval.
    pub const SINCE: &str = "since";
    pub const ADDED: &str = "added";
    pub const CHANGED: &str = "changed";
    pub const REMOVED: &str = "removed";
    /// The files the approval deleted because they were not chosen, relative to `design/`.
    pub const PRUNED: &str = "pruned";
    /// The screens whose design was drawn again after the app (`dfw reopen --catch-up`).
    pub const CAUGHT_UP: &str = "caughtUp";
}

/// The number of the lock's form.
pub const SCHEMA: u64 = 1;

/// Canonical product/design documents live at the project root because Impeccable and Hallmark
/// read them there; they are frozen with the design.
pub const ROOT_DOCS: [&str; 2] = [rel::PRODUCT_DOC, rel::DESIGN_DOC];

/// One file of a lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedFile {
    /// Relative to `design/`; a document of the project root as `docs/<name>`.
    pub path: String,
    pub sha256: String,
    /// The id git gives the file; a lock of 0.6 has none.
    pub blob: Option<String>,
}

/// The lock of an approved version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lock {
    pub version: String,
    pub hash: String,
    pub files: Vec<LockedFile>,
    pub approved_at: Option<String>,
    pub note: Option<Value>,
    /// What is different from the version approved before.
    pub changes: Option<Value>,
}

impl Lock {
    /// The lock in the bytes of a file; `None` when it is not one.
    pub fn parse(bytes: &[u8]) -> Option<Lock> {
        Lock::from_value(&serde_json::from_slice(bytes).ok()?)
    }

    /// The lock in a JSON document; `None` when it is not one.
    fn from_value(lock: &Value) -> Option<Lock> {
        let text = |v: &Value, key: &str| v.get(key)?.as_str().map(str::to_string);
        let files = lock.get(field::FILES)?.as_array()?;
        let files: Option<Vec<LockedFile>> = files
            .iter()
            .map(|f| {
                Some(LockedFile {
                    path: text(f, field::PATH)?,
                    sha256: text(f, field::SHA256)?,
                    blob: text(f, field::BLOB),
                })
            })
            .collect();
        Some(Lock {
            version: text(lock, field::VERSION)?,
            hash: text(lock, field::HASH)?,
            files: files?,
            approved_at: text(lock, field::APPROVED_AT),
            note: lock.get(field::NOTE).cloned(),
            changes: lock.get(field::CHANGES).cloned(),
        })
    }
}

/// The folder of the approved snapshot `version` (`design/approved/v1`): the one join of a
/// version onto `design/approved`, made only for the form `freezeDesign` writes (v1, v2, ...).
pub fn snapshot_dir(p: &ProjectPaths, version: &str) -> Result<PathBuf, DfwError> {
    check_snapshot_name(version)?;
    Ok(p.approved.join(version))
}

/// The version names a folder: only the form `freezeDesign` writes (v1, v2, ...).
pub fn check_snapshot_name(version: &str) -> Result<(), DfwError> {
    let digits = version.strip_prefix('v').unwrap_or_default();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DfwError::new(format!(
            "Unknown snapshot \"{version}\". A snapshot is named v<number>, for example v1."
        )));
    }
    Ok(())
}

/// `verifySnapshot(root, version)`: verify an approved snapshot is intact (nobody edited it).
/// Returns one line per missing, modified or added file.
pub fn verify_snapshot(root: &Path, version: &str) -> Result<Vec<String>, DfwError> {
    let dir = snapshot_dir(&project_paths(root), version)?;
    let lock = read_json(&dir.join(file::APPROVAL_LOCK), Some(Value::Null))?;
    if !js::truthy(&lock) {
        return Err(DfwError::new(format!(
            "No approval.lock.json in {}",
            dir.display()
        )));
    }
    let listed = lock
        .get(field::FILES)
        .and_then(Value::as_array)
        .ok_or_else(|| DfwError::internal("lock.files is not iterable"))?;
    let path_of = |f: &Value| {
        f.get(field::PATH)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let mut problems = Vec::new();
    for f in listed {
        let path = path_of(f).ok_or_else(|| {
            DfwError::internal("The \"path\" argument must be of type string. Received undefined")
        })?;
        let abs = dir.join(&path);
        if !abs.exists() {
            problems.push(format!("missing: {path}"));
        } else if Some(sha256(fs::read(&abs)?).as_str())
            != f.get(field::SHA256).and_then(Value::as_str)
        {
            problems.push(format!("modified: {path}"));
        }
    }
    for rel in list_files(&dir, &[])? {
        let known = listed.iter().any(|f| path_of(f).as_deref() == Some(&rel));
        if rel != file::APPROVAL_LOCK && !known {
            problems.push(format!("added: {rel}"));
        }
    }
    Ok(problems)
}

/// The hash of a design: over the hash and the path of each file, in their order.
pub fn hash_of(files: &[LockedFile]) -> String {
    let lines: Vec<String> = files
        .iter()
        .map(|f| format!("{}  {}", f.sha256, f.path))
        .collect();
    sha256(lines.join("\n"))
}

/// What was found where the lock of an approved version belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Lock(Lock),
    Missing,
    /// Not a lock: conflict markers of a merge, a hand edit.
    Unreadable,
    /// The lock of another design.
    Other(Lock),
}

/// The lock file at `path`: `Missing`, `Unreadable` or a lock, of whatever version.
fn lock_at(path: &Path) -> Result<Found, DfwError> {
    if !path.exists() {
        return Ok(Found::Missing);
    }
    Ok(
        match read_json(path, None)
            .ok()
            .as_ref()
            .and_then(Lock::from_value)
        {
            Some(lock) => Found::Lock(lock),
            None => Found::Unreadable,
        },
    )
}

/// The lock beside the design, of whatever version; `None` when there is none dfw can read.
pub fn own_lock(p: &ProjectPaths) -> Result<Option<Lock>, DfwError> {
    Ok(match lock_at(&p.design.join(file::APPROVAL_LOCK))? {
        Found::Lock(lock) => Some(lock),
        _ => None,
    })
}

/// The lock that names `version`: the one beside the design, else the one in a copy of 0.6.
pub fn lock_named(p: &ProjectPaths, version: &str) -> Result<Option<Lock>, DfwError> {
    if let Some(lock) = own_lock(p)?.filter(|lock| lock.version == version) {
        return Ok(Some(lock));
    }
    Ok(
        match lock_at(&snapshot_dir(p, version)?.join(file::APPROVAL_LOCK))? {
            Found::Lock(lock) if lock.version == version => Some(lock),
            _ => None,
        },
    )
}

/// The lock of the approval `appr` (an entry of `design.approved` in the state): the one in
/// `design/` when it names that version and hash, else the one in the copy that versions before
/// 0.7.0 made, when that does; else why there is none. The one reader of a lock.
pub fn lock_of(p: &ProjectPaths, appr: &Value) -> Result<Found, DfwError> {
    let version = js::to_string(appr.get(state_key::VERSION));
    let hash = appr.get(state_key::HASH).and_then(Value::as_str);
    let of_it = |found: &Found| matches!(found, Found::Lock(l) if l.version == version && Some(l.hash.as_str()) == hash);
    let own = lock_at(&p.design.join(file::APPROVAL_LOCK))?;
    if of_it(&own) {
        return Ok(own);
    }
    // The state is the user's file: a version of another form names no folder.
    if let Ok(copy) = snapshot_dir(p, &version) {
        let copy = lock_at(&copy.join(file::APPROVAL_LOCK))?;
        // In a project of 0.6 the copy's lock is the only one: what is wrong with it is the answer.
        if of_it(&copy) || (own == Found::Missing && copy != Found::Missing) {
            return Ok(as_other(copy, of_it));
        }
    }
    Ok(as_other(own, of_it))
}

/// A lock that is not of the approval, as [`Found::Other`].
fn as_other(found: Found, of_it: impl Fn(&Found) -> bool) -> Found {
    match found {
        Found::Lock(lock) if !of_it(&Found::Lock(lock.clone())) => Found::Other(lock),
        found => found,
    }
}

/// How the design on disk differs from its lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Difference {
    Missing(String),
    Modified(String),
    Added(String),
    /// A link in the design: the approval does not cover what it leads to.
    Link(String),
    /// Nothing to compare with: what is wrong with the lock.
    NoLock(String),
}

impl std::fmt::Display for Difference {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Difference::Missing(path) => write!(f, "missing: {path}"),
            Difference::Modified(path) => write!(f, "modified: {path}"),
            Difference::Added(path) => write!(f, "added: {path}"),
            Difference::Link(path) => write!(
                f,
                "link: {path} (the approval does not cover what it leads to)"
            ),
            Difference::NoLock(why) => f.write_str(why),
        }
    }
}

impl Difference {
    /// The project-relative file it is about.
    pub fn file(&self, root: &Path) -> String {
        let path = match self {
            Difference::Missing(path)
            | Difference::Modified(path)
            | Difference::Added(path)
            | Difference::Link(path) => path,
            Difference::NoLock(_) => return rel::APPROVAL_LOCK.to_string(),
        };
        // `design/` may have a file of that path itself, when the root has none.
        let own = rel::design(path);
        match ROOT_DOCS.iter().find(|doc| *path == locked_doc(doc)) {
            Some(doc) if !root.join(&own).exists() => doc.to_string(),
            _ => own,
        }
    }
}

/// The part of a design's hash that messages and documents show.
pub fn short_hash(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

/// The path of a root document in a lock.
pub fn locked_doc(doc: &str) -> String {
    format!("docs/{doc}")
}

/// The approved design's differences from its lock; `None` while the current version is a draft.
pub fn approved_differences(
    root: &Path,
    state: &Value,
) -> Result<Option<Vec<Difference>>, DfwError> {
    let Some(appr) = current_approval(state)? else {
        return Ok(None);
    };
    let p = project_paths(root);
    let version = js::to_string(appr.get(state_key::VERSION));
    let no_lock = |why: String| Ok(Some(vec![Difference::NoLock(why)]));
    match lock_of(&p, &appr)? {
        Found::Lock(lock) => Ok(Some(differences(root, &lock)?)),
        Found::Missing => no_lock(format!("no lock: {} does not exist", rel::APPROVAL_LOCK)),
        Found::Unreadable => no_lock(format!("the lock of {version} cannot be read")),
        Found::Other(other) => no_lock(format!(
            "the lock is of another design: it names {} ({}), and {} approved {version} ({})",
            other.version,
            short_hash(&other.hash),
            rel::STATE,
            short_hash(&js::to_string(appr.get(state_key::HASH))),
        )),
    }
}

/// The approved content on disk: the path a lock gives each file, and where it is.
fn content(root: &Path) -> Result<BTreeMap<String, PathBuf>, DfwError> {
    let design = project_paths(root).design;
    let mut files: BTreeMap<String, PathBuf> = design_files(&design)?
        .into_iter()
        .map(|rel| {
            let abs = design.join(&rel);
            (rel, abs)
        })
        .collect();
    for doc in ROOT_DOCS {
        let abs = root.join(doc);
        if abs.exists() {
            files.insert(locked_doc(doc), abs);
        }
    }
    Ok(files)
}

/// Compare the files on disk with `lock`: the listed ones in their order, then those it does not
/// list.
pub fn differences(root: &Path, lock: &Lock) -> Result<Vec<Difference>, DfwError> {
    let on_disk = content(root)?;
    let mut found = Vec::new();
    // The state holds the hash too, so a lock changed together with a file is seen.
    if hash_of(&lock.files) != lock.hash {
        found.push(Difference::Modified(file::APPROVAL_LOCK.to_string()));
    }
    let mut seen: BTreeSet<&String> = BTreeSet::new();
    // A lock of 0.6 may list what is no content any more.
    let listed = lock.files.iter().filter(|f| is_content(&f.path));
    for locked in listed {
        let Some((path, abs)) = on_disk_as(root, &on_disk, &locked.path) else {
            found.push(Difference::Missing(locked.path.clone()));
            continue;
        };
        seen.insert(path);
        if !fits(&fs::read(abs)?, &locked.sha256) {
            found.push(Difference::Modified(locked.path.clone()));
        }
    }
    let added = on_disk.keys().filter(|path| !seen.contains(path));
    found.extend(added.map(|path| Difference::Added(path.clone())));
    let links = design_links(&project_paths(root).design)?;
    found.extend(links.into_iter().map(Difference::Link));
    Ok(found)
}

/// The file on disk a lock lists as `path`: by that name, else the one file that name leads to when
/// the disk spells it in another way (NFD on macOS, another letter case).
fn on_disk_as<'a>(
    root: &Path,
    on_disk: &'a BTreeMap<String, PathBuf>,
    path: &str,
) -> Option<(&'a String, &'a PathBuf)> {
    if let Some(found) = on_disk.get_key_value(path) {
        return Some(found);
    }
    let real = canonicalize(&project_paths(root).design.join(path)).ok()?;
    on_disk
        .iter()
        .find(|(_, abs)| canonicalize(abs).is_ok_and(|other| other == real))
}

/// How many bytes decide whether a file is text, as git does it.
const TEXT_PROBE: usize = 8000;

fn is_text(bytes: &[u8]) -> bool {
    !bytes[..bytes.len().min(TEXT_PROBE)].contains(&0)
}

/// `bytes` with every CRLF as LF.
fn with_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if *b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(*b);
        }
    }
    out
}

/// The hash a new lock gives a file: of what the user approved, whatever line ends this machine has.
pub fn content_hash(bytes: &[u8]) -> String {
    if is_text(bytes) {
        sha256(with_lf(bytes))
    } else {
        sha256(bytes)
    }
}

/// Whether a lock's hash is the one of `bytes`: as they are, or for a text file with LF or with CRLF
/// line ends (another machine may check it out with the others, and 0.6 hashed the bytes it had).
pub fn fits(bytes: &[u8], hash: &str) -> bool {
    if sha256(bytes) == hash {
        return true;
    }
    if !is_text(bytes) {
        return false;
    }
    let lf = with_lf(bytes);
    if sha256(&lf) == hash {
        return true;
    }
    let mut crlf = Vec::with_capacity(lf.len());
    for b in lf {
        if b == b'\n' {
            crlf.push(b'\r');
        }
        crlf.push(b);
    }
    sha256(crlf) == hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::{CSS_FILE, HTML_FILE, HTML_FILE_B};
    use crate::core::paths::OS_FILES;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{test_dir, write_json};
    use serde_json::json;

    /// The approved version of the projects below.
    const VERSION: &str = "v2";
    /// A page with two lines.
    const PAGE: &str = "<p>\n</p>\n";

    fn write(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
        let file = root.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn listed(path: &str, bytes: impl AsRef<[u8]>) -> LockedFile {
        LockedFile {
            path: path.to_string(),
            sha256: sha256(bytes),
            blob: None,
        }
    }

    fn lock(version: &str, files: &[LockedFile]) -> Lock {
        Lock {
            version: version.to_string(),
            hash: hash_of(files),
            files: files.to_vec(),
            approved_at: None,
            note: None,
            changes: None,
        }
    }

    fn write_lock(root: &Path, place: &str, lock: &Lock) {
        let files: Vec<Value> = lock
            .files
            .iter()
            .map(|f| json!({ (field::PATH): f.path, (field::SHA256): f.sha256 }))
            .collect();
        let doc = json!({ (field::VERSION): lock.version, (field::HASH): lock.hash, (field::FILES): files });
        write_json(&root.join(place), &doc).unwrap();
    }

    /// The state's entry of the approval that made `lock`.
    fn approval(lock: &Lock) -> Value {
        json!({ (state_key::VERSION): lock.version, (state_key::HASH): lock.hash })
    }

    fn state(lock: &Lock) -> Value {
        json!({ (state_key::DESIGN): { (state_key::STATUS): "approved", (state_key::APPROVED): [approval(lock)] } })
    }

    fn told(root: &Path, lock: &Lock) -> Vec<String> {
        let found = approved_differences(root, &state(lock)).unwrap().unwrap();
        found.iter().map(ToString::to_string).collect()
    }

    /// A design of one page, its lock, and the place of the lock in a copy of 0.6.
    fn project(label: &str) -> (TestDir, Lock, String) {
        let root = test_dir(label);
        write(&root, &rel::design(HTML_FILE), PAGE);
        let lock = lock(VERSION, &[listed(HTML_FILE, PAGE)]);
        let copy = rel::approved(&rel::join(VERSION, file::APPROVAL_LOCK));
        (root, lock, copy)
    }

    #[test]
    fn the_lock_of_an_approval_is_the_one_with_its_version_and_hash() {
        let (root, own, copy) = project("lock-of");
        let p = project_paths(&root);
        let of = |lock: &Lock| lock_of(&p, &approval(lock)).unwrap();
        assert_eq!(of(&own), Found::Missing);
        // A project of 0.6: only the copy has one.
        write_lock(&root, &copy, &own);
        assert_eq!(of(&own), Found::Lock(own.clone()));
        // Somebody approved with 0.6 after the first lock: v1 beside the copy of v2.
        let older = lock("v1", &[listed(HTML_FILE_B, "old")]);
        write_lock(&root, rel::APPROVAL_LOCK, &older);
        assert_eq!(of(&own), Found::Lock(own.clone()));
        fs::remove_file(root.join(&copy)).unwrap();
        assert_eq!(of(&own), Found::Other(older));
        // Two branches approved the same number: the hash tells them apart.
        let theirs = lock(VERSION, &[listed(HTML_FILE, "theirs")]);
        write_lock(&root, rel::APPROVAL_LOCK, &theirs);
        assert_eq!(of(&own), Found::Other(theirs));
        write(&root, rel::APPROVAL_LOCK, "<<<<<<< ours\n{");
        assert_eq!(of(&own), Found::Unreadable);
    }

    #[test]
    fn differences_name_each_file_once() {
        let (root, own, _) = project("lock-compare");
        write_lock(&root, rel::APPROVAL_LOCK, &own);
        assert!(told(&root, &own).is_empty());
        // What is no content changes nothing.
        write(&root, &rel::screen(OS_FILES[0]), "x");
        write(&root, &rel::join(rel::HANDOFF, HTML_FILE), "x");
        assert!(told(&root, &own).is_empty());
        write(&root, &rel::design(HTML_FILE), "<b>");
        write(&root, &rel::design(CSS_FILE), "x");
        write(&root, rel::DESIGN_DOC, "x");
        assert_eq!(
            told(&root, &own),
            [
                format!("modified: {HTML_FILE}"),
                format!("added: {CSS_FILE}"),
                "added: docs/DESIGN.md".to_string()
            ]
        );
        fs::remove_file(root.join(rel::design(HTML_FILE))).unwrap();
        assert_eq!(told(&root, &own)[0], format!("missing: {HTML_FILE}"));
        let about = Difference::Added(locked_doc(rel::DESIGN_DOC));
        assert_eq!(about.file(&root), rel::DESIGN_DOC);
    }

    /// A lock that was changed together with a file it lists.
    #[test]
    fn a_lock_whose_hash_is_not_that_of_its_files_is_modified() {
        const CHANGED: &str = "<b>";
        let (root, mut own, _) = project("lock-tampered");
        write(&root, &rel::design(HTML_FILE), CHANGED);
        own.files = vec![listed(HTML_FILE, CHANGED)];
        write_lock(&root, rel::APPROVAL_LOCK, &own);
        assert_eq!(told(&root, &own), ["modified: approval.lock.json"]);
    }

    /// 0.6 hashed the bytes as they were and listed files that are no content today.
    #[test]
    fn a_lock_of_0_6_fits_with_other_line_ends_and_its_os_files() {
        let (root, _, copy) = project("lock-0-6");
        let crlf = PAGE.replace('\n', "\r\n");
        let own = lock(
            VERSION,
            &[listed(OS_FILES[0], "x"), listed(HTML_FILE, &crlf)],
        );
        write_lock(&root, &copy, &own);
        for text in [PAGE, &crlf] {
            write(&root, &rel::design(HTML_FILE), text);
            assert!(told(&root, &own).is_empty(), "{text:?}");
        }
        assert!(fits(crlf.as_bytes(), &sha256(PAGE)));
        // Not a text file: every byte counts.
        assert!(!fits(b"\0\r\n", &sha256(b"\0\n")));
    }

    /// macOS: the lock has git's spelling of a name, the disk another one.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_name_the_disk_spells_in_another_way_is_found() {
        const TYPED: &str = "A\u{309}nh.svg";
        const LOGO: &str = "logo.svg";
        let root = test_dir("lock-spelling");
        write(&root, &rel::design(TYPED), PAGE);
        write(&root, &rel::design(LOGO), PAGE);
        let own = lock(
            VERSION,
            &[
                listed(&LOGO.to_uppercase(), PAGE),
                listed("\u{1ea2}nh.svg", PAGE),
            ],
        );
        write_lock(&root, rel::APPROVAL_LOCK, &own);
        assert!(told(&root, &own).is_empty());
    }
}
