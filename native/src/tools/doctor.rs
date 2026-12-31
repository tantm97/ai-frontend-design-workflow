//! The checks of `dfw doctor`: the environment, the installed plugins and tools, the project's
//! approved design and the hosts. The command handler in `cli/tools.rs` prints them; this module
//! only finds them out, in report order.

use std::env;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::browser::a11y::{axe_status, AxeStatus, AXE_VERSION};
use crate::browser::launch::{browser_status, BrowserStatus};
use crate::core::copilot;
use crate::core::error::DfwError;
use crate::core::host::{self, Host, Status, HOSTS};
use crate::core::js;
use crate::core::marketplace::{
    claude_installs, claude_state, installed_plugins_file, managed_files, own_marketplaces, Listed,
    Owner, Reach, State, Why, PLUGIN,
};
use crate::core::paths::{claude_dir, global_dir, Project};
use crate::core::platform::{unreleased, PROGRAM_VERSION};
use crate::core::process::{find_executable, plan_for, run_timed};
use crate::core::util::{read_json, MARKETPLACE_NAME};
use crate::review::locate::{
    impeccable_engine, plugin_root_of, sloplint_script, taste_copy_lint_script,
};
use crate::tools::install::copilot_plugin_state;
use crate::tools::mcp_install::mcp_installed;
use crate::workflow::committed::History;
use crate::workflow::lock::approved_differences;
use crate::workflow::places::documents_read_first;
use crate::workflow::state::{field, load_state};

/// One line of the report: what was checked, whether it is fine, and what was found.
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// The vendored design skills whose plugins the report looks for.
const DESIGN_PLUGINS: [&str; 7] = [
    "frontend-design",
    "ux-research",
    "ui-ux-pro-max",
    "impeccable",
    "emil-design-eng",
    "hallmark",
    "taste-reference",
];

/// Upstream plugin names that also exist in dfw-marketplace: installed from elsewhere, they load twice.
const UPSTREAM_PLUGINS: [&str; 8] = [
    "frontend-design",
    "impeccable",
    "ui-ux-pro-max",
    "hallmark",
    "taste-skill",
    "taste",
    "emil-design-eng",
    "example-skills",
];

/// The checks, in the order the report prints them.
#[derive(Default)]
struct Report {
    checks: Vec<Check>,
}

impl Report {
    fn add(&mut self, name: &str, ok: bool, detail: &str) {
        self.checks.push(Check {
            name: name.to_string(),
            ok,
            detail: detail.to_string(),
        });
    }
}

/// Every check of `dfw doctor` for the project at `root`, in report order. The hosts are asked about a
/// session in the current folder: they read the settings of the folder a session starts in, which
/// may be one below `root`.
///
/// # Errors
/// When a plugin lookup, the installed plugins file, the state or a design file cannot be read.
pub fn doctor_checks(root: &Project) -> Result<Vec<Check>, DfwError> {
    let mut report = Report::default();
    check_runtime(&mut report);
    check_programs(&mut report);
    let session = env::current_dir()?;
    let home = claude_dir();
    let claude = claude_state(&home, &session, &managed_files(&home), claude_list);
    check_plugins(&mut report, &claude)?;
    check_engines(&mut report)?;
    check_browser_tools(&mut report);
    check_duplicate_installs(&mut report, &claude, &session);
    check_project(&mut report, root)?;
    for host in HOSTS.iter().filter(|h| h.status != Status::Internal) {
        check_host(&mut report, host, &claude, &session);
    }
    report.add(
        "global config dir",
        true,
        &global_dir().display().to_string(),
    );
    check_path_dfw(&mut report, root);
    Ok(report.checks)
}

/// Whether it ran and succeeded, and what it printed. The program is looked up on PATH, never in
/// the current folder (`claude.bat` in a cloned repository must not run on `dfw doctor`), and gets
/// 15 seconds.
fn version_of(bin: &str) -> (bool, String, String) {
    let Some(exe) = find_executable(bin) else {
        return (false, String::new(), String::new());
    };
    let plan = plan_for(
        &exe.display().to_string(),
        vec!["--version".into()],
        cfg!(windows),
    );
    let ran = run_timed(&plan, None, &[], Duration::from_secs(15));
    (ran.status == Some(0), ran.stdout, ran.stderr)
}

