//! The `dfw` a shell finds on `PATH` against the installed plugin. The host puts the plugin's
//! `bin/` on the agent's `PATH`, but an older `dfw` in `~/.local/bin` comes before it: the hooks then
//! run one version and the commands the agent types another, on one project's state. `dfw doctor`
//! and the session-start hook say so.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use super::binary::{binary_path, installer};
use super::install::leave_pin;
pub use super::older::is_later;
use super::older::{in_bins, is_version, named_versions, numbers, small_text};
use crate::core::copilot;
use crate::core::host::{id, Host};
use crate::core::js;
use crate::core::marketplace::{installed, marketplace_source, scope, ENABLED_PLUGINS, PLUGIN};
use crate::core::paths::{
    canonicalize, claude_dir, file as names, global_dir, same_place, MANIFEST_VERSION,
};
use crate::core::process::{find_executable, is_program, plan_for, run_timed, PATH_VAR};
use crate::core::shown::is_unseen;
use crate::core::util::{plugin_manifest, MARKETPLACE_NAME};
use crate::core::word::command;

/// The second line of the script `install.sh` writes where it cannot make a link (Windows).
const SCRIPT_MARK: &str = "# dfw: written by install.sh, replaced by the next install";
/// How long a `dfw` that files say nothing about has to give its version.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the `dfw` on `PATH` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A link to a binary in dfw's folder.
    Link,
    /// Installed by dfw in another form: a plugin's launcher or the script of `install.sh`.
    Installed,
    /// Any other file, a binary of dfw's folder with that folder on `PATH` included.
    Stranger,
}

/// The `dfw` on `PATH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathDfw {
    file: PathBuf,
    kind: Kind,
    /// The version that runs, not the one its folder is called after.
    version: Option<String>,
    /// What it did when it was asked for its version and gave none.
    failed: Option<String>,
}

/// The first `dfw` on `PATH`, with its version when files tell it.
pub fn on_path() -> Option<PathDfw> {
    Some(read(find()?, &global_dir().join(names::BIN)))
}

/// On Windows the agent's shell is Git Bash, which also finds the script that has no extension.
fn find() -> Option<PathBuf> {
    if cfg!(windows) {
        let path = std::env::var_os(PATH_VAR)?;
        return std::env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .flat_map(|dir| ["dfw", "dfw.exe", "dfw.cmd"].map(|n| dir.join(n)))
            .find(|f| f.is_file());
    }
    find_executable(PLUGIN)
}

fn read(file: PathBuf, bins: &Path) -> PathDfw {
    let (kind, version) = known(&file, bins).unwrap_or((Kind::Stranger, None));
    PathDfw {
        file,
        kind,
        version,
        failed: None,
    }
}

/// A `dfw` in a relative (or empty) folder of `PATH` that comes before every other: a shell runs that
/// one here. It is named and never started, since the folder may be a cloned repository's.
pub fn relative_first() -> Option<String> {
    let path = std::env::var_os(PATH_VAR)?;
    let names = if cfg!(windows) {
        &["dfw", "dfw.exe", "dfw.cmd"][..]
    } else {
        &[PLUGIN]
    };
    let dir = std::env::split_paths(&path).find(|dir| {
        let dir = Path::new(".").join(dir);
        names
            .iter()
            .any(|n| is_program(&dir.join(n).display().to_string()))
    })?;
    if dir.is_absolute() {
        return None;
    }
    Some(format!(
        "PATH has the relative folder \"{}\" first, and here it holds a {PLUGIN}: a shell in this folder runs that one, whatever it is; it was not started (take the folder out of PATH)",
        dir.display()
    ))
}

/// The version a launcher of `version` runs: its own binary, else the newest one there is
/// (`core/bin/dfw`).
fn runs(version: String, bins: &Path) -> String {
    let there = |v: &str| {
        ["dfw", "dfw.exe"]
            .iter()
            .any(|exe| is_program(&bins.join(v).join(exe).display().to_string()))
    };
    if there(&version) {
        return version;
    }
    let newest = fs::read_dir(bins)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|v| numbers(v).is_some() && there(v))
        .max_by_key(|v| numbers(v));
    newest.unwrap_or(version)
}

