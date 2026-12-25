//! Which marketplace dfw came from. dfw is published in [`MARKETPLACE_NAME`], and any other
//! marketplace may carry the same plugins under its own name. The hosts record where a plugin came
//! from, so the name is read from their files and never from a project or a setting of dfw. With
//! dfw from the default marketplace, or not installed, the name is the default.
//!
//! Also here: why Claude Code does not load an installed dfw ([`load_problems`]).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::js;
use super::paths::{canonicalize, manifest_path, same_place};
use super::util::MARKETPLACE_NAME;

/// The name of dfw's own plugin, in every marketplace.
pub const PLUGIN: &str = "dfw";

/// The settings key, in Claude Code and in Copilot, that turns plugins on and off by id.
pub const ENABLED_PLUGINS: &str = "enabledPlugins";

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
}

/// Whether `name` may be a marketplace: it becomes a folder name and an argument of a host CLI.
pub fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// JSON of a file another program owns: a missing or broken one says nothing.
fn read_loose(file: &Path) -> Value {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

/// The marketplace named by the path of the running plugin, `<base>/<marketplace>/dfw[/...]`.
pub fn from_path(own_root: Option<&Path>, base: &Path) -> Option<String> {
    let (own, base) = (canonicalize(own_root?).ok()?, canonicalize(base).ok()?);
    let mut parts = own.strip_prefix(&base).ok()?.components();
    let market = parts.next()?.as_os_str().to_str()?.to_string();
    (is_name(&market) && parts.next()?.as_os_str() == PLUGIN).then_some(market)
}

/// Marketplaces in the order they are used: the default first, then by name, each once.
pub fn ordered(mut names: Vec<String>) -> Vec<String> {
    names.retain(|n| is_name(n));
    names.sort_by_key(|n| (n != MARKETPLACE_NAME, n.clone()));
    names.dedup();
    names
}

/// `<plugin>@<marketplace>` in two parts.
fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once('@')
}

/// Claude Code's list of installed plugins.
pub fn installed_plugins_file(claude: &Path) -> PathBuf {
    claude.join("plugins").join("installed_plugins.json")
}

/// The marketplaces Claude Code has dfw installed from, the default first.
pub fn claude_marketplaces(claude: &Path) -> Vec<String> {
    let list = read_loose(&installed_plugins_file(claude));
    ordered(
        list.get(installed::PLUGINS)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(_, entries)| js::truthy(entries))
            .filter_map(|(id, _)| split_id(id))
            .filter(|(plugin, _)| *plugin == PLUGIN)
            .map(|(_, market)| market.to_string())
            .collect(),
    )
}

/// The marketplaces to look for Claude Code's copy of a design skill in: the one the running dfw
/// came from, then every other one dfw is installed from, then the default.
pub fn claude_search(claude: &Path, own_root: Option<&Path>) -> Vec<String> {
    let mut names: Vec<String> = from_path(own_root, &claude.join("plugins").join("cache"))
        .into_iter()
        .collect();
    for name in claude_marketplaces(claude)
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
}

/// Claude Code's settings for a project, the strongest first: local, project, user.
fn settings_of(claude: &Path, project: &Path) -> [Settings; 3] {
    let own = project.join(".claude");
    [
        own.join("settings.local.json"),
        own.join("settings.json"),
        claude.join("settings.json"),
    ]
    .map(|file| Settings {
        value: read_loose(&file),
        file,
    })
}

/// Whether the settings turn a plugin on, and the file that says so; `None` when none names it.
fn switched<'a>(settings: &'a [Settings], id: &str) -> Option<(bool, &'a Path)> {
    settings.iter().find_map(|s| {
        let on = s.value.get(ENABLED_PLUGINS)?.get(id)?;
        Some((on != &Value::Bool(false), s.file.as_path()))
    })
}

/// The install of `id` that counts in `project`: any but a `project` or `local` one of another folder.
fn install_for<'a>(plugins: &'a Value, id: &str, project: &Path) -> Option<&'a Value> {
    plugins.get(id)?.as_array()?.iter().find(|entry| {
        let elsewhere = matches!(
            entry.get(installed::SCOPE).and_then(Value::as_str),
            Some("project" | "local")
        ) && !entry
            .get(installed::PROJECT_PATH)
            .and_then(Value::as_str)
            .is_some_and(|p| same_place(Path::new(p), project));
        !elsewhere
    })
}