/// What Claude Code says of its plugins for a session in the current folder. The command starts no
/// session, writes nothing in a home that has been used, and takes about half a second.
fn claude_list() -> Listed {
    let exe = find_executable("claude").ok_or("was not run: no claude on PATH")?;
    let args = ["plugin", "list", "--json"].map(String::from).to_vec();
    let plan = plan_for(&exe.display().to_string(), args, cfg!(windows));
    let ran = run_timed(&plan, None, &[], Duration::from_secs(15));
    if ran.timed_out {
        return Err("gave no answer in 15 s".into());
    }
    if ran.status != Some(0) {
        return Err("failed".into());
    }
    match serde_json::from_str(ran.stdout.trim()) {
        Ok(Value::Array(rows)) => Ok(rows),
        _ => Err("did not answer with a list".into()),
    }
}

/// The keys of Claude Code's `installed_plugins.json`.
mod installed {
    /// The installed plugins, by id (`<plugin>@<marketplace>`).
    pub const PLUGINS: &str = "plugins";
}

/// ` (from <marketplace>)`, only for another marketplace than dfw's own.
fn from_other(market: &str) -> String {
    if market == MARKETPLACE_NAME {
        String::new()
    } else {
        format!(" (from {market})")
    }
}

/// The `dfw` on PATH, only when a command typed in a shell runs another version than the hooks.
fn check_path_dfw(report: &mut Report, root: &Path) {
    use crate::tools::path_dfw::{hooks_of, on_path, relative_first, Hooks, PathDfw, LABEL};
    let plugins = hooks_of(root);
    if plugins.is_empty() {
        return;
    }
    if let Some(line) = plugins.iter().find_map(Hooks::behind) {
        report.add("dfw plugin", false, &line);
    }
    if let Some(line) = relative_first() {
        report.add(LABEL, false, &line);
        return;
    }
    let Some(found) = on_path().map(PathDfw::ask) else {
        return;
    };
    let differs = |hooks: &Hooks| found.differs_from(&hooks.version, || hooks.update());
    if let Some(line) = plugins.iter().find_map(differs) {
        report.add(LABEL, false, &line);
    }
}

/// The running binary: its version and where it is.
fn check_runtime(report: &mut Report) {
    let exe = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let note = unreleased().map_or(String::new(), |note| format!("; {note}"));
    report.add(
        "dfw runtime",
        true,
        &format!("binary {PROGRAM_VERSION} ({exe}{note})"),
    );
}

/// python3 (for the UI UX Pro Max search) and git on PATH.
fn check_programs(report: &mut Report) {
    let (py, py_out, py_err) = version_of("python3");
    let py_text = [py_out, py_err]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "not found".into());
    report.add("python3 (UI UX Pro Max search)", py, py_text.trim());
    report.add("git", version_of("git").0, "");
}

/// Where each vendored design skill's plugin is installed.
fn check_plugins(report: &mut Report, claude: &State) -> Result<(), DfwError> {
    // From where a missing one is installed: the marketplace dfw came from.
    let market = claude
        .market
        .clone()
        .unwrap_or_else(|| copilot::installed().market);
    for name in DESIGN_PLUGINS {
        let r = plugin_root_of(name)?;
        report.add(
            &format!("plugin {name}"),
            r.is_some(),
            &r.map_or_else(
                || format!("not found (install from {market})"),
                |p| p.display().to_string(),
            ),
        );
    }
    Ok(())
}

/// The Impeccable engine (and whether its checksum matches), sloplint and Taste's copy-lint.
fn check_engines(report: &mut Report) -> Result<(), DfwError> {
    let label = "impeccable engine verified";
    match impeccable_engine()? {
        Some(e) if e.ready => {
            let cmd = e.cmd.as_deref().map(|c| c.display().to_string());
            let detail = if e.verified {
                format!("{} (sha256 matches the pinned checksum)", e.version)
            } else {
                format!(
                    "UNVERIFIED {} (impeccable.allowUnverifiedEngine)",
                    cmd.unwrap_or_default()
                )
            };
            report.add(label, true, &detail);
        }
        Some(e) => report.add(label, false, &e.detail.unwrap_or_default()),
        None => report.add(label, false, "impeccable plugin not found"),
    }
    report.add("sloplint", sloplint_script()?.is_some(), "");
    report.add(
        "taste copy-lint",
        taste_copy_lint_script()?.is_some(),
        "optional",
    );
    Ok(())
}

