//! Ports `core/lib/install.mjs`: "dfw install" / "dfw uninstall" register dfw with the AI coding
//! tools ("hosts") on this machine: Claude Code and GitHub Copilot today (see core/host). Shared
//! by the npx installer (scripts/install.mjs) and the standalone binary (install.sh), so a
//! machine without Node can install everything with one command.

use std::env;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

mod source;
mod stays;
mod way;
use source::{Asked, Plan};
use stays::Registration;
pub use way::leave_pin;

use super::binary::{self, remove_node_binaries, RELEASE_REPO};
use crate::browser::a11y::{axe_status, install_axe, AxeStatus};
use crate::browser::download::install_browser;
use crate::browser::launch::{browser_status, BrowserStatus};
use crate::core::copilot;
use crate::core::error::DfwError;
use crate::core::host::{self, get_host, supported_hosts, Host, Status, HOSTS};
use crate::core::host_settings::{Dialect, Settings};
use crate::core::marketplace::{
    claude_installs, installed_plugins_file, is_dfw, is_name, is_path, name_of_folder,
    own_marketplaces, scope as scopes, Owner, Reach,
};
use crate::core::paths::{claude_dir, file, plugin_root, rel, resolve};
use crate::core::process::{find_executable, plan_for, run_timed, Ran, Spawn};
use crate::core::shown::without_secrets;
use crate::core::util::make_temp_dir;
use crate::core::util::{out, plugin_manifest, read_json};

/// The key of the plugin manifest that lists the plugins dfw depends on.
const MANIFEST_DEPENDENCIES: &str = "dependencies";

/// The marketplace dfw and its skills are installed from, unless the host has dfw from another one
/// or the user names one.
pub use crate::core::util::MARKETPLACE_NAME as MARKET;

fn dim(s: &str) -> String {
    format!("\x1b[2m{s}\x1b[0m")
}
fn ok(s: &str) -> String {
    format!("\x1b[32m{s}\x1b[0m")
}
fn warn(s: &str) -> String {
    format!("\x1b[33m{s}\x1b[0m")
}
fn bold(s: &str) -> String {
    format!("\x1b[1m{s}\x1b[0m")
}

/// `pluginList()`: plugins to install: dfw first, then the design skills it depends on.
pub fn plugin_list() -> Result<Vec<String>, DfwError> {
    let listed = |v: &Value| {
        v.get(MANIFEST_DEPENDENCIES)
            .filter(|d| !d.is_null())
            .cloned()
    };
    let deps = match plugin_root() {
        Some(root) => match listed(&read_json(&root.join("dfw.json"), Some(Value::Null))?) {
            Some(deps) => Some(deps),
            None => listed(&plugin_manifest(None)?),
        },
        // No plugin folder (the binary installed alone by install.sh): the list it was built with.
        None => listed(&crate::assets::manifest()),
    };
    let mut plugins = vec!["dfw".to_string()];
    plugins.extend(
        deps.as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| d.as_str().map(str::to_string)),
    );
    Ok(plugins)
}

/// How a host CLI (`claude`, `copilot`, a bare name) or dfw itself (an absolute path) is
/// started: a bare name is looked up on PATH, never in the current folder (a cloned repository's
/// `claude.cmd` must not run); a Windows `.cmd` shim goes through cmd.exe with every part quoted.
/// `None` when the program is not found.
pub fn spawn_plan(bin: &str, args: &[String]) -> Option<Spawn> {
    let exe = if Path::new(bin).is_absolute() {
        bin.to_string()
    } else {
        find_executable(bin)?.display().to_string()
    };
    Some(plan_for(&exe, args.to_vec(), cfg!(windows)))
}

/// How long a host CLI call may take: `marketplace add` clones a repository.
const HOST_CLI_TIMEOUT: Duration = Duration::from_secs(300);
/// How long `<cli> --version` may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);
/// How long dfw's own `check --setup` may take: the engine download has three minutes inside.
const SELF_TIMEOUT: Duration = Duration::from_secs(600);

fn spawn_sync(bin: &str, args: &[String], env: &[(&str, &Path)], timeout: Duration) -> Ran {
    let Some(plan) = spawn_plan(bin, args) else {
        return Ran {
            error: Some(format!("spawnSync {bin} ENOENT")),
            ..Ran::default()
        };
    };
    let env: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| (k.to_string(), v.display().to_string()))
        .collect();
    run_timed(&plan, None, &env, timeout)
}

fn has_cli(bin: &str) -> bool {
    spawn_sync(bin, &["--version".to_string()], &[], VERSION_TIMEOUT).status == Some(0)
}

/// The keys of the hosts' JSON listings that are read: a row of
/// `claude plugin marketplace list --json` and of `copilot plugin list --json`.
mod listing {
    /// The name of a marketplace or a plugin.
    pub const NAME: &str = "name";
    /// The rows of a Copilot listing that wraps them in an object.
    pub const PLUGINS: &str = "plugins";
    /// Where a marketplace of Copilot's listing comes from: `GitHub: owner/repo`, `Local: <folder>`.
    pub const SOURCE: &str = "source";
}

/// What [`marketplace_action`] says to do with the marketplace.
pub mod market {
    pub const ADD: &str = "add";
    pub const UPDATE: &str = "update";
    pub const READD: &str = "readd";
}

/// A source without what may differ in the same one.
fn norm(source: &str) -> String {
    let v = source.strip_prefix("https://github.com/").unwrap_or(source);
    let v = v.strip_suffix(".git").unwrap_or(v);
    v.trim_end_matches(['/', '\\']).to_string()
}

/// `marketplaceAction(listOut, source, name)`: what to do with the marketplace in Claude Code,
/// from "claude plugin marketplace list --json": "add" (not registered), "update" (registered
/// from this source), "readd" (registered from another source, e.g. GitHub while --source is a
/// local clone: update would keep the old one).
pub fn marketplace_action(list_out: &str, source: &str, name: &str) -> &'static str {
    let Ok(list) = serde_json::from_str::<Value>(list_out) else {
        // Older Claude Code: no --json.
        return if list_out.contains(name) {
            market::UPDATE
        } else {
            market::ADD
        };
    };
    let cur = list
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m.get(listing::NAME).and_then(Value::as_str) == Some(name));
    let Some(cur) = cur else {
        return market::ADD;
    };
    let known: Vec<String> = ["repo", "path", "url", "directory"]
        .iter()
        .filter_map(|k| cur.get(k).and_then(Value::as_str))
        // Copilot's listing has one field for the kind and the place.
        .chain(
            cur.get(listing::SOURCE)
                .and_then(Value::as_str)
                .and_then(|s| {
                    s.strip_prefix("Local: ")
                        .or_else(|| s.strip_prefix("GitHub: "))
                }),
        )
        .map(norm)
        .collect();
    if known.contains(&norm(source))
        || known.contains(&norm(&resolve(source).display().to_string()))
    {
        market::UPDATE
    } else {
        market::READD
    }
}

