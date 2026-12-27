//! Which marketplace dfw came from. dfw is published in [`MARKETPLACE_NAME`], and any other
//! marketplace may carry the same plugins under its own name. The hosts record where a plugin came
//! from, so the name is read from their files and never from a setting of dfw.
//!
//! The name `dfw` proves nothing: anybody may call a plugin so. dfw removes, replaces or turns off
//! only what is provably its own ([`Owner`]): a plugin of the marketplace [`MARKETPLACE_NAME`], or
//! one whose installed files carry dfw's marks. What cannot be told is left alone and named.
//!
//! Also here: whether the hooks of an installed dfw run in Claude Code ([`claude_state`]).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::host_settings::{Dialect, Settings};
use super::paths::{canonicalize, manifest_path, resolve, same_place};
use super::util::MARKETPLACE_NAME;

/// The name of dfw's own plugin, in every marketplace.
pub const PLUGIN: &str = "dfw";

/// The settings key, in Claude Code and in Copilot, that turns plugins on and off by id.
pub const ENABLED_PLUGINS: &str = "enabledPlugins";

/// The settings key, in Claude Code and in Copilot, that stops every hook.
pub const DISABLE_ALL_HOOKS: &str = "disableAllHooks";
/// The key of Claude Code's managed settings that stops the hooks an organization did not put there.
const MANAGED_HOOKS_ONLY: &str = "allowManagedHooksOnly";

/// The keys of Claude Code's `installed_plugins.json`:
/// `{ plugins: { "<plugin>@<marketplace>": [{ scope, projectPath, installPath }] } }`.
pub mod installed {
    pub const PLUGINS: &str = "plugins";
    pub const SCOPE: &str = "scope";
    /// The folder of a `project` or `local` install.
    pub const PROJECT_PATH: &str = "projectPath";
    pub const INSTALL_PATH: &str = "installPath";
}

/// The scopes Claude Code installs a plugin for.
pub mod scope {
    pub const USER: &str = "user";
    /// One folder, for everybody who works in it, or for this user alone.
    pub const PROJECT: &str = "project";
    pub const LOCAL: &str = "local";
    /// By an organization; no command of the user removes it.
    pub const MANAGED: &str = "managed";
    /// Those a user can name.
    pub const OF_A_USER: [&str; 3] = [USER, PROJECT, LOCAL];
}

/// The settings key, in Claude Code and in Copilot, of the marketplaces a user added.
pub const EXTRA_KNOWN_MARKETPLACES: &str = "extraKnownMarketplaces";

/// The keys read from a plugin manifest and from a marketplace file.
mod manifest {
    pub const NAME: &str = "name";
    pub const DEPENDENCIES: &str = "dependencies";
    /// The plugins of a marketplace file, and the folder of one.
    pub const PLUGINS: &str = "plugins";
    pub const SOURCE: &str = "source";
    /// The folder of a marketplace added from one.
    pub const PATH: &str = "path";
}

/// The kind of a source that is a folder.
const DIRECTORY: &str = "directory";

/// Whether a `--source` is written as a path, as the hosts tell a folder from `owner/repo`.
pub fn is_path(source: &str) -> bool {
    let mut chars = source.chars();
    let drive = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('/' | '\\'));
    drive || source.starts_with(['.', '/', '~', '\\'])
}

/// Whether `name` may be a marketplace: it becomes a folder name and an argument of a host CLI.
pub fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// JSON of a file another program owns, for a look up where a missing or broken one says nothing.
pub fn read_loose(file: &Path) -> Value {
    Settings::read(file, Dialect::Json).map_or(Value::Null, |s| s.value)
}

/// Whether an installed plugin is dfw's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Ours,
    /// Somebody else's plugin of the same name.
    Stranger,
    /// Its files are not there to look at.
    Unknown,
}

/// Two of the design skills every version of dfw depends on.
const DEPENDS_ON: [&str; 2] = ["impeccable", "hallmark"];

/// Whether `dir` holds dfw's plugin: named dfw, with dfw's dependencies in `dfw.json` (every host)
/// or in the manifest.
pub fn is_dfw(dir: &Path) -> bool {
    let Some(manifest) = manifest_path(dir).map(|f| read_loose(&f)) else {
        return false;
    };
    let depends = |v: &Value| {
        v.get(manifest::DEPENDENCIES)
            .and_then(Value::as_array)
            .is_some_and(|list| DEPENDS_ON.iter().all(|d| list.iter().any(|x| x == d)))
    };
    manifest.get(manifest::NAME).and_then(Value::as_str) == Some(PLUGIN)
        && (depends(&manifest) || depends(&read_loose(&dir.join("dfw.json"))))
}

/// Whether `dir` holds dfw's adapted copy of a design skill, by the two files its build writes.
fn is_dfw_skill(dir: &Path) -> bool {
    dir.join("UPSTREAM.json").is_file()
        && fs::read_to_string(dir.join("MODIFICATIONS.md"))
            .is_ok_and(|text| text.contains("in the dfw-marketplace repository"))
}

