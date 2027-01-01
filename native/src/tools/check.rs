//! Orchestrated checks (dfw lint, Impeccable detect, Hallmark sloplint, optional Taste copy-lint)
//! and the report. Severity is normalized to: error (Must fix), warn (Should fix), info (Nice to
//! have).
//!
//! Impeccable (the engine lookup is `review::locate::resolve_engine`, the env filter is in
//! `core::config::load_config`): only a verified engine runs, directly; a tool that did not run is
//! listed as `unverified`.
//!
//! A check result is a JSON object: `{ tool, status, detail?, findings }`.
//
// Split by job: `run` (starting a tool), `report` (the text and the exit code), this file (the tools and the run
// over all of them).

mod approved;
mod decided;
mod report;
mod source_map;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Map, Value};

pub use self::report::{check_exit_code, format_report};
use crate::core::config::{checks_flag, checks_timeout_ms, env_map, key as config_key};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{
    canonicalize, in_design, project_paths, rel, resolve, to_posix, Places, Project,
};
use crate::core::process::{node_executable, plan_for, run_timed, Ran, Spawn};
use crate::core::util::read_json;
use crate::design::compose::{
    build_composed, build_system, components_css_source, load_components, Library,
};
use crate::design::dsaudit::audit_design_system;
use crate::design::manifest::{key as manifest_key, Manifest};

use self::source_map::SourceMap;
use crate::core::level::Level;
use crate::core::level::{finding, result as field};
use crate::core::platform::node_platform;
use crate::design::lint::lint_design;
use crate::design::tokens::relative_path;
use crate::review::locate::{
    impeccable_engine, launcher_command, sloplint_script, taste_copy_lint_script, Engine,
};

/// `UI_EXT`: the files the checks look at.
pub const UI_EXT: [&str; 11] = [
    ".html", ".htm", ".css", ".scss", ".sass", ".less", ".jsx", ".tsx", ".vue", ".svelte", ".astro",
];

/// The tools a check result names; the `tools` option selects the first three external ones by
/// these names too (copy-lint as `taste`).
pub mod tool {
    pub const DFW_LINT: &str = "dfw-lint";
    pub const DS_AUDIT: &str = "dfw-ds-audit";
    pub const APPROVED_DESIGN: &str = "dfw-approved-design";
    pub(crate) use crate::review::locate::IMPECCABLE;
    pub const SLOPLINT: &str = "sloplint";
    pub const TASTE_COPY_LINT: &str = "taste-copy-lint";
}

/// What became of a tool: the `status` of its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ran,
    /// Not run because the configuration selects no files or leaves the tool out.
    Skipped,
    Unavailable,
    NotInstalled,
    Unverifiable,
    Timeout,
    Error,
}

impl Outcome {
    pub const ALL: [Outcome; 7] = [
        Outcome::Ran,
        Outcome::Skipped,
        Outcome::Unavailable,
        Outcome::NotInstalled,
        Outcome::Unverifiable,
        Outcome::Timeout,
        Outcome::Error,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Outcome::Ran => "ran",
            Outcome::Skipped => "skipped",
            Outcome::Unavailable => "unavailable",
            Outcome::NotInstalled => "not-installed",
            Outcome::Unverifiable => "unverifiable",
            Outcome::Timeout => "timeout",
            Outcome::Error => "error",
        }
    }

    /// The outcome a result's `status` names; `None` for a status no tool gives.
    pub fn parse(status: &str) -> Option<Outcome> {
        Outcome::ALL.into_iter().find(|o| o.as_str() == status)
    }

    /// Whether the check looked: only a run and a configured skip did. No wildcard arm, so a new
    /// outcome must say here whether it counts as a pass (`errors.md` E8).
    pub const fn verified(self) -> bool {
        match self {
            Outcome::Ran | Outcome::Skipped => true,
            Outcome::Unavailable
            | Outcome::NotInstalled
            | Outcome::Unverifiable
            | Outcome::Timeout
            | Outcome::Error => false,
        }
    }

    /// Whether a result's `status` is verified; a status no outcome names is not (fail closed).
    pub fn status_verified(status: &str) -> bool {
        Outcome::parse(status).is_some_and(Outcome::verified)
    }
}

/// The [`Outcome`] names, for the results built as JSON. Every one but `ran` and `skipped`
/// means the check did not run, and the report says NOT VERIFIED.
pub mod outcome {
    use super::Outcome;
    pub const RAN: &str = Outcome::Ran.as_str();
    pub const SKIPPED: &str = Outcome::Skipped.as_str();
    pub const UNAVAILABLE: &str = Outcome::Unavailable.as_str();
    pub const NOT_INSTALLED: &str = Outcome::NotInstalled.as_str();
    pub const UNVERIFIABLE: &str = Outcome::Unverifiable.as_str();
    pub const TIMEOUT: &str = Outcome::Timeout.as_str();
    pub const ERROR: &str = Outcome::Error.as_str();
}

