//! Where GitHub Copilot keeps dfw and its skills, and from which marketplace. A marketplace added
//! from a folder is used in place, a GitHub one is copied to `installed-plugins/`. A folder there
//! alone is not an install: Copilot's settings say which plugins are on.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::host_settings::{Dialect, Settings};
use super::marketplace::{
    folder_in, hooks_stopped, marketplaces_of, owner_of, source_of, turned_off, Owner, Source, Why,
    ENABLED_PLUGINS, EXTRA_KNOWN_MARKETPLACES, PLUGIN,
};
use super::paths::env_nonempty;
use super::util::MARKETPLACE_NAME;

/// The keys of Copilot's `settings.json` that name a local marketplace:
/// `{ extraKnownMarketplaces: { <name>: { source: { source: "directory", path } } } }`.
mod key {
    /// Where a marketplace comes from; inside it, the kind of source (`directory`).
    pub const SOURCE: &str = "source";
    /// The folder of a `directory` source.
    pub const PATH: &str = "path";
}

/// Copilot's settings file.
const SETTINGS: &str = "settings.json";
/// The folder of the marketplaces Copilot copies its plugins into.
const INSTALLED_PLUGINS: &str = "installed-plugins";

/// One plugin of one marketplace in Copilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub market: String,
    /// Directory holding the plugin folders.
    pub root: PathBuf,
    /// The plugin's folder.
    pub dir: PathBuf,
    /// What the user's settings say of it; `None` when they do not name it, or not with a boolean.
    pub on: Option<bool>,
    pub owner: Owner,
}

