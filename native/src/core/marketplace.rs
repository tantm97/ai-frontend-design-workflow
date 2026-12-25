//! Which marketplace dfw came from. dfw is published in [`MARKETPLACE_NAME`], and any other
//! marketplace may carry the same plugins under its own name. The hosts record where a plugin came
//! from, so the name is read from their files and never from a setting of dfw.
//!
//! The name `dfw` proves nothing: anybody may call a plugin so. dfw removes, replaces or turns off
//! only what is provably its own ([`Owner`]): a plugin of the marketplace [`MARKETPLACE_NAME`], or
//! one whose installed files carry dfw's marks. What cannot be told is left alone and named.
//!
//! Also here: why no hook of an installed dfw runs in Claude Code ([`claude_state`]).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::paths::{canonicalize, manifest_path, resolve, same_place};
use super::util::MARKETPLACE_NAME;

/// The name of dfw's own plugin, in every marketplace.
pub const PLUGIN: &str = "dfw";

/// The settings key, in Claude Code and in Copilot, that turns plugins on and off by id.
pub const ENABLED_PLUGINS: &str = "enabledPlugins";

/// The key of Claude Code's settings that stops every hook.
const DISABLE_ALL_HOOKS: &str = "disableAllHooks";

/// The keys of Claude Code's `installed_plugins.json`:
/// `{ plugins: { "<plugin>@<marketplace>": [{ scope, projectPath, installPath }] } }`.
mod installed {
    pub const PLUGINS: &str = "plugins";
    pub const SCOPE: &str = "scope";
    /// The folder of a `project` or `local` install.
    pub const PROJECT_PATH: &str = "projectPath";
    pub const INSTALL_PATH: &str = "installPath";
}

/// The keys read from a plugin manifest and from a marketplace file.
mod manifest {
    pub const NAME: &str = "name";
    pub const DEPENDENCIES: &str = "dependencies";
    pub const MARKETPLACE: &str = "marketplace";
    /// The plugins of a marketplace file, and the folder of one.
    pub const PLUGINS: &str = "plugins";
    pub const SOURCE: &str = "source";
    /// The folder of a marketplace added from one.
    pub const PATH: &str = "path";
}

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