/// The keys of the external tools' JSON output that are read. Hallmark's sloplint gives
/// `{ findings: [{ grade, gate, file, line, evidence, fix }] }`, Impeccable's detect
/// `[{ antipattern, name, description, severity, advisory, snippet, file, line }]`, Taste's
/// copy-lint `{ files: [{ findings: [{ id, sev, msg, fix }] }] }`.
mod output {
    /// The file a finding is in (sloplint, Impeccable).
    pub const FILE: &str = "file";
    /// Its line (sloplint, Impeccable).
    pub const LINE: &str = "line";
    /// How to fix it (sloplint, copy-lint).
    pub const FIX: &str = "fix";
    /// Sloplint: `FAIL`, `REFLEX` or `WARN`.
    pub const GRADE: &str = "grade";
    /// Sloplint: the number of the Hallmark gate that failed.
    pub const GATE: &str = "gate";
    /// Sloplint: what was found.
    pub const EVIDENCE: &str = "evidence";
    /// Impeccable: the id of the anti-pattern.
    pub const ANTIPATTERN: &str = "antipattern";
    /// Impeccable: the anti-pattern's display name.
    pub const NAME: &str = "name";
    pub const DESCRIPTION: &str = "description";
    /// Impeccable: `error`, `critical`, `warn`, `info` or `advisory`.
    pub const SEVERITY: &str = "severity";
    /// Impeccable: a finding that only advises.
    pub const ADVISORY: &str = "advisory";
    /// Impeccable: the code it was found in.
    pub const SNIPPET: &str = "snippet";
    /// Copy-lint: one report per file, in the order the files were given.
    pub const FILES: &str = "files";
    /// Copy-lint: the id of the rule.
    pub const ID: &str = "id";
    /// Copy-lint: `FAIL`, `WARN` or `INFO`.
    pub const SEV: &str = "sev";
    /// Copy-lint: the message.
    pub const MSG: &str = "msg";
}

/// `path.extname`: from the last dot of the last segment, unless the name starts with it.
pub fn extname(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 && name != ".." => &name[i..],
        _ => "",
    }
}

fn is_url(target: &str) -> bool {
    target.starts_with("http:") || target.starts_with("https:")
}

/// `{ tool, status, detail, findings }`; `detail` is left out when there is none.
fn result(tool: &str, status: &str, detail: Option<String>, findings: Vec<Value>) -> Value {
    let mut map = Map::new();
    map.insert(field::TOOL.into(), json!(tool));
    map.insert(field::STATUS.into(), json!(status));
    if let Some(detail) = detail {
        map.insert(field::DETAIL.into(), json!(detail));
    }
    map.insert(field::FINDINGS.into(), Value::Array(findings));
    Value::Object(map)
}

/// Where the external tools are. The checks ask only for the tool they are about to run;
/// tests inject stand-ins so the real engine and scripts never start.
pub struct Lookup<'a> {
    pub engine: &'a dyn Fn() -> Result<Option<Engine>, DfwError>,
    pub sloplint: &'a dyn Fn() -> Result<Option<PathBuf>, DfwError>,
    pub taste: &'a dyn Fn() -> Result<Option<PathBuf>, DfwError>,
    /// The Node.js that runs the two scripts.
    pub node: &'a dyn Fn() -> Option<String>,
}

impl Lookup<'static> {
    /// The tools of the installed plugins.
    pub fn installed() -> Self {
        Lookup {
            engine: &impeccable_engine,
            sloplint: &sloplint_script,
            taste: &taste_copy_lint_script,
            node: &installed_node,
        }
    }
}

/// The Node.js on PATH (its absolute path), as the scripts' runner.
fn installed_node() -> Option<String> {
    node_executable().map(|p| p.display().to_string())
}

/// The JSON that starts at the first `[` or `{` of a tool's output.
fn parse_json_loose(s: &str) -> Option<Value> {
    let start = s.find(['[', '{'])?;
    serde_json::from_str(&s[start..]).ok()
}

/// `(r.stderr || r.stdout).slice(0, 400)`.
fn error_detail(ran: &Ran) -> String {
    let text = if ran.stderr.is_empty() {
        &ran.stdout
    } else {
        &ran.stderr
    };
    js::slice16(text, 0, 400).to_string()
}