/// Whose the plugin called `plugin` of `market` is, from the folder it is installed in.
pub fn owner_of(plugin: &str, market: &str, dir: Option<&Path>) -> Owner {
    if market == MARKETPLACE_NAME {
        return Owner::Ours;
    }
    let ours = |dir: &Path| {
        if plugin == PLUGIN {
            is_dfw(dir)
        } else {
            is_dfw_skill(dir)
        }
    };
    match dir.filter(|d| d.is_dir()) {
        None => Owner::Unknown,
        Some(dir) if ours(dir) => Owner::Ours,
        Some(_) => Owner::Stranger,
    }
}

/// `<plugin>@<marketplace>` in two parts.
fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once('@')
}

/// The marketplaces of the ids `<plugin>@<marketplace>`, the default first, then by name.
pub fn marketplaces_of<'a>(ids: impl Iterator<Item = &'a String>, plugin: &str) -> Vec<String> {
    let mut names: Vec<String> = ids
        .filter_map(|id| split_id(id))
        .filter(|(p, market)| *p == plugin && is_name(market))
        .map(|(_, market)| market.to_string())
        .collect();
    names.sort_by_key(|n| (n != MARKETPLACE_NAME, n.clone()));
    names.dedup();
    names
}

/// Claude Code's list of installed plugins.
pub fn installed_plugins_file(claude: &Path) -> PathBuf {
    claude.join("plugins").join("installed_plugins.json")
}

pub fn known_marketplaces_file(claude: &Path) -> PathBuf {
    claude.join("plugins").join("known_marketplaces.json")
}

/// Whether Claude Code has `market` registered; a file that cannot be read does not deny it.
pub fn is_known(claude: &Path, market: &str) -> bool {
    Settings::read(&known_marketplaces_file(claude), Dialect::Json)
        .is_some_and(|known| known.broken.is_some() || known.value.get(market).is_some())
}

/// Where a host has a marketplace from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The folder, `owner/repo` or address.
    pub place: String,
    pub is_folder: bool,
    /// The branch or tag it is pinned to.
    pub pin: Option<String>,
    /// The commit it is pinned to.
    pub sha: Option<String>,
}

impl Source {
    /// The branch, tag or commit it is pinned to: the host looks at nothing else for an update.
    pub fn pinned_to(&self) -> Option<&str> {
        let pin = self.pin.as_deref().or(self.sha.as_deref());
        pin.filter(|_| !self.is_folder)
    }

    /// As it is written after `marketplace add`.
    pub fn written(&self) -> String {
        match self.pin.as_ref().or(self.sha.as_ref()) {
            Some(pin) => format!("{}#{pin}", self.place),
            None => self.place.clone(),
        }
    }
}

/// The source in an entry `{ source: { source: "directory" | "github" | ..., path | repo | url, ref,
/// sha } }`, which both hosts write.
pub fn source_of(entry: &Value) -> Option<Source> {
    let source = entry.get(manifest::SOURCE)?;
    let text = |key: &str| source.get(key).and_then(Value::as_str);
    let is_folder = text(manifest::SOURCE) == Some(DIRECTORY);
    // The path of a repository is the marketplace's place inside it.
    let keys = if is_folder {
        [manifest::PATH, "repo", "url"]
    } else {
        ["repo", "url", manifest::PATH]
    };
    let place = keys.into_iter().find_map(text)?;
    Some(Source {
        place: place.to_string(),
        is_folder,
        pin: text("ref").map(str::to_string),
        sha: text("sha").map(str::to_string),
    })
}

/// The source Claude Code has `market` from, when its file says so.
pub fn marketplace_source(claude: &Path, market: &str) -> Option<Source> {
    source_of(read_loose(&known_marketplaces_file(claude)).get(market)?)
}

/// A plugin Claude Code has installed from one marketplace, for one scope and folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    pub name: String,
    pub scope: String,
    /// The folder of a `project` or `local` install.
    pub project: Option<PathBuf>,
}

impl Used {
    pub fn counts(&self, reach: Reach) -> bool {
        counts(&self.scope, self.project.as_deref(), reach)
    }
}

/// Everything Claude Code has installed from `market`, in every scope and for every folder: what
/// it loses when the marketplace goes. An error says that the list cannot be read or understood.
pub fn plugins_from(claude: &Path, market: &str) -> Result<Vec<Used>, String> {
    let Some(list) = Settings::read(&installed_plugins_file(claude), Dialect::Json) else {
        return Ok(Vec::new());
    };
    if let Some(why) = list.unreadable() {
        return Err(why);
    }
    let odd = || {
        format!(
            "{} cannot be read (not a list dfw knows)",
            list.file.display()
        )
    };
    let plugins = list
        .value
        .get(installed::PLUGINS)
        .and_then(Value::as_object);
    let mut used = Vec::new();
    for (id, entries) in plugins.ok_or_else(odd)? {
        let Some((name, _)) = split_id(id).filter(|(_, m)| *m == market) else {
            continue;
        };
        for entry in entries.as_array().ok_or_else(odd)? {
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            used.push(Used {
                name: name.to_string(),
                scope: text(installed::SCOPE).unwrap_or(scope::USER).to_string(),
                project: text(installed::PROJECT_PATH).map(PathBuf::from),
            });
        }
    }
    Ok(used)
}