/// The browser for screenshots and axe-core for the accessibility check.
fn check_browser_tools(report: &mut Report) {
    match browser_status() {
        BrowserStatus::Installed(b) => report.add(
            "browser for screenshots and layout check",
            true,
            &format!("{}: {}", b.source, b.path.display()),
        ),
        BrowserStatus::Missing { detail } => {
            report.add("browser for screenshots and layout check", false, &detail);
        }
    }
    match axe_status() {
        AxeStatus::Installed { path } => report.add(
            "axe-core for the accessibility check",
            true,
            &format!("{AXE_VERSION}: {}", path.display()),
        ),
        AxeStatus::Missing { detail } => {
            report.add("axe-core for the accessibility check", false, detail);
        }
    }
}

/// Duplicate installs of the same upstream skills from other marketplaces load twice.
fn check_duplicate_installs(report: &mut Report, state: &State, session: &Path) {
    const CHECK: &str = "duplicate install check";
    let claude = claude_dir();
    let Ok(installed) = read_json(&installed_plugins_file(&claude), Some(Value::Null)) else {
        // The problem is the host's row ([`claude_plugin_state`]).
        report.add(
            CHECK,
            true,
            "skipped (installed_plugins.json cannot be read)",
        );
        return;
    };
    let Some(plugins) = installed.get(installed::PLUGINS).filter(|p| js::truthy(p)) else {
        report.add(
            CHECK,
            true,
            "skipped (no installed_plugins.json; plugins may be loaded with --plugin-dir)",
        );
        return;
    };
    let mut own = own_marketplaces(&claude_installs(&claude, PLUGIN), Reach::Here(session));
    if own.is_empty() {
        own.push(MARKETPLACE_NAME.to_string());
    }
    let dups: Vec<&str> = plugins
        .as_object()
        .into_iter()
        .flat_map(|map| map.keys())
        .map(String::as_str)
        .filter(|n| {
            let (plugin, market) = n.split_once('@').unwrap_or((n, ""));
            UPSTREAM_PLUGINS.contains(&plugin) && !own.iter().any(|m| m == market)
        })
        .collect();
    let mut found = Vec::new();
    if !dups.is_empty() {
        found.push(format!(
            "also installed outside {}: {} (skills would load twice; consider disabling them)",
            own.join(" and "),
            dups.join(", ")
        ));
    }
    if let [_, .., last] = state.active.as_slice() {
        found.push(format!("dfw is installed from {}: its hooks run once for each (uninstall one: claude plugin uninstall dfw@{last})", state.active.join(" and ")));
    }
    report.add(
        "no duplicate upstream installs",
        found.is_empty(),
        &found.join("; "),
    );
}