/// A tool's file, project-relative.
fn finding_file(root: &Path, file: Option<&Value>) -> String {
    let file = file
        .filter(|f| js::truthy(f))
        .map(|f| js::to_string(Some(f)))
        .unwrap_or_default();
    to_posix(&relative_path(root, &resolve(root.join(file))))
}

/// `f.line || 1`.
fn finding_line(finding: &Value) -> Value {
    finding
        .get(output::LINE)
        .filter(|l| js::truthy(l))
        .cloned()
        .unwrap_or_else(|| json!(1))
}

/// `${value}${fix ? ` | fix: ${fix}` : ''}`.
fn with_fix(text: String, finding: &Value) -> String {
    match finding.get(output::FIX).filter(|f| js::truthy(f)) {
        Some(fix) => format!("{text} | fix: {}", js::to_string(Some(fix))),
        None => text,
    }
}

fn has_suffix(target: &str, suffixes: &[&str]) -> bool {
    suffixes.iter().any(|s| target.ends_with(s))
}

/// The options every external tool runs with.
#[derive(Clone, Copy)]
pub struct ToolRun<'a> {
    /// `config.env`: variables for the tool, on top of this process's environment.
    pub env: &'a [(String, String)],
    pub timeout_ms: u64,
}

/// Hallmark leads marketing pages only.
fn sloplint_scope(root: &Project) -> Result<&'static str, DfwError> {
    let manifest = read_json(&project_paths(root).manifest, Some(json!({})))?;
    if manifest.is_null() {
        // A design.json that holds `null` ends the run, with what to fix.
        return Err(DfwError::new(
            format!("{} holds null, not the design manifest (a JSON object). Restore it from version control, or fix it by hand, and run the command again.", root.design(in_design::MANIFEST)),
        ));
    }
    Ok(
        if manifest.get(manifest_key::SURFACE).and_then(Value::as_str) == Some("marketing") {
            "page"
        } else {
            "app"
        },
    )
}

/// Run Hallmark's sloplint, a script that needs Node.js.
pub fn run_sloplint(
    root: &Project,
    targets: &[String],
    opts: ToolRun,
    lookup: &Lookup,
) -> Result<Value, DfwError> {
    const TOOL: &str = tool::SLOPLINT;
    let Some(script) = (lookup.sloplint)()? else {
        return Ok(result(TOOL, outcome::UNAVAILABLE, None, Vec::new()));
    };
    // It reads files, not URLs.
    let files: Vec<&String> = targets
        .iter()
        .filter(|t| {
            !is_url(t)
                && has_suffix(
                    t,
                    &[".html", ".css", ".jsx", ".tsx", ".vue", ".svelte", ".astro"],
                )
        })
        .collect();
    if files.is_empty() {
        return Ok(result(TOOL, outcome::SKIPPED, None, Vec::new()));
    }
    let scope = sloplint_scope(root)?;
    let Some(node) = (lookup.node)() else {
        return Ok(result(
            TOOL,
            outcome::UNAVAILABLE,
            Some("needs Node.js on PATH".into()),
            Vec::new(),
        ));
    };
    let mut args = vec![script.to_string_lossy().into_owned()];
    args.extend(files.iter().map(|f| f.to_string()));
    args.extend(["--json", "--scope", scope].map(String::from));
    let ran = run(
        &plan_for(&node, args, cfg!(windows)),
        Some(root),
        opts.env,
        opts.timeout_ms,
    );
    if ran.timed_out {
        return Ok(result(TOOL, outcome::TIMEOUT, None, Vec::new()));
    }
    let Some(data) = parse_json_loose(&ran.stdout) else {
        return Ok(result(
            TOOL,
            outcome::ERROR,
            Some(error_detail(&ran)),
            Vec::new(),
        ));
    };
    // Hallmark leads marketing pages only. On product UI its Floor is a strong recommendation
    // (precedence level 5), so FAILs do not block approval there.
    let grade = |f: &Value| match f.get(output::GRADE).and_then(Value::as_str) {
        Some("FAIL") => Some(
            if scope == "page" {
                Level::Error
            } else {
                Level::Warn
            }
            .as_str(),
        ),
        Some("REFLEX" | "WARN") => Some(Level::Warn.as_str()),
        _ => None,
    };
    let findings = data
        .get(field::FINDINGS)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            // Gate 20 is Hallmark's own stamp requirement; it only applies to pages Hallmark built.
            let gate = js::to_string(f.get(output::GATE));
            let level = grade(f).filter(|_| gate != "20")?;
            Some(json!({
                (finding::LEVEL): level,
                (finding::RULE): format!("hallmark-{gate}"),
                (finding::FILE): finding_file(root, f.get(output::FILE)),
                (finding::LINE): finding_line(f),
                (finding::MESSAGE): with_fix(js::to_string(f.get(output::EVIDENCE)), f),
                (finding::SOURCE): tool::SLOPLINT,
            }))
        })
        .collect();
    Ok(result(TOOL, outcome::RAN, None, findings))
}