fn supported_list() -> String {
    supported_hosts().join(", ")
}

/// `resolveHosts(host)`: hosts to act on: --host claude|copilot|all, default "auto" = every
/// supported host whose CLI is installed.
pub fn resolve_hosts(host: &str) -> Result<Vec<&'static Host>, DfwError> {
    if host == "all" {
        // Each must have its CLI.
        let mut all = Vec::new();
        for id in supported_hosts() {
            all.extend(resolve_hosts(id)?);
        }
        return Ok(all);
    }
    if host != "auto" {
        let h = get_host(Some(host))?;
        if h.status != Status::Supported {
            return Err(DfwError::new(format!(
                "{} support is planned but not available yet. Supported: {}.",
                h.name,
                supported_list()
            )));
        }
        let cli = h.cli.unwrap_or_default();
        if !has_cli(cli) {
            return Err(DfwError::new(format!(
                "{} CLI (\"{cli}\") not found on PATH.",
                h.name
            )));
        }
        return Ok(vec![h]);
    }
    let found: Vec<&'static Host> = HOSTS
        .iter()
        .filter(|h| h.status == Status::Supported && h.cli.is_some_and(has_cli))
        .collect();
    if found.is_empty() {
        let clis: Vec<&str> = HOSTS
            .iter()
            .filter(|h| h.status == Status::Supported)
            .filter_map(|h| h.cli)
            .collect();
        return Err(DfwError::new(format!(
            "No supported AI coding tool found on PATH ({}). Install Claude Code or GitHub Copilot CLI first, or pass --host.",
            clis.join(", ")
        )));
    }
    Ok(found)
}

/// `runner(quiet)`: runs a command, echoing it unless quiet; a failure is an error unless the
/// call allows it.
struct Runner {
    quiet: bool,
}

impl Runner {
    fn run(&self, bin: &str, args: &[&str], allow_fail: bool) -> Result<Ran, DfwError> {
        self.run_env(bin, args, allow_fail, &[], HOST_CLI_TIMEOUT)
    }

    /// A timeout is an error also when the call allows a failure: nothing can be read from it.
    fn run_env(
        &self,
        bin: &str,
        args: &[&str],
        allow_fail: bool,
        env: &[(&str, &Path)],
        timeout: Duration,
    ) -> Result<Ran, DfwError> {
        let line = stays::shown(&format!("{bin} {}", args.join(" ")));
        if !self.quiet {
            out(&dim(&format!("  $ {line}")));
        }
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let failed = |msg: &str| {
            let msg = msg.trim();
            DfwError::internal(if msg.is_empty() {
                format!("{line} failed")
            } else {
                format!("{line} failed:\n{}", without_secrets(msg))
            })
        };
        let r = spawn_sync(bin, &args, env, timeout);
        if let Some(e) = &r.error {
            return Err(failed(e));
        }
        if r.timed_out {
            return Err(failed(&format!(
                "no answer after {} s; it was stopped",
                timeout.as_secs()
            )));
        }
        if r.status != Some(0) && !allow_fail {
            return Err(failed(if r.stderr.is_empty() {
                &r.stdout
            } else {
                &r.stderr
            }));
        }
        Ok(r)
    }
}

/// Why `dfw check --setup` did not set the engine up, from its first line of output (it says why:
/// no plugin, no build for this system, a download that failed), or `None` when it did.
fn setup_skipped(ran: &Ran) -> Option<String> {
    if ran.status == Some(0) {
        return None;
    }
    let first = |text: &str| {
        text.lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_string)
    };
    Some(
        first(&ran.stderr)
            .or_else(|| first(&ran.stdout))
            .unwrap_or_else(|| "dfw check --setup failed".into()),
    )
}

fn step(s: &str) {
    out(&format!("{} {s}", bold("›")));
}

/// Root entries of the dfw plugin folder Copilot installed before one folder served every host
/// (`plugins/dfw-copilot`): a root `hooks.json` and `agents/`. The one folder has neither (its
/// Copilot text is under `hosts/copilot/`).
const OLD_LAYOUT_ENTRIES: [&str; 2] = [OLD_HOOKS, OLD_AGENTS];
/// The root hooks file and the agents folder of the two-folder layout.
const OLD_HOOKS: &str = "hooks.json";
const OLD_AGENTS: &str = "agents";
/// The folder of dfw's own plugin for Copilot before 0.6.2.
const OLD_FOLDER: &str = "dfw-copilot";

/// The name of dfw's plugin in a host's plugin listing.
const PLUGIN: &str = "dfw";