/// The kind and version of a `dfw` that dfw put there; `bins` holds the binaries by version.
fn known(file: &Path, bins: &Path) -> Option<(Kind, Option<String>)> {
    if let Some(version) = in_bins(file, bins) {
        let kind = if file.is_symlink() {
            Kind::Link
        } else {
            Kind::Stranger
        };
        return Some((kind, Some(version)));
    }
    let real = canonicalize(file).ok()?;
    if let Some(text) = small_text(&real).filter(|t| t.lines().nth(1) == Some(SCRIPT_MARK)) {
        // exec '<dfw home>/bin/<version>/dfw.exe' "$@", in Git Bash's form of the path.
        return Some((Kind::Installed, named_versions(&text).pop()));
    }
    let root = real.parent()?.parent()?;
    let version = manifest_version(root)?;
    Some((Kind::Installed, Some(runs(version, bins))))
}

/// What a finding of [`PathDfw::differs_from`] is called in doctor and in the session's context.
pub const LABEL: &str = "dfw on PATH";

/// The version of a dfw plugin folder.
pub fn manifest_version(root: &Path) -> Option<String> {
    let manifest = plugin_manifest(Some(root)).ok()?;
    let text = |key: &str| manifest.get(key).and_then(serde_json::Value::as_str);
    if text("name") != Some(PLUGIN) {
        return None;
    }
    is_version(text(MANIFEST_VERSION)?)
}

/// An installed dfw plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Plugin {
    host: &'static str,
    dir: PathBuf,
    market: String,
    scope: String,
}

/// An installed dfw plugin and the version its hooks run.
pub struct Hooks {
    plugin: Plugin,
    /// The version of the plugin itself. Its program can be gone: then the newest one runs.
    own: String,
    pub version: String,
}

/// The installed dfw plugins whose hooks run: Claude Code's for the project at `root`, from any
/// marketplace, and Copilot's.
pub fn hooks_of(root: &Path) -> Vec<Hooks> {
    let bins = global_dir().join(names::BIN);
    let copilot = copilot::installed();
    // Turned off, none of its hooks run.
    let copilot = (copilot.on != Some(false)).then(|| Plugin {
        host: id::COPILOT,
        dir: copilot.dir,
        market: copilot.market,
        scope: scope::USER.into(),
    });
    claude_plugins(&claude_dir(), root)
        .into_iter()
        .chain(copilot)
        .filter_map(|plugin| {
            let own = manifest_version(&plugin.dir)?;
            let version = runs(own.clone(), &bins);
            Some(Hooks {
                plugin,
                own,
                version,
            })
        })
        .collect()
}

/// What brings plugins to the newest version, unless their source is pinned to one.
fn install() -> String {
    format!("{PLUGIN} {}", command::INSTALL)
}

impl Hooks {
    /// One line when the plugin is older than the program its hooks run: an install removes the
    /// program of its version.
    pub fn behind(&self) -> Option<String> {
        let Self {
            plugin,
            own,
            version,
        } = self;
        is_later(version, own).then(|| {
            format!(
                "the {PLUGIN} plugin of {} is {own}, its hooks run {version}: its skills may not know what this program does. To mend it: {}",
                plugin.host,
                self.update()
            )
        })
    }

    /// What brings this plugin to the newest version.
    pub fn update(&self) -> String {
        let Plugin {
            host,
            market,
            scope,
            ..
        } = &self.plugin;
        // dfw changes the source of its own marketplace only, and no install of an organization.
        if market != MARKETPLACE_NAME || !scope::OF_A_USER.contains(&scope.as_str()) {
            return install();
        }
        let source = if *host == id::COPILOT {
            copilot::source_in(&copilot::home(), market)
        } else {
            marketplace_source(&claude_dir(), market)
        };
        source
            .and_then(|source| leave_pin(host, &source, scope))
            .unwrap_or_else(|| match scope.as_str() {
                scope::USER => install(),
                // Without it the user would get a second dfw, and this one stays as it is.
                _ => format!("{} --host {host} --scope {scope}", install()),
            })
    }
}