/// One install Claude Code has recorded.
#[derive(Debug, Clone)]
pub struct Install {
    pub market: String,
    pub owner: Owner,
    /// `user`, `project`, `local` (or `managed`).
    pub scope: String,
    /// The folder of a `project` or `local` install.
    pub project: Option<PathBuf>,
    /// Where its files should be.
    dir: Option<PathBuf>,
}

/// Which installs count for a question.
#[derive(Clone, Copy)]
pub enum Reach<'a> {
    /// Those a session in this folder has.
    Here(&'a Path),
    /// Those of one `--scope`, for this folder.
    Scope(&'a str, &'a Path),
}

impl Install {
    pub fn counts(&self, reach: Reach) -> bool {
        counts(&self.scope, self.project.as_deref(), reach)
    }
}

/// Whether an install for `scope`, and for the folder `project`, is one of `reach`.
fn counts(scope: &str, project: Option<&Path>, reach: Reach) -> bool {
    let of = |folder: &Path| {
        !matches!(scope, scope::PROJECT | scope::LOCAL)
            || project.is_some_and(|p| same_place(p, folder))
    };
    match reach {
        Reach::Here(folder) => of(folder),
        Reach::Scope(asked, folder) => scope == asked && of(folder),
    }
}

/// Every install of `plugin` in Claude Code, the default marketplace first.
pub fn claude_installs(claude: &Path, plugin: &str) -> Vec<Install> {
    let list = read_loose(&installed_plugins_file(claude));
    let Some(plugins) = list.get(installed::PLUGINS).and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for market in marketplaces_of(plugins.keys(), plugin) {
        let entries = plugins
            .get(&format!("{plugin}@{market}"))
            .and_then(Value::as_array);
        for entry in entries.into_iter().flatten() {
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            let recorded = text(installed::INSTALL_PATH).map(PathBuf::from);
            let dir = match recorded {
                Some(dir) if !dir.is_dir() => in_place(claude, &market, plugin).or(Some(dir)),
                dir => dir,
            };
            found.push(Install {
                owner: owner_of(plugin, &market, dir.as_deref()),
                market: market.clone(),
                scope: text(installed::SCOPE).unwrap_or(scope::USER).to_string(),
                project: text(installed::PROJECT_PATH).map(PathBuf::from),
                dir,
            });
        }
    }
    found
}

/// The plugin's folder in a marketplace that Claude Code reads in place (one added from a folder):
/// it loads from there also when the cached copy is gone.
fn in_place(claude: &Path, market: &str, plugin: &str) -> Option<PathBuf> {
    let known = read_loose(&known_marketplaces_file(claude));
    let source = known.get(market)?.get(manifest::SOURCE)?;
    if source.get(manifest::SOURCE)?.as_str()? != DIRECTORY {
        return None;
    }
    folder_in(Path::new(source.get(manifest::PATH)?.as_str()?), plugin)
}

/// The folder of a plugin in a marketplace folder, as its marketplace file says.
pub fn folder_in(market_dir: &Path, plugin: &str) -> Option<PathBuf> {
    FILES.iter().find_map(|f| {
        let file = read_loose(&market_dir.join(f));
        let entry = file
            .get(manifest::PLUGINS)?
            .as_array()?
            .iter()
            .find(|p| p.get(manifest::NAME).and_then(Value::as_str) == Some(plugin))?;
        let dir = resolve(market_dir.join(entry.get(manifest::SOURCE)?.as_str()?));
        dir.is_dir().then_some(dir)
    })
}

/// The marketplaces of dfw's own installs that count, each once, the default first.
pub fn own_marketplaces(installs: &[Install], reach: Reach) -> Vec<String> {
    let mut names: Vec<String> = installs
        .iter()
        .filter(|i| i.owner == Owner::Ours && i.counts(reach))
        .map(|i| i.market.clone())
        .collect();
    names.dedup();
    names
}

/// The folder of `plugin` from `market` that Claude Code uses for a session in `project`: an install
/// for that folder wins over one for the user.
pub fn installed_dir(claude: &Path, plugin: &str, market: &str, project: &Path) -> Option<PathBuf> {
    claude_installs(claude, plugin)
        .into_iter()
        .filter(|i| i.market == market && i.counts(Reach::Here(project)))
        .min_by_key(|i| !matches!(i.scope.as_str(), scope::PROJECT | scope::LOCAL))?
        .dir
}

/// The marketplace named by the path of the running plugin, `<base>/<marketplace>/dfw[/...]`.
fn from_path(own_root: Option<&Path>, base: &Path) -> Option<String> {
    let (own, base) = (canonicalize(own_root?).ok()?, canonicalize(base).ok()?);
    let mut parts = own.strip_prefix(&base).ok()?.components();
    let market = parts.next()?.as_os_str().to_str()?.to_string();
    (is_name(&market) && parts.next()?.as_os_str() == PLUGIN).then_some(market)
}