/// The names at the top of a folder; none when it cannot be read (not installed).
pub fn root_entries(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// A Copilot dfw folder with the two-folder layout, from its root entries.
pub fn has_old_layout(entries: &[String]) -> bool {
    entries
        .iter()
        .any(|e| OLD_LAYOUT_ENTRIES.contains(&e.as_str()))
}

/// The installed copies of dfw that `dfw install --host copilot` replaces: the installed dfw
/// folder when it has the old layout (`entries` are its root names), and every `dfw` row of
/// `copilot plugin list --json` installed directly (`installed-plugins/_direct/...`) or from a
/// `dfw-copilot` folder. The listing's shape is read loosely (an array of rows, or `plugins`
/// holding one; any text field of a row may hold the path); text that is not JSON names nothing.
pub fn old_copilot_installs(dfw_dir: &Path, entries: &[String], plugin_list: &str) -> Vec<String> {
    let mut found = Vec::new();
    if has_old_layout(entries) {
        found.push(dfw_dir.display().to_string());
    }
    let list: Value = serde_json::from_str(plugin_list).unwrap_or(Value::Null);
    let rows = list
        .as_array()
        .or_else(|| list.get(listing::PLUGINS).and_then(Value::as_array))
        .into_iter()
        .flatten();
    for row in rows {
        let name = row
            .get(listing::NAME)
            .and_then(Value::as_str)
            .unwrap_or_default();
        if name != PLUGIN
            && !name
                .strip_prefix(PLUGIN)
                .is_some_and(|r| r.starts_with('@'))
        {
            continue;
        }
        let mut texts = Vec::new();
        collect_texts(row, &mut texts);
        let old = texts.into_iter().find(|t| {
            let parts: Vec<&str> = t.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
            parts.contains(&"_direct") || parts.last() == Some(&OLD_FOLDER)
        });
        if let Some(path) = old {
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn collect_texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(t) => out.push(t.clone()),
        Value::Array(list) => list.iter().for_each(|x| collect_texts(x, out)),
        Value::Object(map) => map.values().for_each(|x| collect_texts(x, out)),
        _ => {}
    }
}

/// What `dfw doctor` says about the Copilot dfw folder: installed (and with which layout) or
/// missing, and whether that row is ok.
pub fn copilot_plugin_state(dir: &Path) -> (bool, String) {
    if !dir.join("bin").join("dfw").exists() {
        return (false, "missing (dfw install --host copilot)".to_string());
    }
    if has_old_layout(&root_entries(dir)) {
        return (
            false,
            "installed with the old two-folder layout (run dfw install --host copilot to replace it)"
                .to_string(),
        );
    }
    (true, "installed".to_string())
}

/// A plugin called like dfw or one of its skills, in a marketplace, as a host has it installed.
struct Held {
    market: String,
    owner: Owner,
}

/// Every install of `plugin` that `h` has: in Claude Code those of `reach`, in Copilot all, since it
/// has one list for the user.
fn held(h: &Host, plugin: &str, reach: Option<Reach>) -> Vec<Held> {
    if h.id == host::id::CLAUDE {
        return claude_installs(&claude_dir(), plugin)
            .into_iter()
            .filter(|i| reach.is_none_or(|r| i.counts(r)))
            .map(|i| Held {
                owner: i.owner,
                market: i.market,
            })
            .collect();
    }
    copilot::installs(plugin)
        .into_iter()
        .filter(|i| i.on.is_some() || i.dir.is_dir())
        .map(|i| Held {
            owner: i.owner,
            market: i.market,
        })
        .collect()
}

/// The marketplaces `h` has dfw's own `plugin` from for one scope and the current folder.
fn own_markets(h: &Host, plugin: &str, scope: &str) -> Vec<String> {
    let here = env::current_dir().unwrap_or_default();
    if h.id == host::id::CLAUDE {
        let installs = claude_installs(&claude_dir(), plugin);
        return own_marketplaces(&installs, Reach::Scope(scope, &here));
    }
    // Copilot keeps `false` for a plugin that was uninstalled, so what is off is no install.
    copilot::installs(plugin)
        .into_iter()
        .filter(|i| i.owner == Owner::Ours && i.on == Some(true))
        .map(|i| i.market)
        .collect()
}

/// The marketplace dfw is installed or uninstalled from when the user names none: the one it is
/// installed from, else the default.
fn host_marketplace(h: &Host, scope: &str) -> String {
    if h.id == host::id::COPILOT {
        return copilot::installed().market;
    }
    let own = own_markets(h, PLUGIN, scope);
    own.into_iter().next().unwrap_or_else(|| MARKET.to_string())
}

/// Stops when the file that says which plugins `h` has cannot be read: dfw would then take an installed
/// dfw for a missing one, and add a second.
fn plugins_known(h: &Host) -> Result<(), DfwError> {
    let file = if h.id == host::id::CLAUDE {
        Settings::read(&installed_plugins_file(&claude_dir()), Dialect::Json)
    } else {
        copilot::user_settings()
    };
    match file.and_then(|f| f.unreadable()) {
        None => Ok(()),
        Some(why) => Err(DfwError::new(format!(
            "{}: {why}, so dfw cannot tell which plugins are installed. Nothing was changed. Correct the file, then run this again.",
            h.name
        ))),
    }
}

/// Says which plugins called dfw were left alone, and why.
fn say_not_ours(h: &Host, scope: &str) {
    let here = env::current_dir().unwrap_or_default();
    for other in held(h, PLUGIN, Some(Reach::Scope(scope, &here))) {
        let id = format!("{PLUGIN}@{}", other.market);
        match other.owner {
            Owner::Ours => {}
            Owner::Stranger => out(&format!(
                "{}: left {id} alone, it is another plugin of that name.",
                h.name
            )),
            Owner::Unknown => out(&format!(
                "{}: left {id} alone, its files are gone and nothing shows whether it is this dfw. To remove it: {} plugin uninstall {id}",
                h.name,
                h.cli.unwrap_or_default()
            )),
        }
    }
}

/// A `--marketplace` value, checked: it becomes an argument of a host CLI and a folder name.
fn named_marketplace(name: &str) -> Result<String, DfwError> {
    if is_name(name) {
        return Ok(name.to_string());
    }
    Err(DfwError::new(format!(
        "\"{name}\" is not a marketplace name (letters, digits, \".\", \"_\" and \"-\", starting with a letter or digit)."
    )))
}

/// The marketplace `dfw install` was asked for, when `--marketplace` or the marketplace file of a
/// `--source` folder names one.
fn asked_marketplace(opts: &InstallOptions) -> Result<Option<String>, DfwError> {
    let named = opts
        .marketplace
        .as_deref()
        .map(named_marketplace)
        .transpose()?;
    let in_folder = opts
        .source
        .as_ref()
        // `owner/repo` is a repository for the hosts, whatever folder of that name is here.
        .filter(|source| is_path(source))
        .and_then(|source| name_of_folder(&resolve(source)));
    match (named, in_folder) {
        (Some(named), Some(real)) if named != real => Err(DfwError::new(format!(
            "The marketplace in {} is called \"{real}\", not \"{named}\".",
            opts.source.as_deref().unwrap_or_default()
        ))),
        (named, in_folder) => Ok(named.or(in_folder)),
    }
}

/// Registers or updates a marketplace that is not dfw's own. The user may have other plugins from
/// it, so it is never removed or replaced.
fn use_other_marketplace(
    h: &Host,
    run: &Runner,
    scope: &str,
    source: Option<&str>,
    market: &str,
) -> Result<(), DfwError> {
    let cli = h.cli.unwrap_or_default();
    let stranger = held(h, PLUGIN, None)
        .iter()
        .any(|i| i.market == market && i.owner == Owner::Stranger);
    if stranger {
        return Err(DfwError::new(format!(
            "{PLUGIN}@{market} in {} is another plugin of that name. dfw does not touch it.",
            h.name
        )));
    }
    let place = source
        .map(|s| format!(" from {}", stays::shown(s)))
        .unwrap_or_default();
    step(&format!("{}: marketplace {market}{place}", h.name));
    let mut list = run.run(cli, &["plugin", "marketplace", "list", "--json"], true)?;
    if list.status != Some(0) {
        list = run.run(cli, &["plugin", "marketplace", "list"], true)?;
    }
    let action = marketplace_action(&list.stdout, source.unwrap_or_default(), market);
    match (action, source) {
        (market::ADD, None) => Err(DfwError::new(format!(
            "{} has no marketplace \"{market}\". Say where it is: --source <owner/repo or folder>.",
            h.name
        ))),
        (market::ADD, Some(source)) => {
            let mut args = vec!["plugin", "marketplace", "add", source];
            if h.id == host::id::CLAUDE {
                args.extend(["--scope", scope]);
            }
            run.run(cli, &args, false).map(|_| ())
        }
        (market::READD, Some(source)) => Err(DfwError::new(format!(
            "The marketplace \"{market}\" of {} is registered from another source than {}. Leave out --source to use it as it is. dfw does not replace it: that would uninstall every plugin you have from it.",
            h.name,
            stays::shown(source)
        ))),
        _ => run
            .run(cli, &["plugin", "marketplace", "update", market], false)
            .map(|_| ()),
    }
}

/// Registers or updates dfw's own marketplace in Claude Code, as `plan` says; without one, as the
/// list of the host says.
fn use_own_marketplace(run: &Runner, asked: &Asked, plan: &Plan) -> Result<(), DfwError> {
    let (scope, source) = (asked.scope, asked.source.unwrap_or(RELEASE_REPO));
    let from = match plan {
        Plan::Keep(old) => stays::shown(&old.written()),
        _ => stays::shown(source),
    };
    step(&format!("Claude Code: marketplace {MARKET} from {from}"));
    let mut list = run.run("claude", &["plugin", "marketplace", "list", "--json"], true)?;
    if list.status != Some(0) {
        list = run.run("claude", &["plugin", "marketplace", "list"], true)?;
    }
    let listed = marketplace_action(&list.stdout, source, MARKET);
    let action = match plan {
        Plan::Change(change) => {
            change.warn();
            market::READD
        }
        Plan::Same | Plan::Keep(_) => market::UPDATE,
        // Nobody asked for another source, or something else would be uninstalled with it.
        Plan::Unknown if listed == market::READD && asked.source.is_none() => market::UPDATE,
        Plan::Unknown if listed == market::READD => {
            source::nobody_else(asked)?;
            listed
        }
        Plan::Unknown => listed,
    };
    let no_json = serde_json::from_str::<Value>(&list.stdout).is_err();
    if matches!(plan, Plan::Unknown)
        && asked.source.is_some()
        && action == market::UPDATE
        && no_json
    {
        out(&warn(&source::cannot_tell("Claude Code", asked)));
    }
    if action == market::UPDATE {
        run.run(
            "claude",
            &["plugin", "marketplace", "update", MARKET],
            false,
        )?;
    } else {
        if action == market::READD {
            run.run("claude", &["plugin", "marketplace", "remove", MARKET], true)?;
        }
        run.run(
            "claude",
            &["plugin", "marketplace", "add", source, "--scope", scope],
            false,
        )?;
    }
    Ok(())
}

/// How Copilot is told which installed plugin is meant: the bare name for dfw's own marketplace, as
/// always, unless Copilot has a plugin of that name from anywhere else, which it could then mean.
fn copilot_id(plugin: &str, market: &str) -> String {
    if market == MARKET && !copilot::has_elsewhere(plugin, market) {
        plugin.to_string()
    } else {
        format!("{plugin}@{market}")
    }
}

/// Uninstalls the dfw of the two-folder layout, or installed by path, from Copilot, and says where it
/// was. An update is not trusted to remove the old root hooks.json and agents/, which Copilot would
/// load.
fn remove_old_copilot(run: &Runner) -> Result<Vec<String>, DfwError> {
    let used = copilot::installed();
    let listed = run.run("copilot", &["plugin", "list", "--json"], true)?;
    let listed = if listed.status == Some(0) {
        listed.stdout
    } else {
        String::new()
    };
    let in_place = used.dir.display().to_string();
    let (old, unproven): (Vec<String>, Vec<String>) =
        old_copilot_installs(&used.dir, &root_entries(&used.dir), &listed)
            .into_iter()
            .partition(|path| *path == in_place || is_old_dfw(path));
    for path in unproven {
        out(&format!(
            "GitHub Copilot: left the plugin dfw in {path} alone, nothing shows that it is this dfw."
        ));
    }
    if old.is_empty() {
        return Ok(old);
    }
    // One installed by path has only its bare name.
    let id = if old.contains(&in_place) {
        copilot_id(PLUGIN, &used.market)
    } else if copilot::installs(PLUGIN)
        .iter()
        .any(|i| i.market != MARKET && i.on.is_some())
    {
        return Err(DfwError::new(format!(
            "GitHub Copilot has an old dfw ({}) and another plugin called dfw, and one name for both. Uninstall the old one yourself, then run this again.",
            old.join(", ")
        )));
    } else {
        PLUGIN.to_string()
    };
    run.run("copilot", &["plugin", "uninstall", &id], false)?;
    Ok(old)
}

/// Whether an old install at `path` is dfw's: its files say so, or the folder has the name only dfw's
/// old plugin had.
fn is_old_dfw(path: &str) -> bool {
    path.split(['/', '\\']).rfind(|p| !p.is_empty()) == Some(OLD_FOLDER) || is_dfw(Path::new(path))
}

/// Installs dfw and its skills in Claude Code, from a marketplace it knows; returns what the user
/// does next.
fn install_in_claude(
    run: &Runner,
    asked: &Asked,
    market: &str,
    needed: &[String],
) -> Result<&'static str, DfwError> {
    let (scope, plugins) = (asked.scope, asked.plugins);
    step(&format!(
        "Claude Code plugins ({scope} scope): {}",
        plugins.join(", ")
    ));
    // dfw declares the skills as dependencies; installing each explicitly keeps older
    // Claude Code versions working. `plugin install` leaves an installed plugin at its
    // version, so `plugin update` follows it (both exit 0 when nothing changes).
    for p in plugins {
        let plugin = format!("{p}@{market}");
        let may_fail = p != "dfw" && !needed.contains(p);
        run.run(
            "claude",
            &["plugin", "install", &plugin, "--scope", scope],
            may_fail,
        )?;
        run.run(
            "claude",
            &["plugin", "update", &plugin, "--scope", scope],
            may_fail,
        )?;
    }
    Ok("Restart Claude Code (or run /reload-plugins), open a project and type /dfw.")
}

/// `installInHost`: register the marketplace and install dfw + its skills in one host.
/// Returns what the user does next.
fn install_in_host(
    h: &Host,
    run: &Runner,
    asked: &Asked,
    market: &str,
    plan: &Plan,
) -> Result<&'static str, DfwError> {
    let (scope, source, plugins) = (asked.scope, asked.source, asked.plugins);
    // dfw's own marketplace comes from its release repository unless --source says otherwise.
    let own_source = source.unwrap_or(RELEASE_REPO);
    if h.id == host::id::CLAUDE {
        if let Plan::Change(change) = plan {
            return use_own_marketplace(run, asked, plan)
                .and_then(|()| install_in_claude(run, asked, market, &change.installed))
                .map_err(|why| change.take_back(run, asked, &why));
        }
        if market == MARKET {
            use_own_marketplace(run, asked, plan)?;
        } else {
            use_other_marketplace(h, run, scope, source, market)?;
        }
        return install_in_claude(run, asked, market, &[]);
    }
    if h.id == host::id::COPILOT {
        let replaced;
        if market != MARKET {
            // Before anything is removed: this can fail.
            use_other_marketplace(h, run, scope, source, market)?;
            replaced = remove_old_copilot(run)?;
        } else {
            let from = match plan {
                Plan::Keep(old) => stays::shown(&old.written()),
                _ => stays::shown(own_source),
            };
            step(&format!("GitHub Copilot: marketplace {MARKET} from {from}"));
            replaced = remove_old_copilot(run)?;
            // An explicit --source replaces a marketplace registered from somewhere else ("add"
            // alone would fail and keep it).
            if matches!(plan, Plan::Change(_))
                || (source.is_some_and(|s| s != RELEASE_REPO) && !matches!(plan, Plan::Same))
            {
                run.run(
                    "copilot",
                    &["plugin", "marketplace", "remove", MARKET],
                    true,
                )?;
            }
            // Already added -> update below. One that stays is not added: a host may take that as a move.
            let mut refusal = None;
            if !matches!(plan, Plan::Same | Plan::Keep(_)) {
                let args = ["plugin", "marketplace", "add", own_source];
                let ran = run.run("copilot", &args, true)?;
                refusal = (ran.status != Some(0)).then(|| host_words(&ran));
            }
            run.run(
                "copilot",
                &["plugin", "marketplace", "update", MARKET],
                true,
            )?;
            if matches!(plan, Plan::Change(_)) || source.is_some() {
                source::after_copilot(h, run, asked, plan, refusal)?;
            }
        }
        step(&format!("GitHub Copilot plugins: {}", plugins.join(", ")));
        for p in plugins {
            let plugin = format!("{p}@{market}");
            let r = run.run("copilot", &["plugin", "install", &plugin], true)?;
            if r.status != Some(0) {
                let installed = copilot_id(p, market);
                run.run("copilot", &["plugin", "update", &installed], p != "dfw")?;
            }
        }
        for path in &replaced {
            out(&format!(
                "Replaced the old dfw for GitHub Copilot ({path}): two-folder layout."
            ));
        }
        link_copilot_cli();
        return Ok("Restart GitHub Copilot (CLI session or VS Code window), open a project and ask for UI work (the dfw skill loads itself).");
    }
    Err(DfwError::internal(format!("No installer for {}", h.name)))
}

