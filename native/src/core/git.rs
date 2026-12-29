//! The project's git repository, read only: the one place that starts git. Nothing here commits,
//! stages, fetches or checks anything out; `hash-object` runs without `-w`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::error::DfwError;
use crate::core::paths::{canonicalize, file, in_design, rel, Places, Project};
use crate::core::process::{find_executable, run_bytes, Input, Spawn};
use crate::core::util::make_temp_dir;

const PROGRAM: &str = "git";

/// How long one call may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the calls of one search through the history may take together.
pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);

/// The files whose presence says that git is in the middle of something, and what.
const UNFINISHED: [(&str, &str); 5] = [
    ("MERGE_HEAD", "merge"),
    ("rebase-merge", "rebase"),
    ("rebase-apply", "rebase"),
    ("CHERRY_PICK_HEAD", "cherry-pick"),
    ("REVERT_HEAD", "revert"),
];

/// What another git process (a hook that runs dfw) hands down and would point these calls at
/// another repository, index or reading of a path. `git rev-parse --local-env-vars` lists most;
/// its configuration variables stay, they are the user's settings.
const INHERITED: [&str; 16] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_GRAFT_FILE",
    "GIT_SHALLOW_FILE",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_NAMESPACE",
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

/// English messages, no lock on the index, no question, no fetch of a missing object.
const SETTINGS: [(&str, &str); 4] = [
    ("LC_ALL", "C"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_NO_LAZY_FETCH", "1"),
];

/// What git says, in English, for a folder without a repository.
const NO_REPOSITORY: &str = "not a git repository";
/// What git says when it stops at an object that is not in the clone. The words differ from version
/// to version, and for `cat-file` a newer one does not stop: it answers [`MISSING`], as for a name
/// that leads nowhere. Other words are [`GitError::Refused`], which is no answer either.
const NOT_HERE: [&str; 3] = [
    "promisor remote",
    "unable to read tree",
    "not a tree object",
];
/// The end of an answer of `git cat-file` for what it did not find.
const MISSING: &str = " missing";

/// Why git gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    NotInstalled,
    NoRepository,
    /// It ran past its time.
    OutOfTime,
    /// An object of the history is not in this clone, so the history does not say everything.
    Incomplete,
    /// Any other refusal, in git's own words.
    Refused(String),
}

/// What a clone without every object is, and the way out.
pub const INCOMPLETE: &str = "This clone does not have the contents of every file in the history, and dfw fetches nothing. Run \"git fetch --refetch --filter=blob:limit=1g\", then run the command again. If that does not help, \"git fsck\" names what is missing.";

impl From<GitError> for DfwError {
    fn from(err: GitError) -> DfwError {
        DfwError::new(match err {
            GitError::NotInstalled => {
                "git was not found on PATH. The approved design versions live in the history of your git repository: install git and run the command again.".to_string()
            }
            GitError::NoRepository => {
                "This project is in no git repository. The approved design versions live in its history: run \"git init\" in the project's folder and run the command again.".to_string()
            }
            GitError::OutOfTime => format!(
                "git did not answer within {} seconds. Run \"git status\" in the project to see what holds it up, then run the command again.",
                CALL_TIMEOUT.as_secs()
            ),
            GitError::Incomplete => INCOMPLETE.to_string(),
            GitError::Refused(words) => format!("git refused:\n{words}"),
        })
    }
}

/// The repository a project is in.
#[derive(Clone)]
pub struct Git {
    exe: PathBuf,
    root: PathBuf,
    /// Where the project has its design in the commits that are asked for.
    places: Places,
    /// The project's folder in the repository, as git has it: empty, or with a `/` at its end.
    prefix: String,
    /// The top of the repository, when git has the folder's name in another letter case than the
    /// disk. git takes no file below the folder for tracked then, unless it is asked from here.
    top: Option<PathBuf>,
    timeout: Duration,
    /// When a search has to be done.
    deadline: Option<Instant>,
}

/// The commits a search goes through.
pub enum Commits {
    /// `HEAD` and what it is made from.
    Branch,
    /// Every branch and tag, also of remotes, as far as they are here.
    Everywhere,
}

/// A lock some commit has in another folder than the project's.
pub struct LockElsewhere {
    /// The folder of the project then: empty, or with a `/` at its end.
    pub folder: String,
    /// The place of a lock beside the design, as git spells it.
    pub place: String,
    pub bytes: Vec<u8>,
}

/// A file of a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeFile {
    /// Relative to the project.
    pub path: String,
    pub id: String,
}

impl Git {
    pub const HEAD: &'static str = "HEAD";

