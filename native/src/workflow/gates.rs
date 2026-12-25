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
    self, file, global_dir, in_design, inside_real, real_path, resolve, strip_verbatim, to_posix,
    Place, Places, Protected, Seen, Walk, FOLD_CASE, LONGEST_PATH,
};
use crate::core::util::{glob_to_regex, FoldedGlobs};

use super::shell::{Kind, Reading, Target, MAX_TARGETS};
use super::state::{design_lock, field, OpenPart};

/// The text of the gate's refusals and errors, named once (the golden tests record it).
pub mod message {
    use crate::core::paths::{rel, Places};
    use crate::core::state::{design_name, NotPlaces, OpenPart};

    /// A write to the gate's own state in `.dfw/`.
    pub fn gate_state(file: &str) -> String {
        format!("dfw gate: \"{file}\" holds dfw's gates, approvals, decisions, settings or review comments; only dfw commands change it. Run the dfw command for the change (dfw approve, dfw reopen, dfw decide, {CONFIG_SET}dfw stack set, dfw comments ...); approvals, re-opening and gate settings need the user's word first.")
    }

    /// The command for the settings in [`gate_state`]'s list.
    const CONFIG_SET: &str = "dfw config set, ";

    /// `reason` when the config files `files` could not be read: who repairs them, and not the
    /// command that cannot write them either.
    pub fn unreadable_config(reason: &str, files: &str) -> String {
        let reason = reason.replace(CONFIG_SET, "");
        format!("{reason} dfw decided without the settings in {files}, which it cannot read: tell the user, who repairs the file in an editor or with git.")
    }

    /// An approval whose places break the rules: the gate protects the default ones.
    pub fn places_of_approval(broken: &NotPlaces) -> String {
        format!(
            "dfw: {}: the places of the approval {} cannot be used ({} {}); {}/ is protected instead. Take the file back from git.",
            rel::STATE,
            broken.version,
            broken.key,
            broken.why,
            Places::default().folder()
        )
    }

    /// What `dfw config set` says about a setting of the gate while the design is locked.
    pub fn stays_locked(version: &str) -> String {
        let design = design_name(version);
        format!("This does not open the locked design: {design} stays locked until the user runs \"dfw reopen --reason <why>\".")
    }

    /// A write to a frozen snapshot (or another immutable path).
    pub fn frozen(file: &str, places: &Places) -> String {
        format!("dfw gate: \"{file}\" is part of a frozen, approved design snapshot and is immutable. To change the approved design, ask the user, then run \"dfw reopen --reason <why>\" and edit the working copy in {}/.", places.folder())
    }

    /// A write to the lock or the log of the approvals.
    pub fn design_record(file: &str) -> String {
        format!("dfw gate: \"{file}\" records the approvals of the design; only dfw writes it: \"dfw approve G2\" when the user approves the design, \"dfw reopen --reason <why>\" when they want it changed.")
    }

    /// A write to the project's settings of the host CLI.
    pub fn host_settings(file: &str) -> String {
        format!("dfw gate: \"{file}\" can switch off the hooks that protect the approved design; the agent may not change it. If the user wants a setting changed, they edit the file themselves.")
    }

    /// A write to git's store.
    pub fn git_store(file: &str) -> String {
        format!("dfw gate: \"{file}\" is git's own store; the history in it holds the approved design versions. Use git commands to change it.")
    }

    /// Any write outside `.dfw/` in a review-only project.
    pub fn review_only() -> String {
        format!("dfw gate: this project is in review-only mode; no files may be modified except under {}/. Report findings instead.", rel::DFW)
    }

    /// A write to the design while design `v{version}` is locked. The state can be another
    /// project's: see [`design_name`].
    pub fn locked(version: &str) -> String {
        let design = design_name(version);
        format!("dfw gate: {design} is approved and locked. Visual changes to an approved design need user approval: ask the user, then run \"dfw reopen --reason <why>\".")
    }

    /// A design file outside the part that is open.
    pub fn closed(file: &str, version: &str, open: &OpenPart, places: &Places) -> String {
        format!(
            "dfw gate: \"{file}\" is locked: {}",
            open.refusal(version, places)
        )
    }