/// The marketplaces to look for Claude Code's copy of a design skill in: the one the running dfw
/// came from, then those dfw is installed from for `project`, then the default. dfw runs scripts it
/// finds there, so an install for another project does not count.
pub fn claude_search(claude: &Path, own_root: Option<&Path>, project: &Path) -> Vec<String> {
    let mut names: Vec<String> = from_path(own_root, &claude.join("plugins").join("cache"))
        .into_iter()
        .collect();
    let installs = claude_installs(claude, PLUGIN);
    for name in own_marketplaces(&installs, Reach::Here(project))
        .into_iter()
        .chain([MARKETPLACE_NAME.to_string()])
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Where a marketplace folder keeps its own description: Claude Code's file, then Copilot's.
const FILES: [&str; 2] = [
    ".claude-plugin/marketplace.json",
    ".github/plugin/marketplace.json",
];

/// The name a marketplace folder gives itself, when it says a usable one.
pub fn name_of_folder(dir: &Path) -> Option<String> {
    FILES.iter().find_map(|f| {
        read_loose(&dir.join(f))
            .get(manifest::NAME)
            .and_then(Value::as_str)
            .filter(|n| is_name(n))
            .map(str::to_string)
    })
}

/// Why the hooks of an installed dfw are not known to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// They do not run.
    Off(String),
    /// Something could not be read, or is not understood.
    Unsure(String),
}

/// `<id> is turned off in <file>`, with the fix.
pub fn turned_off(id: &str, file: &Path) -> String {
    format!(
        "{id} is turned off in {} (set it to true there)",
        file.display()
    )
}

/// Claude Code's settings files for a session in `folder`, there or not, the strongest first.
pub fn settings_files(claude: &Path, folder: &Path) -> [(&'static str, PathBuf); 3] {
    let own = folder.join(".claude");
    [
        (scope::LOCAL, own.join("settings.local.json")),
        (scope::PROJECT, own.join("settings.json")),
        (scope::USER, claude.join("settings.json")),
    ]
}

/// Claude Code's settings for a session in `folder`, the strongest first: local, project, user.
fn settings_of(claude: &Path, folder: &Path) -> Vec<Settings> {
    settings_files(claude, folder)
        .iter()
        .filter_map(|(_, file)| Settings::read(file, Dialect::Json))
        .collect()
}

/// The files of Claude Code's managed settings, there or not. The macOS profiles are not JSON, so one
/// that is there counts as a file that cannot be read. The registry of Windows is not looked at.
pub fn managed_files(claude: &Path) -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(env::var_os("ProgramFiles").unwrap_or_default()).join("ClaudeCode")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Library/Application Support/ClaudeCode")
    } else {
        PathBuf::from("/etc/claude-code")
    };
    let mut files = vec![
        claude.join("remote-settings.json"),
        base.join("managed-settings.json"),
    ];
    let more = fs::read_dir(base.join("managed-settings.d"));
    files.extend(more.into_iter().flatten().flatten().map(|e| e.path()));
    if cfg!(target_os = "macos") {
        let profiles = Path::new("/Library/Managed Preferences");
        let user = env::var_os("USER").unwrap_or_default();
        for dir in [profiles.to_path_buf(), profiles.join(user)] {
            files.push(dir.join("com.anthropic.claudecode.plist"));
        }
    }
    files
}

/// What the settings, strongest first, say against hooks in general.
pub fn hooks_stopped(settings: &[Settings]) -> Vec<Why> {
    let mut found: Vec<Why> = settings
        .iter()
        .filter_map(Settings::unreadable)
        .map(Why::Unsure)
        .collect();
    let named = settings
        .iter()
        .filter_map(|s| Some((s.value.get(DISABLE_ALL_HOOKS)?, &s.file)))
        .collect::<Vec<_>>();
    if let Some((value, file)) = named.iter().find(|(v, _)| **v != Value::Bool(false)) {
        let text = format!(
            "\"{DISABLE_ALL_HOOKS}\" is {value} in {} (set it to false there)",
            file.display()
        );
        // Only the strongest file decides, when the host accepts it.
        found.push(if **value == Value::Bool(true) && named[0].1 == *file {
            Why::Off(text)
        } else {
            Why::Unsure(text)
        });
    }
    found
}

/// What the managed settings say against the hooks of dfw.
fn managed_stops(files: &[PathBuf]) -> Vec<Why> {
    let settings: Vec<Settings> = files
        .iter()
        .filter_map(|f| Settings::read(f, Dialect::Json))
        .collect();
    let mut found = hooks_stopped(&settings);
    for s in &settings {
        // `false` is the default. With `true`, a plugin that the same settings turn on still runs.
        let only = s.value.get(MANAGED_HOOKS_ONLY);
        if let Some(value) = only.filter(|v| **v != Value::Bool(false)) {
            found.push(Why::Unsure(format!(
                "\"{MANAGED_HOOKS_ONLY}\" is {value} in the managed settings {}",
                s.file.display()
            )));
        }
    }
    found
}

/// How dfw stands in Claude Code for a session in one folder.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The marketplace of dfw's own install that is reported; `None` when there is none.
    pub market: Option<String>,
    /// Why its hooks do not run, or may not; empty only when Claude Code says that it loads dfw and
    /// no settings file stops hooks.
    pub problems: Vec<Why>,
    /// The marketplaces of every dfw of its own that is turned on for the folder.
    pub active: Vec<String>,
}

/// The keys of a row of `claude plugin list --json`.
mod row {
    pub const ID: &str = "id";
    pub const ENABLED: &str = "enabled";
    /// Why Claude Code does not load it, in words, with the fix.
    pub const ERRORS: &str = "errors";
}

/// The rows of `claude plugin list --json`, or why there are none.
pub type Listed = Result<Vec<Value>, String>;