/// Copilot does not put plugin bin/ on PATH: link ~/.local/bin/dfw to the installed launcher
/// (POSIX only). Any failure leaves things as they are.
fn link_copilot_cli() {
    if cfg!(windows) {
        return;
    }
    let Some(target) = HOSTS
        .iter()
        .find(|h| h.id == host::id::COPILOT)
        .and_then(Host::dfw_plugin_dir)
        .map(|dir| dir.join("bin").join("dfw"))
    else {
        return;
    };
    let link = way::user_link();
    if link.exists() {
        let Ok(current) = fs::read_link(&link) else {
            return; // a real file (e.g. install.sh binary link target): leave it
        };
        if current != target && current.exists() {
            return; // points at another working dfw
        }
    }
    if let Some(dir) = link.parent() {
        if fs::create_dir_all(dir).is_err() {
            return;
        }
    }
    // Kept from Node: `fs.rmSync(link, { force: true })` leaves a link whose target is gone
    // where it is, the new link then fails, and the stale one stays.
    if link.exists() {
        let _ = fs::remove_file(&link);
    }
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(&target, &link);
}

/// `selfCommand()`: this dfw, to run again in a child process.
fn self_command() -> Result<String, DfwError> {
    Ok(env::current_exe()?.display().to_string())
}

/// What `install` does (`install({ host, scope, source, runtime, quiet })`). Node's `binary`
/// option (download the dfw binary) has no meaning here: this is the binary.
#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub host: String,
    pub scope: String,
    /// Where the marketplace is, a GitHub repository or a folder; `None` is dfw's release
    /// repository, or for another marketplace the source it is registered from.
    pub source: Option<String>,
    /// The marketplace's name; `None` is the one of `source`, else the one dfw came from.
    pub marketplace: Option<String>,
    /// Also set up what renders and checks need (browser, axe-core, the Impeccable engine).
    pub runtime: bool,
    pub quiet: bool,
}