/// The ids a dfw of `market` depends on. A dependency is `name`, `name@marketplace` or an object
/// with these; without a marketplace it is one of dfw's own.
fn dependencies(entry: &Value, market: &str, fallback: &[String]) -> Vec<String> {
    let listed = entry
        .get(installed::INSTALL_PATH)
        .and_then(Value::as_str)
        .and_then(|dir| manifest_path(Path::new(dir)))
        .and_then(|file| {
            read_loose(&file)
                .get(manifest::DEPENDENCIES)?
                .as_array()
                .cloned()
        });
    let id = |name: &str, from: Option<&str>| match (split_id(name), from) {
        (Some(_), _) => name.to_string(),
        (None, from) => format!("{name}@{}", from.unwrap_or(market)),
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

/// Why Claude Code loads no dfw in `project`: one line per plugin dfw depends on that is not
/// installed for the project or not turned on, with its fix. Empty when a dfw loads, and when dfw
/// is not turned on (then nothing of it is expected). `fallback` names the dependencies of a dfw
/// whose manifest cannot be read.
///
/// Only files are read. They do not hold settings given on the command line or managed by an
/// organization, nor what a session that is already running has loaded.
pub fn load_problems(claude: &Path, project: &Path, fallback: &[String]) -> Vec<String> {
    let list = read_loose(&installed_plugins_file(claude));
    let plugins = list.get(installed::PLUGINS).unwrap_or(&Value::Null);
    let settings = settings_of(claude, project);
    let mut first = None;
    for market in claude_marketplaces(claude) {
        let id = format!("{PLUGIN}@{market}");
        let Some(entry) = install_for(plugins, &id, project) else {
            continue;
        };
        if !switched(&settings, &id).is_some_and(|(on, _)| on) {
            continue;
        }
        let problems: Vec<String> = dependencies(entry, &market, fallback)
            .iter()
            .filter_map(|dep| {
                if install_for(plugins, dep, project).is_none() {
                    return Some(format!(
                        "{dep} is not installed (claude plugin install {dep})"
                    ));
                }
                match switched(&settings, dep) {
                    Some((true, _)) => None,
                    Some((false, file)) => Some(format!(
                        "{dep} is turned off in {} (set it to true there)",
                        file.display()
                    )),
                    None => Some(format!(
                        "{dep} is not turned on (claude plugin enable {dep})"
                    )),
                }
            })
            .collect();
        if problems.is_empty() {
            return Vec::new();
        }
        first.get_or_insert(problems);
    }
    first.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;
    use serde_json::json;

    const ACME: &str = "acme";
    const BETA: &str = "beta";
    const ZETA: &str = "zeta";
    const SETTINGS: &str = "settings.json";

    #[test]
    fn a_marketplace_name_is_a_plain_word() {
        for good in [MARKETPLACE_NAME, "acme", "a.b_c-1", "9x"] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "", ".", "..", "-x", "_direct", "a/b", r"a\b", "a@b", "a b", "é",
        ] {
            assert!(!is_name(bad), "{bad}");
        }
    }

    #[test]
    fn the_marketplace_is_read_from_the_path_then_from_the_list() {
        let claude = test_dir("market-claude");
        let cache = claude.join("plugins").join("cache");
        let own = cache.join(BETA).join(PLUGIN).join("1.0.0");
        fs::create_dir_all(&own).unwrap();
        assert_eq!(claude_search(&claude, None), [MARKETPLACE_NAME]);
        assert_eq!(from_path(Some(&own), &cache).as_deref(), Some(BETA));
        assert_eq!(from_path(Some(&cache), &cache), None);
        let list = |plugins: Value| {
            fs::write(
                installed_plugins_file(&claude),
                json!({ (installed::PLUGINS): plugins }).to_string(),
            )
            .unwrap();
        };
        list(
            json!({ "dfw@zeta": [{}], "dfw@acme": [{}], "dfw@../up": [{}], "dfw@gone": null, "hallmark@x": [{}] }),
        );
        assert_eq!(claude_marketplaces(&claude), [ACME, ZETA]);
        assert_eq!(
            claude_search(&claude, Some(&own)),
            [BETA, ACME, ZETA, MARKETPLACE_NAME]
        );
        list(json!({ "dfw@acme": [{}], "dfw@dfw-marketplace": [{}] }));
        assert_eq!(claude_marketplaces(&claude), [MARKETPLACE_NAME, ACME]);
        fs::write(installed_plugins_file(&claude), "{ broken").unwrap();
        assert!(claude_marketplaces(&claude).is_empty());
        fs::remove_dir_all(&claude).unwrap();
    }

    #[test]
    fn a_dependency_counts_only_where_it_is_installed_and_on() {
        let tmp = test_dir("market-load");
        let (claude, project, sub) = (tmp.join("c"), tmp.join("p"), tmp.join("p/sub"));
        let own_settings = project.join(".claude");
        fs::create_dir_all(claude.join("plugins")).unwrap();
        fs::create_dir_all(&own_settings).unwrap();
        fs::create_dir_all(&sub).unwrap();
        let state = |hallmark: Value, on: Value| {
            let user = json!([{ (installed::SCOPE): "user" }]);
            fs::write(
                installed_plugins_file(&claude),
                json!({ (installed::PLUGINS): { "dfw@acme": user, "hallmark@acme": hallmark } })
                    .to_string(),
            )
            .unwrap();
            fs::write(
                claude.join(SETTINGS),
                json!({ (ENABLED_PLUGINS): on }).to_string(),
            )
            .unwrap();
        };
        let deps = ["hallmark".to_string()];
        let problems = |dir: &Path| load_problems(&claude, dir, &deps);
        let on = json!({ "dfw@acme": true, "hallmark@acme": true });
        let here = json!([{ (installed::SCOPE): "project", (installed::PROJECT_PATH): project }]);
        state(here.clone(), on.clone());
        assert!(problems(&project).is_empty());
        // A project install does not reach another folder, one inside the project included.
        assert!(problems(&sub)[0].contains("is not installed"));
        state(here.clone(), json!({ "dfw@acme": true }));
        assert!(problems(&project)[0].contains("is not turned on"));
        // dfw itself off or never turned on: nothing is expected of it.
        state(Value::Null, json!({ "dfw@acme": false }));
        assert!(problems(&project).is_empty());
        state(Value::Null, json!({}));
        assert!(problems(&project).is_empty());
        // The local settings win over the project's, which win over the user's.
        state(here, on);
        let own = |name: &str, value: bool| {
            fs::write(
                own_settings.join(name),
                json!({ (ENABLED_PLUGINS): { "hallmark@acme": value } }).to_string(),
            )
            .unwrap();
        };
        own(SETTINGS, false);
        assert!(problems(&project)[0].contains("is turned off in"));
        own("settings.local.json", true);
        assert!(problems(&project).is_empty());
        fs::remove_dir_all(&tmp).unwrap();
    }
}