/// Run the Impeccable engine. Never downloads (a hook would time out) and never runs an engine that
/// failed the checksum.
pub fn run_impeccable(
    root: &Path,
    targets: &[String],
    opts: ToolRun,
    engine: Option<&Engine>,
) -> Value {
    const TOOL: &str = tool::IMPECCABLE;
    let Some(engine) = engine else {
        return result(TOOL, outcome::UNAVAILABLE, None, Vec::new());
    };
    let Some(cmd) = engine.cmd.as_ref().filter(|_| engine.ready) else {
        return result(
            TOOL,
            outcome::NOT_INSTALLED,
            engine.detail.clone(),
            Vec::new(),
        );
    };
    let files: Vec<&String> = targets
        .iter()
        .filter(|t| UI_EXT.contains(&extname(t)) || is_url(t))
        .collect();
    if files.is_empty() {
        return result(TOOL, outcome::SKIPPED, None, Vec::new());
    }
    let mut args: Vec<String> = ["detect", "--json"].map(String::from).to_vec();
    args.extend(files.iter().map(|f| f.to_string()));
    let env: Vec<(String, String)> = opts.env.iter().chain(&engine.env).cloned().collect();
    let ran = run(
        &Spawn::direct(cmd.to_string_lossy(), args),
        Some(root),
        &env,
        opts.timeout_ms,
    );
    if ran.timed_out {
        return result(TOOL, outcome::TIMEOUT, None, Vec::new());
    }
    let Some(Value::Array(data)) = parse_json_loose(&ran.stdout) else {
        return result(TOOL, outcome::ERROR, Some(error_detail(&ran)), Vec::new());
    };
    let findings = data
        .iter()
        .map(|f| {
            let severity = match f.get(output::SEVERITY).and_then(Value::as_str) {
                Some("error" | "critical") => Level::Error.as_str(),
                Some("info" | "advisory") => Level::Info.as_str(),
                _ => Level::Warn.as_str(),
            };
            let level = if f.get(output::ADVISORY).is_some_and(js::truthy) {
                Level::Info.as_str()
            } else {
                severity
            };
            let snippet = f
                .get(output::SNIPPET)
                .filter(|s| js::truthy(s))
                .map(|s| format!(" [{}]", js::slice16(&js::to_string(Some(s)), 0, 80)))
                .unwrap_or_default();
            json!({
                (finding::LEVEL): level,
                (finding::RULE): format!("impeccable-{}", js::to_string(f.get(output::ANTIPATTERN))),
                (finding::FILE): finding_file(root, f.get(output::FILE)),
                (finding::LINE): finding_line(f),
                (finding::MESSAGE): format!("{}: {}{snippet}", js::to_string(f.get(output::NAME)), js::to_string(f.get(output::DESCRIPTION))),
                (finding::SOURCE): tool::IMPECCABLE,
            })
        })
        .collect();
    result(TOOL, outcome::RAN, None, findings)
}

/// Variables for a tool, on top of this process's environment.
pub type Env = [(String, String)];

/// A check tool run with its timeout in milliseconds (`checks.timeout`).
fn run(command: &Spawn, cwd: Option<&Path>, env: &Env, timeout_ms: u64) -> Ran {
    run_timed(command, cwd, env, Duration::from_millis(timeout_ms))
}

/// What starting the upstream launcher gave (`dfw check --setup`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Launched {
    pub stderr: String,
    /// Why it did not start.
    pub error: Option<String>,
}

/// The result of [`setup_engine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub ok: bool,
    pub text: String,
}

/// Start the launcher for [`setup_engine`]: up to three minutes, for the download.
pub fn launch(command: &Spawn, env: &Env) -> Launched {
    let ran = run(command, None, env, 180_000);
    Launched {
        stderr: ran.stderr,
        error: ran.error,
    }
}

