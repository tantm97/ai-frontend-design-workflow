//! Whether git holds an approved version: a commit has its lock and every file it lists. And, when
//! none does, where the version is and what the user can do about it. Everything is read; nothing in
//! the repository changes.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde_json::Value;

use super::lock::{
    approved_differences, differences, fits, hash_of, lock_of, locked_doc, short_hash,
    snapshot_dir, verify_snapshot, Difference, Found, Lock, LockedFile,
};
use super::state::{approved_versions, current_approval, field as state_key, state_field_error};
use crate::core::error::{exit, DfwError};
use crate::core::git::{
    Commits, Git, GitError, LockElsewhere, TreeFile, INCOMPLETE, SEARCH_TIMEOUT,
};
use crate::core::js;
use crate::core::paths::{doc, file, in_design, is_content, project_paths, rel, Places, Project};
use crate::core::process::quoted;
use crate::core::project::not_places;
use crate::core::state::places_of_approval;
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
    /// Objects of the history are not in this clone.
    Incomplete,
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
            Why::Incomplete => "incomplete",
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

/// Where an approved version can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The design folder has its files.
    Design,
    /// The copy dfw 0.6 made.
    Copy,
    Commit(Place),
}

/// Where in the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub commit: String,
    /// The folder the project was in then, when it was another one: empty for the top of the
    /// repository, else with a `/` at its end.
    pub folder: Option<String>,
    /// Where the project had its design in that commit.
    pub places: Places,
}

/// How many characters of a commit's id a message shows.
const SHORT_ID: usize = 12;

/// The first characters of a commit's id.
fn short_id(commit: &str) -> &str {
    commit.get(..SHORT_ID).unwrap_or(commit)
}

impl Source {
    /// Where that is, in a project with these places.
    pub fn told(&self, places: &Places) -> String {
        match self {
            Source::Design => format!("{}/ has its files", places.folder()),
            Source::Copy => format!(
                "its copy in {}/ is as it was approved",
                places.design(in_design::APPROVED)
            ),
            Source::Commit(Place { commit, folder, .. }) => {
                let moved = match folder.as_deref() {
                    None => String::new(),
                    Some("") => ", with the project at the top of the repository".to_string(),
                    Some(folder) => format!(", with the project in {folder}"),
                };
                format!("commit {} holds it{moved}", short_id(commit))
            }
        }
    }
}

/// The places approved versions are read back from. Its searches together have the time of one.
pub struct History<'a> {
    root: &'a Project,
    state: &'a Value,
    git: Result<Git, GitError>,
    elsewhere: RefCell<Vec<(Places, Rc<Elsewhere>)>>,
}

/// The locks of other folders, looked for once and only when they are needed.
type Elsewhere = OnceCell<Result<Vec<LockElsewhere>, GitError>>;

impl<'a> History<'a> {
    pub fn open(root: &'a Project, state: &'a Value) -> Self {
        let git = Git::open(root).map(Git::for_a_search);
        History {
            root,
            state,
            git,
            elsewhere: RefCell::default(),
        }
    }

    /// The locks of other folders that have a design at `places`.
    fn elsewhere_at(&self, places: &Places) -> Rc<Elsewhere> {
        let mut known = self.elsewhere.borrow_mut();
        if let Some((_, found)) = known.iter().find(|(at, _)| at == places) {
            return Rc::clone(found);
        }
        let new = Rc::new(Elsewhere::new());
        known.push((places.clone(), Rc::clone(&new)));
        new
    }

    /// The approval of the version `named` (`v1` or `1`), or the last one.
    pub fn approval(&self, named: Option<&str>) -> Result<Value, DfwError> {
        let list = approved_versions(self.state)
            .and_then(Value::as_array)
            .ok_or_else(|| state_field_error("design.approved", "a list"))?;
        let Some(last) = list.last() else {
            return Err(DfwError::new("No approved design."));
        };
        let Some(named) = named else {
            return Ok(last.clone());
        };
        let version_of = |appr: &Value| js::to_string(appr.get(state_key::VERSION));
        let is_it = |version: &str| version == named || version.strip_prefix('v') == Some(named);
        let found = list.iter().rev().find(|appr| is_it(&version_of(appr)));
        found.cloned().ok_or_else(|| {
            let known: Vec<String> = list.iter().map(version_of).collect();
            DfwError::new(format!(
                "There is no approved design \"{named}\". Approved: {}.",
                known.join(", ")
            ))
        })
    }

    /// The approvals whose version the design folder is not, oldest first.
    pub fn earlier(&self) -> Result<Vec<Value>, DfwError> {
        let current = current_approval(self.state)?;
        let all = approved_versions(self.state).and_then(Value::as_array);
        let all = all.into_iter().flatten();
        Ok(all
            .filter(|a| Some(*a) != current.as_ref())
            .cloned()
            .collect())
    }

