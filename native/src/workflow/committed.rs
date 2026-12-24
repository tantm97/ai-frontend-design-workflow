//! Whether git holds an approved version: a commit of this branch has its lock and every file it
//! lists. And, when none does, where the version is and what the user can do about it. Everything
//! is read; nothing in the repository changes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use super::lock::{
    approved_differences, fits, hash_of, lock_of, locked_doc, short_hash, snapshot_dir,
    verify_snapshot, Found, Lock, LockedFile, ROOT_DOCS,
};
use super::state::{current_approval, field as state_key};
use crate::core::error::DfwError;
use crate::core::git::{Commits, Git, GitError, TreeFile};
use crate::core::js;
use crate::core::paths::{file, is_content, project_paths, rel};
use crate::core::util::design_files;

/// Why git does not hold a version, as a record of the loss says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    InNoCommit,
    NotCommitted,
    Shallow,
    OtherBranch,
    NoGit,
    OutOfTime,
}

impl Why {
    pub const fn as_str(self) -> &'static str {
        match self {
            Why::InNoCommit => "in-no-commit",
            Why::NotCommitted => "not-committed",
            Why::Shallow => "shallow",
            Why::OtherBranch => "other-branch",
            Why::NoGit => "no-git",
            Why::OutOfTime => "out-of-time",
        }
    }
}

/// An approved version no commit of this branch holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    pub version: String,
    pub hash: String,
    pub why: Why,
    /// The files that differ or are missing: in the last commit when the files on disk are the
    /// approved ones, else on disk.
    pub files: Vec<String>,
    /// What was found and the next step.
    pub message: String,
}

/// Where an approved version stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Held,
    /// A merge or its like is open: it can always be finished or aborted, so nothing is given up.
    Unfinished(String),
    Lost(Loss),
}

/// Most files a message names.
const SHOWN: usize = 10;

/// An approval as the state has it.
struct Approval<'a> {
    root: &'a Path,
    state: &'a Value,
    version: String,
    hash: String,
}

/// Where the approval `appr` (the current one of `state`) stands.
pub fn standing(root: &Path, state: &Value, appr: &Value) -> Result<Standing, DfwError> {
    let approval = Approval::new(root, state, appr);
    if approval.has_copy()? {
        return Ok(Standing::Held);
    }
    approval.standing(Git::open(root))
}

impl<'a> Approval<'a> {
    fn new(root: &'a Path, state: &'a Value, appr: &Value) -> Self {
        let text = |key: &str| js::to_string(appr.get(key));
        Approval {
            root,
            state,
            version: text(state_key::VERSION),
            hash: text(state_key::HASH),
        }
    }

    /// An intact copy that dfw made before 0.7.0.
    fn has_copy(&self) -> Result<bool, DfwError> {
        let Ok(dir) = snapshot_dir(&project_paths(self.root), &self.version) else {
            return Ok(false);
        };
        let lock = std::fs::read(dir.join(file::APPROVAL_LOCK)).ok();
        Ok(lock.is_some_and(|bytes| self.lock_in(&bytes).is_some())
            && verify_snapshot(self.root, &self.version)?.is_empty())
    }

    /// The lock in `bytes`, when it is the one of this approval.
    fn lock_in(&self, bytes: &[u8]) -> Option<Lock> {
        Lock::parse(bytes).filter(|lock| {
            lock.version == self.version
                && lock.hash == self.hash
                && hash_of(&lock.files) == self.hash
        })
    }

    fn standing(&self, git: Result<Git, GitError>) -> Result<Standing, DfwError> {
        let changed: Vec<String> = approved_differences(self.root, self.state)?
            .unwrap_or_default()
            .iter()
            .map(|difference| difference.file(self.root))
            .collect();
        match git.and_then(|git| self.in_repository(&git.for_a_search(), &changed)) {
            Ok(standing) => Ok(standing),
            Err(err) => Ok(Standing::Lost(self.without_answer(err, changed))),
        }
    }

    fn loss(&self, why: Why, files: Vec<String>, message: String) -> Loss {
        Loss {
            version: self.version.clone(),
            hash: self.hash.clone(),
            why,
            files,
            message,
        }
    }