/// [`Hooks::update`] for the plugin of `host` whose hooks run `version` in the project at `root`.
pub fn update_of(host: &Host, version: &str, root: &Path) -> String {
    hooks_of(root)
        .iter()
        .find(|hooks| hooks.plugin.host == host.id && hooks.version == version)
        .map_or_else(install, Hooks::update)
}

/// The dfw plugins Claude Code has for `project` and does not have turned off. `dfw.json` tells
/// dfw's from another plugin of that name.
fn claude_plugins(claude: &Path, project: &Path) -> Vec<Plugin> {
    let json = |file: PathBuf| -> Value {
        fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null)
    };
    let own = project.join(".claude");
    // The strongest first.
    let settings = [
        own.join("settings.local.json"),
        own.join("settings.json"),
        claude.join("settings.json"),
    ]
    .map(json);
    let off = |id: &str| {
        let named = settings
            .iter()
            .find_map(|s| s.get(ENABLED_PLUGINS)?.get(id));
        named == Some(&Value::Bool(false))
    };
    let list = json(claude.join("plugins").join("installed_plugins.json"));
    let installs = list.get(installed::PLUGINS).and_then(Value::as_object);
    installs
        .into_iter()
        .flatten()
        .filter(|(id, _)| id.split('@').next() == Some(PLUGIN) && !off(id))
        .filter_map(|(id, entries)| Some((id.split_once('@')?.1, entries.as_array()?)))
        .flat_map(|(market, entries)| entries.iter().map(move |entry| (market, entry)))
        .filter(|(_, entry)| {
            let place = entry.get(installed::PROJECT_PATH).filter(|p| js::truthy(p));
            place.is_none_or(|p| {
                p.as_str()
                    .is_some_and(|p| same_place(Path::new(p), project))
            })
        })
        .filter_map(|(market, entry)| {
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            Some(Plugin {
                host: id::CLAUDE,
                dir: PathBuf::from(text(installed::INSTALL_PATH)?),
                market: market.to_string(),
                scope: text(installed::SCOPE).unwrap_or(scope::USER).to_string(),
            })
        })
        .filter(|plugin| plugin.dir.join("dfw.json").is_file())
        .collect()
}

/// `text` as one word of a POSIX shell.
fn shell_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

impl PathDfw {
    /// Asks the program for its version when files did not tell it.
    pub fn ask(mut self) -> Self {
        if self.version.is_none() {
            let exe = self.file.display().to_string();
            let plan = plan_for(&exe, vec![command::VERSION.into()], cfg!(windows));
            // Up to 0.10.1 a dfw gives the version of the plugin this variable names.
            let own = [("DFW_PLUGIN_ROOT".to_string(), String::new())];
            let ran = run_timed(&plan, None, &own, PATIENCE);
            // "dfw 1.2.3 (native)"; another program of that name says something else.
            let mut words = ran.stdout.split_whitespace();
            self.version = words
                .next()
                .filter(|w| *w == PLUGIN)
                .and_then(|_| is_version(words.next()?));
            if self.version.is_none() {
                self.failed = Some(if ran.timed_out {
                    format!("did not answer in {} seconds", PATIENCE.as_secs())
                } else {
                    let line: String = ran
                        .stdout
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .filter(|c| !is_unseen(*c))
                        .take(60)
                        .collect();
                    format!("gave no version (it printed \"{}\")", line.trim())
                });
            }
        }
        self
    }

    /// One line when this `dfw` has another version than the one the hooks run, `wanted`: the file,
    /// both versions and what mends it; also when it was asked and gave no version. `update` says what
    /// brings the hooks to the newest version, and is asked only when they are the older ones.
    pub fn differs_from(&self, wanted: &str, update: impl FnOnce() -> String) -> Option<String> {
        if let Some(failed) = &self.failed {
            return Some(format!(
                "{} {failed} to \"{PLUGIN} {}\", so a {PLUGIN} command typed in a shell may not run what the hooks run (remove or replace it)",
                self.file.display(),
                command::VERSION
            ));
        }
        let version = self.version.as_deref()?;
        let order = numbers(version)?.cmp(&numbers(wanted)?);
        if order == Ordering::Equal {
            return None;
        }
        Some(format!(
            "{} runs {version}, the hooks run {wanted}: commands typed in a shell run another version than the hooks and may record approvals in another form. To mend it: {}",
            self.file.display(),
            self.fix(order, wanted, update)
        ))
    }