    /// Where the approved version `appr` can be read, and its lock.
    ///
    /// # Errors
    /// With [`exit::UNVERIFIED`] when no place holds it; the message says why and what to do.
    pub fn read_back(&self, appr: &Value) -> Result<(Source, Lock), DfwError> {
        let approval = Approval::new(self.root, self.state, appr);
        if let Found::Lock(lock) = lock_of(&project_paths(self.root), appr)? {
            if approval.is_of(&lock) && differences(self.root, &lock)?.is_empty() {
                return Ok((Source::Design, lock));
            }
        }
        if let Some(lock) = approval.copy()? {
            return Ok((Source::Copy, lock));
        }
        // The commits have it where the design was then.
        let then = places_of_approval(appr).map_err(|broken| not_places(self.root, &broken))?;
        let then = Project::with(self.root.root(), then);
        let approval = Approval::new(&then, self.state, appr);
        let git = self.git.as_ref().map_err(Clone::clone);
        let git = git.map(|git| git.with_places(&then.places));
        let elsewhere = self.elsewhere_at(&then.places);
        let message = match git.and_then(|git| approval.in_history(&git, &elsewhere)) {
            Ok(Ok((commit, lock))) => return Ok((Source::Commit(commit), lock)),
            Ok(Err(message)) => message,
            Err(err) => approval.needs_git(err),
        };
        Err(DfwError::with_code(message, exit::UNVERIFIED))
    }
}

/// A file of an approved version: its path in the project, and its bytes as they are stored.
pub struct Stored {
    pub path: String,
    pub bytes: Vec<u8>,
    /// Whether the bytes are the approved ones. Else git keeps the file in a form of a filter.
    pub approved: bool,
}

impl History<'_> {
    /// git, with the project and its design where they were in the commit `at`.
    fn git_at(&self, at: &Place) -> Result<Git, GitError> {
        let git = self.git.as_ref().map_err(Clone::clone)?;
        let git = git.with_places(&at.places);
        let folder = at.folder.as_deref();
        Ok(folder.map(|folder| git.in_folder(folder)).unwrap_or(git))
    }

    /// The links the design had in the commit of `source`. No approval covers what a link leads to.
    pub fn links(&self, source: &Source) -> Result<Vec<String>, DfwError> {
        let Source::Commit(at) = source else {
            return Ok(Vec::new());
        };
        let links = self.git_at(at)?.links(&at.commit)?;
        let content = |path: &str| {
            let below = at.places.below(path).filter(|below| is_content(below))?;
            Some(self.root.design(below))
        };
        Ok(links.iter().filter_map(|f| content(&f.path)).collect())
    }

    /// The files of the version of `lock`, which [`History::read_back`] found at `source`.
    pub fn files(&self, source: &Source, lock: &Lock) -> Result<Vec<Stored>, DfwError> {
        let listed: Vec<&LockedFile> = content_of(lock).collect();
        let contents = match source {
            Source::Commit(at) => {
                let (git, commit) = (&self.git_at(at)?, &at.commit);
                let tree = git.tree(commit)?;
                let (names, mut read) = (Names::of(&tree), Read::default());
                let mut ids = Vec::with_capacity(listed.len());
                for locked in &listed {
                    let held = names.holds(git, commit, lock, locked, &mut read)?;
                    let held = held.ok_or_else(|| {
                        DfwError::internal(format!("{}: not in {commit}", locked.path))
                    })?;
                    ids.push(held.id.clone());
                }
                git.blobs(&ids)?
            }
            Source::Design | Source::Copy => {
                let p = project_paths(self.root);
                let copy = snapshot_dir(&p, &lock.version)?;
                let from = |locked: &&LockedFile| match source {
                    Source::Copy => copy.join(&locked.path),
                    _ => self
                        .root
                        .join(&places_of(&self.root.places, &locked.path)[0]),
                };
                let read = listed.iter().map(from).map(std::fs::read);
                read.collect::<Result<_, _>>()?
            }
        };
        let files = listed.iter().zip(contents);
        Ok(files
            .map(|(locked, bytes)| Stored {
                path: places_of(&self.root.places, &locked.path)[0].clone(),
                approved: fits(&bytes, &locked.sha256),
                bytes,
            })
            .collect())
    }
}

/// What a person can do that dfw has no time for.
fn by_hand_locks(places: &Places) -> String {
    let lock = places.design(in_design::APPROVAL_LOCK);
    let spec = quoted(&format!(":(top,glob)**/{lock}"));
    format!("\"git log --oneline --all -- {spec}\" lists the commits that wrote a lock")
}

/// The same, with the way to the files of a version.
fn by_hand(places: &Places) -> String {
    let locks = by_hand_locks(places);
    format!("{locks}, and \"git worktree add <folder> <commit>\" writes the files of one into a folder of its own.")
}

/// Most files a message names.
const SHOWN: usize = 10;

/// An approval as the state has it.
struct Approval<'a> {
    root: &'a Project,
    state: &'a Value,
    version: String,
    hash: String,
}

/// Where the approval `appr` (the current one of `state`) stands.
pub fn standing(root: &Project, state: &Value, appr: &Value) -> Result<Standing, DfwError> {
    let approval = Approval::new(root, state, appr);
    if approval.copy()?.is_some() {
        return Ok(Standing::Held);
    }
    approval.standing(Git::open(root))
}