    /// git could not say it.
    fn without_answer(&self, err: GitError, changed: Vec<String>) -> Loss {
        let version = &self.version;
        let (why, message) = match err {
            GitError::OutOfTime => (
                Why::OutOfTime,
                format!("The search for design {version} in the git history ran out of time, so it is not known whether git holds it. Nothing was changed. Run the command again."),
            ),
            GitError::NotInstalled => (
                Why::NoGit,
                format!("git was not found on PATH, so it is not known whether a commit holds design {version}. Nothing was changed. Install git and run the command again."),
            ),
            GitError::NoRepository if changed.is_empty() => (
                Why::NoGit,
                format!("This project is in no git repository, so no commit holds design {version}. Nothing was changed. The files are still the approved ones: run \"git init\", commit them with\n  {}\nand run the command again.", self.commit_command(None)),
            ),
            GitError::NoRepository => (
                Why::NoGit,
                format!("This project is in no git repository, so no commit holds design {version}, and these files are not the approved ones any more:\n{}\n{}", listed(&changed), self.give_up()),
            ),
            GitError::Refused(words) => (
                Why::NoGit,
                format!("git refused, so it is not known whether a commit holds design {version}. Nothing was changed.\n{words}"),
            ),
        };
        self.loss(why, changed, message)
    }

    /// The answers of git, in the order in which they matter: a version that is only somewhere else
    /// is never called lost.
    fn in_repository(&self, git: &Git, changed: &[String]) -> Result<Standing, GitError> {
        let version = &self.version;
        let place = lock_place(git, self.root)?;
        if self.find(git, &place, &Commits::Branch)?.is_some() {
            return Ok(Standing::Held);
        }
        let head = Head::read(git, &place, |bytes| self.lock_in(bytes).is_some())?;
        let approved = changed.is_empty();
        if approved && head.has_lock && self.present_in(git, &head)? {
            return Ok(Standing::Held);
        }
        if let Some(what) = git.unfinished()? {
            return Ok(Standing::Unfinished(format!("A {what} is in progress, and design {version} is not in this branch yet. Nothing was changed. Finish or abort the {what}, then run \"dfw reopen\" again.")));
        }
        let lost = |why, files, message| Ok(Standing::Lost(self.loss(why, files, message)));
        if !git.ignored(&[rel::APPROVAL_LOCK])?.is_empty() {
            return lost(
                Why::NotCommitted,
                vec![rel::APPROVAL_LOCK.to_string()],
                format!("git ignores {0}, so no commit holds design {version}. Nothing was changed. \"git check-ignore -v {0}\" prints the rule: change it, commit the lock with\n  {1}\nand run the command again.", rel::APPROVAL_LOCK, self.commit_command(Some(git))),
            );
        }
        let mut uncommitted = None;
        if approved {
            let files = self.not_in(git, &head)?;
            let message = format!("Design {version} is not committed, and opening it again would lose it. Nothing was changed. Missing or different in the last commit:\n{}\nCommit the design with\n  {}\nand run the command again.", listed(&files), self.commit_command(Some(git)));
            // Committed, but with other files: a hook changed them on the way, and would again.
            if !head.has_lock {
                return lost(Why::NotCommitted, files, message);
            }
            uncommitted = Some((files, message));
        }
        let (files, first) = uncommitted.map_or_else(
            || (changed.to_vec(), String::new()),
            |(files, message)| (files, format!("{message}\n")),
        );
        if git.is_shallow()? {
            return lost(Why::Shallow, files, format!("{first}This clone has only a part of the history, and no commit in it holds design {version}. Nothing was changed. Run \"git fetch --unshallow\", then run the command again."));
        }
        if let Some(commit) = self.find(git, &place, &Commits::Everywhere)? {
            let name = git.name_of(&commit)?.unwrap_or(commit);
            return lost(Why::OtherBranch, files, format!("{first}No commit of this branch holds design {version}, but \"{name}\" does. Nothing was changed. Merge it, or take its {}, then run the command again.", rel::STATE));
        }
        if approved {
            let message = format!("{first}If a commit hook changes the design files, a new commit gives the same result: keep {}/ out of that hook, or, if the user explicitly accepts that no commit holds {version} as approved, run the command with --accept-lost (it is recorded).", rel::DESIGN);
            return lost(Why::NotCommitted, files, message);
        }
        let message = format!("No commit holds design {version} (sha256 {}), and these files are not the approved ones any more:\n{}\nNothing was changed. {}", short_hash(&self.hash), listed(&files), self.give_up());
        lost(Why::InNoCommit, files, message)
    }