    fn fix(&self, order: Ordering, wanted: &str, update: impl FnOnce() -> String) -> String {
        let file = self.file.display();
        let binary = binary_path(wanted);
        if order == Ordering::Greater {
            update()
        } else if self.kind == Kind::Stranger {
            format!("remove or replace {file}")
        } else if self.kind == Kind::Link && binary.is_file() {
            format!(
                "ln -sf {} {}",
                shell_word(&binary.display().to_string()),
                shell_word(&file.to_string())
            )
        } else {
            installer()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;

    const OLD: &str = "0.6.11";
    const PLUGIN_VERSION: &str = "0.6.12";
    const TENTH: &str = "0.6.10";
    const NINTH: &str = "0.6.9";

    /// A file the user may run.
    fn program(file: &Path) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "binary").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn the_script_is_the_one_install_sh_writes() {
        assert!(include_str!("../../../install.sh").contains(SCRIPT_MARK));
    }

    #[test]
    fn the_version_is_read_from_where_the_file_leads() {
        let tmp = test_dir("path-dfw");
        let bins = tmp.join("home/bin");
        let old = bins.join(OLD).join(PLUGIN);
        program(&old);
        let version = |file: &Path| read(file.to_path_buf(), &bins);
        // The folder of binaries itself on PATH: no link to point elsewhere.
        assert_eq!(version(&old).kind, Kind::Stranger);
        assert_eq!(version(&old).version.as_deref(), Some(OLD));
        let plugin = tmp.join("plugin");
        let own = plugin.join("bin").join(PLUGIN);
        fs::create_dir_all(own.parent().unwrap()).unwrap();
        fs::write(&own, "#!/bin/sh\n").unwrap();
        assert_eq!(version(&own).version, None);
        fs::write(
            plugin.join("plugin.json"),
            r#"{"name":"dfw","version":"0.6.10"}"#,
        )
        .unwrap();
        let launcher = version(&own);
        assert_eq!(
            launcher.version.as_deref(),
            Some(OLD),
            "its binary is not there"
        );
        program(&bins.join(TENTH).join(PLUGIN));
        let launcher = version(&own);
        assert_eq!(launcher.version.as_deref(), Some(TENTH));
        assert!(launcher
            .differs_from(PLUGIN_VERSION, install)
            .unwrap()
            .contains("install.sh | sh"));
        let script = tmp.join("dfw");
        fs::write(
            &script,
            format!("#!/bin/sh\n{SCRIPT_MARK}\nexec '/c/Users/a b/.config/dfw/bin/0.6.9/dfw.exe' \"$@\"\n"),
        )
        .unwrap();
        assert_eq!(version(&script).version.as_deref(), Some(NINTH));
        // Another program called dfw: unknown until it is asked, and never called dfw's own.
        fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
        assert_eq!(version(&script).version, None);
        assert_eq!(version(&script).differs_from(PLUGIN_VERSION, install), None);
        #[cfg(unix)]
        {
            let link = tmp.join("link");
            std::os::unix::fs::symlink(&old, &link).unwrap();
            assert_eq!(version(&link).kind, Kind::Link);
            assert_eq!(version(&link).version.as_deref(), Some(OLD));
            // What an install must not take from the shell: the link, not the plugin's launcher.
            let shell = tmp.join("shell");
            fs::create_dir_all(&shell).unwrap();
            let mine = shell.join(PLUGIN);
            std::os::unix::fs::symlink(&old, &mine).unwrap();
            const WRAPPER: &str = "wrapper";
            let wrapper = tmp.join(WRAPPER).join(PLUGIN);
            fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
            fs::write(
                &wrapper,
                "#!/bin/sh\nexec ~/.config/dfw/bin/0.6.9/dfw \"$@\"\n",
            )
            .unwrap();
            let dirs = [
                own.parent().unwrap().to_path_buf(),
                PathBuf::from("rel"),
                shell,
                tmp.join(WRAPPER),
            ];
            let found: Vec<_> = crate::tools::older::programs_in(dirs.into_iter(), &bins)
                .into_iter()
                .map(|by| (by.version, by.file))
                .collect();
            assert_eq!(
                found,
                [(OLD.to_string(), mine), (NINTH.to_string(), wrapper)]
            );
        }
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let (old, new) = ("0.9.8", "0.10.4");
        assert!(is_later(new, old));
        assert!(!is_later(old, new) && !is_later(new, new) && !is_later("next", old));
        let dfw = |version: &str| PathDfw {
            file: "/x/dfw".into(),
            kind: Kind::Stranger,
            version: Some(version.into()),
            failed: None,
        };
        assert_eq!(
            dfw(PLUGIN_VERSION).differs_from(PLUGIN_VERSION, install),
            None
        );
        assert!(dfw("0.6.9")
            .differs_from(PLUGIN_VERSION, install)
            .unwrap()
            .ends_with("remove or replace /x/dfw"));
        assert!(dfw("0.10.0")
            .differs_from("0.9.1", install)
            .unwrap()
            .ends_with("To mend it: dfw install"));
        assert_eq!(dfw("dev").differs_from(PLUGIN_VERSION, install), None);
    }

    #[test]
    fn a_launcher_runs_its_own_version_else_the_newest() {
        let bins = test_dir("path-dfw-runs");
        assert_eq!(runs(OLD.into(), &bins), OLD, "nothing installed");
        // The last is no version.
        let folders = [NINTH, TENTH, "notes"];
        for v in folders {
            fs::create_dir_all(bins.join(v)).unwrap();
            fs::write(bins.join(v).join(PLUGIN), "").unwrap();
        }
        #[cfg(unix)]
        assert_eq!(runs(OLD.into(), &bins), OLD, "none of them can be run");
        for v in folders {
            program(&bins.join(v).join(PLUGIN));
        }
        fs::create_dir_all(bins.join("0.7.0")).unwrap();
        assert_eq!(runs(PLUGIN_VERSION.into(), &bins), TENTH);
        assert_eq!(runs(NINTH.into(), &bins), NINTH);
    }

    #[test]
    fn a_path_is_one_word_for_the_shell() {
        assert_eq!(shell_word("/a b/$x`y`\"z"), "'/a b/$x`y`\"z'");
        assert_eq!(shell_word("/it's"), r"'/it'\''s'");
    }

    #[test]
    fn only_dfw_installed_for_the_project_and_not_off_counts() {
        let tmp = test_dir("path-dfw-claude");
        let (claude, here) = (tmp.join("claude"), tmp.join("here"));
        let dir = |name: &str| {
            let dir = tmp.join(name);
            fs::create_dir_all(&dir).unwrap();
            dir
        };
        const ID: &str = "dfw@acme";
        let ours = dir("ours");
        fs::write(ours.join("dfw.json"), "{}").unwrap();
        let list = |id: &str, project: Option<&Path>, dir: &Path| {
            let entry = serde_json::json!({ "projectPath": project, "installPath": dir });
            let text = serde_json::json!({ "plugins": { (id): [entry] } }).to_string();
            fs::create_dir_all(claude.join("plugins")).unwrap();
            fs::write(claude.join("plugins/installed_plugins.json"), text).unwrap();
        };
        let found = || {
            let plugins = claude_plugins(&claude, &here).into_iter();
            plugins.map(|plugin| plugin.dir).collect::<Vec<_>>()
        };
        assert!(found().is_empty());
        list(ID, None, &ours);
        assert_eq!(found(), std::slice::from_ref(&ours));
        list(ID, Some(&here), &ours);
        assert_eq!(found().len(), 1);
        list(ID, Some(&tmp), &ours);
        assert!(found().is_empty(), "another project's");
        list("dfw@tools", None, &dir("theirs"));
        assert!(found().is_empty(), "another author's");
        list(ID, None, &ours);
        fs::create_dir_all(here.join(".claude")).unwrap();
        let off = r#"{"enabledPlugins":{"dfw@acme":false}}"#;
        fs::write(here.join(".claude/settings.json"), off).unwrap();
        assert!(found().is_empty(), "turned off");
    }
}