/// Whether the hooks of dfw run in a session in `folder`, and if not, why. `ask` gives what Claude
/// Code itself says for that folder; it is asked only when dfw is installed. The files give the
/// reason, and what the list does not show: `disableAllHooks` and the `managed` settings. Without an
/// answer nothing proves that the hooks run, so there is always a problem then.
///
/// Settings given on the command line, and what a running session has loaded, are not known here.
pub fn claude_state(
    claude: &Path,
    folder: &Path,
    managed: &[PathBuf],
    ask: impl FnOnce() -> Listed,
) -> State {
    let mut own = claude_installs(claude, PLUGIN);
    own.retain(|i| i.owner == Owner::Ours);
    if own.is_empty() {
        return State::default();
    }
    let settings = settings_of(claude, folder);
    let listed = ask();
    let mut state = State::default();
    let mut best: Option<(u8, State)> = None;
    for install in own {
        let here = install.counts(Reach::Here(folder));
        let mut problems = install_problems(&settings, &listed, &install, folder);
        let rank = match (problems.is_empty(), here) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        let id = format!("{PLUGIN}@{}", install.market);
        let on = match &listed {
            Ok(rows) => rows.iter().any(|r| is_row(r, &id) && enabled(r)),
            Err(_) => here && named(&settings, &id).is_some_and(|(on, _)| on),
        };
        if on && !state.active.contains(&install.market) {
            state.active.push(install.market.clone());
        }
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            problems.extend(hooks_stopped(&settings));
            problems.extend(managed_stops(managed));
            let market = Some(install.market);
            best = Some((
                rank,
                State {
                    market,
                    problems,
                    active: Vec::new(),
                },
            ));
        }
    }
    if let Some((_, found)) = best {
        state.market = found.market;
        state.problems = found.problems;
    }
    state
}

fn is_row(row: &Value, id: &str) -> bool {
    row.get(row::ID).and_then(Value::as_str) == Some(id)
}

fn enabled(row: &Value) -> bool {
    row.get(row::ENABLED) == Some(&Value::Bool(true))
}

/// What the strongest settings file that names `id` says: whether it is on, and the file. Only
/// `true` is on.
fn named<'a>(settings: &'a [Settings], id: &str) -> Option<(bool, &'a Path)> {
    settings.iter().find_map(|s| {
        let on = s.value.get(ENABLED_PLUGINS)?.get(id)?;
        Some((on == &Value::Bool(true), s.file.as_path()))
    })
}

/// What speaks against one install, besides what stops every hook.
fn install_problems(
    settings: &[Settings],
    listed: &Listed,
    install: &Install,
    folder: &Path,
) -> Vec<Why> {
    if !install.counts(Reach::Here(folder)) {
        return vec![Why::Off(
            "it is installed for another project only (dfw install --host claude)".to_string(),
        )];
    }
    let id = format!("{PLUGIN}@{}", install.market);
    let off = || {
        Why::Off(match named(settings, &id) {
            Some((false, file)) => turned_off(&id, file),
            _ => format!("{id} is not turned on (claude plugin enable {id})"),
        })
    };
    if let Some(dir) = install.dir.as_deref().filter(|d| !d.is_dir()) {
        return vec![Why::Off(format!(
            "its folder {} is gone (dfw install --host claude)",
            dir.display()
        ))];
    }
    let rows = match listed {
        Ok(rows) => rows,
        Err(why) => {
            let silent = Why::Unsure(format!("\"claude plugin list --json\" {why}"));
            return match named(settings, &id) {
                Some((true, _)) => vec![silent],
                _ => vec![off(), silent],
            };
        }
    };
    let rows: Vec<&Value> = rows.iter().filter(|r| is_row(r, &id)).collect();
    if rows.is_empty() {
        return vec![Why::Unsure(format!(
            "\"claude plugin list --json\" does not name {id}"
        ))];
    }
    let mut problems = Vec::new();
    for row in rows.into_iter().filter(|r| enabled(r)) {
        match row.get(row::ERRORS) {
            None => return Vec::new(),
            Some(Value::Array(none)) if none.is_empty() => return Vec::new(),
            Some(errors) => {
                let texts: Vec<String> = match errors {
                    Value::Array(list) => list.iter().map(words).collect(),
                    one => vec![words(one)],
                };
                problems.push(Why::Unsure(format!(
                    "Claude Code reports: {}",
                    texts.join("; ")
                )));
            }
        }
    }
    if problems.is_empty() {
        problems.push(off());
    }
    problems
}