    /// The repository of the project `root`.
    pub fn open(root: &Project) -> Result<Git, GitError> {
        let exe = find_executable(PROGRAM).ok_or(GitError::NotInstalled)?;
        Git::with(exe, root, CALL_TIMEOUT)
    }

    fn with(exe: PathBuf, root: &Project, timeout: Duration) -> Result<Git, GitError> {
        let mut git = Git {
            exe,
            root: root.to_path_buf(),
            places: root.places.clone(),
            prefix: String::new(),
            top: None,
            timeout,
            deadline: None,
        };
        let prefix = git.answer(&["rev-parse", "--show-prefix"])?;
        let prefix = String::from_utf8_lossy(&prefix);
        git.prefix = prefix.strip_suffix('\n').unwrap_or(&prefix).to_string();
        if let Some((top, tracked)) = git.tracked_folder()? {
            git.prefix = tracked;
            git.top = Some(top);
        }
        Ok(git)
    }

    /// The top of the repository and the project's folder as git has it, when that differs from
    /// the disk in letter case and both names lead to this folder.
    fn tracked_folder(&self) -> Result<Option<(PathBuf, String)>, GitError> {
        if self.prefix.is_empty() {
            return Ok(None);
        }
        let mut args = vec!["ls-files", "-z", "--full-name", "--"];
        let design = self.design_from_top();
        args.extend(design.iter().map(String::as_str));
        let tracked = self.answer(&args)?;
        let folders: BTreeSet<String> = fields(&tracked)
            .filter_map(|name| Some(split_folder(&name, &self.prefix)?.0.to_string()))
            .collect();
        if folders.is_empty() || folders.contains(&self.prefix) {
            return Ok(None);
        }
        let top = self.top()?;
        let here = canonicalize(&self.root).ok();
        let same = |folder: &String| canonicalize(&top.join(folder)).ok() == here;
        Ok(folders.into_iter().find(same).map(|folder| (top, folder)))
    }

    /// The top of the repository on disk.
    fn top(&self) -> Result<PathBuf, GitError> {
        let up = self.lines(&["rev-parse", "--show-cdup"])?;
        Ok(self.root.join(up.first().map_or("", String::as_str)))
    }

    /// Pathspecs from the top of the repository for the design and its documents, in any letter
    /// case.
    fn design_from_top(&self) -> Vec<String> {
        let paths = self.design_and_docs().into_iter();
        paths
            .map(|path| format!(":(top,icase,literal){}{path}", self.prefix))
            .collect()
    }

    /// What an approval is made of.
    fn design_and_docs(&self) -> Vec<String> {
        let folder = self.places.folder().to_string();
        std::iter::once(folder).chain(self.places.docs()).collect()
    }

    /// Where the project has its design in the commits that are asked for.
    pub fn places(&self) -> &Places {
        &self.places
    }

    /// The same repository, for commits that have the design at `places`.
    pub fn with_places(&self, places: &Places) -> Git {
        Git {
            places: places.clone(),
            ..self.clone()
        }
    }

    /// The same repository, with the project in `folder` of it.
    pub fn in_folder(&self, folder: &str) -> Git {
        Git {
            prefix: folder.to_string(),
            ..self.clone()
        }
    }

    /// The same repository, for calls that together have the time of one search.
    pub fn for_a_search(self) -> Git {
        let whole = SEARCH_TIMEOUT.min(self.timeout * 3);
        Git {
            deadline: Some(Instant::now() + whole),
            timeout: whole,
            ..self
        }
    }

    /// The output of `git <args>` in the project; an exit code other than 0 is an error.
    fn answer(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let (code, out, words) = self.call(args, None)?;
        match code {
            0 => Ok(out),
            _ if words.contains(NO_REPOSITORY) => Err(GitError::NoRepository),
            _ => Err(GitError::Refused(words)),
        }
    }

    /// `git <args>` in the project with `input` on its standard input: the exit code, the output
    /// and what it said on standard error.
    fn call(
        &self,
        args: &[&str],
        input: Option<Vec<u8>>,
    ) -> Result<(i32, Vec<u8>, String), GitError> {
        self.call_in(&self.root, args, input)
    }

    /// [`Git::call`] in the folder `dir`.
    fn call_in(
        &self,
        dir: &Path,
        args: &[&str],
        input: Option<Vec<u8>>,
    ) -> Result<(i32, Vec<u8>, String), GitError> {
        self.call_with(dir, args, input, None)
    }

