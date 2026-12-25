//! Where GitHub Copilot keeps dfw and its skills, and from which marketplace. A marketplace added
//! from a folder is used in place, a GitHub one is copied to `installed-plugins/`. A folder there
//! alone is not an install: Copilot's settings say which plugins are on.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::marketplace::{
    folder_in, marketplaces_of, owner_of, read_loose, Owner, ENABLED_PLUGINS, PLUGIN,
};
use super::paths::env_nonempty;
use super::util::MARKETPLACE_NAME;

/// The keys of Copilot's `settings.json` that name a local marketplace:
/// `{ extraKnownMarketplaces: { <name>: { source: { source: "directory", path } } } }`.
mod key {
    pub const EXTRA_KNOWN_MARKETPLACES: &str = "extraKnownMarketplaces";
    /// Where a marketplace comes from; inside it, the kind of source (`directory`).
    pub const SOURCE: &str = "source";
    /// The folder of a `directory` source.
    pub const PATH: &str = "path";
}

/// Copilot's settings file.
const SETTINGS: &str = "settings.json";
/// The folder of the marketplaces Copilot copies its plugins into.
const INSTALLED_PLUGINS: &str = "installed-plugins";

/// The plugins of one marketplace in Copilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub market: String,
    /// Directory holding the plugin folders.
    pub root: PathBuf,
    /// Folder of the dfw plugin.
    pub dfw: PathBuf,
    /// What the settings say of dfw; `None` when they do not name it.
    pub on: Option<bool>,
    pub owner: Owner,
}

impl Install {
    /// Whose the plugin `name` of this marketplace is.
    pub fn owner(&self, name: &str) -> Owner {
        owner_of(name, &self.market, Some(&self.root.join(name)))
    }
}

/// Copilot's own folder.
pub fn home() -> PathBuf {
    env_nonempty("COPILOT_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".copilot"))
}

/// Copilot's settings file.
pub fn settings_file() -> PathBuf {
    home().join(SETTINGS)
}

/// The dfw Copilot uses ([`installed_in`]).
pub fn installed() -> Install {
    installed_in(&home())
}

/// The dfw Copilot uses: dfw-marketplace's unless it is turned off, else dfw's own from another
/// marketplace that is turned on, else where dfw-marketplace's would be.
fn installed_in(home: &Path) -> Install {
    let all = installs_in(home);
    let found = all.iter().find(|i| {
        let there = i.dfw.join("bin").join(PLUGIN).exists();
        let on = if i.market == MARKETPLACE_NAME {
            i.on != Some(false)
        } else {
            i.on == Some(true)
        };
        there && on && i.owner == Owner::Ours
    });
    found.unwrap_or(&all[0]).clone()
}

/// Every dfw the settings name, and first the place of dfw-marketplace's, whether it is there or not.
pub fn installs() -> Vec<Install> {
    installs_in(&home())
}

fn installs_in(home: &Path) -> Vec<Install> {
    let settings = read_loose(&home.join(SETTINGS));
    let mut markets = vec![MARKETPLACE_NAME.to_string()];
    if let Some(plugins) = settings.get(ENABLED_PLUGINS).and_then(Value::as_object) {
        markets.extend(marketplaces_of(plugins.keys(), PLUGIN));
    }
    markets.dedup();
    markets
        .into_iter()
        .map(|m| install_of(home, &settings, m))
        .collect()
}

/// Where Copilot keeps the plugins of one marketplace.
fn install_of(home: &Path, settings: &Value, market: String) -> Install {
    let local = settings
        .get(key::EXTRA_KNOWN_MARKETPLACES)
        .and_then(|m| m.get(&market)?.get(key::SOURCE))
        .filter(|s| s.get(key::SOURCE).and_then(Value::as_str) == Some("directory"))
        .and_then(|s| s.get(key::PATH)?.as_str())
        .filter(|p| !p.is_empty())
        .map(Path::new);
    // dfw's own marketplace has every plugin in plugins/; another says where in its file.
    let listed = local
        .filter(|_| market != MARKETPLACE_NAME)
        .and_then(|dir| Some(folder_in(dir, PLUGIN)?.parent()?.to_path_buf()));
    let root = listed.unwrap_or_else(|| match local {
        Some(dir) => dir.join("plugins"),
        None => home.join(INSTALLED_PLUGINS).join(&market),
    });
    let dfw = root.join(PLUGIN);
    Install {
        on: settings
            .get(ENABLED_PLUGINS)
            .and_then(|p| p.get(format!("{PLUGIN}@{market}"))?.as_bool()),
        owner: owner_of(PLUGIN, &market, Some(&dfw)),
        dfw,
        root,
        market,
    }
}

/// Whether Copilot has a plugin `name` from anywhere but `market`: its bare name could then mean
/// that one.
pub fn has_elsewhere(name: &str, market: &str) -> bool {
    has_elsewhere_in(&home(), name, market)
}

fn has_elsewhere_in(home: &Path, name: &str, market: &str) -> bool {
    let settings = read_loose(&home.join(SETTINGS));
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
    use crate::core::util::test_dir;
    use serde_json::json;

    const ACME: &str = "acme";
    const DFW_JSON: &str = r#"{"dependencies":["impeccable","hallmark"]}"#;

    #[test]
    fn the_folder_of_dfw_marketplace_follows_its_source() {
        let home = test_dir("copilot-home");
        let copied = home.join(INSTALLED_PLUGINS).join(MARKETPLACE_NAME);
        let root = || installed_in(&home).root;
        assert_eq!(installed_in(&home).dfw, copied.join(PLUGIN));
        assert_eq!(root(), copied);
        let settings = |text: &str| fs::write(home.join(SETTINGS), text).unwrap();
        settings("{ broken");
        assert_eq!(root(), copied);
        let from = |source: Value| {
            settings(&json!({ (key::EXTRA_KNOWN_MARKETPLACES): { (MARKETPLACE_NAME): { (key::SOURCE): source } } }).to_string());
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
        assert_eq!(installs_in(&home)[1].owner, Owner::Stranger);
        // dfw-marketplace's own comes first, unless it is turned off.
        plugin(&dir(MARKETPLACE_NAME), true);
        on(json!({ "dfw@acme": true }));
        assert_eq!(market(), MARKETPLACE_NAME);
        on(json!({ "dfw@acme": true, "dfw@dfw-marketplace": false }));
        assert_eq!(market(), ACME);
    }
}