/// Copilot's own folder.
pub fn home() -> PathBuf {
    env_nonempty("COPILOT_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".copilot"))
}

/// The file of the user's settings of Copilot.
pub fn settings_file() -> PathBuf {
    home().join(SETTINGS)
}

/// The user's settings of Copilot, when they are there.
pub fn user_settings() -> Option<Settings> {
    Settings::read(&settings_file(), Dialect::Relaxed)
}

/// Whether the user's settings name the marketplace `market`; settings that cannot be read do not
/// deny it.
pub fn is_known(market: &str) -> bool {
    user_settings().is_some_and(|s| {
        let known = s.value.get(EXTRA_KNOWN_MARKETPLACES);
        s.broken.is_some() || known.and_then(|k| k.get(market)).is_some()
    })
}

fn settings_in(home: &Path) -> Value {
    Settings::read(&home.join(SETTINGS), Dialect::Relaxed).map_or(Value::Null, |s| s.value)
}

/// The dfw Copilot uses ([`installed_in`]).
pub fn installed() -> Install {
    installed_in(&home())
}

/// The dfw Copilot uses: dfw-marketplace's unless it is turned off, else dfw's own from another
/// marketplace that is turned on, else where dfw-marketplace's would be.
fn installed_in(home: &Path) -> Install {
    let all = installs_in(home, PLUGIN);
    let found = all.iter().find(|i| {
        let there = i.dir.join("bin").join(PLUGIN).exists();
        let on = if i.market == MARKETPLACE_NAME {
            i.on != Some(false)
        } else {
            i.on == Some(true)
        };
        there && on && i.owner == Owner::Ours
    });
    found.unwrap_or(&all[0]).clone()
}

/// Every `plugin` the settings name, and first the place of dfw-marketplace's, whether it is there or
/// not.
pub fn installs(plugin: &str) -> Vec<Install> {
    installs_in(&home(), plugin)
}

fn installs_in(home: &Path, plugin: &str) -> Vec<Install> {
    let settings = settings_in(home);
    let mut markets = vec![MARKETPLACE_NAME.to_string()];
    if let Some(plugins) = settings.get(ENABLED_PLUGINS).and_then(Value::as_object) {
        markets.extend(marketplaces_of(plugins.keys(), plugin));
    }
    markets.dedup();
    markets
        .into_iter()
        .map(|m| install_of(home, &settings, plugin, m))
        .collect()
}

/// Where Copilot keeps `plugin` of one marketplace.
fn install_of(home: &Path, settings: &Value, plugin: &str, market: String) -> Install {
    let local = settings
        .get(EXTRA_KNOWN_MARKETPLACES)
        .and_then(|m| m.get(&market)?.get(key::SOURCE))
        .filter(|s| s.get(key::SOURCE).and_then(Value::as_str) == Some("directory"))
        .and_then(|s| s.get(key::PATH)?.as_str())
        .filter(|p| !p.is_empty())
        .map(Path::new);
    // dfw's own marketplace has every plugin in plugins/; another says where in its file.
    let listed = local
        .filter(|_| market != MARKETPLACE_NAME)
        .and_then(|dir| Some(folder_in(dir, plugin)?.parent()?.to_path_buf()));
    let root = listed.unwrap_or_else(|| match local {
        Some(dir) => dir.join("plugins"),
        None => home.join(INSTALLED_PLUGINS).join(&market),
    });
    let dir = root.join(plugin);
    Install {
        on: settings
            .get(ENABLED_PLUGINS)
            .and_then(|p| p.get(format!("{plugin}@{market}"))?.as_bool()),
        owner: owner_of(plugin, &market, Some(&dir)),
        dir,
        root,
        market,
    }
}

/// Why the hooks of `used` may not run in a session in `folder`; empty only when the user's settings
/// turn it on and no settings file speaks against it.
///
/// Copilot's own list shows neither what a project's settings say nor `disableAllHooks`, and writes a
/// log at each call, so its files are read: the ones `copilot help config` names. In which order the
/// project's files count, and whether the user trusts the folder, is not known here, so what they say
/// against dfw is a doubt and not a fact.
pub fn hooks_doubts(used: &Install, folder: &Path) -> Vec<Why> {
    doubts_in(&home(), used, folder)
}

fn doubts_in(home: &Path, used: &Install, folder: &Path) -> Vec<Why> {
    let id = format!("{PLUGIN}@{}", used.market);
    let file = home.join(SETTINGS);
    let mut settings: Vec<Settings> = Settings::read(&file, Dialect::Relaxed)
        .into_iter()
        .collect();
    let mut found = Vec::new();
    match used.on {
        Some(true) => {}
        Some(false) => found.push(Why::Off(turned_off(&id, &file))),
        None => found.push(Why::Unsure(format!(
            "{} does not say that {id} is on (copilot plugin install {id})",
            file.display()
        ))),
    }
    let project = project_settings(folder);
    for s in &project {
        let on = s.value.get(ENABLED_PLUGINS).and_then(|p| p.get(&id));
        if on.is_some_and(|on| *on != Value::Bool(true)) {
            found.push(Why::Unsure(turned_off(&id, &s.file)));
        }
    }
    settings.extend(project);
    // One file at a time: which of them is the strongest is not known.
    for s in settings {
        let stopped = hooks_stopped(&[s]).into_iter();
        found.extend(stopped.map(|why| match why {
            Why::Off(text) | Why::Unsure(text) => Why::Unsure(text),
        }));
    }
    found
}

/// The settings files of the project around `folder`: of the folder, and of those above it up to the
/// repository's.
fn project_settings(folder: &Path) -> Vec<Settings> {
    const FILES: [&str; 4] = [
        ".github/copilot/settings.local.json",
        ".github/copilot/settings.json",
        ".claude/settings.local.json",
        ".claude/settings.json",
    ];
    let above = folder.ancestors().position(|d| d.join(".git").exists());
    folder
        .ancestors()
        .take(above.unwrap_or(0) + 1)
        .flat_map(|dir| FILES.map(|f| dir.join(f)))
        .filter_map(|f| Settings::read(&f, Dialect::Relaxed))
        .collect()
}

/// The source Copilot has `market` from, when its settings say so.
pub fn source_in(home: &Path, market: &str) -> Option<Source> {
    source_of(
        settings_in(home)
            .get(EXTRA_KNOWN_MARKETPLACES)?
            .get(market)?,
    )
}

/// Where Copilot keeps its copies of the plugins of every marketplace; an uninstall deletes one.
pub fn copies() -> PathBuf {
    home().join(INSTALLED_PLUGINS)
}

/// The plugins Copilot has from `market`: those its settings turn on, and those it has a copy of.
pub fn plugins_from(home: &Path, market: &str) -> Vec<String> {
    let settings = settings_in(home);
    let on = settings.get(ENABLED_PLUGINS).and_then(Value::as_object);
    let mut names: Vec<String> = on
        .into_iter()
        .flatten()
        .filter(|(_, on)| on.as_bool() == Some(true))
        .filter_map(|(id, _)| id.split_once('@'))
        .filter(|(_, m)| *m == market)
        .map(|(name, _)| name.to_string())
        .collect();
    let copies = fs::read_dir(home.join(INSTALLED_PLUGINS).join(market));
    names.extend(
        copies
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned()),
    );
    names.sort();
    names.dedup();
    names
}

