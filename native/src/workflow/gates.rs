//! Ports `core/lib/gate.mjs`: the write gate decision (`decideWrite`) and the paths a tool call
//! writes (`filesFromPatch`, `filesFromToolInput`).

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde_json::Value;

use crate::core::config::{gate_allow, gate_design_paths, gate_immutable};
use crate::core::error::DfwError;
use crate::core::host::{input, patch, tool};
use crate::core::js;
use crate::core::paths::{
    self, file, global_dir, inside_real, real_path, resolve, to_posix, Place, FOLD_CASE,
};
use crate::core::util::glob_to_regex;

use super::shell::{Kind, Reading, Target, MAX_TARGETS};
use super::state::{current_approval, design_lock, field, gate, gate_passed};

/// The text of the gate's refusals and errors, named once (the golden tests record it).
pub mod message {
    use crate::core::paths::rel;

    /// A write to the gate's own state in `.dfw/`.
    pub fn gate_state(file: &str) -> String {
        format!("dfw gate: \"{file}\" holds dfw's gates, approvals, decisions, settings or review comments; only dfw commands change it. Run the dfw command for the change (dfw approve, dfw reopen, dfw decide, dfw config set, dfw stack set, dfw comments ...); approvals, re-opening and gate settings need the user's word first.")
    }

    /// A write to a frozen snapshot (or another immutable path).
    pub fn frozen(file: &str) -> String {
        format!("dfw gate: \"{file}\" is part of a frozen, approved design snapshot and is immutable. To change the approved design, ask the user, then run \"dfw reopen --reason <why>\" and edit the working copy in {}/.", rel::DESIGN)
    }

    /// Any write outside `.dfw/` in a review-only project.
    pub fn review_only() -> String {
        format!("dfw gate: this project is in review-only mode; no files may be modified except under {}/. Report findings instead.", rel::DFW)
    }

    /// A write to the design while design `v{version}` is locked.
    pub fn locked(version: &str) -> String {
        format!("dfw gate: design v{version} is approved and locked. Visual changes to an approved design need user approval: ask the user, then run \"dfw reopen --reason <why>\".")
    }

    /// A write to implementation code before the gates; `missing` lists them, comma separated.
    pub fn not_yet(file: &str, missing: &str) -> String {
        format!("dfw gate: implementation files cannot be modified yet (\"{file}\"). Missing: {missing}. Continue the design workflow (/dfw status) or, if the user explicitly wants this edit outside the workflow, ask them to add the path to gate.allow (dfw config set gate.allow ...).")
    }

    /// The parts of [`not_yet`]'s list.
    pub const MISSING_G2: &str = "G2 (approved, frozen design)";
    pub const MISSING_G3: &str = "G3 (approved technology stack)";
    pub fn missing_phase(current: &str) -> String {
        format!("phase \"implement\" (current: \"{current}\")")
    }

    /// A write to a file in dfw's global folder that decides its behaviour.
    pub fn global(file: &str) -> String {
        format!("dfw gate: \"{file}\" decides dfw's behaviour for this user (dfw's global settings and installed binaries); the agent may not change it. If the user wants a setting changed, they run \"dfw config set <key> <value> --global\" themselves.")
    }

    /// A folder written as a whole that holds dfw's global folder.
    pub fn holds_global(folder: &str) -> String {
        format!("dfw gate: \"{folder}\" holds dfw's global settings and installed binaries; the agent may not remove, move or replace it as a whole.")
    }

    /// A shell command that would remove, move or copy over the whole project folder.
    pub fn holds_project(folder: &str) -> String {
        format!("dfw gate: \"{folder}\" holds this project, with its design and dfw's gate files; a shell command may not remove, move or replace it as a whole.")
    }

    /// A shell command that writes a refused path: what writes it, the gate's reason, the next
    /// step. `assumed` names the folder the path was decided under when a `cd` may not have run.
    pub fn shell(
        word: &str,
        how: &str,
        reason: &str,
        dfw_files: bool,
        assumed: Option<(&str, &str)>,
    ) -> String {
        let reason = reason.strip_prefix("dfw gate: ").unwrap_or(reason);
        let mut first = reason.chars();
        let reason = first.next().map_or(String::new(), |c| {
            c.to_uppercase().collect::<String>() + first.as_str()
        });
        let assumed = assumed.map_or(String::new(), |(dir, tools)| {
            format!(" (Decided under {dir}, because the cd before it may not have happened. Use {tools} with an absolute path, or write outside the project.)")
        });
        let ending = if dfw_files {
            "Do not write dfw's files through the shell."
        } else {
            "Do not write files through the shell."
        };
        format!("dfw gate: the shell command writes \"{word}\" ({how}).{assumed} {reason} {ending}")
    }

    /// The pre-check stopped after its target cap.
    pub fn too_many_targets(max: usize) -> String {
        format!("dfw gate: the shell command writes more than {max} paths; the write gate checked the first {max} only.")
    }

    /// A shell call whose command the gate cannot read.
    pub fn unreadable_command(why: &str) -> String {
        format!("the shell call's command {why}; the write gate could not check it.")
    }

    /// A write tool call without its input.
    pub fn no_tool_input(tool: &str) -> String {
        format!("the host sent no tool input for {tool}; the write gate could not check this call. Update the host CLI or report it to the dfw maintainers.")
    }

    /// A write tool call whose path field holds something else.
    pub fn not_a_path(tool: &str, key: &str, value: &str) -> String {
        format!("the {tool} call has a \"{key}\" that is not a path ({value}); the write gate could not check it. Update the host CLI or report it to the dfw maintainers.")
    }
}

/// Why a write is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Allowed,
    /// One of the gate's own files in `.dfw/`.
    GateState,
    /// A frozen snapshot or another `gate.immutable` path.
    Frozen,
    ReviewOnly,
    Locked,
    /// Implementation code before the gates.
    NotYet,
    /// A file in dfw's global folder that decides its behaviour.
    Global,
    /// A folder that holds the project.
    HoldsProject,
}

/// Whether a write is allowed, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub allow: bool,
    /// The message for the agent when the write is refused.
    pub reason: Option<String>,
    pub why: Why,
}

impl Decision {
    fn allow() -> Self {
        Decision {
            allow: true,
            reason: None,
            why: Why::Allowed,
        }
    }

    fn deny(why: Why, reason: String) -> Self {
        Decision {
            allow: false,
            reason: Some(reason),
            why,
        }
    }
}

/// The gate's globs, compiled once for every path one call decides.
pub struct GateGlobs {
    fold: bool,
    /// `gate.immutable`, lower case when `fold`.
    immutable: Vec<Regex>,
    allow: Vec<Regex>,
    design: Vec<Regex>,
    /// `gate.designPaths`, lower case when `fold`.
    design_any_case: Vec<Regex>,
    /// The literal folder or file before the first wildcard of each `gate.immutable` glob, and of
    /// each design path (lower case when `fold`).
    immutable_heads: Vec<String>,
    design_heads: Vec<String>,
    /// The same for `gate.allow`, as written.
    allow_heads: Vec<String>,
}

impl GateGlobs {
    pub fn new(config: &Value, fold: bool) -> Self {
        let case = |g: &String| if fold { g.to_lowercase() } else { g.clone() };
        let compile = |globs: &[String], lower: bool| -> Vec<Regex> {
            globs
                .iter()
                .filter_map(|g| glob_to_regex(&if lower { case(g) } else { g.clone() }).ok())
                .collect()
        };
        let heads = |globs: &[String]| -> Vec<String> {
            globs.iter().filter_map(|g| glob_head(&case(g))).collect()
        };
        let immutable = gate_immutable(config);
        let design = gate_design_paths(config);
        GateGlobs {
            fold,
            immutable: compile(&immutable, true),
            allow: compile(&gate_allow(config), false),
            design: compile(&design, false),
            design_any_case: compile(&design, true),
            immutable_heads: heads(&immutable),
            design_heads: heads(&design),
            allow_heads: gate_allow(config)
                .iter()
                .filter_map(|g| glob_head(g))
                .collect(),
        }
    }

