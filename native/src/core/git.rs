//! The project's git repository, read only: the one place that starts git. Nothing here commits,
//! stages, fetches or checks anything out; `hash-object` runs without `-w`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::error::DfwError;
use crate::core::paths::{canonicalize, rel};
use crate::core::process::{find_executable, run_bytes, Input, Spawn};

const PROGRAM: &str = "git";

/// How long one call may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the calls of one search through the history may take together.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);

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

/// Why git gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitError {
    NotInstalled,
    NoRepository,
    /// It ran past its time.
    OutOfTime,
    /// Any other refusal, in git's own words.
    Refused(String),
}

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
            GitError::Refused(words) => format!("git refused:\n{words}"),
        })
    }
}

/// The repository a project is in.
pub struct Git {
    exe: PathBuf,
    root: PathBuf,
    /// The project's folder in the repository: empty, or with a `/` at its end.
    prefix: String,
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
    pub fn open(root: &Path) -> Result<Git, GitError> {
        let exe = find_executable(PROGRAM).ok_or(GitError::NotInstalled)?;
        Git::with(exe, root, CALL_TIMEOUT)
    }

    fn with(exe: PathBuf, root: &Path, timeout: Duration) -> Result<Git, GitError> {
        let mut git = Git {
            exe,
            root: root.to_path_buf(),
            prefix: String::new(),
            timeout,
            deadline: None,
        };
        let prefix = git.answer(&["rev-parse", "--show-prefix"])?;
        let prefix = String::from_utf8_lossy(&prefix);
        git.prefix = prefix.strip_suffix('\n').unwrap_or(&prefix).to_string();
        Ok(git)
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
        let left = self.deadline.map_or(self.timeout, |end| {
            end.saturating_duration_since(Instant::now())
        });
        if left.is_zero() {
            return Err(GitError::OutOfTime);
        }
        let root = self.root.to_string_lossy();
        let args: Vec<String> = ["-C", &root]
            .iter()
            .chain(args)
            .map(|a| a.to_string())
            .collect();
        let ran = run_bytes(
            &Spawn::direct(self.exe.to_string_lossy(), args),
            Input {
                set: &SETTINGS,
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
            Some(code) => Ok((code, ran.stdout, words)),
            None => Err(GitError::Refused(words)),
        }
    }

    /// The name git has, or will have, for each of the project's `files` (paths with `/`, relative
    /// to the project); `None` for one git does not take: ignored, in another repository, or
    /// behind a link.
    pub fn names(&self, files: &[String]) -> Result<Vec<Option<String>>, GitError> {
        let known = Names::parse(&self.answer(&[
            "ls-files",
            "-z",
            "-t",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            &any_case(rel::DESIGN),
            &any_case(rel::PRODUCT_DOC),
            &any_case(rel::DESIGN_DOC),
        ])?);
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
        let design = [rel::DESIGN, rel::PRODUCT_DOC, rel::DESIGN_DOC].map(any_case);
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

    /// The name of the file `path` of the project in `commit`, for [`Git::ids_of`].
    pub fn at(&self, commit: &str, path: &str) -> String {
        format!("{commit}:{}{path}", self.prefix)
    }

    /// The ids of the files with these names ([`Git::at`]); `None` where there is none.
    pub fn ids_of(&self, names: &[String]) -> Result<Vec<Option<String>>, GitError> {
        let answer = self.asked(
            &["cat-file", "--batch-check=%(objecttype) %(objectname)"],
            names,
        )?;
        Ok(answer
            .iter()
            .map(|line| line.strip_prefix("blob ").map(str::to_string))
            .collect())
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
        self.answer(&["cat-file", "blob", id])
    }

    /// The bytes of each file of `ids`, as [`Git::blob`] gives them, in one call.
    pub fn blobs(&self, ids: &[String]) -> Result<Vec<Vec<u8>>, GitError> {
        let mut input = ids.join("\n").into_bytes();
        input.push(b'\n');
        let (code, out, words) = self.call(&["cat-file", "--batch"], Some(input))?;
        if code != 0 {
            return Err(GitError::Refused(words));
        }
        let mut rest = out.as_slice();
        let mut blobs = Vec::with_capacity(ids.len());
        for id in ids {
            // `<id> blob <size>`, the bytes, a line end.
            let answer = split_line(rest).and_then(|(head, after)| {
                let size: usize = head.strip_prefix(&format!("{id} blob "))?.parse().ok()?;
                Some((after.get(..size)?, after.get(size + 1..)?))
            });
            let Some((bytes, after)) = answer else {
                return Err(GitError::Refused(format!("{id}: no such file")));
            };
            blobs.push(bytes.to_vec());
            rest = after;
        }
        Ok(blobs)
    }

    /// The files of the project in `commit`; no links and no submodules.
    pub fn tree(&self, commit: &str) -> Result<Vec<TreeFile>, GitError> {
        const FILE: &str = "100";
        Ok(fields(&self.answer(&["ls-tree", "-r", "-z", commit])?)
            .filter_map(|entry| {
                let (about, path) = entry.split_once('\t')?;
                let id = about.rsplit(' ').next()?;
                about.starts_with(FILE).then(|| TreeFile {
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

fn text_lines(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .lines()
        .map(str::to_string)
        .collect()
}

/// A pathspec that finds `path` under any letter case: the folder may be tracked as `Design`.
fn any_case(path: &str) -> String {
    format!(":(icase){path}")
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

    fn parse(out: &[u8]) -> Names {
        let mut names = BTreeMap::new();
        for field in fields(out) {
            if let Some((mark, name)) = field.split_once(' ') {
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
    fn user(dir: &Path, args: &[&str]) {
        let git = Git {
            exe: find_executable(PROGRAM).unwrap(),
            root: dir.to_path_buf(),
            prefix: String::new(),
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
        pub fn out_of_time(root: &Path) -> Git {
            let deadline = Some(Instant::now());
            Git {
                deadline,
                ..Git::open(root).unwrap()
            }
        }
    }

    /// The names git gives `files`, which exist.
    fn names(root: &Path, files: &[&str]) -> Vec<Option<String>> {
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
        symlink(ELSEWHERE, linked.join(rel::DESIGN)).unwrap();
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