impl<'a> Approval<'a> {
    fn new(root: &'a Project, state: &'a Value, appr: &Value) -> Self {
        let text = |key: &str| js::to_string(appr.get(key));
        Approval {
            root,
            state,
            version: text(state_key::VERSION),
            hash: text(state_key::HASH),
        }
    }

    /// The lock of an intact copy that dfw made before 0.7.0.
    fn copy(&self) -> Result<Option<Lock>, DfwError> {
        let Ok(dir) = snapshot_dir(&project_paths(self.root), &self.version) else {
            return Ok(None);
        };
        let lock = std::fs::read(dir.join(file::APPROVAL_LOCK)).ok();
        match lock.and_then(|bytes| self.lock_in(&bytes)) {
            Some(lock) if verify_snapshot(self.root, &self.version)?.is_empty() => Ok(Some(lock)),
            _ => Ok(None),
        }
    }

    /// The commit that holds this version and its lock, else what to say when none does.
    fn in_history(
        &self,
        git: &Git,
        elsewhere: &Elsewhere,
    ) -> Result<Result<(Place, Lock), String>, GitError> {
        let version = &self.version;
        let place = lock_place(git, self.root)?;
        let mut nearest = None;
        let (mut late, mut incomplete) = (false, false);
        for commits in [Commits::Branch, Commits::Everywhere] {
            match self.find(git, &place, &commits) {
                Ok(Search::Held(at, lock)) => return Ok(Ok((at, *lock))),
                Ok(Search::Nearest(near)) => nearest = nearest.or(near),
                Err(GitError::Incomplete) => incomplete = true,
                Err(err) => return Err(err),
            }
        }
        let given_up = self.given_up();
        if given_up.is_none() {
            for commits in [Commits::Branch, Commits::Everywhere] {
                match self.in_other_folders(git, elsewhere, &commits) {
                    Ok(Some((at, lock))) => return Ok(Ok((at, lock))),
                    Ok(None) => {}
                    Err(GitError::OutOfTime) => late = true,
                    Err(GitError::Incomplete) => incomplete = true,
                    Err(err) => return Err(err),
                }
            }
        }
        if incomplete {
            return Err(GitError::Incomplete);
        }
        Ok(Err(if let Some(at) = given_up {
            format!("Design {version} is in no commit: it was given up at {at} (\"dfw reopen --accept-lost\").")
        } else if git.is_shallow()? {
            format!("No commit in this clone holds design {version}, and the clone has only a part of the history. Run \"git fetch --unshallow\", then run the command again.")
        } else if let Some((commit, files)) = nearest {
            format!("No commit holds design {version} as it was approved. Commit {} has its lock, but there these files are missing or different:\n{}\nThe approved files were never committed, their commit was dropped (a squash merge, an amended commit), or an attribute or a filter set after the approval changed what git stores.", short_id(&commit), listed(&files))
        } else if late {
            format!("No commit of this folder holds design {version}. If the project was in another folder of the repository before, a commit may hold it there: the history is too long to look at every folder within {} seconds. {}", SEARCH_TIMEOUT.as_secs(), by_hand(&self.root.places))
        } else {
            format!("Design {version} is in no commit: it was never committed, or its commit was dropped (a squash merge, an amended commit).")
        }))
    }

    /// When the user gave this version up.
    fn given_up(&self) -> Option<String> {
        let history = self.state.get(state_key::HISTORY)?.as_array()?;
        let text = |event: &Value, key: &str| Some(event.get(key)?.as_str()?.to_string());
        let event = history.iter().rev().find(|event| {
            event.get(state_key::LOST).is_some()
                && text(event, state_key::FROM).as_ref() == Some(&self.version)
                && text(event, state_key::HASH).as_ref() == Some(&self.hash)
        })?;
        text(event, state_key::AT)
    }

    /// What to say when git gave no answer.
    fn needs_git(&self, err: GitError) -> String {
        let version = &self.version;
        match err {
            GitError::OutOfTime => format!("The search for design {version} in the git history ran out of time after {} seconds, so it is not known whether a commit holds it. The history is too long, and another run gives the same. {}", SEARCH_TIMEOUT.as_secs(), by_hand(&self.root.places)),
            GitError::NotInstalled => format!("Reading design {version} back needs git, which was not found on PATH. Install git and run the command again."),
            GitError::NoRepository => format!("Reading design {version} back needs git, and this project is in no git repository."),
            GitError::Incomplete => format!("It is not known whether a commit holds design {version}. {INCOMPLETE}"),
            GitError::Refused(words) => format!("git refused, so it is not known whether a commit holds design {version}.\n{words}"),
        }
    }

    /// The lock in `bytes`, when it is the one of this approval.
    fn lock_in(&self, bytes: &[u8]) -> Option<Lock> {
        Lock::parse(bytes).filter(|lock| self.is_of(lock))
    }