/// `install(opts)`: register dfw and its skills with the hosts, set up the runtime, run doctor.
pub fn install(opts: &InstallOptions) -> Result<(), DfwError> {
    let run = Runner { quiet: opts.quiet };
    let asked = asked_marketplace(opts)?;
    let hosts = resolve_hosts(&opts.host)?;
    hosts.iter().try_for_each(|h| plugins_known(h))?;
    let names: Vec<&str> = hosts.iter().map(|h| h.name).collect();
    step(&format!("Hosts: {} · dfw binary", names.join(", ")));
    let plugins = plugin_list()?;
    let here = env::current_dir().unwrap_or_default();
    let wanted = Asked {
        source: opts.source.as_deref(),
        scope: &opts.scope,
        here: &here,
        plugins: &plugins,
    };
    let market_of = |h: &Host| match (&asked, &opts.source) {
        (Some(name), _) => name.clone(),
        (None, Some(_)) => MARKET.to_string(),
        (None, None) => host_marketplace(h, &opts.scope),
    };
    // Every host is looked at before the first one is changed.
    let (mut plans, mut refused) = (Vec::new(), Vec::new());
    for h in hosts {
        let market = market_of(h);
        let plan = if market == MARKET {
            source::look(h, &wanted)
        } else {
            Ok(Plan::Unknown)
        };
        match plan {
            Ok(plan) => plans.push((h, market, plan)),
            Err(why) => refused.push(why.to_string()),
        }
    }
    if !refused.is_empty() {
        return Err(DfwError::new(refused.join("\n")));
    }
    let mut next = Vec::new();
    for (h, market, plan) in &plans {
        if asked.is_none() && opts.source.is_none() {
            say_not_ours(h, &opts.scope);
        }
        next.push(install_in_host(h, &run, &wanted, market, plan)?);
        if let Plan::Keep(old) = plan {
            out(&warn(&source::kept_line(h, old, &opts.scope)));
        }
    }
    let me = self_command()?;
    if opts.runtime {
        match browser_status() {
            BrowserStatus::Installed(b) => step(&format!(
                "Browser for screenshots and layout checks: {}",
                b.path.display()
            )),
            BrowserStatus::Missing { .. } => {
                step("Headless Chrome for screenshots and layout checks (no Chrome/Edge/Chromium found)");
                if let Err(e) = install_browser(&|m| out(&dim(&format!("  {m}")))) {
                    out(&warn(&format!("  skipped: {e}")));
                }
            }
        }
        if matches!(axe_status(), AxeStatus::Missing { .. }) {
            step("axe-core for the accessibility check (pinned, integrity-checked)");
            if let Err(e) = install_axe(&|m| out(&dim(&format!("  {m}")))) {
                out(&warn(&format!("  skipped: {e}")));
            }
        }
        step("Impeccable engine (detect only, telemetry and update checks off)");
        let tmp = make_temp_dir(&env::temp_dir(), "dfw-setup-")?;
        fs::create_dir_all(tmp.join(file::DFW))?;
        let ran = run.run_env(
            &me,
            &["check", "--setup"],
            true,
            &[("CLAUDE_PROJECT_DIR", &tmp)],
            SELF_TIMEOUT,
        );
        let _ = fs::remove_dir_all(&tmp);
        if let Some(why) = setup_skipped(&ran?) {
            out(&warn(&format!("  skipped: {why}")));
        }
    }
    let removed = remove_node_binaries();
    if !removed.is_empty() {
        step(&binary::message::removed_node_binaries(&removed));
    }
    step("Doctor");
    let d = run.run(&me, &["doctor"], true)?;
    let indented: Vec<String> = d.stdout.split('\n').map(|l| format!("  {l}")).collect();
    out(&indented.join("\n"));
    out(&format!("\n{} {}", ok("Done."), next.join(" ")));
    Ok(())
}