/// The project's mode and phase, and whether the approved design is as its lock says.
fn check_project(report: &mut Report, root: &Project) -> Result<(), DfwError> {
    let state = load_state(root)?;
    let detail = state
        .as_ref()
        .map_or("not initialized here".to_string(), |s| {
            format!(
                "{}/{}",
                js::to_string(s.get(field::MODE)),
                js::to_string(s.get(field::PHASE))
            )
        });
    report.add("project workflow", true, &detail);
    let Some(state) = &state else {
        return Ok(());
    };
    let first = documents_read_first(root);
    if !first.is_empty() {
        let detail = format!(
            "{} is read instead of the one in {}/ by the design checks; keep one",
            first.join(", "),
            root.places.docs_folder()
        );
        report.add("product documents", false, &detail);
    }
    if let Some(found) = approved_differences(root, state)? {
        let first: Vec<String> = found.iter().take(5).map(ToString::to_string).collect();
        report.add(
            "approved design matches its lock",
            found.is_empty(),
            &first.join("; "),
        );
    }
    let history = History::open(root, state);
    for appr in history.earlier()? {
        let version = js::to_string(appr.get(field::VERSION));
        let (found, detail) = match history.read_back(&appr) {
            Ok((source, _)) => (true, source.told(&root.places)),
            Err(why) => (
                false,
                why.message()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        };
        report.add(
            &format!("approved {version} can be read back"),
            found,
            &detail,
        );
    }
    Ok(())
}

/// `missing`, with how to install it, and the plugins of that name that are not dfw's.
fn missing(h: &Host, others: Vec<(String, Owner)>) -> String {
    let mut text = format!("missing (dfw install --host {})", h.id);
    for (market, owner) in others {
        text.push_str(&match owner {
            Owner::Ours => continue,
            Owner::Stranger => format!("; {PLUGIN}@{market} is another plugin of that name"),
            Owner::Unknown => format!("; the files of {PLUGIN}@{market} are gone"),
        });
    }
    text
}

/// Whether the hooks of an installed dfw run in a session in `session`: ok only without any doubt.
fn hooks_state(market: &str, session: &Path, problems: &[Why]) -> (bool, String) {
    let (from, place) = (from_other(market), session.display());
    if problems.is_empty() {
        return (
            true,
            format!("installed{from}; its hooks run in a session in {place}"),
        );
    }
    let off = problems.iter().any(|p| matches!(p, Why::Off(_)));
    let texts: Vec<&str> = problems
        .iter()
        .map(|(Why::Off(text) | Why::Unsure(text))| text.as_str())
        .collect();
    let verdict = if off {
        "but none of its hooks and gates run"
    } else {
        "but dfw cannot tell whether its hooks and gates run"
    };
    (
        false,
        format!(
            "installed{from}, {verdict} in a session in {place}: {}",
            texts.join("; ")
        ),
    )
}

/// Whether Claude Code has the dfw plugin and runs its hooks in a session in `session`.
fn claude_plugin_state(h: &Host, state: &State, session: &Path) -> (bool, String) {
    let claude = claude_dir();
    // The lookups read it loosely: with a broken file they find nothing.
    if let Err(why) = read_json(&installed_plugins_file(&claude), Some(json!({}))) {
        return (false, format!("not known: {}", why.message()));
    }
    match &state.market {
        Some(market) => hooks_state(market, session, &state.problems),
        None => {
            let others = claude_installs(&claude, PLUGIN);
            let others = others.into_iter().map(|i| (i.market, i.owner));
            (false, missing(h, others.collect()))
        }
    }
}

/// The same for Copilot; also says when the installed folder still has the two-folder layout.
fn copilot_state(h: &Host, session: &Path) -> (bool, String) {
    if let Some(why) = copilot::user_settings().and_then(|s| s.unreadable()) {
        return (false, format!("not known: {why}"));
    }
    let used = copilot::installed();
    let (ok, state) = copilot_plugin_state(&used.dir);
    if ok {
        return hooks_state(
            &used.market,
            session,
            &copilot::hooks_doubts(&used, session),
        );
    }
    if used.dir.join("bin").join(PLUGIN).exists() {
        return (ok, state);
    }
    let others = copilot::installs(PLUGIN).into_iter();
    (
        false,
        missing(h, others.map(|i| (i.market, i.owner)).collect()),
    )
}

/// One host: its CLI and whether the dfw plugin is installed in it, or its MCP setup when
/// its plugin is still planned.
fn check_host(report: &mut Report, h: &Host, claude: &State, session: &Path) {
    let name = format!("host {}", h.name);
    let cli = h.cli.unwrap_or_default();
    if h.status != Status::Supported {
        let detail = if mcp_installed(h.id) {
            "plugin planned; dfw MCP server configured".to_string()
        } else {
            format!("plugin planned; use \"dfw mcp install {}\"", h.id)
        };
        report.add(&name, true, &detail);
        return;
    }
    let (found, printed, _) = version_of(cli);
    if !found {
        report.add(
            &name,
            true,
            &format!(
                "\"{cli}\" not found (skip, or install it and run \"dfw install --host {}\")",
                h.id
            ),
        );
        return;
    }
    let (plugin, state) = if h.id == host::id::CLAUDE {
        claude_plugin_state(h, claude, session)
    } else {
        copilot_state(h, session)
    };
    report.add(
        &name,
        plugin,
        &format!(
            "{}; dfw plugin {state}",
            printed.trim().split('\n').next().unwrap_or_default()
        ),
    );
}