    /// Whether `lock` is the one of this approval, with files of a design only.
    fn is_of(&self, lock: &Lock) -> bool {
        lock.version == self.version
            && lock.hash == self.hash
            && hash_of(&lock.files) == self.hash
            && lock.files.iter().all(|f| stays_inside(&f.path))
    }

    fn standing(&self, git: Result<Git, GitError>) -> Result<Standing, DfwError> {
        let changed: Vec<String> = approved_differences(self.root, self.state)?
            .unwrap_or_default()
            .iter()
            // A link is no part of the version, so it does not make the files other ones.
            .filter(|difference| !matches!(difference, Difference::Link(_)))
            .map(|difference| difference.file(self.root))
            .collect();
        let asked = git.and_then(|git| {
            let search = git.clone().for_a_search();
            self.in_repository(&git, &search, &changed)
        });
        match asked {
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
                format!("The search for design {version} in the git history ran out of time, so it is not known whether git holds it. Nothing was changed. The history is too long, and another run gives the same. These files are not the approved ones any more:\n{}\n{}. Take the files back from the one of {version} with \"git restore --source <commit> -- <file>\", remove a file that was added since, commit the design, and run the command again.", listed(&changed), by_hand_locks(&self.root.places)),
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
            GitError::Incomplete => (
                Why::Incomplete,
                format!("It is not known whether a commit holds design {version}. Nothing was changed. {INCOMPLETE}"),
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
    ///
    /// The last commit is asked first, then the history of the project's folder: that answers for a
    /// design that is as it was approved, however long the history is. `search` is `git` with the
    /// time of a search.
    fn in_repository(
        &self,
        git: &Git,
        search: &Git,
        changed: &[String],
    ) -> Result<Standing, GitError> {
        let version = &self.version;
        let place = lock_place(git, self.root)?;
        let head = Head::read(git, &place, |bytes| self.lock_in(bytes).is_some())?;
        let approved = changed.is_empty();
        if approved && head.has_lock && self.present_in(git, &head)? {
            return Ok(Standing::Held);
        }
        let mut late = false;
        match self.find(search, &place, &Commits::Branch) {
            Ok(Search::Held(..)) => return Ok(Standing::Held),
            Err(GitError::OutOfTime | GitError::Incomplete) if approved => late = true,
            other => drop(other?),
        }
        if let Some(what) = git.unfinished()? {
            return Ok(Standing::Unfinished(format!("A {what} is in progress, and design {version} is not in this branch yet. Nothing was changed. Finish or abort the {what}, then run \"dfw reopen\" again.")));
        }
        let lost = |why, files, message| Ok(Standing::Lost(self.loss(why, files, message)));
        if !git
            .ignored(&[&self.root.design(in_design::APPROVAL_LOCK)])?
            .is_empty()
        {
            return lost(
                Why::NotCommitted,
                vec![self.root.design(in_design::APPROVAL_LOCK)],
                format!("git ignores {0}, so no commit holds design {version}. Nothing was changed. \"git check-ignore -v {0}\" prints the rule: change it, commit the lock with\n  {1}\nand run the command again.", self.root.design(in_design::APPROVAL_LOCK), self.commit_command(Some(git))),
            );
        }
        let mut uncommitted = None;
        if approved {
            let files = self.not_in(git, &head)?;
            if head.has_lock && self.only_filtered(&head, &files) {
                let again =
                    self.commit_command(Some(git))
                        .replacen("git add", "git add --renormalize", 1);
                return lost(Why::NotCommitted, files.clone(), format!("The last commit holds these files of design {version} as a filter of git wrote them, and no rule in .gitattributes names them where they are now, so git cannot give them back as they were approved. Nothing was changed.\n{}\nWrite them to a commit again with\n  {again}\nand run the command again.", listed(&files)));
            }
            let message = format!("Design {version} is not committed, and opening it again would lose it. Nothing was changed. Missing or different in the last commit:\n{}\nCommit the design with\n  {}\nand run the command again.", listed(&files), self.commit_command(Some(git)));
            // Committed, but with other files: a hook changed them on the way, and would again.
            if !head.has_lock || late {
                return lost(Why::NotCommitted, files, message);
            }
            uncommitted = Some((files, message));
        }
        let (files, first) = uncommitted.map_or_else(
            || (changed.to_vec(), String::new()),
            |(files, message)| (files, format!("{message}\n")),
        );
        let elsewhere = Elsewhere::new();
        if !approved
            && self
                .in_other_folders(search, &elsewhere, &Commits::Branch)?
                .is_some()
        {
            return Ok(Standing::Held);
        }
        if git.is_shallow()? {
            return lost(Why::Shallow, files, format!("{first}This clone has only a part of the history, and no commit in it holds design {version}. Nothing was changed. Run \"git fetch --unshallow\", then run the command again."));
        }
        let other = match self.find(search, &place, &Commits::Everywhere)? {
            Search::Held(at, _) => Some(at),
            Search::Nearest(_) if approved => None,
            Search::Nearest(_) => self
                .in_other_folders(search, &elsewhere, &Commits::Everywhere)?
                .map(|(at, _)| at),
        };
        if let Some(at) = other {
            let name = git.name_of(&at.commit)?.unwrap_or(at.commit);
            return lost(Why::OtherBranch, files, format!("{first}No commit of this branch holds design {version}, but \"{name}\" does. Nothing was changed. Merge it, or take its {}, then run the command again.", rel::STATE));
        }
        if approved {
            let message = format!("{first}If a commit hook changes the design files, a new commit gives the same result: keep {}/ out of that hook, or, if the user explicitly accepts that no commit holds {version} as approved, run the command with --accept-lost (it is recorded).", self.root.places.folder());
            return lost(Why::NotCommitted, files, message);
        }
        let message = format!("No commit holds design {version} (sha256 {}), and these files are not the approved ones any more:\n{}\nNothing was changed. {}", short_hash(&self.hash), listed(&files), self.give_up());
        lost(Why::InNoCommit, files, message)
    }

    /// Whether the last commit has all of these `files` by the id git gave them through a filter,
    /// which no rule names any more.
    fn only_filtered(&self, head: &Head, files: &[String]) -> bool {
        let Ok(Found::Lock(lock)) = lock_of(&project_paths(self.root), &self.entry()) else {
            return false;
        };
        let held: BTreeSet<String> = content_of(&lock)
            .filter(|f| {
                let place = &places_of(&self.root.places, &f.path)[0];
                let mut tree = head.tree.iter();
                tree.any(|t| t.path == *place && f.blob.as_deref() == Some(t.id.as_str()))
            })
            .map(|f| places_of(&self.root.places, &f.path)[0].clone())
            .collect();
        !files.is_empty() && files.iter().all(|f| held.contains(f))
    }

    fn give_up(&self) -> String {
        format!("Opening the design again gives {} up for good. If the user explicitly accepts that, run the command with --accept-lost (it is recorded).", self.version)
    }

    /// The commands that put the approved version into a commit.
    fn commit_command(&self, git: Option<&Git>) -> String {
        commit_command(self.root, git)
    }

    /// The commit that holds this version below another folder of the repository: the project may
    /// have been moved. The hash of the approval says for certain whether it is this one.
    fn in_other_folders(
        &self,
        git: &Git,
        elsewhere: &Elsewhere,
        commits: &Commits,
    ) -> Result<Option<(Place, Lock)>, GitError> {
        let locks = elsewhere.get_or_init(|| git.locks_elsewhere());
        let locks = locks.as_ref().map_err(Clone::clone)?;
        let ours = locks.iter().filter(|l| self.lock_in(&l.bytes).is_some());
        let places: BTreeSet<(&str, &str)> = ours
            .map(|l| (l.folder.as_str(), l.place.as_str()))
            .collect();
        for (folder, place) in places {
            let found = self.find(&git.in_folder(folder), place, commits)?;
            if let Search::Held(at, lock) = found {
                let folder = Some(folder.to_string());
                return Ok(Some((Place { folder, ..at }, *lock)));
            }
        }
        Ok(None)
    }

    /// The newest commit of `commits` that holds the lock of this approval and every file it lists;
    /// else the one with the lock that comes nearest to it.
    ///
    /// # Errors
    /// With [`GitError::Incomplete`] when none does, and one of them has a lock or a file that is not
    /// in this clone.
    fn find(&self, git: &Git, place: &str, commits: &Commits) -> Result<Search, GitError> {
        let copy = git
            .places()
            .approved(&rel::join(&self.version, file::APPROVAL_LOCK));
        let commits = git.commits(commits)?;
        let asked: Vec<String> = commits
            .iter()
            .flat_map(|commit| [place, &copy].map(|path| git.at(commit, path)))
            .collect();
        let ids = git.ids_of(&asked)?;
        let mut incomplete = false;
        let mut locks: BTreeMap<&String, Option<Lock>> = BTreeMap::new();
        for id in ids.iter().flatten() {
            if !locks.contains_key(id) {
                locks.insert(id, self.lock_in(&git.blob(id)?));
            }
        }
        let with_lock: Vec<(&String, &Lock)> = commits
            .iter()
            .enumerate()
            .flat_map(|(n, commit)| {
                let here = ids[2 * n..2 * n + 2].iter().flatten();
                here.filter_map(|id| Some((commit, locks.get(id)?.as_ref()?)))
                    .collect::<Vec<_>>()
            })
            .collect();
        let held = |commit: &String, lock: &Lock| {
            let commit = commit.clone();
            Search::Held(
                Place {
                    commit,
                    folder: None,
                    places: git.places().clone(),
                },
                Box::new(lock.clone()),
            )
        };
        let mut read = Read::default();
        if let Some((commit, lock)) = first_by_ids(git, &with_lock, &mut read)? {
            return Ok(held(commit, lock));
        }
        // An attribute, a filter or a name that changed since: file by file.
        let mut nearest: Option<(String, Vec<String>)> = None;
        for (commit, lock) in with_lock {
            let tree = git.tree(commit)?;
            let files = match missing(git, commit, &tree, lock, &mut read) {
                Err(GitError::Incomplete) => {
                    incomplete = true;
                    continue;
                }
                files => files?,
            };
            if files.is_empty() {
                return Ok(held(commit, lock));
            }
            if nearest
                .as_ref()
                .is_none_or(|(_, least)| files.len() < least.len())
            {
                nearest = Some((commit.clone(), files));
            }
        }
        let not_found = asked.iter().zip(&ids).filter(|(_, id)| id.is_none());
        if incomplete || git.lacks_any(not_found.map(|(name, _)| name.as_str()))? {
            return Err(GitError::Incomplete);
        }
        Ok(Search::Nearest(nearest))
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
        let in_head = |(name, id): (&String, &String)| {
            let mut tree = head.tree.iter();
            tree.any(|f| f.path == *name && f.id == *id)
        };
        if !names.iter().zip(&ids).all(in_head) {
            return Ok(false);
        }
        all_here(git, &ids)?;
        Ok(true)
    }

    /// The files of the approved version the last commit does not have as approved.
    fn not_in(&self, git: &Git, head: &Head) -> Result<Vec<String>, GitError> {
        let lock = match lock_of(&project_paths(self.root), &self.entry()) {
            Ok(Found::Lock(lock)) => lock,
            _ => return Ok(vec![self.root.design(in_design::APPROVAL_LOCK)]),
        };
        let mut files = missing(git, Git::HEAD, &head.tree, &lock, &mut Read::default())?;
        if !head.has_lock {
            files.push(self.root.design(in_design::APPROVAL_LOCK));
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

/// What a search through commits found.
enum Search {
    /// The commit, and the lock it has.
    Held(Place, Box<Lock>),
    /// No commit has everything. The one that has the lock and most of the files, and the files it
    /// has not.
    Nearest(Option<(String, Vec<String>)>),
}

/// What one search read, each thing once.
#[derive(Default)]
struct Read {
    /// Whether the content of a file git has, by its id, is the locked one.
    fits: BTreeMap<(String, String), bool>,
    /// The files of a lock that git keeps through a filter in a commit.
    filtered: BTreeMap<String, BTreeSet<String>>,
}

impl Read {
    /// Whether the file with this id is `f` of a lock. The id a lock names is not covered by its
    /// hash, so the content decides; git may keep it in the form of a filter, and only then is the
    /// id taken for it.
    fn is(
        &mut self,
        git: &Git,
        commit: &str,
        lock: &Lock,
        f: &LockedFile,
        id: &str,
    ) -> Result<bool, GitError> {
        if self.fits(git, id, &f.sha256)? {
            return Ok(true);
        }
        if f.blob.as_deref() != Some(id) {
            return Ok(false);
        }
        let place = |f: &LockedFile| places_of(git.places(), &f.path)[0].clone();
        if !self.filtered.contains_key(commit) {
            let files: Vec<String> = content_of(lock).map(place).collect();
            let filtered = git.filtered(commit, &files)?;
            self.filtered.insert(commit.to_string(), filtered);
        }
        Ok(self.filtered[commit].contains(&place(f)))
    }

    /// Read the content of every file of the lock by the id it names, in one call.
    fn read_named(&mut self, git: &Git, lock: &Lock) -> Result<(), GitError> {
        let named = content_of(lock).filter_map(|f| Some((f.blob.clone()?, f.sha256.clone())));
        let keys: Vec<_> = named.filter(|key| !self.fits.contains_key(key)).collect();
        if keys.is_empty() {
            return Ok(());
        }
        let ids: Vec<String> = keys.iter().map(|(id, _)| id.clone()).collect();
        for (key, bytes) in keys.into_iter().zip(git.blobs(&ids)?) {
            let fit = fits(&bytes, &key.1);
            self.fits.insert(key, fit);
        }
        Ok(())
    }

    fn fits(&mut self, git: &Git, id: &str, sha256: &str) -> Result<bool, GitError> {
        let key = (id.to_string(), sha256.to_string());
        if let Some(known) = self.fits.get(&key) {
            return Ok(*known);
        }
        let fit = fits(&git.blob(id)?, sha256);
        self.fits.insert(key, fit);
        Ok(fit)
    }
}

/// How many names one question to git may have.
const ASKED_AT_ONCE: usize = 20_000;

/// The files of a lock that are design content: 0.6 also locked what an operating system leaves in
/// a folder.
pub fn content_of(lock: &Lock) -> impl Iterator<Item = &LockedFile> {
    lock.files.iter().filter(|f| is_content(&f.path))
}

/// The names a file of the lock may have in `commit`: its own when the lock has its id, else (a lock
/// of 0.6) also its place in the copy.
fn names_at(git: &Git, commit: &str, lock: &Lock, f: &LockedFile) -> Vec<String> {
    let mut places = places_of(git.places(), &f.path);
    match f.blob {
        Some(_) => places.truncate(1),
        None => places.push(copy_of(git.places(), lock, &f.path)),
    }
    places.iter().map(|place| git.at(commit, place)).collect()
}

/// The first commit where every file of the lock has the id the lock says, or the content when it
/// says none: a question or two to git, however many commits there are, and one for each content
/// that was not read before.
fn first_by_ids<'a>(
    git: &Git,
    commits: &[(&'a String, &'a Lock)],
    read: &mut Read,
) -> Result<Option<(&'a String, &'a Lock)>, GitError> {
    let most = commits.iter().map(|(_, lock)| lock.files.len()).max();
    for some in commits.chunks((ASKED_AT_ONCE / most.unwrap_or(1).max(1)).max(1)) {
        let asked: Vec<Vec<Vec<String>>> = some
            .iter()
            .map(|(commit, lock)| {
                let files = content_of(lock);
                files.map(|f| names_at(git, commit, lock, f)).collect()
            })
            .collect();
        let names: Vec<String> = asked.iter().flatten().flatten().cloned().collect();
        let mut ids = git.ids_of(&names)?.into_iter();
        for ((commit, lock), files) in some.iter().zip(asked) {
            let mut same = true;
            for (f, names) in content_of(lock).zip(files) {
                // Every answer is taken, so the next file starts at its own.
                let found: Vec<String> = ids.by_ref().take(names.len()).flatten().collect();
                same = same && has(git, f, &found, read)?;
            }
            if same && holds_what_it_names(git, commit, lock, read)? {
                return Ok(Some((commit, lock)));
            }
        }
    }
    Ok(None)
}

/// Whether the files with the ids a lock names are the approved ones.
fn holds_what_it_names(
    git: &Git,
    commit: &str,
    lock: &Lock,
    read: &mut Read,
) -> Result<bool, GitError> {
    read.read_named(git, lock)?;
    for f in content_of(lock) {
        if let Some(blob) = &f.blob {
            if !read.is(git, commit, lock, f, blob)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether one of the files with these ids can be the locked one: by the id the lock names, else
/// by its content.
fn has(git: &Git, f: &LockedFile, ids: &[String], read: &mut Read) -> Result<bool, GitError> {
    if let Some(blob) = &f.blob {
        return Ok(ids.contains(blob));
    }
    for id in ids {
        if read.fits(git, id, &f.sha256)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a path of a lock, which is outside input when it comes from the history, is a file
/// below the folder it is relative to.
fn stays_inside(path: &str) -> bool {
    let drive = path.as_bytes().get(1) == Some(&b':');
    !drive
        && !path.contains(|c: char| c == '\\' || c.is_control())
        && path.split('/').all(|part| !["", ".", ".."].contains(&part))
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
fn lock_place(git: &Git, root: &Project) -> Result<String, GitError> {
    let name = if root.join(root.design(in_design::APPROVAL_LOCK)).exists() {
        git.names(&[root.design(in_design::APPROVAL_LOCK)])?
            .pop()
            .flatten()
    } else {
        None
    };
    Ok(name.unwrap_or_else(|| root.design(in_design::APPROVAL_LOCK)))
}

/// The files on disk that belong to an approved version, relative to the project.
fn content(root: &Project) -> Result<Vec<String>, DfwError> {
    let design = design_files(&project_paths(root).design)?;
    let docs = root.places.docs();
    let docs = docs.into_iter().filter(|doc| root.join(doc).exists());
    Ok(design.iter().map(|f| root.design(f)).chain(docs).collect())
}

/// The files of a commit by name, and by name without letter case.
struct Names<'a> {
    exact: BTreeMap<&'a str, &'a TreeFile>,
    letters: BTreeMap<String, Vec<&'a TreeFile>>,
}

impl<'a> Names<'a> {
    fn of(tree: &'a [TreeFile]) -> Self {
        let mut names = Names {
            exact: BTreeMap::new(),
            letters: BTreeMap::new(),
        };
        for f in tree {
            names.exact.insert(&f.path, f);
            let same = names.letters.entry(f.path.to_lowercase()).or_default();
            same.push(f);
        }
        names
    }

    fn get(&self, name: &str) -> Option<&'a TreeFile> {
        let exact = self.exact.get(name).copied();
        exact.or_else(
            || match self.letters.get(&name.to_lowercase())?.as_slice() {
                [one] => Some(*one),
                _ => None,
            },
        )
    }

    /// The file that has the approved content of `locked`, a file of the lock of `version`.
    fn holds(
        &self,
        git: &Git,
        commit: &str,
        lock: &Lock,
        locked: &LockedFile,
        read: &mut Read,
    ) -> Result<Option<&'a TreeFile>, GitError> {
        let copy = copy_of(git.places(), lock, &locked.path);
        for place in places_of(git.places(), &locked.path).iter().chain([&copy]) {
            let Some(found) = self.get(place) else {
                continue;
            };
            if read.is(git, commit, lock, locked, &found.id)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }
}

/// Those files of the `lock` that `tree` does not have with the approved content.
fn missing(
    git: &Git,
    commit: &str,
    tree: &[TreeFile],
    lock: &Lock,
    read: &mut Read,
) -> Result<Vec<String>, GitError> {
    let names = Names::of(tree);
    let mut out = Vec::new();
    for locked in content_of(lock) {
        if names.holds(git, commit, lock, locked, read)?.is_none() {
            out.push(places_of(git.places(), &locked.path)[0].clone());
        }
    }
    Ok(out)
}

/// Where in a project with these places a file of a lock is: a root document has the path of a file
/// that the design folder may have instead.
pub fn places_of(places: &Places, path: &str) -> Vec<String> {
    let doc = doc::ALL.iter().find(|name| path == locked_doc(name));
    doc.map(|name| places.doc(name))
        .into_iter()
        .chain([places.design(path)])
        .collect()
}

/// Where the copy of 0.6 has the file `path` of `lock`.
fn copy_of(places: &Places, lock: &Lock, path: &str) -> String {
    places.approved(&rel::join(&lock.version, path))
}

/// What the user has to do so that the approved design can be opened again; `None` when a commit
/// holds it already.
pub fn commit_reminder(root: &Project, state: &Value) -> Result<Option<String>, DfwError> {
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

/// The last commit names these contents; a clone need not have them.
fn all_here(git: &Git, ids: &[String]) -> Result<(), GitError> {
    match git.has_all(ids)? {
        true => Ok(()),
        false => Err(GitError::Incomplete),
    }
}

/// Those of `files`, relative to the project, that the last commit does not hold with the content
/// they have on disk.
///
/// # Errors
/// Also when it holds one whose content is not in this clone: git could not give it back.
pub fn not_in_last_commit(root: &Project, files: &[String]) -> Result<Vec<String>, DfwError> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let git = Git::open(root)?;
    let tree = match git.has_commit()? {
        true => git.tree(Git::HEAD)?,
        false => Vec::new(),
    };
    let names = git.names(files)?;
    let known: Vec<String> = names.iter().flatten().cloned().collect();
    let mut ids = git.ids(&known)?.into_iter();
    let (mut missing, mut there) = (Vec::new(), Vec::new());
    for (file, name) in files.iter().zip(&names) {
        // Every id is taken, so the next file has its own.
        let id = name.as_ref().and_then(|_| ids.next());
        let held = id.filter(|id| {
            let mut tree = tree.iter();
            tree.any(|f| Some(&f.path) == name.as_ref() && f.id == *id)
        });
        match held {
            Some(id) => there.push(id),
            None => missing.push(file.clone()),
        }
    }
    all_here(&git, &there)?;
    Ok(missing)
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
pub fn commit_command(root: &Project, git: Option<&Git>) -> String {
    let docs = root.places.docs();
    let there: Vec<&str> = std::iter::once(root.places.folder())
        .chain(docs.iter().map(String::as_str))
        .chain([rel::DFW])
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::git::tests::repository;
    use serde_json::json;

    /// Not "missing": nobody looked to the end.
    #[test]
    fn a_search_without_time_does_not_call_a_version_lost() {
        let root = repository("committed-time");
        let approval = json!({ (state_key::VERSION): "v1", (state_key::HASH): "0" });
        let state = json!({ (state_key::DESIGN): { (state_key::APPROVED): [approval.clone()] } });
        let mut history = History::open(&root, &state);
        let asked = |history: &History| history.read_back(&approval).unwrap_err();
        assert!(asked(&history).message().contains("in no commit"));
        history.git = Ok(Git::out_of_time(&root));
        let late = asked(&history);
        assert_eq!(late.exit_code(), exit::UNVERIFIED);
        assert!(late.message().contains("ran out of time"));
        assert!(!late.message().contains("no commit"));
        assert!(late.message().contains("git worktree add"));
    }

    /// The history is too long to search: an approved design that is not committed still gets the
    /// answer that helps, and another one more than the advice to try again.
    #[test]
    fn a_reopen_without_time_for_the_history_says_what_to_do() {
        const COMMIT: &str = "git add design";
        let root = repository("committed-late");
        std::fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        std::fs::write(root.join(rel::MANIFEST), "{}").unwrap();
        let state = json!({ (state_key::DESIGN): {} });
        let entry = json!({ (state_key::VERSION): "v1", (state_key::HASH): "0" });
        let approval = Approval::new(&root, &state, &entry);
        let git = Git::open(&root).unwrap();
        let late = Git::out_of_time(&root);
        let approved = approval.in_repository(&git, &late, &[]);
        let Ok(Standing::Lost(loss)) = approved else {
            panic!("{approved:?}");
        };
        assert_eq!(loss.why, Why::NotCommitted);
        assert!(loss.message.contains(COMMIT), "{}", loss.message);
        let changed = [rel::MANIFEST.to_string()];
        let err = approval.in_repository(&git, &late, &changed).unwrap_err();
        let loss = approval.without_answer(err, changed.to_vec());
        assert_eq!(loss.why, Why::OutOfTime);
        assert!(loss.message.contains("git restore --source"));
    }
}