    /// [`Git::call_in`], with `index` in the place of the repository's index.
    fn call_with(
        &self,
        dir: &Path,
        args: &[&str],
        input: Option<Vec<u8>>,
        index: Option<&Path>,
    ) -> Result<(i32, Vec<u8>, String), GitError> {
        let left = self.deadline.map_or(self.timeout, |end| {
            end.saturating_duration_since(Instant::now())
        });
        if left.is_zero() {
            return Err(GitError::OutOfTime);
        }
        let dir = dir.to_string_lossy();
        let args: Vec<String> = ["-C", &dir]
            .iter()
            .chain(args)
            .map(|a| a.to_string())
            .collect();
        let index = index.map(|file| file.to_string_lossy());
        let mut set = SETTINGS.to_vec();
        set.extend(index.as_deref().map(|file| ("GIT_INDEX_FILE", file)));
        let ran = run_bytes(
            &Spawn::direct(self.exe.to_string_lossy(), args),
            Input {
                set: &set,
                unset: &INHERITED,
                stdin: input,
            },
            left,
        );
        if ran.timed_out {
            return Err(GitError::OutOfTime);
        }
        if let Some(why) = ran.error {
            return Err(GitError::Refused(why));
        }
        let words = String::from_utf8_lossy(&ran.stderr).trim().to_string();
        match ran.status {
            Some(code) if code != 0 && NOT_HERE.iter().any(|said| words.contains(said)) => {
                Err(GitError::Incomplete)
            }
            Some(code) => Ok((code, ran.stdout, words)),
            None => Err(GitError::Refused(words)),
        }
    }

    /// The name git has, or will have, for each of the project's `files` (paths with `/`, relative
    /// to the project); `None` for one git does not take: ignored, in another repository, or
    /// behind a link.
    pub fn names(&self, files: &[String]) -> Result<Vec<Option<String>>, GitError> {
        let known = self.known()?;
        let mut by_place = None;
        Ok(files
            .iter()
            .map(|file| {
                if known.tracked(file) {
                    return Some(file.clone());
                }
                // The disk may spell the name in another way: NFD on macOS, or a letter case git
                // did not notice. Both names lead to one file.
                let places = by_place.get_or_insert_with(|| known.places(&self.root));
                let place = canonicalize(&self.root.join(file)).ok()?;
                match places.get(&place) {
                    Some(name) if known.tracked(name) || !known.has(file) => Some(name.clone()),
                    _ => known.has(file).then(|| file.clone()),
                }
            })
            .collect())
    }