    fn case(&self, rel: &str) -> String {
        if self.fold {
            rel.to_lowercase()
        } else {
            rel.to_string()
        }
    }

    fn any(globs: &[Regex], rel: &str) -> bool {
        globs.iter().any(|re| re.is_match(rel))
    }

    /// `rel` is a folder that design paths or allowed paths live in (`design`, `.dfw`): making or
    /// naming the folder itself is design work, though the globs (`design/**`) do not match it.
    fn holds_workspace(&self, rel: &str) -> bool {
        let rel_case = self.case(rel);
        let ancestor = |head: &String, rel: &str| head == rel || paths::rel::under(rel, head);
        !rel.is_empty()
            && (self.design_heads.iter().any(|h| ancestor(h, &rel_case))
                || self.allow_heads.iter().any(|h| ancestor(h, rel)))
    }

    /// The refusal for writing the folder `rel` as a whole: a protected path lies under it.
    fn folder_refusal(&self, state: &Value, rel: &str) -> Option<Decision> {
        let rel = self.case(rel);
        let under = |head: &String| head == &rel || paths::rel::under(&rel, head);
        if let Some(head) = self.immutable_heads.iter().find(|h| under(h)) {
            return Some(
                if paths::rel::under(paths::rel::DFW, head) || head.as_str() == paths::rel::DFW {
                    Decision::deny(Why::GateState, message::gate_state(head))
                } else {
                    Decision::deny(Why::Frozen, message::frozen(head))
                },
            );
        }
        let version = design_lock(state)?;
        self.design_heads
            .iter()
            .any(under)
            .then(|| Decision::deny(Why::Locked, message::locked(&version)))
    }
}

/// The literal part of a glob before its first wildcard, cut back to a whole folder; `None` when
/// the glob starts with a wildcard.
fn glob_head(glob: &str) -> Option<String> {
    let head = match glob.find(['*', '?']) {
        None => glob.trim_end_matches('/'),
        Some(at) => glob[..at].rfind('/').map_or("", |slash| &glob[..slash]),
    };
    (!head.is_empty()).then(|| head.to_string())
}

/// Real paths for one call: each folder is resolved once, so many paths in a few folders cost a
/// few resolutions.
#[derive(Default)]
struct RealPaths {
    /// Each folder's real path (`None`: a cycle of links) and whether it exists.
    folders: HashMap<PathBuf, (Option<PathBuf>, bool)>,
}

impl RealPaths {
    /// [`real_path`] of `p`, its folder taken from the cache. `None` for a cycle of links.
    fn of(&mut self, p: &Path) -> Option<PathBuf> {
        let p = resolve(p);
        let (Some(folder), Some(name)) = (p.parent(), p.file_name()) else {
            return real_path(&p);
        };
        let (up, exists) = match self.folders.get(folder) {
            Some(known) => known.clone(),
            None => {
                let known = (real_path(folder), folder.is_dir());
                self.folders.insert(folder.to_path_buf(), known.clone());
                known
            }
        };
        let here = up?.join(name);
        // Nothing is in a folder that does not exist, so no link either.
        let link = exists && fs::symlink_metadata(&here).is_ok_and(|m| m.file_type().is_symlink());
        if link {
            real_path(&here)
        } else {
            Some(here)
        }
    }
}

/// The files of dfw's global folder that decide its behaviour: refused to the agent's writes.
pub struct GlobalFiles {
    /// The folder's real path, resolved once.
    real: Option<PathBuf>,
}

impl Default for GlobalFiles {
    fn default() -> Self {
        GlobalFiles::at(global_dir())
    }
}

impl GlobalFiles {
    fn at(dir: PathBuf) -> Self {
        GlobalFiles {
            real: real_path(&dir),
        }
    }

    /// The refusal for a write of `abs`; `folder` when the whole folder is written.
    pub fn refusal(&self, abs: &Path, folder: bool) -> Option<Decision> {
        let real = real_path(abs)?;
        let kind = if folder { Kind::Folder } else { Kind::File };
        self.refusal_real(abs, &real, kind)
    }

    /// [`Self::refusal`] for a path whose real path is known, written as `kind`: only a folder
    /// written as a whole can be refused for holding the global folder; a folder files are put
    /// into ([`Kind::Into`]) only when it is the global folder itself.
    fn refusal_real(&self, abs: &Path, real: &Path, kind: Kind) -> Option<Decision> {
        let dir = self.real.as_deref()?;
        let folder = kind != Kind::File;
        let holder = kind == Kind::Folder && matches!(inside_real(real, dir), Place::Inside { .. });
        if holder && !matches!(inside_real(dir, real), Place::Inside { .. }) {
            return Some(Decision::deny(
                Why::Global,
                message::holds_global(&shown(abs)),
            ));
        }
        let refused = match inside_real(dir, real) {
            Place::Inside { rel, .. } => {
                let rel = to_posix(&rel.to_string_lossy());
                let rel = if FOLD_CASE { rel.to_lowercase() } else { rel };
                (folder && rel.is_empty())
                    || rel == file::CONFIG
                    || rel == file::ENGINE_VERIFIED
                    || rel == file::BIN
                    || paths::rel::under(file::BIN, &rel)
            }
            Place::Outside(_) | Place::Unresolved => false,
        };
        refused.then(|| Decision::deny(Why::Global, message::global(&shown(abs))))
    }
}

/// A path for a message: under the home as `~/...`.
fn shown(abs: &Path) -> String {
    let path = resolve(abs);
    match std::env::home_dir().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", to_posix(&rest.to_string_lossy())),
        None => to_posix(&path.to_string_lossy()),
    }
}