/// Whether Copilot has a plugin `name` from anywhere but `market`: its bare name could then mean
/// that one.
pub fn has_elsewhere(name: &str, market: &str) -> bool {
    has_elsewhere_in(&home(), name, market)
}

fn has_elsewhere_in(home: &Path, name: &str, market: &str) -> bool {
    let settings = settings_in(home);
    let named = settings
        .get(ENABLED_PLUGINS)
        .and_then(Value::as_object)
        .is_some_and(|p| {
            p.keys().any(|id| {
                id.split_once('@')
                    .is_some_and(|(p, m)| p == name && m != market)
            })
        });
    named
        || fs::read_dir(home.join(INSTALLED_PLUGINS))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.file_name() != *market)
            .any(|e| e.path().join(name).is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::marketplace::DISABLE_ALL_HOOKS;
    use crate::core::util::test_dir;
    use serde_json::json;

    const ACME: &str = "acme";
    const DFW_JSON: &str = r#"{"dependencies":["impeccable","hallmark"]}"#;

    #[test]
    fn the_folder_of_dfw_marketplace_follows_its_source() {
        let home = test_dir("copilot-home");
        let copied = home.join(INSTALLED_PLUGINS).join(MARKETPLACE_NAME);
        let root = || installed_in(&home).root;
        assert_eq!(installed_in(&home).dir, copied.join(PLUGIN));
        assert_eq!(root(), copied);
        let settings = |text: &str| fs::write(home.join(SETTINGS), text).unwrap();
        settings("{ broken");
        assert_eq!(root(), copied);
        let from = |source: Value| {
            settings(&json!({ (EXTRA_KNOWN_MARKETPLACES): { (MARKETPLACE_NAME): { (key::SOURCE): source } } }).to_string());
        };
        from(json!({ (key::SOURCE): "github", "repo": "x/y" }));
        assert_eq!(root(), copied);
        from(json!({ (key::SOURCE): "directory", (key::PATH): "/repo" }));
        assert!(root().ends_with("repo/plugins"));
    }

    #[test]
    fn another_marketplace_counts_when_it_is_on_and_dfws_own() {
        let home = test_dir("copilot-other");
        let dir = |market: &str| home.join(INSTALLED_PLUGINS).join(market).join(PLUGIN);
        let plugin = |dir: &Path, ours: bool| {
            let bin = dir.join("bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join(PLUGIN), "").unwrap();
            fs::write(dir.join("plugin.json"), r#"{"name":"dfw"}"#).unwrap();
            if ours {
                fs::write(dir.join("dfw.json"), DFW_JSON).unwrap();
            }
        };
        let on = |ids: Value| {
            fs::write(
                home.join(SETTINGS),
                json!({ (ENABLED_PLUGINS): ids }).to_string(),
            )
            .unwrap();
        };
        let market = || installed_in(&home).market;
        plugin(&dir(ACME), true);
        assert_eq!(market(), MARKETPLACE_NAME, "a folder alone is no install");
        assert!(has_elsewhere_in(&home, PLUGIN, MARKETPLACE_NAME));
        assert!(!has_elsewhere_in(&home, PLUGIN, ACME));
        on(json!({ "dfw@acme": false }));
        assert_eq!(market(), MARKETPLACE_NAME, "turned off");
        on(json!({ "dfw@acme": true }));
        assert_eq!(market(), ACME);
        plugin(&dir("tools"), false);
        on(json!({ "dfw@tools": true }));
        assert_eq!(market(), MARKETPLACE_NAME, "another author's");
        assert_eq!(installs_in(&home, PLUGIN)[1].owner, Owner::Stranger);
        // dfw-marketplace's own comes first, unless it is turned off.
        plugin(&dir(MARKETPLACE_NAME), true);
        on(json!({ "dfw@acme": true }));
        assert_eq!(market(), MARKETPLACE_NAME);
        on(json!({ "dfw@acme": true, "dfw@dfw-marketplace": false }));
        assert_eq!(market(), ACME);
    }

    #[test]
    fn a_doubt_about_the_hooks_is_never_silent() {
        const BROKEN: &str = "{ broken";
        let tmp = test_dir("copilot-doubts");
        let [home, repo] = ["home", "repo"].map(|d| tmp.join(d));
        let web = repo.join("web");
        for dir in [&home, &web, &repo.join(".git")] {
            fs::create_dir_all(dir).unwrap();
        }
        let user = |text: &str| fs::write(home.join(SETTINGS), text).unwrap();
        let doubts = || {
            let used = install_of(&home, &settings_in(&home), PLUGIN, ACME.to_string());
            doubts_in(&home, &used, &web)
        };
        let unsure = |file: &str, part: &str| {
            let found = doubts();
            let [Why::Unsure(text)] = &found[..] else {
                panic!("{file} {part}: {found:?}");
            };
            assert!(text.contains(file) && text.contains(part), "{text}");
        };
        // Comments, a last comma and a byte order mark are read, as Copilot reads them.
        user("\u{feff}{ // mine\n \"enabledPlugins\": { \"dfw@acme\": true, }, }");
        assert!(doubts().is_empty());
        for off in [
            "{ \"enabledPlugins\": { \"dfw@acme\": false } } // off",
            "\u{feff}{ \"enabledPlugins\": { \"dfw@acme\": false, } }",
        ] {
            user(off);
            assert!(matches!(&doubts()[..], [Why::Off(_)]), "{off}");
        }
        user("{}");
        unsure(SETTINGS, "does not say that dfw@acme is on");
        let on = r#"{"enabledPlugins":{"dfw@acme":true}}"#;
        user(&on.replace("}}", "},\"disableAllHooks\":true}"));
        unsure(SETTINGS, DISABLE_ALL_HOOKS);
        user(on);
        // Every file `copilot help config` names, in the folder and above it in the repository.
        for dir in [&web, &repo] {
            for name in [
                ".github/copilot/settings.json",
                ".github/copilot/settings.local.json",
                ".claude/settings.json",
                ".claude/settings.local.json",
            ] {
                let file = dir.join(name);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                for (text, part) in [
                    (r#"{"enabledPlugins":{"dfw@acme":false}}"#, "is turned off"),
                    (r#"{"disableAllHooks":true}"#, DISABLE_ALL_HOOKS),
                    (BROKEN, "cannot be read"),
                ] {
                    fs::write(&file, text).unwrap();
                    unsure(name, part);
                }
                fs::remove_file(&file).unwrap();
            }
        }
        // Outside the repository nothing is read.
        let outside = tmp.join(".claude");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join(SETTINGS), BROKEN).unwrap();
        assert!(doubts().is_empty());
    }
}