    /// The names git has for the design and its documents, tracked or not.
    fn known(&self) -> Result<Names, GitError> {
        let (dir, folder) = match &self.top {
            Some(top) => (top, self.prefix.as_str()),
            None => (&self.root, ""),
        };
        let mut paths: Vec<String> = Vec::new();
        let own = self.design_and_docs();
        for path in &own {
            // Two folders or more below the top, git 2.39 finds no untracked file for a pathspec
            // in any letter case, only for a plain one: as we name it, and as the disk does.
            paths.push(format!(":(icase,literal){folder}{path}"));
            paths.push(format!(":(literal){folder}{path}"));
        }
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if own
                .iter()
                .any(|path| *path != name && path.eq_ignore_ascii_case(&name))
            {
                paths.push(format!(":(literal){folder}{name}"));
            }
        }
        let mut args = vec![
            "ls-files",
            "-z",
            "-t",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
        ];
        args.extend(paths.iter().map(String::as_str));
        let (code, out, words) = self.call_in(dir, &args, None)?;
        match code {
            0 => Ok(Names::parse(&out, folder)),
            _ => Err(GitError::Refused(words)),
        }
    }

    /// Those of the project's `files` that git keeps in another form than the disk has them, by the
    /// attributes of `commit` or by today's: a filter (as git LFS has), `ident`, or another
    /// encoding. Line ends are not meant. A rule may have been removed after the commit.
    pub fn filtered(&self, commit: &str, files: &[String]) -> Result<BTreeSet<String>, GitError> {
        const ATTRIBUTES: &str = ".gitattributes";
        let top = self.top()?;
        let files: Vec<String> = files
            .iter()
            .map(|f| format!("{}{f}", self.prefix))
            .collect();
        let mut found = self.with_filter(&top, &files, None)?;
        // Every folder above one of the files can have rules.
        let folders: BTreeSet<&str> = files
            .iter()
            .flat_map(|f| f.match_indices('/').map(|(at, _)| &f[..=at]))
            .chain([""])
            .collect();
        let rules: Vec<String> = folders.iter().map(|f| format!("{f}{ATTRIBUTES}")).collect();
        let names: Vec<String> = rules.iter().map(|f| format!("{commit}:{f}")).collect();
        let entries: String = rules
            .iter()
            .zip(self.known_ids(&names)?)
            .filter_map(|(file, id)| Some(format!("100644 {}\t{file}\0", id?)))
            .collect();
        if !entries.is_empty() {
            // git reads the rules of a commit only through an index: one of its own, outside the
            // repository.
            let failed = |err: std::io::Error| GitError::Refused(err.to_string());
            let dir = make_temp_dir(&std::env::temp_dir(), "dfw-attributes-").map_err(failed)?;
            let index = dir.join("index");
            let args = ["update-index", "-z", "--index-info"];
            let made = self.call_with(&top, &args, Some(entries.into_bytes()), Some(&index));
            let more = made.and_then(|(code, _, words)| match code {
                0 => self.with_filter(&top, &files, Some(&index)),
                _ => Err(GitError::Refused(words)),
            });
            // Cleanup: our own temporary folder.
            let _ = fs::remove_dir_all(&dir);
            found.extend(more?);
        }
        Ok(found
            .iter()
            .filter_map(|f| f.strip_prefix(&self.prefix).map(str::to_string))
            .collect())
    }

    /// Those of `files`, from the `top`, with such an attribute, by the rules on disk or in `index`.
    fn with_filter(
        &self,
        top: &Path,
        files: &[String],
        index: Option<&Path>,
    ) -> Result<BTreeSet<String>, GitError> {
        let mut args = vec!["check-attr", "-z", "--stdin"];
        args.extend(index.map(|_| "--cached"));
        args.extend(["filter", "ident", "working-tree-encoding"]);
        let input = files.iter().flat_map(|f| [f.as_bytes(), b"\0"]).flatten();
        let input = input.copied().collect();
        let (code, out, words) = self.call_with(top, &args, Some(input), index)?;
        if code != 0 {
            return Err(GitError::Refused(words));
        }
        let answer: Vec<String> = fields(&out).collect();
        // Path, attribute, value.
        let set = answer
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|a| !["unspecified", "unset"].contains(&a[2].as_str()));
        Ok(set.map(|a| a[0].clone()).collect())
    }

    /// Whether the index has `file`, a path from the project.
    pub fn tracks(&self, file: &str) -> Result<bool, GitError> {
        let only = format!(":(literal){file}");
        Ok(!self.answer(&["ls-files", "-z", "--", &only])?.is_empty())
    }

    /// Those of `files` a rule of git ignores. A tracked file is not ignored, and a file need not
    /// exist.
    pub fn ignored(&self, files: &[&str]) -> Result<Vec<String>, GitError> {
        let input = files.iter().flat_map(|f| [f.as_bytes(), b"\0"]).flatten();
        let input = input.copied().collect();
        let (code, out, words) = self.call(&["check-ignore", "-z", "--stdin"], Some(input))?;
        match code {
            // 1: none of them.
            0 | 1 => Ok(fields(&out).collect()),
            _ => Err(GitError::Refused(words)),
        }
    }
}

/// The history. Paths are relative to the project; [`Git::at`] makes them git's own.
impl Git {
    /// Whether anything was committed here.
    pub fn has_commit(&self) -> Result<bool, GitError> {
        let (code, _, _) = self.call(&["rev-parse", "--verify", "-q", "HEAD^{commit}"], None)?;
        Ok(code == 0)
    }

    /// The commits that changed the design, newest first; before them `HEAD`, or where every
    /// branch and tag stands.
    pub fn commits(&self, which: &Commits) -> Result<Vec<String>, GitError> {
        let (start, tips): (&[&str], _) = match which {
            Commits::Branch if !self.has_commit()? => return Ok(Vec::new()),
            Commits::Branch => (&[Git::HEAD], self.lines(&["rev-parse", Git::HEAD])?),
            Commits::Everywhere => (
                &["--branches", "--tags", "--remotes"],
                self.lines(&["rev-list", "--no-walk", "--branches", "--tags", "--remotes"])?,
            ),
        };
        let design = self.design_from_top();
        let mut args = vec!["log", "--full-history", "--format=%H"];
        args.extend(start);
        args.push("--");
        args.extend(design.iter().map(String::as_str));
        let mut commits = tips;
        for commit in self.lines(&args)? {
            if !commits.contains(&commit) {
                commits.push(commit);
            }
        }
        Ok(commits)
    }