    /// A shell command that writes the tracking file while the design is locked: a file tool may.
    pub fn tracking_by_shell(file: &str, file_tools: &str) -> String {
        format!("\"{file}\" holds the tickets and the implementation status of the screens, and the approved design stays as it is. Run \"dfw screen link <id> --ticket <t>\" or \"dfw screen mark <id> --status <status>\", or change the file with {file_tools}.")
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
        format!("dfw gate: \"{folder}\" holds this project, with its design and dfw's gate files; a shell command may not remove, move or replace it as a whole. If the user wants that, they do it themselves in a terminal.")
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

    /// A command nested deeper than the gate reads, while a design is locked.
    pub fn too_deep_to_check(max: usize) -> String {
        format!("dfw gate: the shell command nests more than {max} levels deep, so dfw cannot read all of it, and a design here is approved and locked. Write it with fewer brackets and blocks inside each other.")
    }

    /// A write after a `cd` to a wildcard, while a design is locked.
    pub fn unknown_folder() -> String {
        "dfw gate: the shell command writes a file after a cd to a wildcard, so dfw cannot tell in which folder, and a design here is approved and locked. Write the folder's name in the cd.".to_string()
    }

    /// A call with more paths than the gate decides, while a design is locked.
    pub fn too_many_to_check(max: usize) -> String {
        format!("dfw gate: this call writes more than {max} paths, so dfw cannot check them all, and a design here is approved and locked. Split it into smaller calls.")
    }

    /// A path no system opens as it is written, while a design is locked.
    pub fn too_long_to_check(max: usize) -> String {
        format!("dfw gate: a path in this call is longer than the {max} characters this system takes, so dfw cannot check where it leads, and a design here is approved and locked. Write it without the folders that a \"..\" takes away again.")
    }

    /// A call the hook had no time to check, while a design is locked.
    pub fn too_late_to_check() -> String {
        "dfw gate: dfw could not check this call in time, and a design here is approved and locked. Split it into smaller calls, or try again when the computer is less busy.".to_string()
    }

    /// The pre-check stopped after its target cap: the line on stderr when no design is locked.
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
    /// The lock or the log of the approvals.
    DesignRecord,
    /// The project's settings of the host CLI.
    HostSettings,
    /// Git's objects and names.
    GitStore,
    ReviewOnly,
    Locked,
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

/// The gate's globs, compiled once for every path one call decides. The protected ones
/// (`gate.immutable`, and `gate.designPaths` while the design is locked) match without letter case
/// on every operating system and volume (`security-privacy.md` S2): on a case-sensitive volume this
/// only refuses more. `gate.allow` matches with case.
pub struct GateGlobs {
    places: Protected,
    /// `gate.immutable`, without case.
    immutable: FoldedGlobs,
    allow: Vec<Regex>,
    /// What an approval covers, whatever the settings say, with the notes [`Self::covered`] leaves
    /// out. Without case.
    approved: FoldedGlobs,
    /// These and `gate.designPaths` without case: a locked design under any case of its name.
    design_any_case: FoldedGlobs,
    /// The literal folder or file before the first wildcard of each `gate.immutable` glob, and of
    /// each design path, matched without case as the folder itself or one that holds it: a folder
    /// written as a whole is refused under any case too.
    immutable_heads: FoldedGlobs,
    design_heads: FoldedGlobs,
}

impl GateGlobs {
    pub fn new(config: &Value, places: &Protected) -> Self {
        let heads = |globs: &[String]| -> FoldedGlobs {
            let heads: Vec<String> = globs.iter().filter_map(|g| glob_head(g)).collect();
            FoldedGlobs::holding(&heads)
        };
        let immutable = gate_immutable(config);
        let design = design_globs(config, places);
        let design_any_case = FoldedGlobs::new(&design);
        GateGlobs {
            places: places.clone(),
            immutable: FoldedGlobs::new(&immutable),
            allow: gate_allow(config)
                .iter()
                .filter_map(|g| glob_to_regex(g).ok())
                .collect(),
            approved: design_any_case.only(&approved_globs(places)),
            design_any_case,
            immutable_heads: heads(&immutable),
            design_heads: heads(&design),
        }
    }

    /// `rel` is a path `gate.allow` lets through.
    fn allowed(&self, rel: &str) -> bool {
        self.allow.iter().any(|re| re.is_match(rel))
    }

    /// `rel` is a file an approval covers: the design folder without the handoff notes, and the
    /// two documents. The settings cannot open it while the design is locked. `tracking.json` is
    /// in no approval, but counts here: a file tool may write it (`is_tracking_file`), a shell
    /// command could put a link in its place and write through that.
    fn covered(&self, rel: &str) -> bool {
        let notes = |places: &Places| places.under(in_design::HANDOFF, rel);
        self.approved.first_match(&[rel]).is_some() && !notes(&self.places.own)
    }

    /// `rel` is in the part of a locked design that is open. Only the design's own places have one.
    fn is_open(&self, open: &OpenPart, rel: &str) -> bool {
        open.lets(&self.places.own, rel)
    }

    /// The refusal for writing the folder `rel` as a whole: a protected path lies under it.
    /// The message names the protected folder as it is configured.
    fn folder_refusal(&self, state: &Value, rel: &str) -> Option<Decision> {
        if let Some(head) = self.immutable_heads.matching(rel) {
            return Some(immutable_refusal(head, &self.places));
        }
        let version = design_lock(state)?;
        let open = OpenPart::of(state);
        if open.as_ref().is_some_and(|open| self.is_open(open, rel)) {
            return None;
        }
        self.design_heads.matching(rel).is_some().then(|| {
            let message = match open {
                Some(open) => message::closed(rel, &version, &open, &self.places.own),
                None => message::locked(&version),
            };
            Decision::deny(Why::Locked, message)
        })
    }
}

/// The globs of what an approval covers in `places`.
fn approved_globs(places: &Protected) -> Vec<String> {
    let of = |places: &Places| {
        let folder = paths::rel::all_under(places.folder());
        std::iter::once(folder).chain(places.docs())
    };
    let mut globs: Vec<String> = Vec::new();
    // Two places can share the folder of the documents.
    for glob in places.each().flat_map(of) {
        if !globs.contains(&glob) {
            globs.push(glob);
        }
    }
    globs
}

/// The globs of the design while it is locked: `gate.designPaths` can add to what an approval
/// covers, and takes nothing away.
fn design_globs(config: &Value, places: &Protected) -> Vec<String> {
    let mut globs = approved_globs(places);
    // Each one is resolved on the disk, in every call of the hook ([`Linked`]).
    for glob in gate_design_paths(config) {
        if !globs.contains(&glob) {
            globs.push(glob);
        }
    }
    globs
}

/// The refusal for a path `gate.immutable` matched, by what the path is.
fn immutable_refusal(path: &str, places: &Protected) -> Decision {
    let lower = path.to_lowercase();
    let within = |dir: &str| lower == dir || paths::rel::under(dir, &lower);
    if within(paths::rel::DFW) {
        Decision::deny(Why::GateState, message::gate_state(path))
    } else if places.each().any(|places| {
        let mut records = in_design::RECORDS.iter();
        records.any(|record| places.design(record).to_lowercase() == lower)
    }) {
        Decision::deny(Why::DesignRecord, message::design_record(path))
    } else if within(paths::rel::GIT) {
        Decision::deny(Why::GitStore, message::git_store(path))
    } else if paths::rel::HOST_SETTINGS.contains(&lower.as_str()) {
        Decision::deny(Why::HostSettings, message::host_settings(path))
    } else {
        Decision::deny(Why::Frozen, message::frozen(path, &places.own))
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
pub struct RealPaths {
    /// Each folder's real path (`None`: a cycle of links) and whether it exists.
    folders: HashMap<PathBuf, (Option<PathBuf>, bool)>,
    /// The way to each folder that paths are relative to.
    walks: HashMap<PathBuf, Option<Walk>>,
    /// What the walks found.
    seen: Seen,
}

impl RealPaths {
    /// What a write of `p`, seen from the folder `base`, may reach: the path with its `..` taken
    /// away as text, and, when a link before a `..` leads elsewhere, the path as the system follows
    /// it. A shell's own `cd` goes by the text, a program by the system, so a write is decided by
    /// both.
    pub fn readings(&mut self, base: &Path, p: &Path) -> Vec<PathBuf> {
        let text = resolve(base.join(p));
        let other = self.followed(base, p).filter(|real| *real != text);
        std::iter::once(text).chain(other).collect()
    }

    /// `p` as the system follows it up to its last `..`; `None` when it is the same as text, or
    /// cannot be followed (a cycle of links).
    fn followed(&mut self, base: &Path, p: &Path) -> Option<PathBuf> {
        // In a verbatim path only `\` parts names, but a host may take the prefix away.
        let p = &strip_verbatim(p.to_path_buf());
        let parts: Vec<Component> = p.components().collect();
        let last = parts
            .iter()
            .rposition(|part| *part == Component::ParentDir)?;
        let (head, tail) = parts.split_at(last + 1);
        let head: PathBuf = head.iter().collect();
        let start = if p.has_root() {
            Walk::default()
        } else {
            let known = self.walks.entry(base.to_path_buf());
            let go = || Walk::default().go(base, &mut self.seen);
            known.or_insert_with(go).clone()?
        };
        let real = start.go(&head, &mut self.seen)?.end()?;
        let as_text = self.folder(&resolve(base.join(&head))).0;
        (as_text.as_ref() != Some(&real)).then(|| real.join(tail.iter().collect::<PathBuf>()))
    }

    /// The real path of a folder, and whether it exists.
    fn folder(&mut self, folder: &Path) -> (Option<PathBuf>, bool) {
        if let Some(known) = self.folders.get(folder) {
            return known.clone();
        }
        let known = (real_path(folder), folder.is_dir());
        self.folders.insert(folder.to_path_buf(), known.clone());
        known
    }

    /// [`real_path`] of `p`, its folder taken from the cache. `None` for a cycle of links.
    fn of(&mut self, p: &Path) -> Option<PathBuf> {
        let p = resolve(p);
        let (Some(folder), Some(name)) = (p.parent(), p.file_name()) else {
            return real_path(&p);
        };
        let (up, exists) = self.folder(folder);
        let here = up?.join(name);
        // Nothing is in a folder that does not exist, so no link either. The name keeps the case
        // it was written in (`shell_refusal` looks up the stored case for a refused target); one
        // with accents is taken as the disk has it, which can be another form of the same letters.
        let link = exists && fs::symlink_metadata(&here).is_ok_and(|m| m.file_type().is_symlink());
        if link || (exists && !is_ascii(name.as_ref())) {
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
    /// written as a whole or a path's own entry ([`Kind::Entry`]: `chmod 000 ~/.config`) can be
    /// refused for holding the global folder; a folder files are put into ([`Kind::Into`]) only
    /// when it is the global folder itself.
    fn refusal_real(&self, abs: &Path, real: &Path, kind: Kind) -> Option<Decision> {
        let dir = self.real.as_deref()?;
        let folder = kind != Kind::File;
        let holder = matches!(kind, Kind::Folder | Kind::Entry)
            && matches!(inside_real(real, dir), Place::Inside { .. });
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

/// Whether each letter of `p` has one form on every disk.
fn is_ascii(p: &Path) -> bool {
    p.as_os_str().as_encoded_bytes().is_ascii()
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
/// written form, and is never "outside the project". Tests only: product code builds one
/// [`WriteGate`] per call and decides each file with it (§0 row 47).
#[cfg(test)]
pub fn decide_write(
    root: &Path,
    state: Option<&Value>,
    config: &Value,
    abs_file: &Path,
) -> Decision {
    WriteGate::new(root, state, config, &Protected::default()).decide(abs_file)
}

/// The write gate of one call: dfw's global files, the project's globs and its snapshot folder,
/// worked out once and used for every file the call writes (PF1, PF6). A call that writes many
/// files (an apply_patch, `dfw_can_write` with a list) builds one and decides each file with it.
pub struct WriteGate<'a> {
    root: &'a Path,
    global: GlobalFiles,
    /// The state, globs and snapshot folder of an active workflow; `None` when writes are not
    /// gated (no workflow, or a paused one).
    active: Option<(&'a Value, GateGlobs, Snapshots)>,
}

impl<'a> WriteGate<'a> {
    /// `state` is `None` when the project has no workflow.
    pub fn new(
        root: &'a Path,
        state: Option<&'a Value>,
        config: &Value,
        places: &Protected,
    ) -> Self {
        let active = state
            .filter(|s| s.get(field::ACTIVE) != Some(&Value::Bool(false)))
            .map(|s| {
                (
                    s,
                    GateGlobs::new(config, places),
                    Snapshots::of(root, config, places),
                )
            });
        WriteGate {
            root,
            global: GlobalFiles::default(),
            active,
        }
    }

    /// Whether a write to `abs_file` is allowed, and why not.
    pub fn decide(&self, abs_file: &Path) -> Decision {
        if let Some(refused) = self.global.refusal(&self.root.join(abs_file), false) {
            return refused;
        }
        let Some((state, globs, snapshots)) = &self.active else {
            return Decision::allow();
        };
        // By real path: a symlink, a case variant or an alias of the root (`/tmp` and
        // `/private/tmp`) names the file it reaches.
        let place = paths::inside(self.root, &self.root.join(abs_file));
        let tracking = is_tracking_file(self.root, &globs.places.own, &place, abs_file);
        let decision = decide_at(self.root, snapshots, state, globs, place, abs_file);
        // The lock is for the approved design, and the tracking file is no part of it. Every
        // other refusal holds for it too.
        if tracking && decision.why == Why::Locked {
            return Decision::allow();
        }
        decision
    }
}

/// Whether a file tool writes `design/tracking.json` itself: under exactly this name, no link to
/// it or in its place, no folder. The shell is not asked: one command can put a link there and
/// write through it.
fn is_tracking_file(root: &Path, places: &Places, place: &Place, abs_file: &Path) -> bool {
    let Place::Inside { real, rel } = place else {
        return false;
    };
    let written = relative(&resolve(root), &resolve(root.join(abs_file)));
    places.is(in_design::TRACKING, &written)
        && to_posix(&rel.to_string_lossy()) == written
        && fs::symlink_metadata(real).map_or(true, |m| m.is_file() && !has_other_names(&m))
}

/// The file has another name as well (a hard link): a write under one name changes the other.
#[cfg(unix)]
fn has_other_names(file: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    file.nlink() > 1
}

#[cfg(not(unix))]
fn has_other_names(_: &fs::Metadata) -> bool {
    false
}

/// The design paths (`design/`, `DESIGN.md`, `PRODUCT.md`, `gate.designPaths`) that are links, with
/// the real path of each: what is there is the design, whatever name a write gives it.
struct Linked(Vec<(String, PathBuf)>);

impl Linked {
    /// Resolved once per call. A link to the project itself, or to a folder that holds it, is left
    /// out: every file of the project would be design.
    fn of(root: &Path, config: &Value, places: &Protected) -> Self {
        let Some(real_root) = real_path(root) else {
            return Linked(Vec::new());
        };
        let place = |head: String| {
            let real = real_path(&root.join(&head))?;
            let own = matches!(
                inside_real(&real_root.join(&head), &real),
                Place::Inside { .. }
            );
            let holds_project = matches!(inside_real(&real, &real_root), Place::Inside { .. });
            (!own && !holds_project).then_some((head, real))
        };
        Linked(
            design_globs(config, places)
                .iter()
                .filter_map(|g| glob_head(g))
                .filter_map(place)
                .collect(),
        )
    }

    /// The name in the design of what is at `real`.
    fn name(&self, real: &Path) -> Option<String> {
        self.0
            .iter()
            .find_map(|(head, at)| match inside_real(at, real) {
                Place::Inside { rel, .. } if rel.as_os_str().is_empty() => Some(head.clone()),
                Place::Inside { rel, .. } => {
                    Some(paths::rel::join(head, &to_posix(&rel.to_string_lossy())))
                }
                _ => None,
            })
    }

    /// The design path that is at `real` or somewhere under it.
    fn held(&self, real: &Path) -> Option<&str> {
        self.0
            .iter()
            .find(|(_, at)| matches!(inside_real(real, at), Place::Inside { .. }))
            .map(|(head, _)| head.as_str())
    }
}

/// The folder the frozen snapshots really are in (what `design/approved` is, or links to inside
/// the project), relative to the project and matched without case like the protected globs: on
/// Linux a real path keeps the case it was written in, also on a volume that ignores case.
struct Snapshots {
    /// A path under the folder.
    under: FoldedGlobs,
    /// The folder itself, or a folder that holds it.
    holding: FoldedGlobs,
    linked: Linked,
}

impl Snapshots {
    /// Resolved once per call. Nothing when the folder is a link out of the project, or its real
    /// name holds a glob wildcard (the `gate.immutable` glob still applies).
    fn of(root: &Path, config: &Value, places: &Protected) -> Self {
        let real_name = |places: &Places| {
            let folder = root.join(places.design(in_design::APPROVED));
            let Place::Inside { rel, .. } = paths::inside(root, &folder) else {
                return None;
            };
            let rel = to_posix(&rel.to_string_lossy());
            (!rel.is_empty() && !rel.contains(['*', '?'])).then_some(rel)
        };
        let folder: Vec<String> = places.each().filter_map(real_name).collect();
        let under: Vec<String> = folder.iter().map(|f| paths::rel::all_under(f)).collect();
        Snapshots {
            under: FoldedGlobs::new(&under),
            holding: FoldedGlobs::holding(&folder),
            linked: Linked::of(root, config, places),
        }
    }
}

/// [`decide_with`] for a path whose place, compared with the root, is known.
fn decide_at(
    root: &Path,
    snapshots: &Snapshots,
    state: &Value,
    globs: &GateGlobs,
    place: Place,
    abs_file: &Path,
) -> Decision {
    let written = relative(&resolve(root), &resolve(root.join(abs_file)));
    let spot = match place {
        Place::Inside { rel, real } => {
            let rel = to_posix(&rel.to_string_lossy());
            // The frozen folder by its real name: what `design/approved` links to is frozen too.
            let in_approved = snapshots.under.first_match(&[&rel]).is_some();
            Spot {
                rel,
                // The name as written, when it is in the project: a frozen snapshot or a gate
                // file reached through a link inside the project is refused by that name.
                written: (written != ".." && !written.starts_with("../")).then_some(written),
                in_approved,
                design: snapshots.linked.name(&real),
                resolved: true,
            }
        }
        Place::Outside(real) => match snapshots.linked.name(&real) {
            Some(rel) => Spot {
                rel,
                written: None,
                in_approved: false,
                design: None,
                resolved: true,
            },
            None => return Decision::allow(),
        },
        Place::Unresolved => Spot {
            rel: written,
            written: None,
            in_approved: false,
            design: None,
            resolved: false,
        },
    };
    decide_rel(state, globs, &spot)
}

/// A path the gate decides, relative to the project.
struct Spot {
    /// The real path; the path as written when it could not be resolved.
    rel: String,
    /// The path as written, when the real path is inside and the written one names a place in the
    /// project (no leading `..`): tried for `gate.immutable` only.
    written: Option<String>,
    /// The real path is under the real path of `design/approved/`.
    in_approved: bool,
    /// Its name in the design, when `design/` (or another design path) is a link to where it is.
    design: Option<String>,
    /// False for a path that could not be resolved: it is never "outside".
    resolved: bool,
}

/// The decision for a path relative to the project. `gate.immutable` is decided first, on the real
/// and the written path, then `gate.allow` and the locked design on the real path only (so
/// `design/code -> src` is no design file), and on its name in the design when `design/` itself is a
/// link ([`Linked`]). `gate.allow` opens nothing that an approval covers while the design is locked. Every other path is allowed: app code belongs to the project's own process.
fn decide_rel(state: &Value, globs: &GateGlobs, spot: &Spot) -> Decision {
    let rel = spot.rel.as_str();
    // Outside the project; "..x.ts" is inside.
    if spot.resolved && (rel == ".." || rel.starts_with("../")) {
        return Decision::allow();
    }
    // A refusal names the path as it was written when that is in the project (E2): the shell
    // names its target the same way. The real path names it when only the real path matched.
    let shown = spot.written.as_deref().unwrap_or(rel);
    let names: Vec<&str> = spot
        .written
        .as_deref()
        .into_iter()
        .chain(std::iter::once(rel).filter(|r| Some(*r) != spot.written.as_deref()))
        .chain(spot.design.as_deref())
        .collect();
    let real: Vec<&str> = std::iter::once(rel).chain(spot.design.as_deref()).collect();
    // The reason comes from the path that matched.
    if let Some(hit) = globs.immutable.first_match(&names) {
        return immutable_refusal(hit, &globs.places);
    }
    if spot.in_approved {
        return Decision::deny(Why::Frozen, message::frozen(shown, &globs.places.own));
    }
    // What a linked design path leads to is allowed by its name in the design only: `docs/**` does
    // not open `design -> docs/look`.
    let version = design_lock(state);
    let covered = version.is_some() && real.iter().any(|name| globs.covered(name));
    if !covered && globs.allowed(spot.design.as_deref().unwrap_or(rel)) {
        return Decision::allow();
    }
    if state.get(field::MODE).and_then(Value::as_str) == Some("review-only") {
        return Decision::deny(Why::ReviewOnly, message::review_only());
    }
    // A locked design is refused under any case of its name.
    let locked = version.filter(|_| globs.design_any_case.first_match(&real).is_some());
    // The open part names the files as the design does. A file that is two of them, one a link to
    // the other, is open only when both are.
    let is_design = |name: &&&str| globs.design_any_case.first_match(&[**name]).is_some();
    let held = |open: &OpenPart| {
        real.iter()
            .filter(is_design)
            .all(|name| globs.is_open(open, name))
    };
    if let Some(version) = locked {
        return match OpenPart::of(state) {
            Some(open) if held(&open) => Decision::allow(),
            Some(open) => Decision::deny(
                Why::Locked,
                message::closed(shown, &version, &open, &globs.places.own),
            ),
            None => Decision::deny(Why::Locked, message::locked(&version)),
        };
    }
    Decision::allow()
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
    reals: &mut RealPaths,
    room: usize,
    full: &mut bool,
) -> Vec<ShellPath> {
    let mut out = Vec::new();
    let several = target.dirs.len() > 1;
    let mut bases: Vec<PathBuf> = Vec::new();
    for dir in &target.dirs {
        bases.extend(reals.readings(cwd, Path::new(dir)));
    }
    let words = if target.glob {
        globs_of(&target.word)
    } else {
        vec![(target.word.clone(), None)]
    };
    let mut places: Vec<(&PathBuf, PathBuf, &Option<GlobPart>)> = Vec::new();
    for (word, glob) in &words {
        for base in &bases {
            for abs in reals.readings(base, Path::new(word)) {
                if !places.iter().any(|p| p.1 == abs && p.2 == glob) {
                    places.push((base, abs, glob));
                }
            }
        }
    }
    for (base, abs, glob) in places {
        if out.len() >= room {
            *full = true;
            break;
        }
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
        if let Some(part) = glob {
            let folder = abs;
            // A glob in the last part matches the folder's entries, each written as the command
            // writes it (a whole folder for `rm -r`); any other glob is its literal folder.
            let GlobPart::Last(last) = part else {
                push(folder, Kind::Folder);
                continue;
            };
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
        if !target.sources.is_empty() || target.contents {
            // A copy or move: into a folder it writes `<folder>/<name>` (a whole folder for a
            // recursive copy); a contents copy or `-T` writes the folder itself.
            // A destination the command does not follow (`ln -sfn`, `mv -T`) is the link itself
            // when it is one, not the folder the link reaches.
            let entry_link = target.kind == Kind::Entry
                && fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_symlink());
            let folder = target.into_folder || (abs.is_dir() && !entry_link);
            if target.contents || !folder {
                push(abs.clone(), target.kind);
            }
            if folder {
                // Named files put into a folder are single files (whole folders when copied
                // recursively).
                let kind = if matches!(target.kind, Kind::Into | Kind::Entry) {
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

/// The first part of a path with a wildcard.
#[derive(PartialEq)]
enum GlobPart {
    /// It is the last part and is matched against its folder's entries.
    Last(String),
    /// Something follows it, or it holds a brace.
    Inner,
}

const WILDCARDS: [char; 4] = ['*', '?', '[', '{'];

/// What a word with a wildcard names: the folder before its first part with one, and that part;
/// and, when a `..` takes the part away again (`src/*/../a.ts`), the path that is left.
fn globs_of(word: &str) -> Vec<(String, Option<GlobPart>)> {
    let cut = |word: &str| {
        let parts: Vec<&str> = word.split('/').collect();
        let at = parts.iter().position(|part| part.contains(WILDCARDS))?;
        let last = at + 1 == parts.len() && !parts[at].contains('{');
        let part = if last {
            GlobPart::Last(parts[at].to_string())
        } else {
            GlobPart::Inner
        };
        Some((parts[..at].join("/"), Some(part)))
    };
    let Some(first) = cut(word) else {
        return Vec::new();
    };
    let mut left: Vec<&str> = Vec::new();
    for (i, part) in word.split('/').enumerate() {
        match part {
            "" if i > 0 => {}
            "." => {}
            ".." if left.last().is_some_and(|l| !l.is_empty() && *l != "..") => {
                left.pop();
            }
            _ => left.push(part),
        }
    }
    let left = left.join("/");
    let climbs = word[first.0.len()..].split('/').any(|part| part == "..");
    let past = climbs.then(|| cut(&left).unwrap_or((left, None)));
    std::iter::once(first).chain(past).collect()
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
    /// A path is longer than [`LONGEST_PATH`].
    pub too_long: bool,
}

impl ShellPaths {
    pub fn new(cwd: &Path, reading: &Reading) -> Self {
        let mut cache = GlobCache::default();
        let mut reals = RealPaths::default();
        let mut paths = Vec::new();
        let mut capped = false;
        let mut too_long = false;
        for (i, target) in reading.targets.iter().enumerate() {
            too_long |= too_long_for_a_path(Path::new(&target.word));
            let room = MAX_TARGETS - paths.len();
            let found = shell_paths(cwd, target, &mut cache, &mut reals, room, &mut capped);
            paths.extend(found.into_iter().map(|p| (i, p)));
            if capped {
                break;
            }
        }
        ShellPaths {
            paths,
            capped,
            too_long,
        }
    }

    /// The paths, absolute.
    pub fn written(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter().map(|(_, path)| path.abs.as_path())
    }
}

/// Whether `p` is longer than any path the system opens as it is written. A program may take its
/// `..` away first and open what is left, so it is no proof that a write fails.
pub fn too_long_for_a_path(p: &Path) -> bool {
    p.as_os_str().len() > LONGEST_PATH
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

/// How a refusal names the folder a target was decided under when a `cd` may not have run.
fn assumed_name(root: &Path, dir: &Path) -> String {
    match paths::inside(root, dir) {
        Place::Inside { rel, .. } if rel.as_os_str().is_empty() => "the project root".to_string(),
        Place::Inside { rel, .. } => format!("\"{}\"", to_posix(&rel.to_string_lossy())),
        _ => format!("\"{}\"", shown(dir)),
    }
}

/// The name a shell refusal gives a target: as the command wrote it when that is in the project,
/// else `other` (its real path, relative to the project or as `~/...`).
fn shown_as(written_inside: bool, written: &str, other: String) -> String {
    if written_inside {
        written.to_string()
    } else {
        other
    }
}

/// The refusal of the first shell target the gate refuses in an active workflow, worded for the
/// host whose file tools are `file_tools`.
pub fn shell_refusal(
    root: &Path,
    state: &Value,
    config: &Value,
    places: &Protected,
    reading: &Reading,
    paths: &ShellPaths,
    file_tools: &str,
) -> Option<String> {
    let globs = GateGlobs::new(config, places);
    let mut reals = RealPaths::default();
    let real_root = real_path(root);
    let snapshots = Snapshots::of(root, config, places);
    let mut folders = places.each().map(|places| Path::new(places.folder()));
    let named_beyond_ascii = !folders.all(is_ascii);
    let decide =
        |place: &Place, abs: &Path| decide_at(root, &snapshots, state, &globs, place.clone(), abs);
    for (i, p) in &paths.paths {
        let target = &reading.targets[*i];
        {
            let place_of = |real: &Option<PathBuf>| match (&real_root, real) {
                (Some(r), Some(real)) => inside_real(r, real),
                _ => Place::Unresolved,
            };
            // The target by the name the command wrote, as the gate's reason names it (a link
            // inside the project keeps its own name); its real path when that name is not inside.
            let written = relative(&resolve(root), &resolve(&p.abs));
            let written_inside =
                !written.is_empty() && written != ".." && !written.starts_with("../");
            // The name a refusal gives the target: as written when that is in the project.
            let name_of = |real_name: String| shown_as(written_inside, &written, real_name);
            // The protected folders by the name as written (a link inside the project,
            // `legacy -> old`, keeps its own name; a link out of it too).
            let by_written = || {
                written_inside
                    .then(|| globs.folder_refusal(state, &written))
                    .flatten()
            };
            // A folder written whole and a path's own entry are refused for holding the project.
            let whole = matches!(p.kind, Kind::Folder | Kind::Entry);
            // The protected folders by where a linked design is.
            let by_design = |real: &Path| {
                let linked = &snapshots.linked;
                let held = || linked.held(real).filter(|_| whole).map(String::from);
                let name = linked.name(real).or_else(held)?;
                globs.folder_refusal(state, &name)
            };
            let judge = |place: &Place| -> Decision {
                match (place, p.kind) {
                    (Place::Inside { rel, .. }, _) if whole && rel.as_os_str().is_empty() => {
                        Decision::deny(Why::HoldsProject, message::holds_project("."))
                    }
                    (Place::Outside(real), _)
                        if whole
                            && real_root.as_deref().is_some_and(|r| {
                                matches!(inside_real(real, r), Place::Inside { .. })
                            }) =>
                    {
                        let name = name_of(shown(&p.abs));
                        Decision::deny(Why::HoldsProject, message::holds_project(&name))
                    }
                    // A protected name in the project that links out of it: refused to a command
                    // that writes more than one file there by that name; a file written through
                    // it lands outside.
                    // A name that cannot be resolved (a cycle of links) is decided by that name.
                    (Place::Outside(_) | Place::Unresolved, kind) if kind != Kind::File => {
                        let by_real = || match place {
                            Place::Outside(real) => by_design(real),
                            _ => None,
                        };
                        match by_written().or_else(by_real) {
                            Some(refused) => refused,
                            None => decide(place, &p.abs),
                        }
                    }
                    (Place::Inside { rel, real }, kind) => {
                        let rel = to_posix(&rel.to_string_lossy());
                        // A folder removed, moved or replaced whole that is, or holds, the real
                        // snapshot folder: `design/approved` may be a link (to `design/.snapshots`).
                        let holds_snapshots = matches!(kind, Kind::Folder | Kind::Entry)
                            && snapshots.holding.matching(&rel).is_some();
                        // The protected folders by the name as written, then by the real one.
                        let folder = (kind != Kind::File)
                            .then(|| by_written().or_else(|| globs.folder_refusal(state, &rel)))
                            .flatten()
                            .or_else(|| by_design(real).filter(|_| kind != Kind::File))
                            .or_else(|| {
                                let name = if written_inside { &written } else { &rel };
                                holds_snapshots.then(|| {
                                    Decision::deny(Why::Frozen, message::frozen(name, &places.own))
                                })
                            });
                        match folder {
                            Some(refused) => refused,
                            None => decide(place, &p.abs),
                        }
                    }
                    _ => decide(place, &p.abs),
                }
            };
            let real = reals.of(&p.abs);
            let mut place = place_of(&real);
            let mut decision = judge(&place);
            // A refused target that exists is decided again by its real path, in the letter case
            // stored on disk (macOS, Windows), as a file tool's path is: `design/Handoff` is the
            // allowed `design/handoff` there. Only refusals pay for the lookup (PF3), and every
            // target when the design's folder has a name the disk can take for one in other
            // letters: `strasse` is `straße` on macOS.
            if !decision.allow || named_beyond_ascii {
                let stored = Some(&p.abs)
                    .filter(|abs| fs::symlink_metadata(abs).is_ok())
                    .and_then(|abs| real_path(abs));
                if stored.is_some() && stored != real {
                    place = place_of(&stored);
                    decision = judge(&place);
                }
            }
            if decision.allow {
                continue;
            }
            let word = match &place {
                Place::Inside { rel, .. } if rel.as_os_str().is_empty() => ".".to_string(),
                Place::Inside { rel, .. } => {
                    shown_as(written_inside, &written, to_posix(&rel.to_string_lossy()))
                }
                _ => name_of(shown(&p.abs)),
            };
            let assumed_dir = p.assumed.as_ref().map(|dir| assumed_name(root, dir));
            let dfw_files = matches!(
                decision.why,
                Why::GateState | Why::Frozen | Why::DesignRecord | Why::Global | Why::HoldsProject
            );
            // No reopening for a file the lock leaves out ([`is_tracking_file`]).
            let tracking = decision.why == Why::Locked && places.own.is(in_design::TRACKING, &word);
            let reason = if tracking {
                message::tracking_by_shell(&word, file_tools)
            } else {
                decision.reason.unwrap_or_default()
            };
            return Some(message::shell(
                &word,
                &target.how,
                &reason,
                dfw_files,
                assumed_dir.as_deref().map(|d| (d, file_tools)),
            ));
        }
    }
    None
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
    use crate::core::fixture::rel;
    use crate::core::fixture::{
        ADDED_APP_FILE, APP_COMPONENT, APP_FILE, APP_MODULE, ELSEWHERE_FILE, HANDOFF_NOTE,
        HTML_FILE, NOTES_FILE, OTHER_HTML_FILE, SCREEN, SCREEN_PAGE, SCREEN_PAGE_B, SIBLING_FILE,
    };
    use crate::core::growth::assert_linear;
    use crate::core::host::normalize_hook_input;
    #[cfg(unix)]
    use crate::core::paths::real_path;
    #[cfg(unix)]
    use crate::core::paths::Recorded;
    use crate::workflow::state::new_state;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;

    /// The project root of the tests that need no folder on disk.
    const PROJ: &str = "/proj";
    const DESIGN_MODE: &str = "design";
    const REVIEW_ONLY: &str = "review-only";
    const OUTSIDE: &str = "outside the project";

    /// write gate decisions (tests/unit/dfw.test.mjs)
    #[test]
    fn write_gate_decisions() {
        const SCREEN: &str = "a/a.html";
        let root = PathBuf::from(PROJ);
        let config = defaults();
        let s = new_state(DESIGN_MODE, "".into()).unwrap();
        let w = |s: &Value, f: &str| decide_write(&root, Some(s), &config, &root.join(f)).allow;
        assert!(w(&s, &rel::screen(SCREEN)));
        assert!(w(&s, "PRODUCT.md"));
        assert!(w(&s, &rel::join(rel::DFW, NOTES_FILE)));
        assert!(w(&s, APP_COMPONENT), "app code before any gate");
        assert!(
            decide_write(
                &root,
                Some(&s),
                &config,
                &Path::new("/").join(ELSEWHERE_FILE)
            )
            .allow,
            "{OUTSIDE}"
        );
        assert!(
            !w(&s, &rel::approved("v1/screens/a.html")),
            "snapshots immutable"
        );
        // After freeze: the design is locked; the handoff and the app code are not.
        let mut s = locked_design();
        assert!(!w(&s, &rel::screen(SCREEN)));
        assert!(!w(&s, "DESIGN.md"));
        assert!(w(&s, &rel::join(rel::HANDOFF, HANDOFF_NOTE)));
        assert!(w(&s, APP_COMPONENT));
        // Paused workflow lets everything through.
        s["active"] = false.into();
        assert!(w(&s, &rel::screen(SCREEN)));
        // Review-only blocks everything except .dfw.
        let r = reviewing();
        assert!(!w(&r, &rel::design(OTHER_HTML_FILE)));
        assert!(!w(&r, APP_COMPONENT));
        assert!(w(&r, &rel::join(rel::DFW, NOTES_FILE)));
    }

    /// App code is refused in no mode but `review-only`, in no phase and with any gates.
    #[test]
    fn app_code_is_refused_in_review_only_alone() {
        let root = PathBuf::from(PROJ);
        let config = defaults();
        for mode in crate::workflow::state::MODES.map(|m| m.name) {
            for phase in crate::workflow::state::PHASES {
                for frozen in [false, true] {
                    let mut s = new_state(mode, "".into()).unwrap();
                    s["phase"] = phase.into();
                    s["design"]["locked"] = frozen.into();
                    let d = decide_write(&root, Some(&s), &config, &root.join(APP_FILE));
                    let refused = (mode == REVIEW_ONLY).then(message::review_only);
                    assert_eq!(d.reason, refused, "{mode} {phase} {frozen}");
                }
            }
        }
    }

    #[test]
    fn refusals_say_why() {
        let root = PathBuf::from(PROJ);
        let config = defaults();
        let mut s = new_state(DESIGN_MODE, "".into()).unwrap();
        let reason = |s: &Value, f: &str| {
            decide_write(&root, Some(s), &config, &root.join(f))
                .reason
                .unwrap()
        };
        let frozen = rel::approved("v1/a.html");
        assert_eq!(
            reason(&s, &frozen),
            message::frozen(&frozen, &Places::default())
        );
        s["design"]["locked"] = true.into();
        assert_eq!(reason(&s, &rel::design(HTML_FILE)), message::locked("1"));
        let page = rel::design(HTML_FILE);
        assert!(decide_write(&root, None, &config, &root.join(&page)).allow);
        // A relative path is taken from the project root; `..` is resolved before the check.
        let up = Path::new(crate::core::fixture::APP_DIR)
            .join(Component::ParentDir)
            .join(&page);
        assert!(!decide_write(&root, Some(&s), &config, &up).allow);
        assert!(decide_write(&root, Some(&s), &config, Path::new(SIBLING_FILE)).allow);
    }

    /// d: the write gate applies to a file whose name starts with two dots
    /// (tests/unit/node-stable.test.mjs)
    #[test]
    fn the_write_gate_applies_to_a_file_whose_name_starts_with_two_dots() {
        let root = crate::core::util::test_dir("gate-dots");
        let s = reviewing();
        let config = defaults();
        let allow = |f: &Path| decide_write(&root, Some(&s), &config, f).allow;
        assert!(!allow(Path::new("..x.ts")));
        assert!(!allow(&root.join("..x").join("y.ts")));
        assert!(!allow(Path::new("...")));
        assert!(allow(Path::new("../x.ts")), "{OUTSIDE}");
        assert!(allow(Path::new("..")), "{OUTSIDE}");
    }

    /// A frozen design: v1 approved and locked.
    fn locked_design() -> Value {
        let mut s = new_state(DESIGN_MODE, "".into()).unwrap();
        s["design"] = json!({ "version": 1, "status": "approved", "locked": true, "approved": [{ "version": "v1" }] });
        s
    }

    /// The key of the gate's settings in the config.
    const GATE: &str = "gate";

    /// Every path of the project but `.dfw/` is refused in this mode.
    fn reviewing() -> Value {
        new_state(REVIEW_ONLY, "".into()).unwrap()
    }

    /// The decision for a resolved path inside the project, written as it is named.
    fn decide_text(s: &Value, config: &Value, rel: &str) -> Decision {
        let spot = Spot {
            rel: rel.to_string(),
            written: None,
            in_approved: false,
            design: None,
            resolved: true,
        };
        decide_rel(s, &GateGlobs::new(config, &Protected::default()), &spot)
    }

    /// The settings that opened a locked design in 0.8.0, in each form they were tried in.
    fn weak_settings() -> Vec<Value> {
        let mut out = Vec::new();
        for gate in [
            json!({ "designPaths": [] }),
            json!({ "designPaths": ["docs/**"] }),
            json!({ "designPaths": 5 }),
            json!({ "allow": [rel::all_under(rel::DESIGN)] }),
            json!({ "allow": ["**"] }),
            json!({ "designPaths": [], "allow": ["**"] }),
        ] {
            let mut config = defaults();
            for (key, value) in gate.as_object().unwrap() {
                config[GATE][key] = value.clone();
            }
            out.push(config);
        }
        for gate in [json!(5), json!(null), json!({ "designPaths": [] })] {
            let mut config = defaults();
            config[GATE] = gate;
            out.push(config);
        }
        out
    }

    /// What an approval covers is locked whatever the settings say, for a file, a folder and a
    /// shell command, and under any letter case; what it leaves out stays open.
    #[test]
    fn no_setting_opens_a_locked_design() {
        let page = rel::screen(SCREEN_PAGE);
        let upper = page.to_uppercase();
        let notes = rel::design(&rel::join(in_design::HANDOFF, HANDOFF_NOTE));
        let root = shell_project("gate-weak-settings");
        for config in weak_settings() {
            for path in [&page, &upper, rel::DESIGN_DOC, rel::PRODUCT_DOC] {
                let decision = decide_text(&locked_design(), &config, path);
                assert_eq!(decision.why, Why::Locked, "{path}: {config}");
                assert!(decide_text(&draft(), &config, path).allow, "{path}");
            }
            assert!(decide_text(&locked_design(), &config, APP_COMPONENT).allow);
            let folder = GateGlobs::new(&config, &Protected::default());
            let refused = folder.folder_refusal(&locked_design(), rel::DESIGN);
            assert!(refused.is_some(), "{config}");
            let cmd = format!("echo x > {page}");
            let reading = crate::workflow::shell::read(&cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            let places = Protected::default();
            let locked = locked_design();
            let refused = shell_refusal(&root, &locked, &config, &places, &reading, &paths, TOOLS);
            assert!(refused.is_some(), "{config}");
        }
        assert!(decide_text(&locked_design(), &defaults(), &notes).allow);
        let mut config = defaults();
        config[GATE] = json!({ "allow": ["docs/**"], "designPaths": ["ui/**"] });
        assert!(decide_text(&locked_design(), &config, "docs/a.md").allow);
        assert!(!decide_text(&locked_design(), &config, "ui/a.html").allow);
    }

    /// A design folder that is a link is the design at both of its names.
    #[cfg(unix)]
    #[test]
    fn no_setting_opens_a_locked_design_that_is_a_link() {
        const LOOK: &str = "look";
        let root = crate::core::util::test_dir("gate-weak-link");
        fs::create_dir_all(root.join(LOOK)).unwrap();
        std::os::unix::fs::symlink(LOOK, root.join(rel::DESIGN)).unwrap();
        for config in weak_settings() {
            for path in [rel::design(HTML_FILE), rel::join(LOOK, HTML_FILE)] {
                let decision =
                    decide_write(&root, Some(&locked_design()), &config, &root.join(&path));
                assert_eq!(decision.why, Why::Locked, "{path}: {config}");
            }
        }
    }

    /// The open part of the state names files by their recorded names, which the default folder's
    /// files have as paths too: it opens the files of the project's own places only.
    #[test]
    fn the_open_part_is_in_the_projects_own_places() {
        let page = rel::screen(SCREEN_PAGE);
        let mut state = locked_design();
        let design = &mut state[field::DESIGN];
        design[field::STATUS] = "draft".into();
        design[field::OPEN] = json!({ "screens": [SCREEN], "shared": false, "files": [page], "folders": [], "manifest": "" });
        let elsewhere = Places::in_folder("ui/design");
        let both = [Places::default().folder(), elsewhere.folder()].map(rel::all_under);
        let config = json!({ "gate": { "designPaths": both } });
        let allowed = |own: &Places, path: &str| {
            let places = Protected {
                own: own.clone(),
                also: vec![Places::default()],
            };
            let spot = Spot {
                rel: path.to_string(),
                written: None,
                in_approved: false,
                design: None,
                resolved: true,
            };
            decide_rel(&state, &GateGlobs::new(&config, &places), &spot).allow
        };
        assert!(allowed(&Places::default(), &page));
        assert!(allowed(&elsewhere, &elsewhere.screen(SCREEN_PAGE)));
        assert!(!allowed(&elsewhere, &page));
        assert!(!allowed(&elsewhere, &elsewhere.screen(SCREEN_PAGE_B)));
    }

    /// CO-4: a case variant of a frozen, gate or locked path is refused on every operating system
    /// and volume (the globs fold the text, whatever the volume does with case).
    #[test]
    fn case_variants_of_frozen_and_locked_paths() {
        /// `design/approved/v1/a.html` with another case.
        const FROZEN_VARIANT: &str = "Approved/v1/a.html";
        /// `design/screens/a.html` with another case.
        const LOCKED_VARIANT: &str = "Design/screens/a.html";
        /// `design/screens/x.html` with another case.
        const DESIGN_UPPER: &str = "DESIGN/screens/x.html";
        let config = defaults();
        let draft = new_state(DESIGN_MODE, "".into()).unwrap();
        let decide = |s: &Value, rel: &str| decide_text(s, &config, rel);
        let frozen = rel::design(FROZEN_VARIANT);
        for variant in [frozen.as_str(), "DESIGN/APPROVED/v1/a.html"] {
            let d = decide(&draft, variant);
            assert_eq!(
                d.reason.as_deref(),
                Some(message::frozen(variant, &Places::default()).as_str())
            );
        }
        for variant in [
            rel::STATE.to_uppercase(),
            rel::join(rel::DFW, &file::STATE.to_uppercase()),
        ] {
            let d = decide(&draft, &variant);
            assert_eq!(
                d.reason.as_deref(),
                Some(message::gate_state(&variant).as_str())
            );
        }
        // An open design is refused under no name.
        assert_eq!(decide(&draft, DESIGN_UPPER).reason, None);
        let s = locked_design();
        for variant in [LOCKED_VARIANT, DESIGN_UPPER, "design.MD"] {
            let d = decide(&s, variant);
            assert_eq!(
                d.reason.as_deref(),
                Some(message::locked("1").as_str()),
                "locked under any case: {variant}"
            );
        }
        assert!(decide(&s, &rel::join(rel::HANDOFF, HANDOFF_NOTE)).allow);
        // On the file system of this machine: a reopened project, the frozen file by another case.
        let root = crate::core::util::test_dir("gate-case");
        fs::create_dir_all(root.join(rel::approved("v1"))).unwrap();
        fs::write(root.join(rel::approved("v1/a.html")), "x").unwrap();
        let mut reopened = draft.clone();
        reopened["design"]["version"] = 2.into();
        let written = decide_write(&root, Some(&reopened), &config, &root.join(&frozen));
        assert!(!written.allow);
        assert_eq!(written.why, Why::Frozen);
    }

    /// The tracking file is no part of the approved design: a file tool may write it while the
    /// design is locked, under its own name and nothing else's.
    #[test]
    fn the_lock_leaves_out_the_tracking_file() {
        let root = crate::core::util::test_dir("gate-tracking");
        let place = root.join(rel::TRACKING);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        let s = locked_design();
        let config = defaults();
        let decide = |s: &Value, f: &str| decide_write(&root, Some(s), &config, &root.join(f));
        let upper = rel::TRACKING.to_uppercase();
        let below = rel::join(rel::TRACKING, HTML_FILE);
        let beside = format!("{}.bak", rel::TRACKING);
        assert!(decide(&s, rel::TRACKING).allow, "not there yet");
        fs::write(&place, "{}").unwrap();
        assert!(decide(&s, rel::TRACKING).allow);
        for other in [&upper, &below, &beside, &rel::design(HTML_FILE)] {
            assert_eq!(decide(&s, other).why, Why::Locked, "{other}");
        }
        let mut review = s.clone();
        review["mode"] = REVIEW_ONLY.into();
        assert_eq!(decide(&review, rel::TRACKING).why, Why::ReviewOnly);
        let own = json!({ "gate": { "immutable": [rel::TRACKING] } });
        assert_eq!(
            decide_write(&root, Some(&s), &own, &place).why,
            Why::Frozen,
            "the project's own list"
        );
        fs::remove_file(&place).unwrap();
        fs::create_dir(&place).unwrap();
        assert_eq!(decide(&s, rel::TRACKING).why, Why::Locked, "a folder");
        fs::remove_dir(&place).unwrap();
        #[cfg(unix)]
        {
            let page = root.join(rel::design(HTML_FILE));
            fs::write(&page, "x").unwrap();
            fs::hard_link(&page, &place).unwrap();
            assert_eq!(decide(&s, rel::TRACKING).why, Why::Locked, "a hard link");
            fs::remove_file(&place).unwrap();
            std::os::unix::fs::symlink(&page, &place).unwrap();
            assert_eq!(decide(&s, rel::TRACKING).why, Why::Locked, "a link");
            fs::remove_file(&place).unwrap();
            fs::write(&place, "{}").unwrap();
            let to_it = format!("{}.link", rel::TRACKING);
            std::os::unix::fs::symlink(&place, root.join(&to_it)).unwrap();
            assert_eq!(decide(&s, &to_it).why, Why::Locked, "a link to it");
        }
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
        // The other way round: a link in the app's folder to the design.
        fs::create_dir_all(root.join(rel::SCREENS)).unwrap();
        let to_design = rel::join(APP_DIR, SNAP);
        symlink(root.join(rel::SCREENS), root.join(&to_design)).unwrap();
        let s = locked_design();
        let decide = |f: &str| decide_write(&root, Some(&s), &config, &root.join(f));
        let snap = decide(&rel::design(THROUGH_SNAP));
        assert!(!snap.allow);
        assert_eq!(
            snap.reason.unwrap(),
            message::frozen(&rel::approved("v1/a.html"), &Places::default())
        );
        let through = decide(&rel::join(&to_design, HTML_FILE));
        assert_eq!(through.why, Why::Locked);
        assert!(!decide(&rel::screen(HTML_FILE)).allow);
        assert!(
            decide(&rel::design(DANGLING)).allow,
            "a write through a dangling link creates {LINKED_APP_FILE}"
        );
        assert!(decide(&rel::design(THROUGH_CODE)).allow);
    }

    /// A frozen snapshot or a gate file reached through a link inside the project is refused by
    /// its written name, the folder `design/approved` links to by its real name; `gate.allow` and
    /// the locked design stay on the real path.
    #[cfg(unix)]
    #[test]
    fn protected_paths_through_links_inside_the_project() {
        use crate::core::fixture::{APP_DIR, CODE_LINK, SNAPSHOTS_DIR};
        use std::os::unix::fs::symlink;
        let config = defaults();
        let root = crate::core::util::test_dir("gate-link-inside");
        let snapshots = rel::design(SNAPSHOTS_DIR);
        fs::create_dir_all(root.join(&snapshots).join("v1")).unwrap();
        fs::create_dir_all(root.join(APP_DIR)).unwrap();
        fs::create_dir_all(root.join(rel::DFW)).unwrap();
        fs::write(root.join(rel::STATE), "{}").unwrap();
        // design/approved -> design/.snapshots, design/code -> src, design/notes.md -> .dfw/state.json
        symlink(SNAPSHOTS_DIR, root.join(rel::APPROVED)).unwrap();
        symlink(root.join(APP_DIR), root.join(rel::design(CODE_LINK))).unwrap();
        symlink(root.join(rel::STATE), root.join(rel::design(NOTES_FILE))).unwrap();
        let draft = new_state(DESIGN_MODE, "".into()).unwrap();
        let reason =
            |s: &Value, f: &str| decide_write(&root, Some(s), &config, &root.join(f)).reason;
        let page = crate::core::fixture::index_page("v1");
        let by_link = rel::approved(&page);
        assert_eq!(
            reason(&draft, &by_link),
            Some(message::frozen(&by_link, &Places::default()))
        );
        let by_real_name = rel::join(&snapshots, &page);
        assert_eq!(
            reason(&draft, &by_real_name),
            Some(message::frozen(&by_real_name, &Places::default()))
        );
        // The real folder under another case: refused on every volume (on Linux the real path
        // keeps the case as written, also where the volume ignores case).
        let upper = rel::join(&rel::design(&SNAPSHOTS_DIR.to_uppercase()), &page);
        let d = decide_write(&root, Some(&draft), &config, &root.join(&upper));
        assert_eq!(d.why, Why::Frozen, "{upper}");
        assert_eq!(
            reason(&draft, &rel::design(NOTES_FILE)),
            Some(message::gate_state(rel::STATE))
        );
        // Locked: the app's code through a design link is no design file.
        assert_eq!(
            reason(
                &locked_design(),
                &rel::design(&APP_FILE.replacen(APP_DIR, CODE_LINK, 1))
            ),
            None
        );
        assert_eq!(
            fs::read_dir(root.join(&snapshots).join("v1"))
                .unwrap()
                .count(),
            0,
            "nothing was written"
        );
    }

    /// `dfw reopen --screens` opens files by their name in the design, also when `design/` is a link.
    #[cfg(unix)]
    #[test]
    fn a_reopened_screen_is_open_in_a_design_that_is_a_link() {
        use crate::core::state::field as state_key;
        use std::os::unix::fs::symlink;
        const LOOK: &str = "look";
        let root = crate::core::util::test_dir("gate-link-open");
        fs::create_dir_all(root.join(LOOK)).unwrap();
        for page in [HTML_FILE, OTHER_HTML_FILE] {
            fs::write(root.join(LOOK).join(page), page).unwrap();
        }
        symlink(LOOK, root.join(rel::DESIGN)).unwrap();
        // One document of the design is a link to a page that stays closed.
        symlink(
            root.join(LOOK).join(OTHER_HTML_FILE),
            root.join(rel::PRODUCT_DOC),
        )
        .unwrap();
        let mut state = locked_design();
        state[state_key::DESIGN]["status"] = json!("draft");
        state[state_key::DESIGN][state_key::OPEN] = OpenPart {
            screens: Vec::new(),
            shared: true,
            files: vec![
                Recorded::design(HTML_FILE),
                Recorded::read(rel::PRODUCT_DOC),
            ],
            folders: Vec::new(),
            manifest: "0".into(),
        }
        .to_json();
        let config = defaults();
        let why = |f: &str| {
            let decision = decide_write(&root, Some(&state), &config, &root.join(f));
            (decision.allow, decision.why)
        };
        assert!(why(&rel::design(HTML_FILE)).0, "by its name in the design");
        assert!(why(&rel::join(LOOK, HTML_FILE)).0, "by its real path");
        for closed in [
            rel::design(OTHER_HTML_FILE),
            rel::join(LOOK, OTHER_HTML_FILE),
            rel::PRODUCT_DOC.into(),
        ] {
            assert_eq!(why(&closed), (false, Why::Locked), "{closed}");
        }
        // The same document as a link inside a design that is a folder.
        fs::remove_file(root.join(rel::DESIGN)).unwrap();
        fs::remove_file(root.join(rel::PRODUCT_DOC)).unwrap();
        fs::rename(root.join(LOOK), root.join(rel::DESIGN)).unwrap();
        symlink(
            root.join(rel::design(OTHER_HTML_FILE)),
            root.join(rel::PRODUCT_DOC),
        )
        .unwrap();
        assert_eq!(why(rel::PRODUCT_DOC), (false, Why::Locked));
        assert!(why(&rel::design(HTML_FILE)).0);
    }

    /// While the design is locked, an allowed path written in another case is allowed only where
    /// the real path has the case stored on disk (macOS, Windows); where it keeps the case as
    /// written (Linux, also on a volume that ignores case) it is refused as locked: `gate.allow`
    /// matches with case, the lock without.
    #[test]
    fn a_locked_allowed_path_in_another_case_follows_the_real_path() {
        let config = defaults();
        let root = crate::core::util::test_dir("gate-handoff-case");
        fs::create_dir_all(root.join(rel::HANDOFF)).unwrap();
        let variant = rel::join(&rel::HANDOFF.replacen("/h", "/H", 1), HANDOFF_NOTE);
        let d = decide_write(&root, Some(&locked_design()), &config, &root.join(&variant));
        let real = real_path(&root.join(&variant)).unwrap();
        let stored_case = real.ends_with(rel::join(rel::HANDOFF, HANDOFF_NOTE));
        if stored_case {
            assert!(d.allow, "{:?}", d.reason);
        } else {
            assert_eq!(d.reason, Some(message::locked("1")));
        }
    }

    /// The reason of a `gate.immutable` refusal comes from the path that matched: under `.dfw/`
    /// the gate's own files, elsewhere a frozen file.
    #[test]
    fn the_immutable_reason_follows_the_path_that_matched() {
        use crate::core::fixture::SECRETS_FILE;
        let mut config = defaults();
        config["gate"]["immutable"] = json!([format!("**/{SECRETS_FILE}")]);
        let draft = new_state(DESIGN_MODE, "".into()).unwrap();
        let in_dfw = rel::join(rel::DFW, SECRETS_FILE);
        let in_app = rel::join(crate::core::fixture::APP_DIR, SECRETS_FILE);
        assert_eq!(
            decide_text(&draft, &config, &in_dfw).reason,
            Some(message::gate_state(&in_dfw))
        );
        assert_eq!(
            decide_text(&draft, &config, &in_app).reason,
            Some(message::frozen(&in_app, &Places::default()))
        );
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
        let s = reviewing();
        let reason = |r: &Path, f: PathBuf| decide_write(r, Some(&s), &config, &f);
        for (r, f) in [
            (&root, alias.join(APP_FILE)),
            (&alias, root.join(APP_FILE)),
            (&alias, alias.join(NEW_APP_FILE)),
        ] {
            let d = reason(r, f.clone());
            assert!(!d.allow, "{} in {}", f.display(), r.display());
            assert_eq!(d.why, Why::ReviewOnly);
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
        new_state(DESIGN_MODE, "".into()).unwrap()
    }

    /// The refusal of `cmd`; the test fails when it is allowed.
    fn refused_to_shell(root: &Path, state: &Value, cmd: &str) -> String {
        shell(root, state, cmd).unwrap_or_else(|| panic!("allowed: {cmd}"))
    }

    fn shell(root: &Path, state: &Value, cmd: &str) -> Option<String> {
        let reading = crate::workflow::shell::read(cmd, HOME);
        let paths = ShellPaths::new(root, &reading);
        shell_refusal(
            root,
            state,
            &defaults(),
            &Protected::default(),
            &reading,
            &paths,
            TOOLS,
        )
    }

    /// Shell commands that write `{}`, a folder, in some way, and some that only read it.
    #[cfg(unix)]
    const FOLDER_COMMANDS: [&str; 44] = [
        r#"echo x > {}/a.html"#,
        r#"echo x >> {}/a.html"#,
        r#"echo x >| {}/a.html"#,
        r#"echo x > {}/new.html"#,
        r#"echo x | tee {}/a.html"#,
        r#"echo x | tee -a {}/a.html"#,
        r#"cp run.sh {}/a.html"#,
        r#"cp run.sh {}/"#,
        r#"cp run.sh {}"#,
        r#"cp -r src {}/screens"#,
        r#"cp -t {} run.sh"#,
        r#"mv run.sh {}/a.html"#,
        r#"mv {}/a.html src/"#,
        r#"mv {} old"#,
        r#"rm {}/a.html"#,
        r#"rm -f {}/*.html"#,
        r#"rm -rf {}"#,
        r#"rm -rf {}/screens"#,
        r#"rmdir {}/screens"#,
        r#"unlink {}/a.html"#,
        r#"rsync -a src/ {}/"#,
        r#"ln -sf run.sh {}/a.html"#,
        r#"ln -sfn src {}/screens"#,
        r#"dd if=run.sh of={}/a.html"#,
        r#"sed -i s/a/b/ {}/a.html"#,
        r#"sed -i.bak s/a/b/ {}/a.html"#,
        r#"perl -pi -e s/a/b/ {}/a.html"#,
        r#"install run.sh {}/a.html"#,
        r#"touch {}/a.html"#,
        r#"truncate -s 0 {}/a.html"#,
        r#"shred {}/a.html"#,
        r#"chmod 000 {}/a.html"#,
        r#"cd {} && echo x > a.html"#,
        r#"cd {}; echo x > a.html"#,
        r#"pushd {} && rm a.html"#,
        r#"(cd {} && rm -rf screens)"#,
        r#"sh -c 'echo x > {}/a.html'"#,
        r#"git -C {} checkout -- a.html"#,
        r#"env -C {} touch a.html"#,
        r#"echo x > {}/handoff/v1.md"#,
        r#"cat {}/a.html"#,
        r#"cp {}/a.html src/"#,
        r#"ls {} > src/list.txt"#,
        r#"grep -r x {}"#,
    ];

    /// A link before a `..` is followed first, as the system does it: a protected folder gets the
    /// answer its plain name gets, whatever the name goes through.
    #[cfg(unix)]
    #[test]
    fn a_parent_after_a_link_is_the_parent_of_what_it_leads_to() {
        use std::os::unix::fs::symlink;
        let root = shell_project("shell-parts");
        fs::create_dir_all(root.join(r#"src/deep/er"#)).unwrap();
        fs::write(root.join(rel::design(HTML_FILE)), "x").unwrap();
        symlink(r#"src/deep"#, root.join(r#"l"#)).unwrap();
        symlink(r#"l/er"#, root.join(r#"chain"#)).unwrap();
        let state = locked_design();
        let ask = |command: &str, name: &str| {
            shell(&root, &state, &command.replace("{}", name)).is_some()
        };
        let at = |name: &str| root.join(name).to_string_lossy().into_owned();
        let mut refused = 0;
        for command in FOLDER_COMMANDS {
            let plain = ask(command, rel::DESIGN);
            refused += usize::from(plain);
            for name in [
                r#"l/../../design"#.to_string(),
                r#"l/er/../../../design"#.to_string(),
                r#"l/../deep/../../design"#.to_string(),
                r#"chain/../../../design"#.to_string(),
                r#"src/../l/../../design"#.to_string(),
                r#"src/../design"#.to_string(),
                r#"missing/../design"#.to_string(),
                at(r#"l/../../design"#),
            ] {
                assert_eq!(ask(command, &name), plain, "{command}, {name}");
            }
        }
        assert!(refused > 30, "{refused}");
        for command in [
            r#"echo x > l/../../.dfw/state.json"#,
            r#"cp run.sh l/../../.dfw/config.json"#,
            r#"rm -rf l/../../.dfw"#,
            r#"rm -rf l/../.."#,
            r#"cd l/../.. && rm design/a.html"#,
            r#"cd l && echo x > ../../design/a.html"#,
            // A shell's own `cd` takes the `..` away as text.
            r#"cd l/.. && echo x > design/a.html"#,
            r#"cd l/.. && echo x > l/../../design/a.html"#,
        ] {
            assert!(shell(&root, &state, command).is_some(), "{command}");
        }
    }

    /// What stays open: app files by any name, and a design that is not locked.
    #[cfg(unix)]
    #[test]
    fn a_parent_after_a_link_refuses_no_app_file() {
        use std::os::unix::fs::symlink;
        let root = shell_project("shell-parts-open");
        fs::create_dir_all(root.join(r#"store/kit/lib"#)).unwrap();
        fs::create_dir_all(root.join(r#"node_modules"#)).unwrap();
        symlink(r#"../store/kit"#, root.join(r#"node_modules/kit"#)).unwrap();
        symlink(r#"loop"#, root.join(r#"loop"#)).unwrap();
        for command in [
            r#"echo x > node_modules/kit/../other/a.ts"#,
            r#"rm -rf node_modules/kit/lib/../dist"#,
            r#"cd node_modules/kit && echo x > ../a.ts"#,
            r#"cp run.sh src/../src/a.ts"#,
            r#"echo x > loop/../src/a.ts"#,
        ] {
            assert_eq!(shell(&root, &locked_design(), command), None, "{command}");
        }
        let draft_write = r#"echo x > node_modules/kit/../../design/a.html"#;
        assert_eq!(shell(&root, &draft(), draft_write), None);
        assert!(shell(&root, &locked_design(), draft_write).is_some());
        // What cannot be followed is decided by its text.
        let looped = r#"echo x > loop/../design/a.html"#;
        assert!(shell(&root, &locked_design(), looped).is_some());
    }

    /// The disk is looked at once for a place, however often a path comes back to it, and no more
    /// below one that does not exist, so no path makes the hook reach its time limit.
    #[test]
    fn a_path_costs_one_look_for_each_place() {
        use crate::core::paths::looks;
        let root = shell_project("shell-parts-looks");
        let there = root.components().count();
        let missing = |n: usize| format!("{}{}", r#"a/"#.repeat(n), r#"../"#.repeat(n));
        for (path, parts) in [
            (missing(1000) + r#"design/a.html"#, 2000),
            (r#"src/../"#.repeat(1000) + r#"design/a.html"#, 2000),
            (r#"q/w/../../"#.repeat(1000) + r#"design/a.html"#, 4000),
            (r#"a/"#.repeat(40_000) + r#"x"#, 40_000),
        ] {
            let spent = looks::of(|| {
                let refused = shell(&root, &locked_design(), &format!("echo x > {path}"));
                assert_eq!(refused.is_some(), path.ends_with(r#"a.html"#));
            });
            assert!(spent <= 20 * there, "{spent} for {parts} parts");
        }
        let many: Vec<String> = (0..100)
            .map(|i| format!("p{i}/{}x", missing(150)))
            .collect();
        let page = rel::design(HTML_FILE);
        let command = format!("touch {}; echo x > {page}", many.join(" "));
        let spent = looks::of(|| assert!(shell(&root, &locked_design(), &command).is_some()));
        assert!(spent <= 100 * (300 + there), "{spent}");
    }

    /// A wildcard whose folder a `..` leaves again is decided by where the path ends, too.
    #[test]
    fn a_parent_after_a_wildcard_is_followed() {
        let root = shell_project("shell-glob-parent");
        for command in [
            r#"rm src/*/../../design/a.html"#,
            r#"echo x > src/d*/../../design/a.html"#,
            r#"cp run.sh src/*/../../design/a.html"#,
            r#"rm src/*/../../design/*.html"#,
            r#"rm src/*/../../.dfw/state.json"#,
        ] {
            let command = command.replace(r#"*.html"#, r#"screen*"#);
            assert!(
                shell(&root, &locked_design(), &command).is_some(),
                "{command}"
            );
        }
        for command in [
            r#"rm src/*/../a.ts"#,
            r#"rm src/*/../../src/*.ts"#,
            r#"rm src/*/a.ts"#,
        ] {
            assert_eq!(shell(&root, &locked_design(), command), None, "{command}");
        }
    }

    /// A shell command may not remove, move or replace the folder the snapshots really are in,
    /// by its own name or through the link `design/approved`; the refusal names the target as
    /// the command wrote it, in both places.
    #[cfg(unix)]
    #[test]
    fn a_shell_command_may_not_remove_the_snapshot_folder_through_a_link() {
        use crate::core::fixture::SNAPSHOTS_DIR;
        use std::os::unix::fs::symlink;
        let root = crate::core::util::test_dir("shell-snapshot-link");
        let snapshots = rel::design(SNAPSHOTS_DIR);
        let version = crate::core::fixture::INDEX_SCREEN;
        fs::create_dir_all(root.join(&snapshots).join(version)).unwrap();
        symlink(SNAPSHOTS_DIR, root.join(rel::APPROVED)).unwrap();
        let s = draft();
        let moved = format!("{}/old", rel::DESIGN);
        // The real folder under another case, and by Unicode simple case folding (`ſ` is `s`).
        let upper = rel::design(&SNAPSHOTS_DIR.to_uppercase());
        let long_s = rel::design(&SNAPSHOTS_DIR.replacen('s', "\u{17F}", 1));
        // A folder inside it, under another case: the target and the reason use one name.
        let inner = rel::join(&upper, version);
        for (cmd, name) in [
            (format!("rm -rf {snapshots}"), snapshots.as_str()),
            (format!("rm -rf {}/", rel::APPROVED), rel::APPROVED),
            (format!("mv {snapshots} {moved}"), snapshots.as_str()),
            (format!("rm -rf {upper}"), upper.as_str()),
            (format!("rm -rf {long_s}"), long_s.as_str()),
            (format!("rm -rf {inner}"), inner.as_str()),
        ] {
            let r = shell(&root, &s, &cmd).unwrap_or_else(|| panic!("allowed: {cmd}"));
            let says = format!("writes \"{name}\"");
            let frozen = format!("\"{name}\" is part of a frozen, approved design snapshot");
            assert!(r.contains(&says) && r.contains(&frozen), "{cmd}: {r}");
        }
        assert!(root.join(&snapshots).is_dir());
    }

    /// A protected folder reached through a link inside the project is refused to a whole-folder
    /// shell write by the name the command wrote, as a file write is: `legacy -> old` with
    /// `gate.immutable: legacy/**`, and `.dfw/reviews` linked elsewhere in the project. The
    /// target and the reason use that one name.
    #[cfg(unix)]
    #[test]
    fn a_shell_command_may_not_remove_a_protected_folder_through_a_link() {
        use std::os::unix::fs::symlink;
        /// A folder of the user's that `gate.immutable` protects, as a link, and its target.
        const LEGACY: &str = "legacy";
        const OLD: &str = "old";
        /// Where `.dfw/reviews` links to.
        const KEPT: &str = "keep";
        let root = crate::core::util::test_dir("shell-protected-link");
        fs::create_dir_all(root.join(OLD)).unwrap();
        symlink(OLD, root.join(LEGACY)).unwrap();
        fs::create_dir_all(root.join(KEPT).join(file::REVIEWS)).unwrap();
        fs::create_dir_all(root.join(rel::DFW)).unwrap();
        let reviews_target = format!("../{KEPT}/{}", file::REVIEWS);
        symlink(reviews_target, root.join(rel::REVIEWS)).unwrap();
        let mut config = defaults();
        let mut immutable = gate_immutable(&config);
        immutable.push(rel::all_under(LEGACY));
        config["gate"]["immutable"] = json!(immutable);
        let refusal = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            shell_refusal(
                &root,
                &locked_design(),
                &config,
                &Protected::default(),
                &reading,
                &paths,
                TOOLS,
            )
            .unwrap_or_else(|| panic!("allowed: {cmd}"))
        };
        const FROZEN: &str = "is part of a frozen";
        for (cmd, name, reason) in [
            (format!("rm -rf {LEGACY}/"), LEGACY, FROZEN),
            (format!("mv {LEGACY}/ gone"), LEGACY, FROZEN),
            (
                format!("rm -rf {}/", rel::REVIEWS),
                rel::REVIEWS,
                "holds dfw's gates",
            ),
        ] {
            let r = refusal(&cmd);
            let says = format!("writes \"{name}\"");
            let why = format!("\"{name}\" {reason}");
            assert!(r.contains(&says) && r.contains(&why), "{cmd}: {r}");
        }
        assert!(root.join(OLD).is_dir());
    }

    /// The state after `dfw reopen`: v1 approved, v2 a draft, G2 open.
    #[cfg(unix)]
    fn reopened() -> Value {
        let mut s = draft();
        s["design"] = json!({ "version": 2, "status": "draft", "locked": false, "approved": [{ "version": "v1" }] });
        s
    }

    /// `rm`, `unlink` and a non-following `ln`/`mv`/`install` write the link `design/approved`
    /// itself: refused as the frozen snapshot, named by the link (not `<link>/<source>`). `ln -sf`
    /// follows the link and writes into the snapshot folder, under that name.
    #[cfg(unix)]
    #[test]
    fn a_shell_command_may_not_remove_or_replace_the_link_to_the_snapshots() {
        use crate::core::fixture::{FAKE_SNAPSHOTS_DIR, SNAPSHOTS_DIR};
        use std::os::unix::fs::symlink;
        let root = crate::core::util::test_dir(r#"shell-entry-link"#);
        fs::create_dir_all(root.join(rel::design(SNAPSHOTS_DIR)).join(r#"v1"#)).unwrap();
        fs::create_dir_all(root.join(rel::design(FAKE_SNAPSHOTS_DIR))).unwrap();
        symlink(SNAPSHOTS_DIR, root.join(rel::APPROVED)).unwrap();
        let s = reopened();
        let frozen_as = |cmd: &str, name: &str| {
            let r = refused_to_shell(&root, &s, cmd);
            let says = format!("writes \"{name}\"");
            assert!(
                r.contains(&says) && r.contains("is part of a frozen, approved design snapshot"),
                "{cmd}: {r}"
            );
        };
        for cmd in [
            r#"rm design/approved"#,
            r#"rm -f design/approved"#,
            r#"unlink design/approved"#,
            r#"ln -sfn fake design/approved"#,
            r#"ln -sfh fake design/approved"#,
            r#"ln -sF fake design/approved"#,
            r#"ln -sf --no-dereference fake design/approved"#,
            r#"ln -sfT fake design/approved"#,
            r#"mv -T design/fake design/approved"#,
            r#"install -T x design/approved"#,
        ] {
            frozen_as(cmd, rel::APPROVED);
        }
        frozen_as(r#"rm design/APPROVED"#, r#"design/APPROVED"#);
        frozen_as(r#"ln -sf fake design/approved"#, r#"design/approved/fake"#);
        // The real snapshot folder by its own name.
        frozen_as(r#"chmod 000 design/.snapshots"#, r#"design/.snapshots"#);
        assert!(fs::symlink_metadata(root.join(rel::APPROVED))
            .unwrap()
            .file_type()
            .is_symlink());
        // A link that cannot be resolved (a cycle) is decided by its name.
        let cycle = crate::core::util::test_dir(r#"shell-entry-cycle"#);
        fs::create_dir_all(cycle.join(rel::DESIGN)).unwrap();
        symlink(
            crate::core::paths::file::APPROVED,
            cycle.join(rel::APPROVED),
        )
        .unwrap();
        for cmd in [
            r#"rm design/approved"#,
            r#"unlink design/approved"#,
            r#"ln -sfn x design/approved"#,
            r#"chmod 000 design/approved"#,
            r#"rm -rf design/approved"#,
        ] {
            let r = refused_to_shell(&cycle, &s, cmd);
            assert!(r.contains("is part of a frozen"), "cycle, {cmd}: {r}");
        }
    }

    /// A link out of the project at a protected name is refused to a command that removes or
    /// replaces it, by the name as written; a write through it lands outside and stays allowed.
    /// A link that holds the project is named as written too.
    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_at_a_protected_name_is_not_removed() {
        use std::os::unix::fs::symlink;
        let root = crate::core::util::test_dir(r#"shell-entry-out"#);
        let outside = crate::core::util::test_dir(r#"shell-entry-out-snapshots"#);
        fs::create_dir_all(outside.join(r#"v1"#)).unwrap();
        fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        symlink(&*outside, root.join(rel::APPROVED)).unwrap();
        symlink(r#".."#, root.join(r#"up"#)).unwrap();
        let s = reopened();
        for cmd in [
            r#"rm design/approved"#,
            r#"rm -rf design/approved"#,
            r#"ln -sfn x design/approved"#,
            r#"ln -sfn "$X" design/approved"#,
            r#"ln -sF x design/approved"#,
        ] {
            let r = refused_to_shell(&root, &s, cmd);
            assert!(
                r.contains(r#"writes "design/approved""#) && r.contains("is part of a frozen"),
                "{cmd}: {r}"
            );
        }
        assert_eq!(
            shell(&root, &s, r#"echo x > design/approved/v1/a.html"#),
            None
        );
        for cmd in [r#"rm -rf up"#, r#"rm up"#] {
            let r = refused_to_shell(&root, &s, cmd);
            assert!(
                r.contains(r#"writes "up""#) && r.contains(r#""up" holds this project"#),
                "{cmd} -> {r}"
            );
        }
    }

    /// `.dfw` as a link inside the project: after the gates its own entry cannot be removed or
    /// replaced (the hook would then find no state). The link's real folder by its own name is
    /// not covered by this rule (a later change).
    #[cfg(unix)]
    #[test]
    fn the_gate_folder_s_own_entry_cannot_be_removed_through_a_link() {
        use std::os::unix::fs::symlink;
        let root = crate::core::util::test_dir(r#"shell-entry-dfw-link"#);
        fs::create_dir_all(root.join(r#"dfwdata"#)).unwrap();
        fs::create_dir_all(root.join(r#"kept-reviews"#)).unwrap();
        fs::write(root.join(r#"dfwdata/state.json"#), "{}").unwrap();
        symlink(r#"../kept-reviews"#, root.join(r#"dfwdata/reviews"#)).unwrap();
        symlink(r#"dfwdata"#, root.join(rel::DFW)).unwrap();
        let s = locked_design();
        for (cmd, name) in [
            (r#"rm .dfw"#, rel::DFW),
            (r#"unlink .dfw"#, rel::DFW),
            (r#"ln -sfn x .dfw"#, rel::DFW),
            (r#"rm .dfw/reviews"#, rel::REVIEWS),
        ] {
            let r = refused_to_shell(&root, &s, cmd);
            let says = format!("writes \"{name}\"");
            assert!(
                r.contains(&says) && r.contains("holds dfw's gates"),
                "{cmd}: {r}"
            );
        }
        assert_eq!(shell(&root, &s, r#"rm -rf dfwdata"#), None, "not covered");
    }

    /// The mode, owner and flag commands, `rm` and `unlink` on a protected folder itself, or on a
    /// folder that holds it or the project, are refused like a whole-folder write.
    #[test]
    fn commands_on_a_protected_folder_s_own_entry_are_refused() {
        let root = shell_project(r#"shell-entry-mode"#);
        let refused = |s: &Value, cmd: &str, name: &str, why: &str| {
            let r = refused_to_shell(&root, s, cmd);
            let says = format!("writes \"{name}\"");
            assert!(r.contains(&says) && r.contains(why), "{cmd}: {r}");
        };
        const GATE: &str = "holds dfw's gates";
        const FROZEN: &str = "is part of a frozen";
        const PROJECT: &str = "holds this project";
        let s = draft();
        refused(&s, r#"chmod 000 .dfw"#, rel::DFW, GATE);
        refused(&s, r#"chown nobody .dfw"#, rel::DFW, GATE);
        refused(&s, r#"chmod 000 .dfw/reviews"#, rel::REVIEWS, GATE);
        for cmd in [
            r#"chmod 000 design/approved"#,
            r#"chflags uchg design/approved"#,
            r#"rm design/approved"#,
            r#"unlink design/approved"#,
            r#"rm design/*"#,
            r#"rm -f design/*"#,
            r#"chmod 644 design/*"#,
        ] {
            refused(&s, cmd, rel::APPROVED, FROZEN);
        }
        assert_eq!(shell(&root, &s, r#"rm design/*.html"#), None);
        // `..` is not in the project: it is named by its real path, as `rm -rf ..` is.
        let holds = |s: &Value, cmd: &str| {
            let r = refused_to_shell(&root, s, cmd);
            assert!(r.contains(PROJECT), "{cmd} -> {r}");
        };
        holds(&s, r#"chmod 000 .."#);
        let s = locked_design();
        refused(&s, r#"chmod 000 ."#, r#"."#, PROJECT);
        holds(&s, r#"chmod 000 .."#);
        refused(&s, r#"chmod 644 *"#, rel::DESIGN, FROZEN);
        refused(&s, r#"rm -f *"#, rel::DESIGN, FROZEN);
        assert_eq!(shell(&root, &s, r#"rm -f *.log"#), None);
    }

    /// An `Entry` command on a folder that open design paths or `gate.allow` paths live in is
    /// allowed, and so is one on a link from the locked design to the app code.
    #[test]
    fn entry_commands_on_unprotected_folders_stay_allowed() {
        let root = shell_project(r#"shell-entry-allow"#);
        for dir in [r#"docs"#, r#"ui"#] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let mut config = defaults();
        for (key, glob) in [(r#"allow"#, r#"docs/**"#), (r#"designPaths"#, r#"ui/**"#)] {
            config["gate"][key]
                .as_array_mut()
                .unwrap()
                .push(glob.into());
        }
        let check = |s: &Value, cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            shell_refusal(
                &root,
                s,
                &config,
                &Protected::default(),
                &reading,
                &paths,
                TOOLS,
            )
        };
        for cmd in [
            r#"chmod 755 docs"#,
            r#"chmod 755 ui"#,
            r#"ln -sfn ../x docs"#,
        ] {
            assert_eq!(check(&draft(), cmd), None, "{cmd}");
        }
        #[cfg(unix)]
        {
            let link = root.join(rel::design(crate::core::fixture::CODE_LINK));
            std::os::unix::fs::symlink(r#"../src"#, link).unwrap();
            for cmd in [r#"rm design/code"#, r#"ln -sfn ../src2 design/code"#] {
                assert_eq!(check(&locked_design(), cmd), None, "{cmd}");
            }
        }
    }

    /// A refused shell write of a file that exists is decided again by its real path, in the letter
    /// case stored on disk where the volume keeps one (macOS, Windows), as a file tool's write is:
    /// there `design/Handoff` is the allowed `design/handoff`. Elsewhere the real path keeps the
    /// case as written and the file is a locked design file.
    #[test]
    fn a_shell_write_of_an_existing_allowed_file_follows_its_stored_case() {
        let root = crate::core::util::test_dir("shell-case-existing");
        fs::create_dir_all(root.join(rel::HANDOFF)).unwrap();
        let note = rel::join(rel::HANDOFF, HANDOFF_NOTE);
        fs::write(root.join(&note), "x").unwrap();
        let word = rel::join(&rel::HANDOFF.replacen("/h", "/H", 1), HANDOFF_NOTE);
        let r = shell(&root, &locked_design(), &format!("echo x > {word}"));
        if real_path(&root.join(&word)).unwrap().ends_with(&note) {
            assert_eq!(r, None);
        } else {
            assert!(r.is_some_and(|r| r.contains("Design v1")));
        }
    }

    /// A folder written as a whole is refused under any case of a protected folder, by the
    /// globs' Unicode simple case folding (`ſ` is `s`); the refusal names the folder as configured.
    #[test]
    fn whole_folder_writes_fold_like_the_protected_globs() {
        let root = shell_project("shell-fold-heads");
        let long_s = |p: &str| p.replacen('s', "\u{17F}", 1);
        let refusal = |config: &Value, state: &Value, cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            shell_refusal(
                &root,
                state,
                config,
                &Protected::default(),
                &reading,
                &paths,
                TOOLS,
            )
            .unwrap_or_else(|| panic!("allowed: {cmd}"))
        };
        let config = defaults();
        // `deſign` holds the snapshots: frozen first; `deſign.md` is a locked design file.
        let design = long_s(rel::DESIGN);
        for cmd in [format!("rm -rf {design}"), format!("mv {design} old")] {
            let r = refusal(&config, &locked_design(), &cmd);
            let frozen = format!("\"{}\" is part of", rel::APPROVED);
            assert!(r.contains(&frozen), "{r}");
        }
        let doc = long_s(&rel::DESIGN_DOC.to_lowercase());
        let r = refusal(&config, &locked_design(), &format!("rm -rf {doc}"));
        assert!(r.contains("v1 is approved and locked"), "{r}");
        let reviews = long_s(rel::REVIEWS);
        let r = refusal(&config, &draft(), &format!("rm -rf {reviews}"));
        let named = format!("\"{}\" holds dfw's gates", rel::REVIEWS);
        assert!(r.contains(&named), "{r}");
        // A user's glob is named as configured.
        const LEGACY: &str = "Legacy";
        let mut config = defaults();
        config["gate"]["immutable"] = json!([rel::all_under(LEGACY)]);
        let r = refusal(
            &config,
            &draft(),
            &format!("rm -rf {}", LEGACY.to_lowercase()),
        );
        assert!(
            r.contains(&format!("\"{LEGACY}\" is part of a frozen")),
            "{r}"
        );
    }

    /// Without a link, the snapshot folder is refused by the glob's folder, as before.
    #[test]
    fn a_shell_command_may_not_remove_the_snapshot_folder() {
        let root = shell_project("shell-snapshot-plain");
        let r = shell(&root, &draft(), &format!("rm -rf {}", rel::APPROVED))
            .unwrap_or_else(|| panic!("allowed"));
        let frozen = format!("\"{}\" is part of a frozen", rel::APPROVED);
        assert!(r.contains(&frozen), "{r}");
    }

    #[test]
    fn shell_writes_the_gate_refuses_are_denied() {
        let root = shell_project(r#"shell-deny"#);
        fs::write(root.join(r#"design/screens/x.html"#), "x").unwrap();
        let s = draft();
        let deny = |cmd: &str| shell(&root, &s, cmd).unwrap_or_else(|| panic!(r#"allowed: {cmd}"#));
        let locked = |cmd: &str| refused_to_shell(&root, &locked_design(), cmd);
        let r = locked(r#"echo x > design/screens/a.html"#);
        assert!(
            r.starts_with(
                r#"dfw gate: the shell command writes "design/screens/a.html" (redirection)."#
            ),
            r#"{r}"#
        );
        assert!(
            r.contains(r#"Design v1 is approved"#) && r.contains(r#"dfw reopen"#),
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
            (
                r#"cd design/screens && touch a.html"#,
                r#"design/screens/a.html"#,
            ),
            (
                r#"sh -c 'printf x >> design/screens/a.html'"#,
                r#"design/screens/a.html"#,
            ),
            (
                r#"x=$(echo y > design/screens/a.html)"#,
                r#"design/screens/a.html"#,
            ),
            (
                r#"timeout 5 tee design/screens/a.html"#,
                r#"design/screens/a.html"#,
            ),
            (
                r#"git --no-pager -C design/screens checkout -- a.html"#,
                r#"design/screens/a.html"#,
            ),
            (
                r#"bash <<'EOF'|echo x > design/screens/a.html|EOF"#
                    .replace('|', "\n")
                    .as_str(),
                r#"design/screens/a.html"#,
            ),
            (r#"rm design/screens/x*"#, r#"design/screens/x.html"#),
            (
                r##"echo y > design/screens/b.html
echo ""##,
                r#"design/screens/b.html"#,
            ),
        ] {
            let r = locked(cmd);
            assert!(
                r.starts_with(&format!(r##"dfw gate: the shell command writes "{path}""##)),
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
            r#"echo x > design"#,
            r#"touch design/approved"#,
            r#"rm design/screens/a.html"#,
            r#"chmod 644 design/screens/a.html"#,
            r#"ln -sfn ../tokens design/screens/t"#,
            r#"chmod 755 /tmp/scratch"#,
            r#"cat <<'EOF' > design/screens/a.html
rm -rf src
EOF"#,
        ] {
            assert_eq!(shell(&root, &s, cmd), None, r#"{cmd}"#);
        }
        let locked = locked_design();
        for cmd in [
            r#"cat design/screens/a.html"#,
            r#"git rm --cached design/screens/a.html"#,
            r#"cp -R design/screens /tmp/x"#,
            r##"OUT=design/screens/a.html; echo x > "$OUT""##,
            r#"echo "x > design/screens/a.html"#,
        ] {
            assert_eq!(shell(&root, &locked, cmd), None, r#"{cmd}"#);
        }
        // App code, before any gate and beside a locked design.
        for cmd in [
            r#"echo x > src/App.tsx"#,
            r#"rm *.log"#,
            r#"chmod +x *.sh"#,
            r#"mkdir -p {src,tests}/utils"#,
            r#"touch {a,b}.ts"#,
            r#"mv ~/Downloads/a.zip ."#,
            r#"cp out.png ./"#,
            r#"cp build.zip ../"#,
            r#"rm src/old.ts"#,
            r#"chmod +x scripts/build.sh"#,
            r#"ln -sfn dist current"#,
            r#"mv -T build dist"#,
        ] {
            for state in [&s, &locked] {
                assert_eq!(shell(&root, state, cmd), None, r#"{cmd}"#);
            }
        }
    }

    #[test]
    fn a_refusal_that_assumed_a_folder_says_so() {
        let root = shell_project(r#"shell-assumed"#);
        let s = locked_design();
        let r = shell(&root, &s, r#"cd /tmp/scratch; ls > DESIGN.md"#).unwrap();
        assert!(
            r.contains(
                r#"Decided under the project root, because the cd before it may not have happened"#
            ),
            r#"{r}"#
        );
        assert!(r.contains(TOOLS), r#"{r}"#);
        let r = shell(&root, &s, r#"pushd src; echo x > ../design/a.html"#).unwrap();
        assert!(
            r.starts_with(r##"dfw gate: the shell command writes "design/a.html""##),
            r#"{r}"#
        );
    }

    #[test]
    fn the_time_for_many_targets_grows_with_their_number() {
        let root = shell_project(r#"shell-many"#);
        // Every candidate folder is in the design, so all 1600 paths are decided and allowed.
        let cds = r#"cd design && "#.to_string()
            + &(0..3).map(|i| format!(r#"cd d{i}; "#)).collect::<String>();
        let files = (0..200)
            .map(|i| format!(r#"f{i}.html"#))
            .collect::<Vec<_>>()
            .join(" ");
        // `touch` writes files; `rm` writes each path's own entry, which is also checked against
        // the protected folders and the project as a whole folder is.
        for program in [r#"touch"#, r#"rm"#] {
            let cmd = format!(r#"{cds}{program} {files}"#);
            let reading = crate::workflow::shell::read(&cmd, HOME);
            assert_eq!(reading.targets[0].dirs.len(), 8);
            assert_eq!(shell(&root, &draft(), &cmd), None, "{program}");
            // Two folders and up to 512 files: all of them within the cap on paths.
            let files = |n: usize| (0..n).map(|i| format!(" f{i}")).collect::<String>();
            assert_linear(
                program,
                512,
                |n| format!("cd design; {program}{}", files(n)),
                |cmd| assert_eq!(shell(&root, &draft(), cmd), None),
            );
        }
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
            r#"touch ~/.config"#,
            r#"chmod 644 ~/notes.txt"#,
        ] {
            assert!(!refused(cmd), "{cmd}");
        }
        // The mode of the global folder, or of a folder that holds it, is its own entry: refused
        // as `chmod -R` of it is (the next hook call could not read the global settings).
        let reason = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, &home_text);
            global_refusal_of(&global, &reading, &ShellPaths::new(&home, &reading))
                .unwrap_or_else(|| panic!("allowed: {cmd}"))
        };
        for cmd in [r#"chmod 000 ~/.config/dfw"#, r#"rm ~/.config/dfw"#] {
            assert!(
                reason(cmd).contains("decides dfw's behaviour for this user"),
                "{cmd}"
            );
        }
        for cmd in [r#"chmod 000 ~/.config"#, r#"chmod 700 ~"#] {
            assert!(reason(cmd).contains("holds dfw's global settings"), "{cmd}");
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
        config[GATE] = json!({ "allow": ["ui/legacy/**"], "designPaths": ["ui/**"] });
        let check = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            shell_refusal(
                &root,
                &locked_design(),
                &config,
                &Protected::default(),
                &reading,
                &paths,
                TOOLS,
            )
        };
        for cmd in [r#"rm -rf ui"#, r#"mv ui /tmp/x"#, r#"git checkout -- ui"#] {
            assert!(check(cmd).is_some(), "{cmd}");
        }
        assert_eq!(check(r#"mkdir -p ui"#), None);
        assert_eq!(check(r#"touch ui/legacy/a.html"#), None);
    }

    /// A recursive copy into a folder writes `<folder>/<name>`, not the folder.
    #[test]
    fn a_recursive_copy_writes_the_named_folder() {
        let root = shell_project("shell-copy-into");
        assert_eq!(
            shell(&root, &locked_design(), r#"cp -r ~/Downloads/icons ."#),
            None
        );
        assert!(
            shell(&root, &locked_design(), r#"cp -R /tmp/x/ ."#).is_some(),
            "contents into the root"
        );
        let r = shell(&root, &locked_design(), r#"echo x > DESIGN.md"#).unwrap();
        assert!(
            r.contains(". Design v1 is approved"),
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
            assert!(shell(&root, &locked_design(), cmd).is_some(), "{cmd}");
        }
        assert_eq!(
            shell(&root, &locked_design(), r#"cp /tmp/x/*.png src/"#),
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
            shell(&root, &locked_design(), r#"rm -rf ../app-old-*"#),
            None
        );
        assert!(shell(&root, &locked_design(), r#"rm -rf .dfw/*"#).is_some());
        assert!(
            shell(&root, &locked_design(), r#"rm -rf *"#).is_some(),
            "design holds the snapshots"
        );
    }

    /// Deciding has a bound too: concrete paths are capped, so the time of a huge command grows
    /// with its length and no faster (`core::growth`).
    #[test]
    fn deciding_huge_commands_is_bounded() {
        let root = shell_project("shell-huge");
        const MB: usize = 1_048_576;
        let dests = (0..60)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let decide = |cmd: &str| {
            let reading = crate::workflow::shell::read(cmd, HOME);
            let paths = ShellPaths::new(&root, &reading);
            let _ = shell_global_refusal(&reading, &paths);
            let _ = shell_refusal(
                &root,
                &locked_design(),
                &defaults(),
                &Protected::default(),
                &reading,
                &paths,
                TOOLS,
            );
            assert!(paths.paths.len() <= MAX_TARGETS);
        };
        let into_many = format!("{{{dests}}}/");
        for (program, part, end) in [
            ("cp", "a ", into_many.as_str()),
            ("rm", "/usr/bin/* ", ""),
            ("cp", "a ", "src/"),
            ("touch", "{a,b}", ""),
        ] {
            let command = |n| format!("{program} {}{end}", part.repeat(n));
            let full = (MB - 300) / part.len(); // 300: room for the start and the end
            assert_linear(&format!("{program} {part}"), full, command, decide);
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
            assert_eq!(shell(&root, &locked_design(), cmd), None, "{cmd}");
        }
        for cmd in [r#"cp /tmp/*.json .dfw/"#, r#"cp {x,.dfw/state.json}"#] {
            assert!(shell(&root, &locked_design(), cmd).is_some(), "{cmd}");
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
            assert_eq!(shell(&root, &locked_design(), cmd), None, "{cmd}");
        }
        assert!(shell(&root, &locked_design(), r#"rm .dfw/[s]tate.json"#).is_some());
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