    fn give_up(&self) -> String {
        format!("Opening the design again gives {} up for good. If the user explicitly accepts that, run the command with --accept-lost (it is recorded).", self.version)
    }

    /// The commands that put the approved version into a commit.
    fn commit_command(&self, git: Option<&Git>) -> String {
        commit_command(self.root, git)
    }

    /// The newest commit of `commits` that holds the lock of this approval and every file it lists.
    fn find(&self, git: &Git, place: &str, commits: &Commits) -> Result<Option<String>, GitError> {
        let copy = rel::join(&rel::approved(&self.version), file::APPROVAL_LOCK);
        let commits = git.commits(commits)?;
        let asked: Vec<String> = commits
            .iter()
            .flat_map(|commit| [place, &copy].map(|path| git.at(commit, path)))
            .collect();
        let ids = git.ids_of(&asked)?;
        let mut locks: BTreeMap<&String, Option<Lock>> = BTreeMap::new();
        for (n, commit) in commits.iter().enumerate() {
            for id in ids[2 * n..2 * n + 2].iter().flatten() {
                if !locks.contains_key(id) {
                    locks.insert(id, self.lock_in(&git.blob(id)?));
                }
                if let Some(Some(lock)) = locks.get(id) {
                    if missing(git, &git.tree(commit)?, &lock.files)?.is_empty() {
                        return Ok(Some(commit.clone()));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Whether the last commit has each file on disk, which is the approved one, under the name and
    /// with the id git gives it now. Both can have changed since the approval: a folder renamed by
    /// letter case, a filter rule.
    fn present_in(&self, git: &Git, head: &Head) -> Result<bool, GitError> {
        let Ok(files) = content(self.root) else {
            return Ok(false);
        };
        let Some(names) = git.names(&files)?.into_iter().collect::<Option<Vec<_>>>() else {
            return Ok(false);
        };
        let ids = git.ids(&names)?;
        Ok(names
            .iter()
            .zip(&ids)
            .all(|(name, id)| head.tree.iter().any(|f| f.path == *name && f.id == *id)))
    }

    /// The files of the approved version the last commit does not have as approved.
    fn not_in(&self, git: &Git, head: &Head) -> Result<Vec<String>, GitError> {
        let lock = match lock_of(&project_paths(self.root), &self.entry()) {
            Ok(Found::Lock(lock)) => lock,
            _ => return Ok(vec![rel::APPROVAL_LOCK.to_string()]),
        };
        let mut files = missing(git, &head.tree, &lock.files)?;
        if !head.has_lock {
            files.push(rel::APPROVAL_LOCK.to_string());
        }
        Ok(files)
    }

    /// The approval as [`lock_of`] takes it.
    fn entry(&self) -> Value {
        js::object(vec![
            (state_key::VERSION, Some(self.version.clone().into())),
            (state_key::HASH, Some(self.hash.clone().into())),
        ])
    }
}

/// The last commit: its files, and whether it has the lock.
struct Head {
    tree: Vec<TreeFile>,
    has_lock: bool,
}

impl Head {
    fn read(git: &Git, place: &str, is_lock: impl Fn(&[u8]) -> bool) -> Result<Head, GitError> {
        if !git.has_commit()? {
            return Ok(Head {
                tree: Vec::new(),
                has_lock: false,
            });
        }
        let tree = git.tree(Git::HEAD)?;
        let has_lock = match tree.iter().find(|f| f.path == place) {
            Some(lock) => is_lock(&git.blob(&lock.id)?),
            None => false,
        };
        Ok(Head { tree, has_lock })
    }
}

/// The name git has for the lock: its folder may be tracked as `Design`.
fn lock_place(git: &Git, root: &Path) -> Result<String, GitError> {
    let name = if root.join(rel::APPROVAL_LOCK).exists() {
        git.names(&[rel::APPROVAL_LOCK.to_string()])?
            .pop()
            .flatten()
    } else {
        None
    };
    Ok(name.unwrap_or_else(|| rel::APPROVAL_LOCK.to_string()))
}

/// The files on disk that belong to an approved version, relative to the project.
fn content(root: &Path) -> Result<Vec<String>, DfwError> {
    let design = design_files(&project_paths(root).design)?;
    let docs = ROOT_DOCS.into_iter().filter(|doc| root.join(doc).exists());
    Ok(design
        .iter()
        .map(|f| rel::design(f))
        .chain(docs.map(str::to_string))
        .collect())
}

/// Those of the locked `files` that `tree` does not have with the approved content.
fn missing(git: &Git, tree: &[TreeFile], files: &[LockedFile]) -> Result<Vec<String>, GitError> {
    let mut by_name: BTreeMap<&str, &TreeFile> = BTreeMap::new();
    let mut by_letters: BTreeMap<String, Vec<&TreeFile>> = BTreeMap::new();
    for f in tree {
        by_name.insert(&f.path, f);
        by_letters.entry(f.path.to_lowercase()).or_default().push(f);
    }
    let mut out = Vec::new();
    for locked in files.iter().filter(|f| is_content(&f.path)) {
        let places = places_of(&locked.path);
        let mut held = false;
        for place in &places {
            let found = by_name.get(place.as_str()).copied().or_else(|| {
                match by_letters.get(&place.to_lowercase()).map(Vec::as_slice) {
                    Some([one]) => Some(*one),
                    _ => None,
                }
            });
            if let Some(found) = found {
                held = held
                    || locked.blob.as_deref() == Some(&found.id)
                    || fits(&git.blob(&found.id)?, &locked.sha256);
            }
        }
        if !held {
            out.push(places[0].clone());
        }
    }
    Ok(out)
}

/// Where in the project a file of a lock is: a root document has the path of a file that `design/`
/// may have instead.
fn places_of(path: &str) -> Vec<String> {
    let doc = ROOT_DOCS.iter().find(|doc| path == locked_doc(doc));
    doc.map(|doc| doc.to_string())
        .into_iter()
        .chain([rel::design(path)])
        .collect()
}

/// What the user has to do so that the approved design can be opened again; `None` when a commit
/// holds it already.
pub fn commit_reminder(root: &Path, state: &Value) -> Result<Option<String>, DfwError> {
    let Some(appr) = current_approval(state)? else {
        return Ok(None);
    };
    if standing(root, state, &appr)? == Standing::Held {
        return Ok(None);
    }
    let git = Git::open(root).ok();
    Ok(Some(format!(
        "Commit it: {}. \"dfw reopen\" works only when a commit holds the approved version.",
        commit_command(root, git.as_ref())
    )))
}

/// The first files of a list, one per line, and how many more there are.
pub fn listed(files: &[String]) -> String {
    let mut lines: Vec<String> = files.iter().take(SHOWN).map(|f| format!("  {f}")).collect();
    if files.len() > SHOWN {
        lines.push(format!("  and {} more", files.len() - SHOWN));
    }
    lines.join("\n")
}

/// The commands that commit the design, its documents and the workflow's records.
pub fn commit_command(root: &Path, git: Option<&Git>) -> String {
    let there = [rel::DESIGN, rel::PRODUCT_DOC, rel::DESIGN_DOC, rel::DFW];
    let there: Vec<&str> = there
        .into_iter()
        .filter(|f| root.join(f).exists())
        .collect();
    // git refuses the whole command when it names an ignored folder.
    let ignored: BTreeSet<String> = git
        .and_then(|git| git.ignored(&there).ok())
        .unwrap_or_default()
        .into_iter()
        .collect();
    let named: Vec<&str> = there
        .into_iter()
        .filter(|f| !ignored.contains(*f))
        .collect();
    format!("git add {} && git commit", named.join(" "))
}