    /// Every lock a commit ever had in another folder of the repository: the project's folder may
    /// have been moved. This looks at every commit of the repository, so it is asked last.
    pub fn locks_elsewhere(&self) -> Result<Vec<LockElsewhere>, GitError> {
        let copy = self.places.approved(&rel::join("*", file::APPROVAL_LOCK));
        let places = [self.places.design(in_design::APPROVAL_LOCK), copy]
            .map(|f| format!(":(top,icase,glob)**/{f}"));
        let mut args = vec!["log", "-m", "--full-history", "--no-renames", "--format="];
        args.extend([
            "--raw",
            "--no-abbrev",
            "-z",
            "--branches",
            "--tags",
            "--remotes",
        ]);
        if self.has_commit()? {
            args.push(Git::HEAD);
        }
        args.push("--");
        args.extend(places.iter().map(String::as_str));
        let out = self.answer(&args)?;
        // `:<mode> <mode> <id> <id> <letter>`, then the path.
        let changes: Vec<String> = fields(&out).collect();
        let found: BTreeSet<(String, String, String)> = changes
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|change| {
                let id = change[0].split(' ').nth(3)?;
                let (folder, place) = split_lock(&self.places, &change[1])?;
                let gone = id.bytes().all(|b| b == b'0');
                (!gone && folder != self.prefix)
                    .then(|| (folder.to_string(), place, id.to_string()))
            })
            .collect();
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = found.iter().map(|(_, _, id)| id.clone()).collect();
        let locks = found.into_iter().zip(self.blobs(&ids)?);
        Ok(locks
            .map(|((folder, place, _), bytes)| LockElsewhere {
                folder,
                place,
                bytes,
            })
            .collect())
    }

    /// The name of the file `path` of the project in `commit`, for [`Git::ids_of`].
    pub fn at(&self, commit: &str, path: &str) -> String {
        format!("{commit}:{}{path}", self.prefix)
    }

    /// The ids of the files with these names ([`Git::at`]); `None` where there is none, and where the
    /// object is not in this clone: [`Git::lacks_any`] tells them apart.
    pub fn ids_of(&self, names: &[String]) -> Result<Vec<Option<String>>, GitError> {
        let answer = self.kinds_of(names)?;
        Ok(answer
            .iter()
            .map(|line| line.strip_prefix("blob ").map(str::to_string))
            .collect())
    }

    /// [`Git::ids_of`], and an error when a commit has one of the files and this clone does not.
    fn known_ids(&self, names: &[String]) -> Result<Vec<Option<String>>, GitError> {
        let ids = self.ids_of(names)?;
        let none = names.iter().zip(&ids).filter(|(_, id)| id.is_none());
        match self.lacks_any(none.map(|(name, _)| name.as_str()))? {
            true => Err(GitError::Incomplete),
            false => Ok(ids),
        }
    }

    /// Whether a commit has a file with one of these `names` ([`Git::at`]), for which
    /// [`Git::ids_of`] gave no id: the folder it is in names it, and only its object is not here.
    /// Every version of git gives one answer for that and for a name that leads nowhere.
    pub fn lacks_any<'a>(&self, names: impl Iterator<Item = &'a str>) -> Result<bool, GitError> {
        let mut open: BTreeSet<String> = names.map(str::to_string).collect();
        while !open.is_empty() {
            // Each folder, and the entries of it that were not found.
            let mut folders: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for name in &open {
                let Some((commit, path)) = name.split_once(':') else {
                    continue;
                };
                if path.is_empty() {
                    // The top folder of a commit: there always is one.
                    return Ok(true);
                }
                let (folder, entry) = path.rsplit_once('/').unwrap_or(("", path));
                let entries = folders.entry(format!("{commit}:{folder}")).or_default();
                entries.insert(entry.to_string());
            }
            let asked: Vec<String> = folders.keys().cloned().collect();
            let kinds = self.kinds_of(&asked)?;
            open = BTreeSet::new();
            let mut trees: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for ((folder, entries), kind) in folders.into_iter().zip(kinds) {
                if let Some(id) = kind.strip_prefix("tree ") {
                    trees.entry(id.to_string()).or_default().extend(entries);
                } else if kind.ends_with(MISSING) {
                    open.insert(folder);
                }
            }
            let ids: Vec<String> = trees.keys().cloned().collect();
            for (tree, entries) in self.objects("tree", &ids)?.iter().zip(trees.values()) {
                if entries_of(tree, ids[0].len() / 2).any(|name| entries.contains(&name)) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// The kind and the id of what each of `names` leads to, else a text that ends with [`MISSING`].
    fn kinds_of(&self, names: &[String]) -> Result<Vec<String>, GitError> {
        self.asked(
            &["cat-file", "--batch-check=%(objecttype) %(objectname)"],
            names,
        )
    }

    /// The id git gives each of the project's `files` when it is added now, with the filters of
    /// this repository.
    pub fn ids(&self, files: &[String]) -> Result<Vec<String>, GitError> {
        let from_top: Vec<String> = files
            .iter()
            .map(|f| format!("{}{f}", self.prefix))
            .collect();
        self.asked(&["hash-object", "--stdin-paths"], &from_top)
    }

    /// The answer of a command that takes one line and gives one for each of `lines`.
    fn asked(&self, args: &[&str], lines: &[String]) -> Result<Vec<String>, GitError> {
        if lines.is_empty() {
            return Ok(Vec::new());
        }
        let mut input = lines.join("\n").into_bytes();
        input.push(b'\n');
        let (code, out, words) = self.call(args, Some(input))?;
        let answer: Vec<String> = text_lines(&out);
        if code != 0 || answer.len() != lines.len() {
            return Err(GitError::Refused(words));
        }
        Ok(answer)
    }

    fn lines(&self, args: &[&str]) -> Result<Vec<String>, GitError> {
        Ok(text_lines(&self.answer(args)?))
    }

    /// The bytes of a file as git stores them: no program of a filter runs.
    pub fn blob(&self, id: &str) -> Result<Vec<u8>, GitError> {
        let read = self.blobs(&[id.to_string()])?;
        Ok(read.into_iter().next().unwrap_or_default())
    }

    /// The bytes of each file of `ids`, as [`Git::blob`] gives them, in one call.
    pub fn blobs(&self, ids: &[String]) -> Result<Vec<Vec<u8>>, GitError> {
        self.objects("blob", ids)
    }

    /// The bytes of each object of `ids`, all of one `kind`, in one call.
    fn objects(&self, kind: &str, ids: &[String]) -> Result<Vec<Vec<u8>>, GitError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut input = ids.join("\n").into_bytes();
        input.push(b'\n');
        let (code, out, words) = self.call(&["cat-file", "--batch"], Some(input))?;
        if code != 0 {
            return Err(GitError::Refused(words));
        }
        let mut rest = out.as_slice();
        let mut objects = Vec::with_capacity(ids.len());
        for id in ids {
            // `<id> <kind> <size>`, the bytes, a line end; or `<id> missing`.
            let head = split_line(rest);
            if head
                .as_ref()
                .is_some_and(|(head, _)| head.ends_with(MISSING))
            {
                return Err(GitError::Incomplete);
            }
            let answer = head.and_then(|(head, after)| {
                let size: usize = head.strip_prefix(&format!("{id} {kind} "))?.parse().ok()?;
                Some((after.get(..size)?, after.get(size + 1..)?))
            });
            let Some((bytes, after)) = answer else {
                return Err(GitError::Refused(format!("{id}: no such file")));
            };
            objects.push(bytes.to_vec());
            rest = after;
        }
        Ok(objects)
    }

    /// Whether this clone has the objects with these ids.
    pub fn has_all(&self, ids: &[String]) -> Result<bool, GitError> {
        let kinds = self.kinds_of(ids)?;
        Ok(!kinds.iter().any(|kind| kind.ends_with(MISSING)))
    }

    /// The files of the project in `commit`; no links and no submodules.
    pub fn tree(&self, commit: &str) -> Result<Vec<TreeFile>, GitError> {
        const FILE: &str = "100";
        self.entries(commit, FILE)
    }

    /// The links of the project in `commit`.
    pub fn links(&self, commit: &str) -> Result<Vec<TreeFile>, GitError> {
        const LINK: &str = "120";
        self.entries(commit, LINK)
    }

    /// The entries of the project in `commit` whose mode starts with `mode`.
    fn entries(&self, commit: &str, mode: &str) -> Result<Vec<TreeFile>, GitError> {
        let mut args = vec!["ls-tree", "-r", "-z", "--full-tree", commit];
        if !self.prefix.is_empty() {
            args.push(&self.prefix);
        }
        Ok(fields(&self.answer(&args)?)
            .filter_map(|entry| {
                let (about, path) = entry.split_once('\t')?;
                let id = about.rsplit(' ').next()?;
                let path = path.strip_prefix(&self.prefix)?;
                about.starts_with(mode).then(|| TreeFile {
                    path: path.to_string(),
                    id: id.to_string(),
                })
            })
            .collect())
    }

    /// What git is in the middle of, when it is.
    pub fn unfinished(&self) -> Result<Option<&'static str>, GitError> {
        let mut args = vec!["rev-parse"];
        for (file, _) in UNFINISHED {
            args.extend(["--git-path", file]);
        }
        let places = self.lines(&args)?;
        Ok(places
            .iter()
            .zip(UNFINISHED)
            .find(|(place, _)| self.root.join(place).exists())
            .map(|(_, (_, what))| what))
    }

    pub fn is_shallow(&self) -> Result<bool, GitError> {
        let answer = self.lines(&["rev-parse", "--is-shallow-repository"])?;
        Ok(answer.first().is_some_and(|line| line == "true"))
    }

    /// A branch or tag with `commit` in its history; a branch of this repository first.
    pub fn name_of(&self, commit: &str) -> Result<Option<String>, GitError> {
        let contains = format!("--contains={commit}");
        let names = self.lines(&[
            "for-each-ref",
            &contains,
            "--format=%(symref) %(refname:short)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ])?;
        Ok(names
            .iter()
            .find_map(|line| line.strip_prefix(' ').map(str::to_string)))
    }
}

/// The first line of `out` and what follows it.
fn split_line(out: &[u8]) -> Option<(String, &[u8])> {
    let end = out.iter().position(|b| *b == b'\n')?;
    let line = String::from_utf8_lossy(&out[..end]).into_owned();
    Some((line, &out[end + 1..]))
}

/// The names in the folder that git stores as `tree`: `<mode> <name>`, a NUL and an id of `id`
/// bytes for each. A repository in it (a submodule) is left out: its object is never here.
fn entries_of(tree: &[u8], id: usize) -> impl Iterator<Item = String> + '_ {
    const SUBMODULE: &str = "160000";
    let mut rest = tree;
    std::iter::from_fn(move || {
        let end = rest.iter().position(|b| *b == 0)?;
        let entry = String::from_utf8_lossy(&rest[..end]).into_owned();
        rest = rest.get(end + 1 + id..)?;
        Some(entry)
    })
    .filter_map(|entry| {
        let (mode, name) = entry.split_once(' ')?;
        (mode != SUBMODULE).then(|| name.to_string())
    })
}

fn text_lines(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .lines()
        .map(str::to_string)
        .collect()
}

/// The project's folder and the place of a lock beside its design, from the path of a lock.
fn split_lock<'a>(places: &Places, path: &'a str) -> Option<(&'a str, String)> {
    let lower = path.to_ascii_lowercase();
    let lock = places.design(in_design::APPROVAL_LOCK);
    if lower.ends_with(&lock.to_ascii_lowercase()) {
        let (folder, place) = path.split_at_checked(path.len() - lock.len())?;
        return Some((folder, place.to_string()));
    }
    let approved = places.design(in_design::APPROVED).to_ascii_lowercase();
    let copies = lower.rfind(&format!("{approved}/"))?;
    Some((path.get(..copies)?, lock))
}