/// `uninstall({ host, scope, quiet })`: remove dfw and its skills from the hosts. From another
/// marketplace than dfw's own only what is provably dfw's is removed, and it stays registered: the
/// user may have other plugins from it. dfw's own goes when nothing comes from it any more. For
/// `project` and `local` only Claude Code is touched: Copilot has no scopes.
pub fn uninstall(
    host: &str,
    scope: &str,
    marketplace: Option<&str>,
    quiet: bool,
) -> Result<(), DfwError> {
    let run = Runner { quiet };
    let host = stays::host_for(host, scope)?;
    let asked = marketplace.map(named_marketplace).transpose()?;
    let hosts = resolve_hosts(host)?;
    let here = env::current_dir().unwrap_or_default();
    hosts.iter().try_for_each(|h| plugins_known(h))?;
    let plugins = plugin_list()?;
    // `refused`: hosts where nothing of dfw was there; `failed`: where something of it is left.
    let (mut refused, mut failed) = (Vec::new(), Vec::new());
    let mut removed = false;
    for h in hosts {
        say_not_ours(h, scope);
        let own = own_markets(h, PLUGIN, scope);
        let market = match &asked {
            Some(name) => name.clone(),
            None if own.is_empty() => left_over(h, &plugins, scope),
            None => host_marketplace(h, scope),
        };
        // One of its skills is enough: dfw goes first, so an uninstall that stopped leaves those.
        let provable = plugins.iter().any(|p| {
            held(h, p, Some(Reach::Scope(scope, &here)))
                .iter()
                .any(|i| i.market == market && i.owner == Owner::Ours)
        });
        if market != MARKET && !provable {
            refused.push(format!(
                "{} has no dfw of its own from \"{market}\" (scope {scope}). Nothing was removed.",
                h.name
            ));
            continue;
        }
        let done = uninstall_from(h, &run, scope, &market, &plugins)?;
        if !done.left.is_empty() {
            failed.push(format!(
                "{} did not remove everything. Still installed: {}. Run the same command again when that is solved.",
                h.name,
                done.left.join("; ")
            ));
            continue;
        }
        let mut rest = if h.id == host::id::CLAUDE {
            stays::other_dfw(&claude_dir(), Reach::Scope(scope, &here))
        } else {
            Vec::new()
        };
        if let Some(why) = done.registration.stays() {
            rest.push(format!("{}: {why}", h.name));
        }
        match done.refusal {
            Some(_) if done.removed == 0 && done.registration.is_removed() => {
                out(&ok(&format!(
                    "{}: removed the registration of {MARKET}{}, no plugin was left.",
                    h.name,
                    done.registration.only_in(scope)
                )));
            }
            Some(why) if done.removed == 0 => {
                rest.insert(0, format!("{} removed nothing: {why}", h.name));
                refused.push(rest.join("\n"));
                continue;
            }
            _ => out(&ok(&format!(
                "{}: removed dfw and its skills{}.",
                h.name,
                stays::from_where(scope, &here)
            ))),
        }
        removed = true;
        for left in own.iter().filter(|m| **m != market) {
            out(&warn(&format!(
                "{}: dfw from {left} is still installed (dfw uninstall --host {}{} --marketplace {left}).",
                h.name,
                h.id,
                stays::options(scope, MARKET)
            )));
        }
        rest.iter().for_each(|line| out(&warn(line)));
    }
    if removed && scope != scopes::USER {
        stays::copilot_line().iter().for_each(|l| out(&warn(l)));
    }
    if !failed.is_empty() || !removed {
        failed.extend(refused);
        return Err(DfwError::new(failed.join("\n")));
    }
    for line in refused {
        out(&warn(&line));
    }
    out(&format!(
        "Project files ({}/, {}/) are untouched.",
        rel::DFW,
        file::DESIGN
    ));
    Ok(())
}