/// "dfw check --setup": let the upstream launcher download the engine, then accept it only when dfw
/// verifies it too. The launcher is not started when it would run a binary dfw cannot verify.
pub fn setup_engine(
    env: &[(String, String)],
    target: &str,
    resolve: &dyn Fn() -> Result<Option<Engine>, DfwError>,
    launch: &dyn Fn(&Spawn, &Env) -> Launched,
) -> Result<Setup, DfwError> {
    let ready = || Setup {
        ok: true,
        text: "Impeccable engine ready.".into(),
    };
    let Some(engine) = resolve()? else {
        return Ok(Setup {
            ok: false,
            text: "Impeccable plugin not found.".into(),
        });
    };
    if engine.ready {
        return Ok(ready());
    }
    if let Some(first) = engine.unverified.first() {
        return Ok(Setup { ok: false, text: format!("Impeccable setup stopped: the launcher would run an engine dfw cannot verify ({}). Remove it or unset IMPECCABLE_BIN, or allow it: dfw config set impeccable.allowUnverifiedEngine true --global", first.display()) });
    }
    // No engine build runs here (Linux without glibc): the launcher would download one anyway.
    if engine.no_download {
        return Ok(Setup {
            ok: false,
            text: format!(
                "Impeccable setup skipped: {}",
                engine.detail.unwrap_or_default()
            ),
        });
    }
    let args: Vec<String> = ["detect", "--json", target].map(String::from).to_vec();
    let command = launcher_command(&engine.launcher.to_string_lossy(), &args, node_platform());
    let launched = launch(&command, env);
    let after = resolve()?;
    if after.as_ref().is_some_and(|e| e.ready) {
        return Ok(ready());
    }
    let why = [
        Some(launched.stderr),
        launched.error,
        after.and_then(|e| e.detail),
    ]
    .into_iter()
    .flatten()
    .find(|text| !text.is_empty())
    .unwrap_or_default();
    Ok(Setup {
        ok: false,
        text: format!("Impeccable setup failed: {}", js::slice16(&why, 0, 500)),
    })
}

/// Run Taste's copy-lint, a script that needs Node.js.
pub fn run_taste_copy_lint(
    root: &Path,
    targets: &[String],
    opts: ToolRun,
    lookup: &Lookup,
) -> Result<Value, DfwError> {
    const TOOL: &str = tool::TASTE_COPY_LINT;
    let Some(script) = (lookup.taste)()? else {
        return Ok(result(TOOL, outcome::UNAVAILABLE, None, Vec::new()));
    };
    let files: Vec<&String> = targets
        .iter()
        .filter(|t| has_suffix(t, &[".html", ".md", ".txt"]))
        .collect();
    if files.is_empty() {
        return Ok(result(TOOL, outcome::SKIPPED, None, Vec::new()));
    }
    let Some(node) = (lookup.node)() else {
        return Ok(result(
            TOOL,
            outcome::UNAVAILABLE,
            Some("needs Node.js on PATH".into()),
            Vec::new(),
        ));
    };
    let mut args = vec![script.to_string_lossy().into_owned()];
    args.extend(files.iter().map(|f| f.to_string()));
    args.push("--json".into());
    let ran = run(
        &plan_for(&node, args, cfg!(windows)),
        Some(root),
        opts.env,
        opts.timeout_ms,
    );
    let Some(data) = parse_json_loose(&ran.stdout) else {
        return Ok(result(
            TOOL,
            outcome::ERROR,
            Some(error_detail(&ran)),
            Vec::new(),
        ));
    };
    let mut findings = Vec::new();
    let reports = data.get(output::FILES).and_then(Value::as_array);
    for (i, report) in reports
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let list = report.get(field::FINDINGS).and_then(Value::as_array);
        for f in list.map(Vec::as_slice).unwrap_or_default() {
            let sev = f.get(output::SEV).and_then(Value::as_str);
            if sev == Some("INFO") {
                continue;
            }
            let text = f
                .get(output::MSG)
                .filter(|m| js::truthy(m))
                .or(f.get(output::ID));
            findings.push(json!({
                // Reference-mode skill: never a hard blocker.
                (finding::LEVEL): if sev == Some("FAIL") { Level::Warn } else { Level::Info }.as_str(),
                (finding::RULE): format!("taste-{}", js::to_string(f.get(output::ID))),
                (finding::FILE): files.get(i).map(|f| f.as_str()).unwrap_or_default(),
                (finding::LINE): 1,
                (finding::MESSAGE): with_fix(js::to_string(text), f),
                (finding::SOURCE): tool::TASTE_COPY_LINT,
            }));
        }
    }
    Ok(result(TOOL, outcome::RAN, None, findings))
}

// ---------------------------------------------------------------- all checks