/// `name` as the folder it starts with, which is `folder` in any letter case, and the rest.
fn split_folder<'a>(name: &'a str, folder: &str) -> Option<(&'a str, &'a str)> {
    let (first, rest) = name.split_at_checked(folder.len())?;
    (first.to_lowercase() == folder.to_lowercase()).then_some((first, rest))
}

/// The NUL-terminated fields of an output.
fn fields(out: &[u8]) -> impl Iterator<Item = String> + '_ {
    out.split(|b| *b == 0)
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
}

/// The names of `git ls-files -t`, each with whether git tracks it.
struct Names(BTreeMap<String, bool>);

impl Names {
    /// How `-t` marks a file git does not track yet.
    const UNTRACKED: &'static str = "?";

    /// The names of the project in `folder`; they are given without it.
    fn parse(out: &[u8], folder: &str) -> Names {
        let mut names = BTreeMap::new();
        for field in fields(out) {
            let entry = field.split_once(' ');
            let name = |name| Some(split_folder(name, folder)?.1);
            if let Some((mark, name)) = entry.and_then(|(mark, full)| Some((mark, name(full)?))) {
                let tracked = names.entry(name.to_string()).or_insert(false);
                *tracked |= mark != Names::UNTRACKED;
            }
        }
        Names(names)
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    fn tracked(&self, name: &str) -> bool {
        self.0.get(name) == Some(&true)
    }

    /// The name for the real path of each file that exists; a tracked name wins. A link is not the
    /// file it leads to.
    fn places(&self, root: &Path) -> BTreeMap<PathBuf, String> {
        let mut places: BTreeMap<PathBuf, String> = BTreeMap::new();
        for (name, tracked) in &self.0 {
            let abs = root.join(name);
            if !fs::symlink_metadata(&abs).is_ok_and(|m| m.is_file()) {
                continue;
            }
            let Ok(place) = canonicalize(&abs) else {
                continue;
            };
            if *tracked || !places.contains_key(&place) {
                places.insert(place, name.clone());
            }
        }
        places
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{HTML_FILE, HTML_FILE_B};
    use crate::core::test_dir::TestDir;
    use crate::core::util::test_dir;

    /// A folder of the design that is a repository of its own.
    const REPOSITORY: &str = "nested";
    /// Where a linked `design/` leads.
    #[cfg(unix)]
    const ELSEWHERE: &str = "elsewhere";

    fn write(root: &Path, rel: &str) {
        let file = root.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "x").unwrap();
    }

    /// `git <args>` in `dir`, for what a test's user did.
    pub fn user(dir: &Path, args: &[&str]) {
        let git = Git {
            exe: find_executable(PROGRAM).unwrap(),
            root: dir.to_path_buf(),
            places: Places::in_folder(rel::DESIGN),
            prefix: String::new(),
            top: None,
            deadline: None,
            timeout: CALL_TIMEOUT,
        };
        git.answer(args).unwrap();
    }

    /// A project in a repository of its own, nothing in it yet.
    pub fn repository(label: &str) -> TestDir {
        let root = test_dir(label);
        user(&root, &["init", "-q"]);
        root
    }

    impl Git {
        /// A search in the repository of `root` that has no time left.
        pub fn out_of_time(root: &Project) -> Git {
            let deadline = Some(Instant::now());
            Git {
                deadline,
                ..Git::open(root).unwrap()
            }
        }
    }

    /// The names git gives `files`, which exist.
    fn names(root: &Project, files: &[&str]) -> Vec<Option<String>> {
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        Git::open(root).unwrap().names(&files).unwrap()
    }

    #[test]
    fn a_file_git_does_not_take_has_no_name() {
        let root = repository("git-names");
        let page = rel::design(HTML_FILE);
        let ignored = rel::design(HTML_FILE_B);
        let nested = rel::design(REPOSITORY);
        let inside = rel::join(&nested, HTML_FILE);
        for file in [&page, &ignored, &inside, rel::PRODUCT_DOC] {
            write(&root, file);
        }
        fs::write(root.join(".gitignore"), HTML_FILE_B).unwrap();
        user(&root.join(&nested), &["init", "-q"]);
        assert_eq!(
            names(&root, &[&page, &ignored, &inside, rel::PRODUCT_DOC]),
            [
                Some(page.clone()),
                None,
                None,
                Some(rel::PRODUCT_DOC.to_string())
            ]
        );
        let git = Git::open(&root).unwrap();
        assert_eq!(
            git.ignored(&[&page, &ignored]).unwrap(),
            std::slice::from_ref(&ignored)
        );
        assert!(git.ignored(&[&page]).unwrap().is_empty());
        // A tracked file is taken, whatever a rule says.
        user(&root, &["add", "-f", &ignored]);
        assert!(git.ignored(&[&ignored]).unwrap().is_empty());
        assert_eq!(names(&root, &[&ignored]), [Some(ignored)]);
    }

    /// Behind a link git has only the link, and the link is not the file it leads to.
    #[test]
    #[cfg(unix)]
    fn a_file_behind_a_link_has_no_name() {
        use std::os::unix::fs::symlink;
        let root = repository("git-links");
        let page = rel::design(HTML_FILE);
        write(&root, &page);
        fs::write(root.join(".gitignore"), rel::design(HTML_FILE)).unwrap();
        symlink(HTML_FILE, root.join(rel::design(HTML_FILE_B))).unwrap();
        assert_eq!(
            names(&root, &[&page]),
            [None],
            "an ignored file with a link to it"
        );
        let linked = repository("git-linked-design");
        write(&linked, &rel::join(ELSEWHERE, HTML_FILE));
        symlink(ELSEWHERE, linked.join(linked.places.folder())).unwrap();
        assert_eq!(names(&linked, &[&page]), [None], "a linked folder");
    }

    /// macOS: the disk keeps the name as it was typed, git composes it; and git does not see a
    /// rename that changes the letter case only.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_name_the_disk_spells_in_another_way_is_gits() {
        let root = repository("git-spelling");
        const LOGO: &str = "logo.svg";
        /// One name in both Unicode forms.
        const TYPED: &str = "A\u{309}nh.svg";
        const COMPOSED: &str = "\u{1ea2}nh.svg";
        let typed = rel::design(TYPED);
        write(&root, &typed);
        assert_eq!(names(&root, &[&typed]), [Some(rel::design(COMPOSED))]);
        let old = rel::design(&LOGO.to_uppercase());
        let new = rel::design(LOGO);
        write(&root, &old);
        user(&root, &["add", &old]);
        fs::rename(root.join(&old), root.join(&new)).unwrap();
        assert_eq!(names(&root, &[&new]), [Some(old)]);
    }

    #[test]
    fn a_folder_without_a_repository_says_so() {
        let root = test_dir("git-none");
        assert_eq!(Git::open(&root).err(), Some(GitError::NoRepository));
    }

    #[test]
    #[cfg(unix)]
    fn a_git_that_does_not_answer_is_given_up() {
        use std::os::unix::fs::PermissionsExt;
        let root = test_dir("git-slow");
        let exe = root.join("slow");
        fs::write(&exe, "#!/bin/sh\nsleep 20\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let open = Git::with(exe, &root, Duration::from_millis(200));
        assert_eq!(open.err(), Some(GitError::OutOfTime));
    }
}