/// The marketplace an uninstall that stopped has left skills of dfw from, else the default.
fn left_over(h: &Host, plugins: &[String], scope: &str) -> String {
    plugins
        .iter()
        .flat_map(|p| own_markets(h, p, scope))
        .next()
        .unwrap_or_else(|| MARKET.to_string())
}

/// What became of an uninstall in one host.
#[derive(Default)]
struct Uninstalled {
    /// How many plugins the host removed.
    removed: usize,
    /// Those it did not remove and still has, each with its words.
    left: Vec<String>,
    /// Its words about a plugin it does not have.
    refusal: Option<String>,
    registration: Registration,
}

/// Removes the registration of dfw-marketplace, in Claude Code only when no plugin comes from it any
/// more: every one of them would go along. For `project` and `local` that scope's only.
fn unregister(
    h: &Host,
    run: &Runner,
    scope: &str,
    plugins: &[String],
) -> Result<Registration, DfwError> {
    if h.id == host::id::CLAUDE {
        if let Some(why) = stays::needed(&claude_dir(), plugins) {
            return Ok(Registration::Kept(why));
        }
    }
    let was_there = stays::is_registered(h);
    let ran = run.run(h.cli.unwrap_or_default(), &stays::removal(scope), true)?;
    let refusal = (ran.status != Some(0)).then(|| host_words(&ran));
    let is_there = stays::is_registered(h);
    Ok(Registration::after(scope, was_there, is_there, refusal))
}

/// Whether `h` still records `plugin` from `market`. A plugin of Copilot that its settings do not
/// name counts when its folder is there.
fn is_recorded(h: &Host, plugin: &str, market: &str, scope: &str) -> bool {
    if h.id == host::id::COPILOT {
        return copilot::installs(plugin)
            .iter()
            .any(|i| i.market == market && i.on.unwrap_or_else(|| i.dir.is_dir()));
    }
    let here = env::current_dir().unwrap_or_default();
    held(h, plugin, Some(Reach::Scope(scope, &here)))
        .iter()
        .any(|i| i.market == market)
}

/// The first line a failed host call printed.
fn host_words(ran: &Ran) -> String {
    let lines = ran.stderr.lines().chain(ran.stdout.lines());
    let first = lines.map(str::trim).find(|l| !l.is_empty());
    stays::shown(first.unwrap_or("the call failed"))
}