/// Options of [`run_checks`].
#[derive(Clone, Copy, Default)]
pub struct CheckOptions<'a> {
    /// Budget of each external tool; `checks.timeoutMs`, then 8 s, when `None`.
    pub timeout_ms: Option<u64>,
    /// Only these tools (`dfw`, `impeccable`, `sloplint`, `taste`); every tool when `None`.
    pub tools: Option<&'a [&'a str]>,
}

/// The targets that are files or folders nobody finds, as they were typed.
pub fn missing_files<'a>(root: &Path, targets: &'a [String]) -> Vec<&'a str> {
    let missing = |t: &&String| !is_url(t) && !root.join(project_rel(root, t)).exists();
    targets.iter().filter(missing).map(String::as_str).collect()
}

/// A target typed as `./design/x.html`, an absolute path or relative to the current directory, made
/// project-relative.
fn project_rel(root: &Path, target: &str) -> String {
    let abs = if Path::new(target).is_absolute() {
        PathBuf::from(target)
    } else {
        let from_cwd = resolve(target);
        if from_cwd.exists() {
            from_cwd
        } else {
            resolve(root.join(target))
        }
    };
    let mut rel = relative_path(root, &abs);
    if rel.starts_with("..") {
        // The same file reached through a symlinked directory (/tmp vs /private/tmp).
        if let (Ok(real_root), Ok(real_abs)) = (canonicalize(root), canonicalize(&abs)) {
            rel = relative_path(&real_root, &real_abs);
        }
    }
    to_posix(&rel)
}

/// Every UI file under design/, without the approved snapshots, the handoff and the component
/// masters.
fn list_design_ui(root: &Project) -> Result<Vec<String>, DfwError> {
    fn walk(places: &Places, abs: &Path, dir: &str, out: &mut Vec<String>) -> Result<(), DfwError> {
        // Sorted by bytes, so the order never depends on the system.
        let mut entries: Vec<(String, bool)> = Vec::new();
        for entry in fs::read_dir(abs)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            entries.push((name, entry.file_type()?.is_dir()));
        }
        entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        for (name, is_dir) in entries {
            let r = rel::join(dir, &name);
            if is_dir {
                if !places.is(in_design::COMPONENTS, &r) && places.is_content_or_elsewhere(&r) {
                    walk(places, &abs.join(&name), &r, out)?;
                }
            } else if UI_EXT.contains(&extname(&name)) {
                out.push(r);
            }
        }
        Ok(())
    }
    let dir = project_paths(root).design;
    let mut out = Vec::new();
    if dir.exists() {
        walk(&root.places, &dir, root.places.folder(), &mut out)?;
    }
    Ok(out)
}

/// A composed copy handed to the tools: the copy (`.dfw/build/...`), the design file it was
/// made from and where its lines come from.
struct Copy {
    out: String,
    source: String,
    map: SourceMap,
}

/// The composed copies of a run.
type Composed = Vec<Copy>;

/// The files to hand to the external tools, and which of them are composed copies. A
/// stylesheet that a composed copy inlines is analysed there, with the tokens and the page
/// around it, so it is not handed over alone as well: a lone `components.css` has no tokens to
/// resolve and no `html` or `body` rule, and every finding in it would come twice. The shared
/// head part (`design/system/head.html`) is never handed over from the whole design either.
fn tool_targets(
    root: &Project,
    external: Vec<String>,
) -> Result<(Vec<String>, Composed), DfwError> {
    let mut expanded = Vec::new();
    for t in external {
        if t == root.places.folder() {
            // A design.json that is not JSON is dfw lint's finding.
            let manifest =
                read_json(&project_paths(root).manifest, Some(Value::Null)).unwrap_or_default();
            let aside = Manifest(&manifest)
                .set_aside_files()
                .into_iter()
                .map(|f| root.design(f))
                .collect::<Vec<_>>();
            // The shared head part is no page: every composed screen holds it.
            let ui = list_design_ui(root)?
                .into_iter()
                .filter(|f| f != &root.design(in_design::HEAD) && !aside.contains(f));
            expanded.extend(ui);
        } else {
            expanded.push(t);
        }
    }
    expanded.retain(|t| !root.places.under(in_design::COMPONENTS, t));
    let mut composed = Composed::new();
    let mut targets = Vec::new();
    for t in expanded {
        if is_url(&t) || !t.ends_with(".html") {
            targets.push(t);
            continue;
        }
        let built = build_composed(root, std::slice::from_ref(&t))?;
        match built.first().filter(|b| b.composed) {
            Some(b) => {
                let out = to_posix(&relative_path(root, &b.out));
                let map = SourceMap::new(
                    root,
                    &t,
                    &js::read_text(&b.out)?,
                    &js::read_text(&root.join(&t))?,
                );
                let copy = Copy {
                    out: out.clone(),
                    source: t,
                    map,
                };
                match composed.iter_mut().find(|c| c.out == out) {
                    Some(slot) => *slot = copy,
                    None => composed.push(copy),
                }
                targets.push(out);
            }
            None => targets.push(t),
        }
    }
    let inlined: Vec<String> = composed
        .iter()
        .flat_map(|c| c.map.inlined_files(&root.places))
        .collect();
    targets.retain(|t| !inlined.contains(t));
    Ok((targets, composed))
}