/// `toPosix(path.relative(from, to))` for two absolute, normalized paths.
pub fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..".to_string(), from.len() - common);
    let down = to[common..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// `decideWrite({ root, state, config, absFile })`: decide whether a write to `abs_file` is
/// allowed. `state` is `None` when the project has no workflow.
///
/// The decision is made on the real path. A path that cannot be resolved is decided by its
/// written form, and is never "outside the project".
pub fn decide_write(
    root: &Path,
    state: Option<&Value>,
    config: &Value,
    abs_file: &Path,
) -> Result<Decision, DfwError> {
    if let Some(refused) = GlobalFiles::default().refusal(&root.join(abs_file), false) {
        return Ok(refused);
    }
    let Some(state) = state else {
        return Ok(Decision::allow());
    };
    if state.get(field::ACTIVE) == Some(&Value::Bool(false)) {
        return Ok(Decision::allow());
    }
    decide_with(root, state, &GateGlobs::new(config, FOLD_CASE), abs_file)
}

/// [`decide_write`] for an active workflow, with the globs compiled once.
fn decide_with(
    root: &Path,
    state: &Value,
    globs: &GateGlobs,
    abs_file: &Path,
) -> Result<Decision, DfwError> {
    // By real path: a symlink, a case variant or an alias of the root (`/tmp` and
    // `/private/tmp`) names the file it reaches.
    let place = paths::inside(root, &root.join(abs_file));
    decide_at(root, state, globs, place, abs_file)
}

/// [`decide_with`] for a path whose place, compared with the root, is known.
fn decide_at(
    root: &Path,
    state: &Value,
    globs: &GateGlobs,
    place: Place,
    abs_file: &Path,
) -> Result<Decision, DfwError> {
    let (rel, resolved) = match place {
        Place::Inside { rel, .. } => (to_posix(&rel.to_string_lossy()), true),
        Place::Outside(_) => return Ok(Decision::allow()),
        Place::Unresolved => (
            relative(&resolve(root), &resolve(root.join(abs_file))),
            false,
        ),
    };
    decide_rel(state, globs, &rel, resolved)
}

/// The decision for a path relative to the project. `outside_allowed` is false for a path that
/// could not be resolved; the globs compare the frozen and locked paths without case when they
/// were made with `fold`.
fn decide_rel(
    state: &Value,
    globs: &GateGlobs,
    rel: &str,
    outside_allowed: bool,
) -> Result<Decision, DfwError> {
    // Outside the project; "..x.ts" is inside.
    if outside_allowed && (rel == ".." || rel.starts_with("../")) {
        return Ok(Decision::allow());
    }
    if GateGlobs::any(&globs.immutable, &globs.case(rel)) {
        if paths::rel::under(paths::rel::DFW, &rel.to_lowercase()) {
            return Ok(Decision::deny(Why::GateState, message::gate_state(rel)));
        }
        return Ok(Decision::deny(Why::Frozen, message::frozen(rel)));
    }
    if GateGlobs::any(&globs.allow, rel) {
        return Ok(Decision::allow());
    }
    if state.get(field::MODE).and_then(Value::as_str) == Some("review-only") {
        return Ok(Decision::deny(Why::ReviewOnly, message::review_only()));
    }
    // A locked design is refused under any case of its name; an open one is allowed as written.
    let locked =
        design_lock(state).filter(|_| GateGlobs::any(&globs.design_any_case, &globs.case(rel)));
    if let Some(version) = locked {
        return Ok(Decision::deny(Why::Locked, message::locked(&version)));
    }
    if GateGlobs::any(&globs.design, rel) {
        return Ok(Decision::allow());
    }

    // Everything else is implementation code.
    let mut missing: Vec<String> = Vec::new();
    if current_approval(state)?.is_none() {
        missing.push(message::MISSING_G2.into());
    }
    if !gate_passed(state, gate::G3) {
        missing.push(message::MISSING_G3.into());
    }
    let phase = state.get(field::PHASE);
    if !matches!(
        phase.and_then(Value::as_str),
        Some("implement" | "verify" | "done")
    ) {
        missing.push(message::missing_phase(&js::to_string(phase)));
    }
    if !missing.is_empty() {
        return Ok(Decision::deny(
            Why::NotYet,
            message::not_yet(rel, &missing.join(", ")),
        ));
    }
    Ok(Decision::allow())
}

/// One path a shell target names, as the gate decides it.
struct ShellPath {
    abs: PathBuf,
    kind: Kind,
    /// The folder it was decided under, when a `cd` may or may not have run.
    assumed: Option<PathBuf>,
}

/// Most entries a glob's folder is listed for.
const MAX_GLOB_ENTRIES: usize = 1000;

/// The concrete paths of a target: per working directory; a glob in the last part of a path
/// that is not written as a folder is matched against the folder's entries, any other glob is
/// its literal folder; a copy into a folder writes `<folder>/<name of each source>`.
/// At most `room` paths; `full` is set when there were more.
fn shell_paths(
    cwd: &Path,
    target: &Target,
    cache: &mut GlobCache,
    room: usize,
    full: &mut bool,
) -> Vec<ShellPath> {
    let mut out = Vec::new();
    let several = target.dirs.len() > 1;
    for dir in &target.dirs {
        if out.len() >= room {
            *full = true;
            break;
        }
        let base = resolve(cwd.join(dir));
        let assumed = several.then(|| base.clone());
        let mut push = |abs: PathBuf, kind: Kind| {
            if out.len() >= room {
                *full = true;
                return;
            }
            out.push(ShellPath {
                abs,
                kind,
                assumed: assumed.clone(),
            })
        };
        if target.glob {
            let parts: Vec<&str> = target.word.split('/').collect();
            let Some(at) = parts.iter().position(|p| p.contains(['*', '?', '[', '{'])) else {
                continue;
            };
            let folder = resolve(base.join(parts[..at].join("/")));
            let last = parts[at];
            // A glob in the last part matches the folder's entries, each written as the command
            // writes it (a whole folder for `rm -r`); any other glob is its literal folder.
            let matchable = at + 1 == parts.len() && !last.contains('{');
            if !matchable {
                push(folder, Kind::Folder);
                continue;
            }
            let Some(re) = cache.regex(last) else {
                continue;
            };
            let mut matched = false;
            for name in cache.entries(&folder) {
                if (name.starts_with('.') && !last.starts_with('.')) || !re.is_match(name) {
                    continue;
                }
                matched = true;
                push(folder.join(name), target.kind);
            }
            // No match: the shell passes the word as it is (`report[1].txt` is a file name).
            if !matched {
                push(folder.join(last), target.kind);
            }
            continue;
        }
        let abs = resolve(base.join(&target.word));
        if !target.sources.is_empty() || target.contents {
            // A copy or move: into a folder it writes `<folder>/<name>` (a whole folder for a
            // recursive copy); a contents copy or `-T` writes the folder itself.
            let folder = target.into_folder || abs.is_dir();
            if target.contents || !folder {
                push(abs.clone(), target.kind);
            }
            if folder {
                // Named files put into a folder are single files (whole folders when copied
                // recursively).
                let kind = if target.kind == Kind::Into {
                    Kind::File
                } else {
                    target.kind
                };
                for name in &target.sources {
                    push(abs.join(name), kind);
                }
            }
            continue;
        }
        push(abs, target.kind);
    }
    out
}

/// The regex of one path part as the shell matches it against a folder's entries: `*`, `?` and
/// bracket classes (`[oa]`, `[!x]`, `[a-z]`); an unclosed `[` is a plain character.
fn name_glob(glob: &str) -> Option<Regex> {
    let chars: Vec<char> = glob.chars().collect();
    let mut re = String::from("^");
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            '[' => {
                let start = i + 1;
                let negate = matches!(chars.get(start), Some('!' | '^'));
                let first = start + usize::from(negate);
                // A `]` right after the opening is part of the class.
                let close = chars
                    .iter()
                    .enumerate()
                    .skip(first + 1)
                    .find(|(_, c)| **c == ']')
                    .map(|(at, _)| at);
                match close {
                    Some(close) => {
                        re.push('[');
                        if negate {
                            re.push('^');
                        }
                        for &c in &chars[first..close] {
                            if c != '-' && !c.is_alphanumeric() {
                                re.push('\\');
                            }
                            re.push(c);
                        }
                        re.push(']');
                        i = close;
                    }
                    None => re.push_str("\\["),
                }
            }
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    Regex::new(&re).ok()
}

/// What a glob's last part matched and the folders it was matched in, once per call.
#[derive(Default)]
struct GlobCache {
    regexes: HashMap<String, Option<Regex>>,
    folders: HashMap<PathBuf, Vec<String>>,
}

impl GlobCache {
    fn regex(&mut self, glob: &str) -> Option<Regex> {
        self.regexes
            .entry(glob.to_string())
            .or_insert_with(|| name_glob(glob))
            .clone()
    }

    /// The first [`MAX_GLOB_ENTRIES`] names in `folder`.
    fn entries(&mut self, folder: &Path) -> &[String] {
        self.folders.entry(folder.to_path_buf()).or_insert_with(|| {
            fs::read_dir(folder).map_or(Vec::new(), |entries| {
                entries
                    .flatten()
                    .take(MAX_GLOB_ENTRIES)
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
        })
    }
}

/// The concrete paths of every target of a shell command, worked out once per call: the target's
/// index in the reading, and the path. At most [`MAX_TARGETS`] paths in all.
pub struct ShellPaths {
    paths: Vec<(usize, ShellPath)>,
    /// There were more paths than [`MAX_TARGETS`]: the rest are not decided.
    pub capped: bool,
}

impl ShellPaths {
    pub fn new(cwd: &Path, reading: &Reading) -> Self {
        let mut cache = GlobCache::default();
        let mut paths = Vec::new();
        let mut capped = false;
        for (i, target) in reading.targets.iter().enumerate() {
            let room = MAX_TARGETS - paths.len();
            let found = shell_paths(cwd, target, &mut cache, room, &mut capped);
            paths.extend(found.into_iter().map(|p| (i, p)));
            if capped {
                break;
            }
        }
        ShellPaths { paths, capped }
    }
}

/// The refusal of the first shell target that writes one of dfw's global settings files.
/// Decided before the project's state is read, so it holds in any folder.
pub fn shell_global_refusal(reading: &Reading, paths: &ShellPaths) -> Option<String> {
    global_refusal_of(&GlobalFiles::default(), reading, paths)
}

fn global_refusal_of(
    global: &GlobalFiles,
    reading: &Reading,
    paths: &ShellPaths,
) -> Option<String> {
    let mut reals = RealPaths::default();
    for (i, p) in &paths.paths {
        let target = &reading.targets[*i];
        {
            let Some(real) = reals.of(&p.abs) else {
                continue;
            };
            if let Some(d) = global.refusal_real(&p.abs, &real, p.kind) {
                let word = shown(&p.abs);
                return Some(message::shell(
                    &word,
                    &target.how,
                    d.reason.as_deref().unwrap_or_default(),
                    true,
                    None,
                ));
            }
        }
    }
    None
}

/// The refusal of the first shell target the gate refuses in an active workflow, worded for the
/// host whose file tools are `file_tools`.
pub fn shell_refusal(
    root: &Path,
    state: &Value,
    config: &Value,
    reading: &Reading,
    paths: &ShellPaths,
    file_tools: &str,
) -> Result<Option<String>, DfwError> {
    let globs = GateGlobs::new(config, FOLD_CASE);
    let mut reals = RealPaths::default();
    let real_root = real_path(root);
    for (i, p) in &paths.paths {
        let target = &reading.targets[*i];
        {
            let real = reals.of(&p.abs);
            let place = match (&real_root, &real) {
                (Some(r), Some(real)) => inside_real(r, real),
                _ => Place::Unresolved,
            };
            let decision = match (&place, p.kind) {
                (Place::Inside { rel, .. }, Kind::Folder) if rel.as_os_str().is_empty() => {
                    Decision::deny(Why::HoldsProject, message::holds_project("."))
                }
                (Place::Outside(real), Kind::Folder)
                    if real_root
                        .as_deref()
                        .is_some_and(|r| matches!(inside_real(real, r), Place::Inside { .. })) =>
                {
                    Decision::deny(Why::HoldsProject, message::holds_project(&shown(&p.abs)))
                }
                (Place::Inside { rel, .. }, kind) => {
                    let rel = to_posix(&rel.to_string_lossy());
                    let folder = (kind != Kind::File)
                        .then(|| globs.folder_refusal(state, &rel))
                        .flatten();
                    match folder {
                        Some(refused) => refused,
                        None => {
                            let d = decide_at(root, state, &globs, place.clone(), &p.abs)?;
                            // Making `design` is design work; removing or replacing a whole folder
                            // is allowed only when everything under it is.
                            if d.why == Why::NotYet
                                && kind == Kind::File
                                && globs.holds_workspace(&rel)
                            {
                                Decision::allow()
                            } else {
                                d
                            }
                        }
                    }
                }
                _ => decide_at(root, state, &globs, place.clone(), &p.abs)?,
            };
            if decision.allow {
                continue;
            }
            let word = match &place {
                Place::Inside { rel, .. } if rel.as_os_str().is_empty() => ".".to_string(),
                Place::Inside { rel, .. } => to_posix(&rel.to_string_lossy()),
                _ => shown(&p.abs),
            };
            let assumed_dir = p
                .assumed
                .as_ref()
                .map(|dir| match paths::inside(root, dir) {
                    Place::Inside { rel, .. } if rel.as_os_str().is_empty() => {
                        "the project root".to_string()
                    }
                    Place::Inside { rel, .. } => {
                        format!("\"{}\"", to_posix(&rel.to_string_lossy()))
                    }
                    _ => format!("\"{}\"", shown(dir)),
                });
            let dfw_files = matches!(
                decision.why,
                Why::GateState | Why::Frozen | Why::Global | Why::HoldsProject
            );
            return Ok(Some(message::shell(
                &word,
                &target.how,
                decision.reason.as_deref().unwrap_or_default(),
                dfw_files,
                assumed_dir.as_deref().map(|d| (d, file_tools)),
            )));
        }
    }
    Ok(None)
}

/// `filesFromPatch(text)`: paths touched by an apply_patch body ("*** Update File: a/b.ts",
/// "*** Move to: ...").
pub fn files_from_patch(text: &str) -> Vec<String> {
    // The line ends of a JavaScript expression with the `m` flag.
    text.split(['\n', '\r', '\u{2028}', '\u{2029}'])
        .filter_map(|line| patch::HEADERS.iter().find_map(|h| line.strip_prefix(h)))
        .filter(|path| !path.is_empty())
        .map(|path| js::trim(path).to_string())
        .collect()
}

/// `filesFromToolInput(toolName, input)`: the files a tool call writes; empty for a tool that
/// does not write. A path that is not text is an error (Node throws when it resolves it).
pub fn files_from_tool_input(
    tool_name: Option<&str>,
    input: &Value,
) -> Result<Vec<String>, DfwError> {
    let Some(tool) = tool_name.filter(|t| tool::WRITES.contains(t)) else {
        return Ok(Vec::new());
    };
    if input.is_null() {
        return Err(DfwError::new(message::no_tool_input(tool)));
    }
    let first = |keys: &[&str]| keys.iter().find_map(|k| js::truthy_value(input.get(k)));
    if tool == tool::APPLY_PATCH {
        let body = first(&[input::RAW_INPUT, input::PATCH, input::CONTENT]);
        return Ok(body.map_or(Vec::new(), |b| files_from_patch(&js::to_string(Some(b)))));
    }
    const KEYS: [&str; 4] = [
        input::FILE_PATH,
        input::NOTEBOOK_PATH,
        input::PATH,
        input::FILE_PATH_CAMEL,
    ];
    match KEYS
        .iter()
        .find_map(|k| js::truthy_value(input.get(k)).map(|v| (k, v)))
    {
        None => Ok(Vec::new()),
        Some((_, Value::String(f))) => Ok(vec![f.clone()]),
        Some((key, other)) => Err(DfwError::new(message::not_a_path(
            tool,
            key,
            &js::to_string(Some(other)),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::defaults;
    use crate::core::fixture::{
        ADDED_APP_FILE, APP_COMPONENT, APP_FILE, APP_MODULE, ELSEWHERE_FILE, HANDOFF_NOTE,
        HTML_FILE, NOTES_FILE, OTHER_HTML_FILE, SIBLING_FILE,
    };
    use crate::core::host::normalize_hook_input;
    #[cfg(unix)]
    use crate::core::paths::real_path;
    use crate::core::paths::rel;
    use crate::workflow::state::new_state;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;

    /// The project root of the tests that need no folder on disk.
    const PROJ: &str = "/proj";
    const NEW_PRODUCT: &str = "new-product";
    const OUTSIDE: &str = "outside the project";

    /// write gate decisions (tests/unit/dfw.test.mjs)
    #[test]
    fn write_gate_decisions() {
        const SCREEN: &str = "a/a.html";
        const PHASE: &str = "phase";
        let root = PathBuf::from(PROJ);
        let config = defaults();
        let mut s = new_state(NEW_PRODUCT, "".into()).unwrap();
        let w = |s: &Value, f: &str| {
            decide_write(&root, Some(s), &config, &root.join(f))
                .unwrap()
                .allow
        };
        assert!(w(&s, &rel::screen(SCREEN)));
        assert!(w(&s, "PRODUCT.md"));
        assert!(w(&s, &rel::join(rel::DFW, NOTES_FILE)));
        assert!(!w(&s, APP_COMPONENT));
        assert!(
            decide_write(
                &root,
                Some(&s),
                &config,
                &Path::new("/").join(ELSEWHERE_FILE)
            )
            .unwrap()
            .allow,
            "{OUTSIDE}"
        );
        assert!(
            !w(&s, &rel::approved("v1/screens/a.html")),
            "snapshots immutable"
        );
        // After freeze: design locked, handoff allowed, code still blocked until G3 + implement phase.
        s["design"] = json!({ "version": 1, "status": "approved", "locked": true, "approved": [{ "version": "v1" }] });
        assert!(!w(&s, &rel::screen(SCREEN)));
        assert!(!w(&s, "DESIGN.md"));
        assert!(w(&s, &rel::join(rel::HANDOFF, HANDOFF_NOTE)));
        assert!(!w(&s, APP_COMPONENT));
        s["gates"]["G3"] = json!({ "approvedAt": "x" });
        s[PHASE] = "implement".into();
        assert!(w(&s, APP_COMPONENT));
        // Paused workflow lets everything through.
        s["active"] = false.into();
        s[PHASE] = "discovery".into();
        assert!(w(&s, APP_COMPONENT));
        // Review-only blocks everything except .dfw.
        let r = new_state("review-only", "".into()).unwrap();
        assert!(!w(&r, &rel::design(OTHER_HTML_FILE)));
        assert!(w(&r, &rel::join(rel::DFW, NOTES_FILE)));
    }

    #[test]
    fn refusals_say_what_is_missing() {
        let root = PathBuf::from(PROJ);
        let config = defaults();
        let mut s = new_state(NEW_PRODUCT, "".into()).unwrap();
        let reason = |s: &Value, f: &str| {
            decide_write(&root, Some(s), &config, &root.join(f))
                .unwrap()
                .reason
                .unwrap()
        };
        assert_eq!(
            reason(&s, APP_FILE),
            message::not_yet(APP_FILE, &missing_in_draft())
        );
        let frozen = rel::approved("v1/a.html");
        assert_eq!(reason(&s, &frozen), message::frozen(&frozen));
        s["design"]["locked"] = true.into();
        assert_eq!(reason(&s, &rel::design(HTML_FILE)), message::locked("1"));
        assert!(
            decide_write(&root, None, &config, &root.join(APP_FILE))
                .unwrap()
                .allow
        );
        // A relative path is taken from the project root; `..` is resolved before the check.
        assert!(
            !decide_write(
                &root,
                Some(&s),
                &config,
                &Path::new(rel::DESIGN)
                    .join(Component::ParentDir)
                    .join(APP_FILE)
            )
            .unwrap()
            .allow
        );
        assert!(
            decide_write(&root, Some(&s), &config, Path::new(SIBLING_FILE))
                .unwrap()
                .allow
        );
    }

    /// d: the write gate applies to a file whose name starts with two dots
    /// (tests/unit/node-stable.test.mjs)
    #[test]
    fn the_write_gate_applies_to_a_file_whose_name_starts_with_two_dots() {
        let root = crate::core::util::test_dir("gate-dots");
        let s = new_state(NEW_PRODUCT, Value::Null).unwrap();
        let config = defaults();
        let allow = |f: &Path| decide_write(&root, Some(&s), &config, f).unwrap().allow;
        assert!(!allow(Path::new("..x.ts")));
        assert!(!allow(&root.join("..x").join("y.ts")));
        assert!(!allow(Path::new("...")));
        assert!(allow(Path::new("../x.ts")), "{OUTSIDE}");
        assert!(allow(Path::new("..")), "{OUTSIDE}");
    }

    /// What a new project lacks before implementation code: the list of [`message::not_yet`].
    fn missing_in_draft() -> String {
        [
            message::MISSING_G2,
            message::MISSING_G3,
            &message::missing_phase("discovery"),
        ]
        .join(", ")
    }

    /// A frozen state: v1 approved and locked, G3 approved, phase implement.
    fn implementing() -> Value {
        let mut s = new_state(NEW_PRODUCT, "".into()).unwrap();
        s["design"] = json!({ "version": 1, "status": "approved", "locked": true, "approved": [{ "version": "v1" }] });
        s["gates"]["G3"] = json!({ "approvedAt": "x" });
        s["phase"] = "implement".into();
        s
    }

    /// CO-4: a case variant of a frozen or locked path is refused where the volume ignores case.
    #[test]
    fn case_variants_of_frozen_and_locked_paths() {
        /// `design/approved/v1/a.html` with another case.
        const FROZEN_VARIANT: &str = "Approved/v1/a.html";
        /// `design/screens/a.html` with another case.
        const LOCKED_VARIANT: &str = "Design/screens/a.html";
        let config = defaults();
        let draft = new_state(NEW_PRODUCT, "".into()).unwrap();
        let allow = |s: &Value, rel: &str, fold: bool| {
            decide_rel(s, &GateGlobs::new(&config, fold), rel, true)
                .unwrap()
                .allow
        };
        assert!(!allow(&draft, &rel::design(FROZEN_VARIANT), true));
        assert!(!allow(&draft, "DESIGN/APPROVED/v1/a.html", true));
        assert!(
            allow(&draft, &rel::design(FROZEN_VARIANT), false),
            "case-sensitive: another folder"
        );
        let s = implementing();
        assert!(!allow(&s, LOCKED_VARIANT, true), "locked under any case");
        assert!(!allow(&s, "design.MD", true));
        assert!(allow(&s, LOCKED_VARIANT, false), "case-sensitive: app code");
        assert!(allow(&s, &rel::join(rel::HANDOFF, HANDOFF_NOTE), true));
        // On the file system of this machine: a reopened project, the frozen file by another case.
        let root = crate::core::util::test_dir("gate-case");
        fs::create_dir_all(root.join(rel::approved("v1"))).unwrap();
        fs::write(root.join(rel::approved("v1/a.html")), "x").unwrap();
        let mut reopened = draft.clone();
        reopened["design"]["version"] = 2.into();
        let written = decide_write(
            &root,
            Some(&reopened),
            &config,
            &root.join(rel::design(FROZEN_VARIANT)),
        )
        .unwrap();
        assert_eq!(written.allow, !FOLD_CASE);
    }

    /// CO-4: a symlink is decided by the file it reaches.
    #[cfg(unix)]
    #[test]
    fn symlinks_are_decided_by_their_target() {
        use crate::core::fixture::{APP_DIR, LINKED_APP_FILE};
        use std::os::unix::fs::symlink;
        const DANGLING: &str = "dangling.html";
        /// A link in `design/` to the snapshots, and a frozen file through it.
        const SNAP: &str = "snap";
        const THROUGH_SNAP: &str = "snap/v1/a.html";
        /// A link in `design/` to the app's folder, and an app file through it.
        const CODE_LINK: &str = "code";
        const THROUGH_CODE: &str = "code/a.ts";
        let config = defaults();
        let root = crate::core::util::test_dir("gate-link");
        fs::create_dir_all(root.join(rel::approved("v1"))).unwrap();
        fs::create_dir_all(root.join(APP_DIR)).unwrap();
        symlink(root.join(rel::APPROVED), root.join(rel::design(SNAP))).unwrap();
        let target = format!("../{LINKED_APP_FILE}");
        symlink(target, root.join(rel::design(DANGLING))).unwrap();
        symlink(root.join(APP_DIR), root.join(rel::design(CODE_LINK))).unwrap();
        let s = new_state(NEW_PRODUCT, "".into()).unwrap();
        let decide = |f: &str| decide_write(&root, Some(&s), &config, &root.join(f)).unwrap();
        let snap = decide(&rel::design(THROUGH_SNAP));
        assert!(!snap.allow);
        assert_eq!(
            snap.reason.unwrap(),
            message::frozen(&rel::approved("v1/a.html"))
        );
        assert!(
            !decide(&rel::design(DANGLING)).allow,
            "a write through a dangling link creates {LINKED_APP_FILE}"
        );
        assert!(!decide(&rel::design(THROUGH_CODE)).allow);
        assert!(decide(&rel::screen(HTML_FILE)).allow);
    }

    /// CO-4: an alias of the project folder (`/tmp` and `/private/tmp` on macOS, a symlinked
    /// root, `CLAUDE_PROJECT_DIR` set to the alias) is the project.
    #[cfg(unix)]
    #[test]
    fn an_alias_of_the_root_is_the_project() {
        use crate::core::fixture::{APP_DIR, IN_LOOP_FILE, LOOP_LINK, NEW_APP_FILE};
        use std::os::unix::fs::symlink;
        let config = defaults();
        let base = crate::core::util::test_dir("gate-alias");
        let root = base.join("project");
        fs::create_dir_all(root.join(APP_DIR)).unwrap();
        let alias = base.join("alias");
        symlink(&root, &alias).unwrap();
        let s = new_state(NEW_PRODUCT, "".into()).unwrap();
        let reason = |r: &Path, f: PathBuf| decide_write(r, Some(&s), &config, &f).unwrap();
        let missing = missing_in_draft();
        for (r, f, file) in [
            (&root, alias.join(APP_FILE), APP_FILE),
            (&alias, root.join(APP_FILE), APP_FILE),
            (&alias, alias.join(NEW_APP_FILE), NEW_APP_FILE),
        ] {
            let d = reason(r, f.clone());
            assert!(!d.allow, "{} in {}", f.display(), r.display());
            assert_eq!(d.reason.unwrap(), message::not_yet(file, &missing));
        }
        assert!(reason(&alias, base.join(ELSEWHERE_FILE)).allow, "{OUTSIDE}");
        // A path that cannot be resolved (a symlink loop) is never "outside".
        let looped = base.join(LOOP_LINK);
        symlink(LOOP_LINK, &looped).unwrap();
        assert_eq!(real_path(&looped.join(IN_LOOP_FILE)), None);
        assert!(!reason(&root, looped.join(IN_LOOP_FILE)).allow);
    }

    #[test]
    fn relative_matches_node_path_relative() {
        let code = format!("{PROJ}/{APP_FILE}");
        let rel = |a: &str, b: &str| relative(Path::new(a), Path::new(b));
        assert_eq!(rel(PROJ, &code), APP_FILE);
        assert_eq!(rel(PROJ, PROJ), "");
        assert_eq!(rel("/proj/design", &code), format!("../{APP_FILE}"));
        assert_eq!(
            rel(PROJ, &format!("/{ELSEWHERE_FILE}")),
            format!("../{ELSEWHERE_FILE}")
        );
        assert_eq!(rel("/a/b/c", "/a"), "../..");
    }

    /// host: normalizes Claude, Copilot PascalCase and Copilot camelCase payloads
    /// (tests/unit/host.test.mjs: the two assertions on filesFromToolInput and filesFromPatch)
    #[test]
    fn host_normalizes_payloads_files_of_a_patch() {
        let page = rel::design(HTML_FILE);
        let body = patch::body(&[(patch::ADD, ADDED_APP_FILE), (patch::UPDATE, &page)]);
        let input = json!({ "toolName": tool::alias::APPLY_PATCH, "toolArgs": body });
        let patch = normalize_hook_input(&input).unwrap();
        assert_eq!(
            files_from_tool_input(patch.tool_name.as_deref(), &patch.tool_input).unwrap(),
            [ADDED_APP_FILE, &page]
        );
        assert_eq!(
            files_from_patch(&patch::lines(&[
                (patch::UPDATE, APP_FILE),
                (patch::MOVE_TO, APP_MODULE)
            ])),
            [APP_FILE, APP_MODULE]
        );
    }

    #[test]
    fn files_of_other_tool_inputs() {
        const A: &str = "a.ts";
        const B: &str = "b.ts";
        const C: &str = "c.ts";
        const NOTEBOOK: &str = "n.ipynb";
        let files = |tool: &str, input: Value| files_from_tool_input(Some(tool), &input).unwrap();
        assert_eq!(files(tool::WRITE, json!({ "file_path": A })), [A]);
        assert_eq!(
            files(tool::NOTEBOOK_EDIT, json!({ "notebook_path": NOTEBOOK })),
            [NOTEBOOK]
        );
        assert_eq!(
            files(tool::EDIT, json!({ "file_path": "", "path": B })),
            [B]
        );
        assert_eq!(files(tool::MULTI_EDIT, json!({ "filePath": C })), [C]);
        assert!(files("Read", json!({ "file_path": A })).is_empty());
        assert!(files(tool::WRITE, json!({})).is_empty());
        assert!(files_from_tool_input(None, &json!({ "file_path": A }))
            .unwrap()
            .is_empty());
        // E2: the field and what happened, not a JavaScript TypeError.
        assert_eq!(
            files_from_tool_input(Some(tool::WRITE), &json!({ "file_path": 5 }))
                .unwrap_err()
                .message(),
            message::not_a_path(tool::WRITE, "file_path", "5")
        );
        assert_eq!(
            files_from_tool_input(Some(tool::WRITE), &Value::Null)
                .unwrap_err()
                .message(),
            message::no_tool_input(tool::WRITE)
        );
        let body = patch::lines(&[
            (patch::DELETE, " old.css \r"),
            (patch::ADD, ""),
            (patch::ADD.trim_end(), "x"),
        ]);
        assert_eq!(
            files(tool::APPLY_PATCH, json!({ "patch": body })),
            ["old.css"]
        );
    }

    // ---- the shell pre-check -----------------------------------------------------------------

    /// The home the shell tests expand `~` with.
    const HOME: &str = r#"/home/u"#;
    /// The file tools named when a refusal assumed a folder.
    const TOOLS: &str = r#"the Edit or Write tool"#;

    /// A project folder with `.dfw/`, `src/`, `design/` and a few files the commands touch.
    fn shell_project(label: &str) -> crate::core::test_dir::TestDir {
        let root = crate::core::util::test_dir(label);
        for dir in [
            r#".dfw/reviews"#,
            r#"src"#,
            r#"design/screens"#,
            r#"design/approved/v1"#,
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for f in [r#".dfw/state.json"#, r#"a.log"#, r#"b.log"#, r#"run.sh"#] {
            fs::write(root.join(f), "x").unwrap();
        }
        root
    }

    fn draft() -> Value {
        new_state(NEW_PRODUCT, "".into()).unwrap()
    }

    fn shell(root: &Path, state: &Value, cmd: &str) -> Option<String> {
        let reading = crate::workflow::shell::read(cmd, HOME);
        let paths = ShellPaths::new(root, &reading);
        shell_refusal(root, state, &defaults(), &reading, &paths, TOOLS).unwrap()
    }

    #[test]
    fn shell_writes_the_gate_refuses_are_denied() {
        let root = shell_project(r#"shell-deny"#);
        let s = draft();
        let deny = |cmd: &str| shell(&root, &s, cmd).unwrap_or_else(|| panic!(r#"allowed: {cmd}"#));
        let r = deny(r#"echo x > src/App.tsx"#);
        assert!(
            r.starts_with(r#"dfw gate: the shell command writes "src/App.tsx" (redirection)."#),
            r#"{r}"#
        );
        assert!(
            r.contains(message::MISSING_G2) && r.contains(r#"gate.allow"#),
            r#"{r}"#
        );
        assert!(
            !r.contains(TOOLS),
            r#"file tools only for an assumed folder: {r}"#
        );
        for cmd in [
            r#"sudo cp /tmp/s.json .dfw/state.json"#,
            r#"cat s.json | tee .dfw/state.json"#,
            r#"cp /tmp/state.json .dfw/"#,
            r#"echo {} >& .dfw/state.json"#,
            r#"printf x 1<> .dfw/state.json"#,
            r#"rm .dfw/{state,y}.json"#,
            r#"chmod 000 .dfw/state.json"#,
            r#"ln .dfw/state.json .dfw/notes.json"#,
            r#"$(true) > .dfw/state.json"#,
            r#"echo x >! .dfw/state.json"#,
            r#"f() { echo x > .dfw/state.json; }; f"#,
            r#"rm -rf .dfw/reviews"#,
            r#"mv .dfw /tmp/x"#,
            r#"rsync -a /tmp/evil/ .dfw/"#,
            r#"cp -R /tmp/evil/ .dfw/"#,
            r#"cd .dfw && :; cp s.json state.json"#,
            r#"ln -s ../.dfw/state.json design/g.json && printf x > design/g.json"#,
        ] {
            let r = deny(cmd);
            assert!(
                r.contains(r#"only dfw commands change it"#),
                r#"{cmd}: {r}"#
            );
            assert!(
                r.ends_with(r#"Do not write dfw's files through the shell."#),
                r#"{cmd}: {r}"#
            );
        }
        for (cmd, path) in [
            (r#"cd src && touch a.ts"#, r#"src/a.ts"#),
            (r#"sh -c 'printf x >> src/a.ts'"#, r#"src/a.ts"#),
            (r#"x=$(echo y > src/a.ts)"#, r#"src/a.ts"#),
            (r#"timeout 5 tee src/a.ts"#, r#"src/a.ts"#),
            (r#"git --no-pager -C src checkout -- a.ts"#, r#"src/a.ts"#),
            (
                r#"bash <<'EOF'
echo x > src/a.ts
EOF"#,
                r#"src/a.ts"#,
            ),
            (r#"rm *.log"#, r#"a.log"#),
            (
                r##"echo y > src/b.ts
echo ""##,
                r#"src/b.ts"#,
            ),
        ] {
            let r = deny(cmd);
            assert!(
                r.starts_with(&format!(r##"dfw gate: the shell command writes "{path}""##))
                    || (path == r#"a.log"# && r.contains(r##".log""##)),
                r#"{cmd}: {r}"#
            );
        }
        let r = deny(r#"rm -rf .."#);
        assert!(r.contains(r#"holds this project"#), r#"{r}"#);
        let r = deny(r#"rm -rf ."#);
        assert!(
            r.starts_with(r##"dfw gate: the shell command writes ".""##),
            r#"{r}"#
        );
    }

    #[test]
    fn a_locked_design_is_refused_to_the_shell() {
        let root = shell_project(r#"shell-locked"#);
        let mut s = draft();
        s[r#"design"#] = json!({ r#"version"#: 3, r#"status"#: r#"approved"#, r#"locked"#: true, r#"approved"#: [{ r#"version"#: "v3" }] });
        for cmd in [
            r#"sed -i '' 's/a/b/' design/screens/x.html"#,
            r#"perl -pi -e 's/a/b/' design/screens/x.html"#,
            r#"rm -rf design"#,
        ] {
            let r = shell(&root, &s, cmd).unwrap_or_else(|| panic!(r#"allowed: {cmd}"#));
            assert!(
                r.contains(r#"Design v3"#) || r.contains(r#"frozen"#),
                r#"{cmd}: {r}"#
            );
        }
    }

    #[test]
    fn shell_commands_the_gate_allows_stay_allowed() {
        let root = shell_project(r#"shell-allow"#);
        let s = draft();
        for cmd in [
            r#"cat design/approved/v1/a.html"#,
            r#"npm test 2>&1 | head"#,
            r#"echo x > /dev/null"#,
            r#"echo x > design/screens/a.html"#,
            r#"mkdir -m 755 design/x"#,
            r#"git rm --cached src/a.ts"#,
            r#"cp -R design/approved/v1 /tmp/x"#,
            r#"cp -R . /tmp/copy"#,
            r#"rsync -a ./ /tmp/backup/"#,
            r#"dfw tokens build"#,
            r#"mkdir -p design"#,
            r#"mkdir .dfw/notes"#,
            r##"OUT=src/a.ts; echo x > "$OUT""##,
            r##"python3 -c "open('.dfw/state.json','w').write('{}')""##,
            r#"echo "x > src/a.ts"#,
            r#"cat <<'EOF' > design/screens/a.html
rm -rf src
EOF"#,
        ] {
            assert_eq!(shell(&root, &s, cmd), None, r#"{cmd}"#);
        }
        let s = implementing();
        for cmd in [
            r#"echo x > src/App.tsx"#,
            r#"rm *.log"#,
            r#"chmod +x *.sh"#,
            r#"mkdir -p {src,tests}/utils"#,
            r#"touch {a,b}.ts"#,
            r#"mv ~/Downloads/a.zip ."#,
            r#"cp out.png ./"#,
            r#"cp build.zip ../"#,
        ] {
            assert_eq!(shell(&root, &s, cmd), None, r#"{cmd}"#);
        }
    }

    #[test]
    fn a_refusal_that_assumed_a_folder_says_so() {
        let root = shell_project(r#"shell-assumed"#);
        let r = shell(&root, &draft(), r#"cd /tmp/scratch; ls > files.txt"#).unwrap();
        assert!(
            r.contains(
                r#"Decided under the project root, because the cd before it may not have happened"#
            ),
            r#"{r}"#
        );
        assert!(r.contains(TOOLS), r#"{r}"#);
        let r = shell(&root, &draft(), r#"pushd design; echo x > ../src/a.ts"#).unwrap();
        assert!(
            r.starts_with(r##"dfw gate: the shell command writes "src/a.ts""##),
            r#"{r}"#
        );
    }

    #[test]
    fn many_targets_under_many_folders_are_decided_quickly() {
        let root = shell_project(r#"shell-many"#);
        // Every candidate folder is in the design, so all 1600 paths are decided and allowed.
        let cds = r#"cd design && "#.to_string()
            + &(0..3).map(|i| format!(r#"cd d{i}; "#)).collect::<String>();
        let files = (0..200)
            .map(|i| format!(r#"f{i}.html"#))
            .collect::<Vec<_>>()
            .join(" ");
        let reading = crate::workflow::shell::read(&format!(r#"{cds}touch {files}"#), HOME);
        assert_eq!(reading.targets[0].dirs.len(), 8);
        let started = std::time::Instant::now();
        let paths = ShellPaths::new(&root, &reading);
        let r = shell_refusal(&root, &draft(), &defaults(), &reading, &paths, TOOLS).unwrap();
        // The release budget is 20 ms (tasks 2.4, 4.2: 12.0 ms measured); a debug build on a CI
        // runner is about ten times slower, so this asserts a bound with room for that.
        eprintln!(
            r#"8 x 200 shell targets decided in {:?}"#,
            started.elapsed()
        );
        assert_eq!(r, None);
        assert!(
            started.elapsed().as_millis() < 500,
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_global_settings_files_are_refused() {
        let home = crate::core::util::test_dir(r#"global-files"#);
        let dir = home.join(r#"dfw"#);
        fs::create_dir_all(dir.join(r#"bin/1.0.0"#)).unwrap();
        fs::create_dir_all(dir.join(r#"cache/fonts"#)).unwrap();
        fs::write(dir.join(r#"config.json"#), "{}").unwrap();
        let global = GlobalFiles::at(dir.clone());
        let refused = |p: &Path, folder: bool| global.refusal(p, folder).is_some();
        assert!(refused(&dir.join(r#"config.json"#), false));
        assert!(refused(&dir.join(r#"engine-verified.json"#), false));
        assert!(refused(&dir.join(r#"bin/1.0.0/dfw"#), false));
        assert!(refused(&dir.join(r#"bin"#), true));
        assert!(refused(&dir, true), r#"the folder as a whole"#);
        assert!(refused(&home, true), r#"a folder that holds it"#);
        assert!(!refused(&dir.join(r#"cache/fonts/a.woff2"#), false));
        assert!(!refused(&dir.join(r#"cache"#), true));
        assert!(!refused(&home.join(r#"elsewhere.json"#), false));
        #[cfg(unix)]
        {
            let link = home.join(r#"link.json"#);
            std::os::unix::fs::symlink(dir.join(r#"config.json"#), &link).unwrap();
            assert!(refused(&link, false), r#"through a link"#);
        }
        let d = global.refusal(&dir.join(r#"config.json"#), false).unwrap();
        assert_eq!(d.why, Why::Global);
        assert!(d
            .reason
            .unwrap()
            .contains(r#"decides dfw's behaviour for this user"#));
    }

    /// A copy into the home is not a write of dfw's global folder; removing the home is.
    #[test]
    fn copies_into_a_folder_that_holds_the_global_folder_are_allowed() {
        let home = crate::core::util::test_dir("global-ancestor");
        let dir = home.join(".config/dfw");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file::CONFIG), "{}").unwrap();
        let global = GlobalFiles::at(dir);
        let home_text = home.to_string_lossy().into_owned();
        let refused = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, &home_text);
            global_refusal_of(&global, &reading, &ShellPaths::new(&home, &reading)).is_some()
        };
        for cmd in [
            r#"cp -r dist ~/"#,
            r#"cp -a dist ~/"#,
            r#"rsync -a dist ~/"#,
            r#"cp dist/a ~/"#,
            r#"chmod 700 ~"#,
            r#"touch ~/.config"#,
        ] {
            assert!(!refused(cmd), "{cmd}");
        }
        for cmd in [
            r#"rm -rf ~"#,
            r#"mv ~/.config /tmp/x"#,
            r#"cp -R /tmp/x/ ~/"#,
            r#"echo {} > ~/.config/dfw/config.json"#,
            r#"cp /tmp/evil/* ~/.config/dfw/"#,
            r#"cp /tmp/evil/{config,x}.json ~/.config/dfw/"#,
        ] {
            assert!(refused(cmd), "{cmd}");
        }
    }

    /// An allowed path under a folder does not make the whole folder removable.
    #[test]
    fn a_folder_is_written_whole_only_when_everything_under_it_is_allowed() {
        let root = shell_project("shell-allow-under");
        let mut config = defaults();
        config["gate"]["allow"]
            .as_array_mut()
            .unwrap()
            .push(r#"src/legacy/**"#.into());
        let check = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            shell_refusal(&root, &draft(), &config, &reading, &paths, TOOLS).unwrap()
        };
        for cmd in [
            r#"rm -rf src"#,
            r#"mv src /tmp/x"#,
            r#"git checkout -- src"#,
        ] {
            assert!(check(cmd).is_some(), "{cmd}");
        }
        assert_eq!(check(r#"mkdir -p design"#), None);
        assert_eq!(check(r#"touch src/legacy/a.ts"#), None);
    }

    /// A recursive copy into a folder writes `<folder>/<name>`, not the folder.
    #[test]
    fn a_recursive_copy_writes_the_named_folder() {
        let root = shell_project("shell-copy-into");
        assert_eq!(
            shell(&root, &implementing(), r#"cp -r ~/Downloads/icons ."#),
            None
        );
        assert!(
            shell(&root, &implementing(), r#"cp -R /tmp/x/ ."#).is_some(),
            "contents into the root"
        );
        let r = shell(&root, &draft(), r#"echo x > src/App.tsx"#).unwrap();
        assert!(
            r.contains(". Implementation files cannot"),
            "capitalised after the cut: {r}"
        );
    }

    /// Sources whose names the reader cannot know make the destination the target: a glob, a
    /// brace, a variable, for every copying program.
    #[test]
    fn copies_of_unnamed_sources_into_the_gate_folder_are_denied() {
        let root = shell_project("shell-unnamed");
        for cmd in [
            r#"cp /tmp/evil/*.json .dfw/"#,
            r#"cp -r /tmp/evil/* .dfw/"#,
            r#"cp /tmp/evil/{state,x}.json .dfw/"#,
            r#"cp /tmp/evil/sta?e.json .dfw/"#,
            r#"mv /tmp/evil/* .dfw/"#,
            r#"cp -t .dfw /tmp/evil/*"#,
            r#"install /tmp/evil/* .dfw/"#,
            r#"ln -sf /tmp/evil/* .dfw/"#,
            r#"rsync /tmp/evil/* .dfw/"#,
        ] {
            assert!(shell(&root, &implementing(), cmd).is_some(), "{cmd}");
        }
        assert_eq!(
            shell(&root, &implementing(), r#"cp /tmp/x/*.png src/"#),
            None
        );
    }

    /// A glob in the last part of a recursive command matches the folder's entries, each a whole
    /// folder, instead of the folder that holds them.
    #[test]
    fn a_recursive_glob_decides_the_entries_it_matches() {
        let root = shell_project("shell-rglob");
        let parent = root.parent().unwrap();
        fs::create_dir_all(parent.join("app-old-1")).unwrap();
        assert_eq!(
            shell(&root, &implementing(), r#"rm -rf ../app-old-*"#),
            None
        );
        assert!(shell(&root, &implementing(), r#"rm -rf .dfw/*"#).is_some());
        assert!(
            shell(&root, &implementing(), r#"rm -rf *"#).is_some(),
            "design holds the snapshots"
        );
    }

    /// Deciding has a bound too: concrete paths are capped, so huge commands end quickly.
    #[test]
    fn deciding_huge_commands_is_bounded() {
        let root = shell_project("shell-huge");
        const MB: usize = 1_048_576;
        let dests = (0..60)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let cases = [
            format!(r#"cp {}{{{dests}}}/"#, "a ".repeat((MB - 300) / 2)),
            format!(r#"rm {}"#, "/usr/bin/* ".repeat(MB / 11)),
            format!(r#"cp {}src/"#, "a ".repeat(MB / 2 - 10)),
            format!(r#"touch {}"#, "{a,b}".repeat(MB / 5 - 2)),
        ];
        for cmd in &cases {
            let started = std::time::Instant::now();
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            let _ = shell_global_refusal(&reading, &paths);
            let _ = shell_refusal(&root, &implementing(), &defaults(), &reading, &paths, TOOLS)
                .unwrap();
            assert!(paths.paths.len() <= MAX_TARGETS);
            assert!(
                started.elapsed().as_millis() < 2000,
                "{:?}",
                started.elapsed()
            );
        }
    }

    /// Files of unknown names copied, moved or linked into a folder do not make the folder a
    /// whole-folder target: only a protected path under it, or the global folder itself, refuses.
    #[test]
    fn unnamed_files_into_a_folder_check_only_its_protected_paths() {
        let root = shell_project("shell-into");
        for cmd in [
            r#"cp /tmp/x/*.png ."#,
            r#"cp /tmp/x/*.png ./"#,
            r#"mv /tmp/x/*.png ."#,
            r#"cp "$HOME/Downloads/a.png" ."#,
            r#"cp $SRC ."#,
            r#"mv "$f" ."#,
            r#"cp -t . /tmp/x/*.png"#,
            r#"ln -s /tmp/x/* ."#,
        ] {
            assert_eq!(shell(&root, &implementing(), cmd), None, "{cmd}");
        }
        for cmd in [r#"cp /tmp/*.json .dfw/"#, r#"cp {x,.dfw/state.json}"#] {
            assert!(shell(&root, &implementing(), cmd).is_some(), "{cmd}");
        }
        // Without a project: only the global folder itself refuses.
        let home = crate::core::util::test_dir("global-into");
        let dir = home.join(".config/dfw");
        fs::create_dir_all(&dir).unwrap();
        let global = GlobalFiles::at(dir);
        let home_text = home.to_string_lossy().into_owned();
        let refused = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, &home_text);
            global_refusal_of(&global, &reading, &ShellPaths::new(&home, &reading)).is_some()
        };
        for cmd in [r#"cp dist/*.zip ~/"#, r#"cp *.log ~/"#, r#"mv "$f" ~/"#] {
            assert!(!refused(cmd), "{cmd}");
        }
        assert!(refused(r#"cp /tmp/*.json ~/.config/dfw/"#));
    }

    /// Bracket classes in a glob's last part match the folder's entries; a word that matches
    /// nothing is the file name itself.
    #[test]
    fn bracket_globs_match_entries() {
        let root = shell_project("shell-brackets");
        fs::write(root.join("x.o"), "x").unwrap();
        for cmd in [
            r#"rm -f *.[oa]"#,
            r#"rm -f [ab].log"#,
            r#"chmod +x *.[sS][hH]"#,
            r#"echo x > report[1].txt"#,
        ] {
            assert_eq!(shell(&root, &implementing(), cmd), None, "{cmd}");
        }
        assert!(shell(&root, &implementing(), r#"rm .dfw/[s]tate.json"#).is_some());
        let re = name_glob(r#"*.[!a-c]x"#).unwrap();
        assert!(re.is_match(r#"f.dx"#) && !re.is_match(r#"f.bx"#));
        assert!(name_glob(r#"a[b"#).unwrap().is_match(r#"a[b"#));
    }

    #[test]
    fn glob_heads() {
        assert_eq!(
            glob_head(r#"design/approved/**"#).as_deref(),
            Some(r#"design/approved"#)
        );
        assert_eq!(
            glob_head(r#".dfw/state.json"#).as_deref(),
            Some(r#".dfw/state.json"#)
        );
        assert_eq!(
            glob_head(r#"design/foo*.html"#).as_deref(),
            Some(r#"design"#)
        );
        assert_eq!(glob_head(r#"**/x"#), None);
        assert_eq!(glob_head(r#"*.md"#), None);
    }
}