fn uninstall_from(
    h: &Host,
    run: &Runner,
    scope: &str,
    market: &str,
    plugins: &[String],
) -> Result<Uninstalled, DfwError> {
    let here = env::current_dir().unwrap_or_default();
    let cli = h.cli.unwrap_or_default();
    // All chosen before the first removal changes what the host has.
    let mut ids = Vec::new();
    for p in plugins {
        let id = if h.id == host::id::COPILOT {
            copilot_id(p, market)
        } else {
            format!("{p}@{market}")
        };
        if market != MARKET {
            let Some(found) = held(h, p, Some(Reach::Scope(scope, &here)))
                .into_iter()
                .find(|i| i.market == market)
            else {
                continue;
            };
            if found.owner != Owner::Ours {
                out(&format!(
                    "{}: left {id} alone, nothing shows that it is dfw's copy.",
                    h.name
                ));
                continue;
            }
        }
        ids.push((p, id));
    }
    let mut done = Uninstalled::default();
    for (plugin, id) in &ids {
        let mut args = vec!["plugin", "uninstall", id];
        if h.id == host::id::CLAUDE {
            args.extend(["--scope", scope]);
        }
        let ran = run.run(cli, &args, true)?;
        if ran.status == Some(0) {
            done.removed += 1;
        } else if is_recorded(h, plugin, market, scope) {
            done.left.push(format!("{id} ({})", host_words(&ran)));
        } else {
            done.refusal.get_or_insert(host_words(&ran));
        }
    }
    // It stays when something is left: removing it could take that along, or stop the next try.
    if market == MARKET && done.left.is_empty() {
        done.registration = unregister(h, run, scope, plugins)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    //! tests/unit/install-paths.test.mjs, the install.mjs cases (the launcher, checks and
    //! upstream bot cases test JavaScript that stays). `install` and `uninstall` themselves run
    //! against fake host CLIs in tests/golden/browser.golden.mjs.
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    /// install: the runtime step says why the engine was not set up (it used to stay silent)
    #[test]
    fn a_failed_engine_setup_prints_its_reason() {
        let ran = |status, stderr: &str| Ran {
            status,
            stderr: stderr.into(),
            ..Ran::default()
        };
        assert_eq!(setup_skipped(&ran(Some(0), "")), None);
        assert_eq!(
            setup_skipped(&ran(
                Some(1),
                "\nImpeccable setup skipped: No Impeccable engine build for Linux without glibc; nothing is downloaded.\n"
            ))
            .as_deref(),
            Some("Impeccable setup skipped: No Impeccable engine build for Linux without glibc; nothing is downloaded.")
        );
        assert_eq!(
            setup_skipped(&ran(None, "")).as_deref(),
            Some("dfw check --setup failed")
        );
    }

    /// install: a host CLI is looked up on PATH, an absolute dfw runs as it is (the Windows
    /// quoting is tested in core::process)
    #[test]
    fn spawn_plan_resolves_bare_names_only() {
        // An absolute path of this platform (`/opt/...` has no drive, so Windows looks it up).
        let own = if cfg!(windows) {
            r"C:\dfw\bin\dfw.exe"
        } else {
            "/opt/dfw/bin/dfw"
        };
        let doctor = args(&["doctor"]);
        assert_eq!(
            spawn_plan(own, &doctor),
            Some(Spawn::direct(own, doctor.clone()))
        );
        assert_eq!(spawn_plan("dfw-no-such-host-cli", &[]), None);
        if cfg!(unix) {
            let spaced = args(&["a b"]);
            let sh = spawn_plan("sh", &spaced).unwrap();
            assert!(Path::new(&sh.cmd).is_absolute() && sh.args == spaced && !sh.shell);
        }
    }

    /// install: marketplace is re-added only when registered from another source
    #[test]
    fn marketplace_is_readded_only_from_another_source() {
        let repo = "tantm97/ai-frontend-design-workflow";
        let list = r#"[{"name":"other","source":"github","repo":"a/b"},{"name":"dfw-marketplace","source":"github","repo":"tantm97/ai-frontend-design-workflow"}]"#;
        use market::{ADD, READD, UPDATE};
        /// A local clone given as the source.
        const CLONE: &str = "./my-clone";
        let action = |list: &str, source: &str| marketplace_action(list, source, MARKET);
        assert_eq!(action(list, repo), UPDATE);
        assert_eq!(
            action(
                list,
                "https://github.com/tantm97/ai-frontend-design-workflow.git"
            ),
            UPDATE
        );
        assert_eq!(action(list, CLONE), READD);
        assert_eq!(action("[]", CLONE), ADD);
        let local = serde_json::json!([{ "name": "dfw-marketplace", "source": "directory", "path": resolve("my-clone").display().to_string() }]).to_string();
        assert_eq!(action(&local, CLONE), UPDATE);
        assert_eq!(action(&local, repo), READD);
        // Older Claude Code without --json: the text listing.
        assert_eq!(
            action("Configured marketplaces:\n  dfw-marketplace\n", "x"),
            UPDATE
        );
        assert_eq!(action("Configured marketplaces:\n", "x"), ADD);
        assert_eq!(action("", "x"), ADD);
        assert_eq!(action("42", "x"), ADD);
    }

    /// plugin-packaging: what `dfw install --host copilot` replaces
    #[test]
    fn old_copilot_installs_are_found_by_folder_and_by_listing() {
        let dir = Path::new("/home/me/.copilot/installed-plugins/dfw-marketplace/dfw");
        /// The plugin manifest at the root, in both layouts.
        const MANIFEST: &str = "plugin.json";
        let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let new_layout = names(&[".claude-plugin", MANIFEST, "hosts", "bin", "dfw.json"]);
        // Already on the one folder, nothing listed: nothing to replace.
        assert!(old_copilot_installs(dir, &new_layout, "").is_empty());
        assert!(
            old_copilot_installs(dir, &[], "[]").is_empty(),
            "not installed"
        );
        // A root hooks.json or agents/ is the two-folder layout.
        for old in [
            &[OLD_HOOKS, MANIFEST, "skills"][..],
            &[OLD_AGENTS, MANIFEST],
        ] {
            assert_eq!(
                old_copilot_installs(dir, &names(old), ""),
                [dir.display().to_string()]
            );
        }
        // Installed directly, or from a dfw-copilot folder; the same copy is named once.
        let direct = r#"[{"name":"dfw","path":"/home/me/.copilot/installed-plugins/_direct/ab12"},{"name":"impeccable","path":"/x/_direct/y"}]"#;
        assert_eq!(
            old_copilot_installs(dir, &new_layout, direct),
            ["/home/me/.copilot/installed-plugins/_direct/ab12"]
        );
        let local = r#"{"plugins":[{"name":"dfw@dfw-marketplace","source":{"path":"C:\\clone\\plugins\\dfw-copilot\\"}}]}"#;
        assert_eq!(
            old_copilot_installs(dir, &new_layout, local),
            [r"C:\clone\plugins\dfw-copilot\"]
        );
        let same =
            serde_json::json!([{ "name": PLUGIN, "path": dir.display().to_string() }]).to_string();
        assert_eq!(
            old_copilot_installs(dir, &names(&[OLD_AGENTS]), &same),
            [dir.display().to_string()]
        );
        // A marketplace install of the one folder, a listing that is not JSON, another plugin.
        let fine = serde_json::json!([{ "name": PLUGIN, "path": dir.display().to_string(), "marketplace": "dfw-marketplace" }]).to_string();
        assert!(old_copilot_installs(dir, &new_layout, &fine).is_empty());
        assert!(old_copilot_installs(dir, &new_layout, "dfw  /x/dfw-copilot").is_empty());
        assert!(old_copilot_installs(
            dir,
            &new_layout,
            r#"[{"name":"dfw-tools","path":"/x/dfw-copilot"}]"#
        )
        .is_empty());
        assert!(old_copilot_installs(
            dir,
            &new_layout,
            r#"[{"name":"dfw","path":"/x/dfw-copilot-notes/a"}]"#
        )
        .is_empty());
    }

    /// doctor: the Copilot dfw folder is missing, installed, or installed with the old layout
    #[test]
    fn doctor_names_the_old_copilot_layout() {
        let dir = crate::core::util::test_dir("copilot-layout");
        assert_eq!(
            copilot_plugin_state(&dir),
            (false, "missing (dfw install --host copilot)".to_string())
        );
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("dfw"), "").unwrap();
        fs::create_dir_all(dir.join("hosts").join("copilot")).unwrap();
        assert_eq!(copilot_plugin_state(&dir), (true, "installed".to_string()));
        fs::write(dir.join(OLD_HOOKS), "{}").unwrap();
        let (ok, state) = copilot_plugin_state(&dir);
        assert!(!ok);
        assert_eq!(
            state,
            "installed with the old two-folder layout (run dfw install --host copilot to replace it)"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unknown_and_planned_hosts_are_refused() {
        let err = resolve_hosts("cursor").unwrap_err();
        assert_eq!(
            err.message(),
            "Cursor support is planned but not available yet. Supported: claude, copilot."
        );
        assert_eq!(
            err.report(),
            err.message(),
            "a user's choice, not an internal error"
        );
        assert!(resolve_hosts("nope")
            .unwrap_err()
            .message()
            .starts_with("Unknown host \"nope\""));
    }

    #[test]
    fn a_missing_program_is_reported_like_spawn_sync() {
        let run = Runner { quiet: true };
        let err = run
            .run("dfw-no-such-host-cli", &["plugin", "list"], true)
            .err()
            .unwrap();
        assert_eq!(
            err.message(),
            "dfw-no-such-host-cli plugin list failed:\nspawnSync dfw-no-such-host-cli ENOENT"
        );
        if cfg!(unix) {
            let err = run
                .run("sh", &["-c", "echo no >&2; exit 3"], false)
                .err()
                .unwrap();
            assert_eq!(err.message(), "sh -c echo no >&2; exit 3 failed:\nno");
            // A host CLI that hangs is stopped, also when the call allows a failure.
            let err = run
                .run_env(
                    "sh",
                    &["-c", "sleep 30"],
                    true,
                    &[],
                    Duration::from_millis(200),
                )
                .err()
                .unwrap();
            assert!(
                err.message()
                    .starts_with("sh -c sleep 30 failed:\nno answer after "),
                "{}",
                err.message()
            );
            assert_eq!(
                run.run("sh", &["-c", "echo out; exit 3"], true)
                    .unwrap()
                    .stdout,
                "out\n"
            );
        }
    }
}