fn words(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::test_dir::TestDir;
    use crate::core::util::test_dir;
    use serde_json::json;

    const ACME: &str = "acme";
    const TOOLS: &str = "deploy-tools";
    const HALLMARK: &str = "hallmark";
    const USER: &str = "user";
    const PROJECT: &str = "project";
    const SETTINGS: &str = "settings.json";
    /// How [`problems`] writes the two kinds of [`Why`].
    const OFF: &str = "off";
    const UNSURE: &str = "unsure";
    const TRUE: &str = "true";

    #[test]
    fn a_marketplace_name_is_a_plain_word() {
        for good in [MARKETPLACE_NAME, ACME, "a.b_c-1", "9x"] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "", ".", "..", "-x", "_direct", "a/b", r"a\b", "a@b", "a b", "é",
        ] {
            assert!(!is_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_marketplace_is_used_from_every_scope_and_folder() {
        let home = Home::new("market-used");
        assert_eq!(plugins_from(&home.claude, ACME), Ok(vec![]), "no list");
        let gone = home.tmp.join("gone");
        let mut two = home.entry(PROJECT, &gone, &gone);
        let managed = json!({ (installed::SCOPE): scope::MANAGED });
        two.as_array_mut().unwrap().push(managed);
        home.list(&json!({
            (format!("{HALLMARK}@{ACME}")): two,
            (format!("{PLUGIN}@{ACME}")): [],
            (format!("{PLUGIN}@{TOOLS}")): home.entry(USER, &home.here, &gone),
        }));
        let used = |scope: &str, project: Option<&Path>| Used {
            name: HALLMARK.to_string(),
            scope: scope.to_string(),
            project: project.map(Path::to_path_buf),
        };
        assert_eq!(
            plugins_from(&home.claude, ACME),
            Ok(vec![used(PROJECT, Some(&gone)), used(scope::MANAGED, None)])
        );
        // Nothing is not the same as not known.
        let flat = r#"{"plugins":{"x@acme":{}}}"#;
        for odd in ["", "{}", "[]", "{", r#"{"plugins":[]}"#, flat] {
            fs::write(installed_plugins_file(&home.claude), odd).unwrap();
            let why = plugins_from(&home.claude, ACME).unwrap_err();
            assert!(why.contains("cannot be read"), "{odd}: {why}");
        }
    }

    #[test]
    fn a_marketplace_is_known_when_its_file_says_so_or_cannot_be_read() {
        let home = Home::new("market-known");
        let file = known_marketplaces_file(&home.claude);
        assert!(!is_known(&home.claude, ACME), "no file");
        for (text, known) in [("{}", false), (r#"{"acme":{}}"#, true), ("{", true)] {
            fs::write(&file, text).unwrap();
            assert_eq!(is_known(&home.claude, ACME), known, "{text}");
        }
    }

    #[test]
    fn a_folder_is_written_as_a_path() {
        for path in [
            "./m",
            "../m",
            "/m",
            "~/m",
            ".",
            r"C:\m",
            "c:/m",
            r"\\server\m",
        ] {
            assert!(is_path(path), "{path}");
        }
        for other in ["owner/repo", "https://github.com/a/b", "m", ""] {
            assert!(!is_path(other), "{other}");
        }
    }

    /// A Claude Code home with the folders of its plugins, and two projects.
    struct Home {
        tmp: TestDir,
        claude: PathBuf,
        here: PathBuf,
        there: PathBuf,
    }

    impl Home {
        fn new(name: &str) -> Self {
            let tmp = test_dir(name);
            let [claude, here, there] = ["claude", "here", "there"].map(|d| tmp.join(d));
            fs::create_dir_all(claude.join("plugins")).unwrap();
            fs::create_dir_all(here.join(".claude")).unwrap();
            fs::create_dir_all(&there).unwrap();
            Home {
                tmp,
                claude,
                here,
                there,
            }
        }

        /// The folder of an installed plugin; dfw's own when `ours`.
        fn plugin(&self, name: &str, market: &str, ours: bool) -> PathBuf {
            let dir = self.tmp.join(market).join(name);
            let manifest = dir.join(crate::core::paths::CLAUDE_MANIFEST);
            fs::create_dir_all(manifest.parent().unwrap()).unwrap();
            let deps = if ours && name == PLUGIN {
                json!([HALLMARK, "impeccable"])
            } else {
                json!([])
            };
            fs::write(
                &manifest,
                json!({ (manifest::NAME): name, (manifest::DEPENDENCIES): deps }).to_string(),
            )
            .unwrap();
            if ours && name != PLUGIN {
                fs::write(dir.join("UPSTREAM.json"), "{}").unwrap();
                let text = "adapted by overlays in the dfw-marketplace repository.";
                fs::write(dir.join("MODIFICATIONS.md"), text).unwrap();
            }
            dir
        }

        fn list(&self, plugins: &Value) {
            let text = json!({ (installed::PLUGINS): plugins }).to_string();
            fs::write(installed_plugins_file(&self.claude), text).unwrap();
        }

        fn entry(&self, scope: &str, project: &Path, dir: &Path) -> Value {
            json!([{ (installed::SCOPE): scope, (installed::PROJECT_PATH): project, (installed::INSTALL_PATH): dir }])
        }

        fn own(&self, reach: Reach) -> Vec<String> {
            own_marketplaces(&claude_installs(&self.claude, PLUGIN), reach)
        }
    }

    #[test]
    fn a_plugin_is_dfws_own_only_with_proof() {
        let h = Home::new("market-owner");
        let owner = |plugin: &str, market: &str, dir: &Path| owner_of(plugin, market, Some(dir));
        assert_eq!(
            owner(PLUGIN, ACME, &h.plugin(PLUGIN, ACME, true)),
            Owner::Ours
        );
        let stranger = h.plugin(PLUGIN, TOOLS, false);
        assert_eq!(owner(PLUGIN, TOOLS, &stranger), Owner::Stranger);
        // Copilot's manifest names no dependencies; dfw.json does.
        let deps = json!({ (manifest::DEPENDENCIES): DEPENDS_ON }).to_string();
        fs::write(stranger.join("dfw.json"), deps).unwrap();
        assert_eq!(owner(PLUGIN, TOOLS, &stranger), Owner::Ours);
        assert_eq!(owner(PLUGIN, ACME, &h.tmp.join("gone")), Owner::Unknown);
        assert_eq!(owner_of(PLUGIN, ACME, None), Owner::Unknown);
        assert_eq!(owner_of(PLUGIN, MARKETPLACE_NAME, None), Owner::Ours);
        assert_eq!(
            owner(HALLMARK, ACME, &h.plugin(HALLMARK, ACME, true)),
            Owner::Ours
        );
        assert_eq!(
            owner(HALLMARK, TOOLS, &h.plugin(HALLMARK, TOOLS, false)),
            Owner::Stranger
        );
    }

    #[test]
    fn an_install_counts_for_its_scope_and_its_folder() {
        let h = Home::new("market-reach");
        let (ours, not) = (h.plugin(PLUGIN, ACME, true), h.plugin(PLUGIN, TOOLS, false));
        h.list(&json!({
            "dfw@acme": h.entry(PROJECT, &h.there, &ours),
            "dfw@deploy-tools": h.entry(USER, &h.there, &not),
            "dfw@../up": [{}],
        }));
        assert!(h.own(Reach::Here(&h.here)).is_empty());
        assert_eq!(h.own(Reach::Here(&h.there)), [ACME]);
        assert_eq!(h.own(Reach::Scope(PROJECT, &h.there)), [ACME]);
        assert!(h.own(Reach::Scope(USER, &h.there)).is_empty());
        assert_eq!(claude_search(&h.claude, None, &h.here), [MARKETPLACE_NAME]);
        assert_eq!(
            claude_search(&h.claude, None, &h.there),
            [ACME, MARKETPLACE_NAME]
        );
        // An install for the user reaches every folder, and the default comes first.
        h.list(&json!({ "dfw@acme": h.entry(USER, &h.there, &ours), "dfw@dfw-marketplace": [{}] }));
        assert_eq!(h.own(Reach::Here(&h.here)), [MARKETPLACE_NAME, ACME]);
        fs::write(installed_plugins_file(&h.claude), "{ broken").unwrap();
        assert!(claude_installs(&h.claude, PLUGIN).is_empty());
    }

    #[test]
    fn a_marketplace_read_in_place_proves_a_plugin_whose_copy_is_gone() {
        let h = Home::new("market-in-place");
        let dir = h.plugin(PLUGIN, ACME, true);
        let market = dir.parent().unwrap();
        fs::create_dir_all(market.join(".claude-plugin")).unwrap();
        let file = json!({ (manifest::PLUGINS): [{ (manifest::NAME): PLUGIN, (manifest::SOURCE): "./dfw" }] });
        fs::write(market.join(FILES[0]), file.to_string()).unwrap();
        h.list(&json!({ "dfw@acme": h.entry(USER, &h.here, &h.tmp.join("gone")) }));
        assert!(h.own(Reach::Here(&h.here)).is_empty());
        let known = |kind: &str| {
            let source = json!({ (manifest::SOURCE): kind, (manifest::PATH): market });
            let text = json!({ (ACME): { (manifest::SOURCE): source } }).to_string();
            fs::write(h.claude.join("plugins/known_marketplaces.json"), text).unwrap();
        };
        known("directory");
        assert_eq!(h.own(Reach::Here(&h.here)), [ACME]);
        known("github");
        assert!(h.own(Reach::Here(&h.here)).is_empty());
    }

    /// What `claude plugin list --json` says of `id`, with its errors.
    fn listed(id: &str, on: bool, errors: &Value) -> Value {
        json!({ (row::ID): id, (row::ENABLED): on, (row::ERRORS): errors })
    }

    const ID: &str = "dfw@acme";

    /// The problems of `dfw@acme` for a session in `here`, as text: `off: ...` or `unsure: ...`.
    fn problems(h: &Home, answer: Listed, managed: &[PathBuf]) -> Vec<String> {
        let state = claude_state(&h.claude, &h.here, managed, || answer);
        assert_eq!(state.market.as_deref(), Some(ACME));
        let text = |why: &Why| match why {
            Why::Off(t) => format!("{OFF}: {t}"),
            Why::Unsure(t) => format!("{UNSURE}: {t}"),
        };
        state.problems.iter().map(text).collect()
    }

    fn assert_why(found: &[String], kind: &str, part: &str) {
        let good = found.len() == 1 && found[0].starts_with(kind) && found[0].contains(part);
        assert!(good, "{kind} {part}: {found:?}");
    }

    /// `dfw@acme` for the user, turned on in the user's settings.
    fn with_dfw(name: &str) -> Home {
        let h = Home::new(name);
        let dir = h.plugin(PLUGIN, ACME, true);
        h.list(&json!({ (ID): h.entry(USER, &h.here, &dir) }));
        h.user(&json!({ (ENABLED_PLUGINS): { (ID): true } }).to_string());
        h
    }

    impl Home {
        fn user(&self, text: &str) {
            fs::write(self.claude.join(SETTINGS), text).unwrap();
        }
        fn project(&self, text: &str) {
            fs::write(self.here.join(".claude").join(SETTINGS), text).unwrap();
        }
    }

    #[test]
    fn only_claude_code_itself_proves_that_the_hooks_run() {
        let h = with_dfw("market-state");
        let yes = || Ok(vec![listed(ID, true, &json!([]))]);
        assert!(problems(&h, yes(), &[]).is_empty());
        // The files say yes; the list says no, reports a problem, does not name dfw, or is silent.
        let no = || Ok(vec![listed(ID, false, &json!([]))]);
        assert_why(
            &problems(&h, no(), &[]),
            OFF,
            "claude plugin enable dfw@acme",
        );
        let gone = json!(["Dependency \"hallmark@acme\" is not installed"]);
        let reported = Ok(vec![listed(ID, true, &gone)]);
        assert_why(&problems(&h, reported, &[]), UNSURE, "hallmark@acme");
        let other = Ok(vec![listed("dfw@tools", true, &json!([]))]);
        assert_why(&problems(&h, other, &[]), UNSURE, "does not name dfw@acme");
        let odd = Ok(vec![json!({ (row::ID): ID, (row::ENABLED): "yes" })]);
        assert_why(&problems(&h, odd, &[]), OFF, ID);
        let silent = || Err("failed".to_string());
        assert_why(&problems(&h, silent(), &[]), UNSURE, "--json\" failed");
        // Without an answer the files still give the reason.
        for value in ["false", "[]", "1"] {
            h.project(&format!(
                "\u{feff}{{\"{ENABLED_PLUGINS}\":{{\"{ID}\":{value}}}}}"
            ));
            let found = problems(&h, silent(), &[]);
            assert!(
                found[0].starts_with("off: dfw@acme is turned off in"),
                "{found:?}"
            );
        }
        // The list knows better than the files which of them count.
        assert!(problems(&h, yes(), &[]).is_empty());
        let state = claude_state(&h.claude, &h.here, &[], yes);
        assert_eq!(state.active, [ACME]);
    }

    #[test]
    fn what_the_list_does_not_show_is_read_from_the_files() {
        let h = with_dfw("market-hooks-off");
        let found =
            |managed: &[PathBuf]| problems(&h, Ok(vec![listed(ID, true, &json!([]))]), managed);
        let set = |key: &str, value: &str| format!("{{\"{key}\":{value}}}");
        h.project(&set(DISABLE_ALL_HOOKS, TRUE));
        assert_why(&found(&[]), OFF, DISABLE_ALL_HOOKS);
        h.project(&set(DISABLE_ALL_HOOKS, "\"yes\""));
        assert_why(&found(&[]), UNSURE, DISABLE_ALL_HOOKS);
        // A stronger file says no: it decides only when Claude Code accepts it.
        h.user(&set(DISABLE_ALL_HOOKS, TRUE));
        h.project(&set(DISABLE_ALL_HOOKS, "false"));
        assert_why(&found(&[]), UNSURE, DISABLE_ALL_HOOKS);
        h.user("{}");
        assert!(found(&[]).is_empty());
        h.project("{ \"permissions\": {}, }");
        assert_why(&found(&[]), UNSURE, "cannot be read");
        h.project("{}");
        const MANAGED: &str = "managed.json";
        let managed = [h.tmp.join(MANAGED), h.tmp.join("none.json")];
        let manage = |text: &str| fs::write(&managed[0], text).unwrap();
        manage("{\"model\":\"x\"}");
        assert!(found(&managed).is_empty());
        manage(&set(DISABLE_ALL_HOOKS, TRUE));
        assert_why(&found(&managed), OFF, MANAGED);
        manage(&set(MANAGED_HOOKS_ONLY, TRUE));
        assert_why(&found(&managed), UNSURE, "managed settings");
        manage("bplist00");
        assert_why(&found(&managed), UNSURE, "managed.json cannot be read");
    }

    #[test]
    fn an_install_elsewhere_or_without_files_runs_nothing() {
        let h = with_dfw("market-elsewhere");
        let yes = |id: &str| Ok(vec![listed(id, true, &json!([]))]);
        let dir = h.plugin(PLUGIN, ACME, true);
        h.list(&json!({ (ID): h.entry(PROJECT, &h.there, &dir) }));
        assert_why(&problems(&h, yes(ID), &[]), OFF, "another project only");
        let gone = h.tmp.join("gone");
        let ask = |asked: &std::cell::Cell<bool>| {
            claude_state(&h.claude, &h.here, &[], || {
                asked.set(true);
                yes("dfw@dfw-marketplace")
            })
        };
        // Nothing proves that it is dfw, so Claude Code is not asked.
        let asked = std::cell::Cell::new(false);
        h.list(&json!({ (ID): h.entry(USER, &h.here, &gone) }));
        assert_eq!(ask(&asked), State::default());
        assert!(!asked.get());
        // Of the default marketplace the name is enough, so a missing folder is named.
        h.list(&json!({ "dfw@dfw-marketplace": h.entry(USER, &h.here, &gone) }));
        let state = ask(&asked);
        assert!(asked.get());
        assert!(matches!(&state.problems[..], [Why::Off(t)] if t.contains("is gone")));
    }
}