/// Point the findings a tool reported on a composed copy at the file and line they come from
/// (the design file, a stylesheet it inlined, the master a line of `components.css` was copied
/// from), then drop the findings that are now the same: a stylesheet inlined in every screen is
/// reported once.
fn remap(
    root: &Project,
    mut res: Value,
    composed: &[Copy],
    lib: &Library,
) -> Result<Value, DfwError> {
    let copy_of = |key: &str| composed.iter().find(|c| c.out == key);
    let list = res.get_mut(field::FINDINGS).and_then(Value::as_array_mut);
    let Some(list) = list else { return Ok(res) };
    for f in list.iter_mut() {
        let k = to_posix(
            &f.get(finding::FILE)
                .filter(|v| js::truthy(v))
                .map(|v| js::to_string(Some(v)))
                .unwrap_or_default(),
        );
        // `k.replace(/^.*?(\.dfw\/build\/)/, '$1')`: an absolute path of a composed copy.
        let tail = k
            .find(&format!("{}/", rel::BUILD))
            .filter(|i| !k[..*i].contains(['\n', '\r', '\u{2028}', '\u{2029}']));
        let line = f.get(finding::LINE).and_then(Value::as_u64);
        let (file, at) = match copy_of(&k).or_else(|| tail.and_then(|i| copy_of(&k[i..]))) {
            Some(copy) => match line.map(|l| copy.map.locate(l as usize)) {
                Some((css, at)) => (css.unwrap_or(&copy.source).to_string(), Some(at)),
                None => (copy.source.clone(), None),
            },
            None => (k, line.map(|l| l as usize)),
        };
        let master = match at.filter(|_| file == root.design(in_design::COMPONENTS_CSS)) {
            Some(at) => components_css_source(root, lib, at)?,
            None => None,
        };
        let (file, at) = master.map_or((file, at), |(m, l)| (m, Some(l)));
        if let Value::Object(map) = f {
            map.insert(finding::FILE.into(), json!(file));
            if let Some(at) = at {
                map.insert(finding::LINE.into(), json!(at));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    list.retain(|f| {
        let id = [
            finding::RULE,
            finding::FILE,
            finding::LINE,
            finding::MESSAGE,
        ]
        .map(|k| js::to_string(f.get(k)))
        .join("\n");
        let new = !seen.contains(&id);
        seen.push(id);
        new
    });
    merge_page_findings(list, composed);
    Ok(res)
}

/// Screens a merged finding names before it says how many more.
const MERGED_NAMED: usize = 3;

/// A finding about a whole page (line 1) that more than one composed screen gives in the same words
/// comes from what they share (tokens, the head, `base.css`): keep the first and say which
/// other screens gave it.
fn merge_page_findings(list: &mut Vec<Value>, composed: &[Copy]) {
    let page_level = |f: &Value| {
        f.get(finding::LINE).and_then(Value::as_u64) == Some(1)
            && composed
                .iter()
                .any(|c| f.get(finding::FILE).and_then(Value::as_str) == Some(&c.source))
    };
    let key = |f: &Value| [finding::RULE, finding::MESSAGE].map(|k| js::to_string(f.get(k)));
    let mut others: Vec<([String; 2], Vec<String>)> = Vec::new();
    let mut keep = Vec::with_capacity(list.len());
    for f in list.drain(..) {
        if !page_level(&f) {
            keep.push(f);
            continue;
        }
        let k = key(&f);
        match others.iter_mut().find(|(seen, _)| *seen == k) {
            Some((_, files)) => files.push(js::to_string(f.get(finding::FILE))),
            None => {
                others.push((k, Vec::new()));
                keep.push(f);
            }
        }
    }
    for f in keep.iter_mut().filter(|f| page_level(f)) {
        let k = key(f);
        let Some((_, files)) = others.iter().find(|(seen, _)| *seen == k) else {
            continue;
        };
        if files.is_empty() {
            continue;
        }
        let mut named = files
            .iter()
            .take(MERGED_NAMED)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        if files.len() > MERGED_NAMED {
            named.push_str(", …");
        }
        let text = format!("{} (also on {} more screen(s): {named})", k[1], files.len());
        if let Value::Object(map) = f {
            map.insert(finding::MESSAGE.into(), json!(text));
        }
    }
    *list = keep;
}

/// Run the configured checks with the installed tools.
pub fn run_checks(
    root: &Project,
    targets: Option<&[String]>,
    config: &Value,
    opts: CheckOptions,
) -> Result<Vec<Value>, DfwError> {
    run_checks_with(root, targets, config, opts, &Lookup::installed())
}

/// Run all enabled checks on `targets` (project-relative paths or URLs). When `targets` is
/// `None`, checks the whole design workspace.
pub fn run_checks_with(
    root: &Project,
    targets: Option<&[String]>,
    config: &Value,
    opts: CheckOptions,
    lookup: &Lookup,
) -> Result<Vec<Value>, DfwError> {
    let p = project_paths(root);
    // The `checks` settings are read typed: a wrong type stops the run with the key and the
    // file, never a value coerced by JavaScript truthiness (`errors.md` E7).
    let setting = |name: &str, default: bool| checks_flag(config, Some(root), name, default);
    let env = env_map(config);
    let budget = match opts.timeout_ms.filter(|n| *n > 0) {
        Some(n) => n,
        None => checks_timeout_ms(config, Some(root))?,
    };
    // Targets may be typed as ./design/x.html, an absolute path or relative to the current
    // directory: make them project-relative.
    let targets: Option<Vec<String>> = targets.map(|list| {
        list.iter()
            .map(|t| {
                if is_url(t) {
                    t.clone()
                } else {
                    project_rel(root, t)
                }
            })
            .collect()
    });
    let design_targets: Vec<String> = match &targets {
        Some(list) => list.iter().filter(|t| !is_url(t)).cloned().collect(),
        None if p.design.exists() => vec![root.places.folder().to_string()],
        None => Vec::new(),
    };
    let mut results = Vec::new();
    let want = |name: &str| opts.tools.is_none_or(|tools| tools.contains(&name));

    if want("dfw") {
        let lint_targets: Option<Vec<String>> = targets.as_ref().map(|_| {
            design_targets
                .iter()
                .filter(|t| root.places.under_folder(t))
                .cloned()
                .collect()
        });
        let findings = match &lint_targets {
            Some(list) if list.is_empty() => Vec::new(),
            other => lint_design(root, other.as_deref())?,
        };
        results.push(result(tool::DFW_LINT, outcome::RAN, None, findings));
        // The whole design, not the files of one edit: every file is hashed.
        if targets.is_none() {
            if let Some(findings) = approved::changed_since_approval(root)? {
                results.push(result(tool::APPROVED_DESIGN, outcome::RAN, None, findings));
            }
        }
        let system_touched = lint_targets.as_ref().is_none_or(|list| {
            list.iter().any(|t| {
                root.places.under(in_design::TOKENS, t) || root.places.under(in_design::SYSTEM, t)
            })
        });
        if system_touched {
            results.push(result(
                tool::DS_AUDIT,
                outcome::RAN,
                None,
                audit_design_system(root)?,
            ));
        }
    }
    if ![tool::IMPECCABLE, tool::SLOPLINT, "taste"]
        .iter()
        .any(|t| want(t))
    {
        return Ok(results);
    }
    // External tools read plain HTML: give them composed copies (components and icons expanded)
    // and map findings back to the source files.
    build_system(root)?;
    let external = targets.unwrap_or(design_targets);
    let (tool_targets, composed) = tool_targets(root, external)?;
    let lib = load_components(root)?;
    let remap = |res: Value| remap(root, res, &composed, &lib);
    let run_opts = ToolRun {
        env: &env,
        timeout_ms: budget,
    };
    if want(tool::IMPECCABLE) && setting(config_key::IMPECCABLE, true)? {
        let engine = (lookup.engine)()?;
        let found = remap(run_impeccable(
            root,
            &tool_targets,
            run_opts,
            engine.as_ref(),
        ))?;
        results.push(decided::honour_approved_canvas(root, found)?);
    }
    if want(tool::SLOPLINT) && setting(config_key::SLOPLINT, true)? {
        results.push(remap(run_sloplint(root, &tool_targets, run_opts, lookup)?)?);
    }
    if want("taste") && setting(config_key::TASTE_COPY_LINT, false)? {
        results.push(remap(run_taste_copy_lint(
            root,
            &tool_targets,
            run_opts,
            lookup,
        )?)?);
    }
    Ok(results)
}

#[cfg(test)]
mod tests;