/// JSON of a file another program owns: a missing or broken one says nothing.
pub fn read_loose(file: &Path) -> Value {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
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

/// One install Claude Code has recorded.
#[derive(Debug, Clone)]
pub struct Install {
    pub market: String,
    pub owner: Owner,
    /// `user`, `project`, `local` (or `managed`).
    scope: String,
    /// The folder of a `project` or `local` install.
    project: Option<PathBuf>,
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
        let of = |folder: &Path| {
            !matches!(self.scope.as_str(), "project" | "local")
                || self
                    .project
                    .as_deref()
                    .is_some_and(|p| same_place(p, folder))
        };
        match reach {
            Reach::Here(folder) => of(folder),
            Reach::Scope(scope, folder) => self.scope == scope && of(folder),
        }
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
                scope: text(installed::SCOPE).unwrap_or("user").to_string(),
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
    let known = read_loose(&claude.join("plugins").join("known_marketplaces.json"));
    let source = known.get(market)?.get(manifest::SOURCE)?;
    if source.get(manifest::SOURCE)?.as_str()? != "directory" {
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

/// A settings file and what it holds.
struct Settings {
    file: PathBuf,
    value: Value,
    /// There, and not JSON: the host then takes nothing from it.
    broken: bool,
}

fn settings_file(file: PathBuf) -> Settings {
    let value = read_loose(&file);
    Settings {
        broken: value.is_null() && file.is_file(),
        value,
        file,
    }
}

/// Claude Code's settings for a project, the strongest first: local, project, user.
fn settings_of(claude: &Path, project: &Path) -> [Settings; 3] {
    let own = project.join(".claude");
    [
        own.join("settings.local.json"),
        own.join("settings.json"),
        claude.join("settings.json"),
    ]
    .map(settings_file)
}

/// Why the settings do not turn `id` on, with the fix; `None` when they do.
fn not_on(settings: &[Settings], id: &str) -> Option<String> {
    let named = settings.iter().find_map(|s| {
        let on = s.value.get(ENABLED_PLUGINS)?.get(id)?;
        Some((on != &Value::Bool(false), &s.file))
    });
    match named {
        Some((true, _)) => None,
        Some((false, file)) => Some(turned_off(id, file)),
        None => Some(match settings.iter().find(|s| s.broken) {
            Some(s) => format!(
                "{id} is not turned on, and {} is not valid JSON",
                s.file.display()
            ),
            None => format!("{id} is not turned on (claude plugin enable {id})"),
        }),
    }
}

/// `<id> is turned off in <file>`, with the fix.
pub fn turned_off(id: &str, file: &Path) -> String {
    format!(
        "{id} is turned off in {} (set it to true there)",
        file.display()
    )
}

/// The ids a dfw of `market` in `dir` depends on. A dependency is `name`, `name@marketplace` or an
/// object with these; without a marketplace it is one of dfw's own.
fn dependencies(dir: Option<&Path>, market: &str, fallback: &[String]) -> Vec<String> {
    let listed = dir.and_then(manifest_path).and_then(|file| {
        read_loose(&file)
            .get(manifest::DEPENDENCIES)?
            .as_array()
            .cloned()
    });
    let id = |name: &str, from: Option<&str>| match split_id(name) {
        Some(_) => name.to_string(),
        None => format!("{name}@{}", from.unwrap_or(market)),
    };
    match listed {
        Some(list) => list
            .iter()
            .filter_map(|d| match d {
                Value::String(name) => Some(id(name, None)),
                d => Some(id(
                    d.get(manifest::NAME)?.as_str()?,
                    d.get(manifest::MARKETPLACE).and_then(Value::as_str),
                )),
            })
            .collect(),
        None => fallback.iter().map(|name| id(name, None)).collect(),
    }
}

/// How dfw stands in Claude Code for one project.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The marketplace of dfw's own install that is reported; `None` when there is none.
    pub market: Option<String>,
    /// Why none of its hooks runs, each with its fix; empty when they run.
    pub problems: Vec<String>,
    /// The marketplaces of every dfw that is turned on for the project.
    pub active: Vec<String>,
}

/// Whether the hooks of dfw run in `project`, and if not, why. `fallback` names the dependencies of a
/// dfw whose manifest does not.
///
/// Only files are read. They do not hold settings given on the command line or managed by an
/// organization, nor what a session that is already running has loaded.
pub fn claude_state(claude: &Path, project: &Path, fallback: &[String]) -> State {
    let settings = settings_of(claude, project);
    let mut state = State::default();
    let mut best: Option<(String, Vec<String>)> = None;
    for install in claude_installs(claude, PLUGIN) {
        if install.owner != Owner::Ours {
            continue;
        }
        let here = install.counts(Reach::Here(project));
        let market = install.market.clone();
        let id = format!("{PLUGIN}@{market}");
        if here && not_on(&settings, &id).is_none() && !state.active.contains(&market) {
            state.active.push(market.clone());
        }
        let problems = install_problems(claude, project, &settings, &install, fallback);
        // The first whose hooks run, else the first that is installed for this project.
        let better = match &best {
            None => true,
            Some((_, found)) => !found.is_empty() && problems.is_empty(),
        };
        if better || (here && best.as_ref().is_some_and(|(_, p)| p[..] == [elsewhere()])) {
            best = Some((market, problems));
        }
    }
    if let Some((market, problems)) = best {
        state.market = Some(market);
        state.problems = problems;
    }
    state
}

fn elsewhere() -> String {
    "it is installed for another project only (dfw install --host claude)".to_string()
}

fn install_problems(
    claude: &Path,
    project: &Path,
    settings: &[Settings],
    install: &Install,
    fallback: &[String],
) -> Vec<String> {
    if !install.counts(Reach::Here(project)) {
        return vec![elsewhere()];
    }
    if let Some(why) = not_on(settings, &format!("{PLUGIN}@{}", install.market)) {
        return vec![why];
    }
    if let Some(dir) = install.dir.as_deref().filter(|d| !d.is_dir()) {
        return vec![format!(
            "its folder {} is gone (dfw install --host claude)",
            dir.display()
        )];
    }
    let mut problems: Vec<String> = dependencies(install.dir.as_deref(), &install.market, fallback)
        .iter()
        .filter_map(|dep| {
            let (plugin, market) = split_id(dep)?;
            let installed = claude_installs(claude, plugin)
                .iter()
                .any(|i| i.market == market && i.counts(Reach::Here(project)));
            if installed {
                not_on(settings, dep)
            } else {
                Some(format!(
                    "{dep} is not installed (claude plugin install {dep})"
                ))
            }
        })
        .collect();
    let hooks_off = settings.iter().find_map(|s| {
        let off = s.value.get(DISABLE_ALL_HOOKS)?.as_bool()?;
        Some((off, &s.file))
    });
    if let Some((true, file)) = hooks_off {
        problems.push(format!(
            "\"{DISABLE_ALL_HOOKS}\" is true in {} (set it to false there)",
            file.display()
        ));
    }
    problems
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

    #[test]
    fn a_state_without_problems_means_that_the_hooks_run() {
        let h = Home::new("market-state");
        let dir = h.plugin(PLUGIN, ACME, true);
        let skill = h.plugin(HALLMARK, ACME, true);
        fs::write(
            dir.join(crate::core::paths::CLAUDE_MANIFEST),
            json!({ (manifest::NAME): PLUGIN, (manifest::DEPENDENCIES): [HALLMARK] }).to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("dfw.json"),
            json!({ (manifest::DEPENDENCIES): DEPENDS_ON }).to_string(),
        )
        .unwrap();
        let installed = |dfw: &Value, hallmark: &Value| {
            h.list(&json!({ "dfw@acme": dfw, "hallmark@acme": hallmark }));
        };
        let user =
            |settings: &Value| fs::write(h.claude.join(SETTINGS), settings.to_string()).unwrap();
        let project = |settings: &Value| {
            fs::write(h.here.join(".claude").join(SETTINGS), settings.to_string()).unwrap()
        };
        let gone = h.tmp.join("gone");
        let state = || claude_state(&h.claude, &h.here, &[]);
        let why = |part: &str| {
            let problems = state().problems;
            assert!(
                problems.len() == 1 && problems[0].contains(part),
                "{part}: {problems:?}"
            );
        };
        let on = json!({ (ENABLED_PLUGINS): { "dfw@acme": true, "hallmark@acme": true } });
        let (dfw, hallmark) = (h.entry(USER, &h.here, &dir), h.entry(USER, &h.here, &skill));
        assert_eq!(state(), State::default());
        installed(&dfw, &hallmark);
        user(&on);
        let good = State {
            market: Some(ACME.into()),
            problems: vec![],
            active: vec![ACME.into()],
        };
        assert_eq!(state(), good);
        installed(&h.entry(PROJECT, &h.there, &dir), &hallmark);
        why("for another project only");
        installed(&h.entry(USER, &h.here, &gone), &hallmark);
        assert_eq!(state().market, None, "nothing proves that it is dfw");
        installed(&dfw, &h.entry(PROJECT, &h.there, &skill));
        why("hallmark@acme is not installed");
        installed(&dfw, &hallmark);
        project(&json!({ (ENABLED_PLUGINS): { "dfw@acme": false } }));
        why("dfw@acme is turned off in");
        assert!(state().active.is_empty());
        project(&json!({ (ENABLED_PLUGINS): { "hallmark@acme": false } }));
        why("hallmark@acme is turned off in");
        project(&json!({ (DISABLE_ALL_HOOKS): true }));
        why(DISABLE_ALL_HOOKS);
        project(&json!({}));
        user(&json!({}));
        why("dfw@acme is not turned on");
        fs::write(h.claude.join(SETTINGS), "{ broken").unwrap();
        why("is not valid JSON");
        // Of the default marketplace the name is enough, so a missing folder is named.
        h.list(&json!({ "dfw@dfw-marketplace": h.entry(USER, &h.here, &gone) }));
        user(&json!({ (ENABLED_PLUGINS): { "dfw@dfw-marketplace": true } }));
        why("is gone");
    }
}
