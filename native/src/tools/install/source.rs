//! Where a host has dfw-marketplace from, and whether that may change. A host has one source for a
//! name, and changing it uninstalls what came from the old one, in every scope and folder. So dfw
//! looks before the first change in any host, and leaves the source alone when others use it.

use std::path::{Path, PathBuf};

use crate::core::copilot;
use crate::core::error::DfwError;
use crate::core::host::{id, Host};
use crate::core::host_settings::{Dialect, Settings};
use crate::core::marketplace::{
    folder_in, is_path, marketplace_source, name_of_folder, plugins_from, scope, settings_files,
    Reach, Source, Used, EXTRA_KNOWN_MARKETPLACES, PLUGIN,
};
use crate::core::paths::{claude_dir, resolve, same_place};
use crate::core::util::out;
use crate::tools::binary::RELEASE_REPO;

use super::stays::{folder, listed, other_dfw, shown};
use super::{norm, warn, Runner, MARKET, OLD_FOLDER};

/// What `dfw install` does with the source of dfw-marketplace in one host.
pub enum Plan {
    /// The host's files do not say where it is from: its own list decides.
    Unknown,
    /// It is the source that is asked for.
    Same,
    /// No source is asked for, and it is from somewhere else than the release repository.
    Keep(Source),
    Change(Change),
}

/// A source that may change: nothing else comes from it.
pub struct Change {
    old: Source,
    /// Folders that do not exist any more, for which something is still recorded.
    gone: Vec<PathBuf>,
    /// Whether dfw or a skill of it is installed from the old source for what is asked.
    installed: bool,
    /// The scopes that declare the marketplace.
    declared: Vec<&'static str>,
    /// The settings files of the current folder among them.
    files: Vec<PathBuf>,
}

/// What is asked for.
pub struct Asked<'a> {
    /// `--source`.
    pub source: Option<&'a str>,
    pub scope: &'a str,
    /// The current folder.
    pub here: &'a Path,
    /// dfw and its skills.
    pub plugins: &'a [String],
}

impl Asked<'_> {
    fn place(&self) -> &str {
        self.source.unwrap_or(RELEASE_REPO)
    }

    fn is_from(&self, old: &Source) -> bool {
        let asked = self.place();
        norm(&old.place) == norm(asked)
            || old.is_folder && is_path(asked) && same_place(Path::new(&old.place), &resolve(asked))
    }
}

fn is_gone(source: &Source) -> bool {
    source.is_folder && !Path::new(&source.place).is_dir()
}

/// The source as text; that a folder is gone is said.
fn described(source: &Source) -> String {
    let gone = if is_gone(source) {
        ", a folder that does not exist any more"
    } else {
        ""
    };
    format!("{}{gone}", shown(&source.place))
}

/// The plan for one host, from its files alone; an error says why nothing may be changed.
pub fn look(h: &Host, asked: &Asked) -> Result<Plan, DfwError> {
    let refused = if h.id == id::CLAUDE {
        look_claude(&claude_dir(), asked)
    } else {
        look_copilot(&copilot::home(), asked)
    };
    refused.map_err(|why| DfwError::new(format!("{MARKET} of {} {why}", h.name)))
}

/// The plan as far as the source alone decides it.
fn first_look(old: Option<Source>, asked: &Asked) -> Result<Source, Plan> {
    let Some(old) = old else {
        return Err(Plan::Unknown);
    };
    if asked.is_from(&old) {
        return Err(Plan::Same);
    }
    if asked.source.is_none() && !is_gone(&old) {
        return Err(Plan::Keep(old));
    }
    Ok(old)
}

fn comes_from(old: &Source, asked: &Asked) -> String {
    format!(
        "comes from {}, not from {}",
        described(old),
        shown(asked.place())
    )
}

fn look_claude(claude: &Path, asked: &Asked) -> Result<Plan, String> {
    let old = match first_look(marketplace_source(claude, MARKET), asked) {
        Ok(old) => old,
        Err(plan) => return Ok(plan),
    };
    let comes = comes_from(&old, asked);
    let used = plugins_from(claude, MARKET).map_err(|why| {
        format!(
            "{comes}, and dfw cannot tell what else comes from it: {}. Nothing was changed.",
            shown(&why)
        )
    })?;
    let reach = Reach::Scope(asked.scope, asked.here);
    let is_own = |u: &Used| u.counts(reach) && asked.plugins.contains(&u.name);
    let (own, others): (Vec<Used>, Vec<Used>) = used.into_iter().partition(is_own);
    let (gone, others): (Vec<Used>, Vec<Used>) = others
        .into_iter()
        .partition(|u| u.project.as_deref().is_some_and(|p| !p.is_dir()));
    if !others.is_empty() {
        let mut lines = vec![format!(
            "{comes}. Changing that would uninstall what else comes from it: {}. Nothing was changed.",
            listed(&others, asked.plugins)
        )];
        lines.extend(other_dfw(claude, reach));
        if others.iter().any(|u| u.scope == scope::MANAGED) {
            lines.push("So dfw cannot change the source: your organization uses it.".to_string());
        }
        return Err(lines.join("\n"));
    }
    if let Some(source) = asked.source.filter(|s| !own.is_empty() && is_path(s)) {
        let dir = resolve(source);
        if name_of_folder(&dir).as_deref() != Some(MARKET) || folder_in(&dir, PLUGIN).is_none() {
            return Err(format!(
                "{comes}: {} has no marketplace \"{MARKET}\" with the plugin {PLUGIN}. Nothing was changed.",
                shown(source)
            ));
        }
    }
    let declares = |file: &PathBuf| {
        Settings::read(file, Dialect::Json)
            .and_then(|s| s.value.get(EXTRA_KNOWN_MARKETPLACES)?.get(MARKET).cloned())
            .is_some()
    };
    let declared: Vec<(&'static str, PathBuf)> = settings_files(claude, asked.here)
        .into_iter()
        .filter(|(_, file)| declares(file))
        .collect();
    let mut gone: Vec<PathBuf> = gone.into_iter().filter_map(|u| u.project).collect();
    gone.dedup();
    Ok(Plan::Change(Change {
        old,
        gone,
        installed: !own.is_empty(),
        files: declared
            .iter()
            .filter(|(s, _)| *s != scope::USER)
            .map(|(_, file)| file.clone())
            .collect(),
        declared: declared.into_iter().map(|(s, _)| s).collect(),
    }))
}

/// Stops when something else comes from the marketplace, for a host whose files do not say where that
/// is from but whose list does.
pub fn nobody_else(asked: &Asked) -> Result<(), DfwError> {
    let refused = |why: String| DfwError::new(format!("{MARKET} of Claude Code {why}"));
    let used = plugins_from(&claude_dir(), MARKET).map_err(|why| {
        refused(format!(
            "comes from another source, and dfw cannot tell what else comes from it: {}.",
            shown(&why)
        ))
    })?;
    let reach = Reach::Scope(asked.scope, asked.here);
    let others: Vec<Used> = used
        .into_iter()
        .filter(|u| !(u.counts(reach) && asked.plugins.contains(&u.name)))
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    Err(refused(format!(
        "comes from another source than {}. Changing that would uninstall what else comes from it: {}.",
        shown(asked.place()),
        listed(&others, asked.plugins)
    )))
}

fn look_copilot(home: &Path, asked: &Asked) -> Result<Plan, String> {
    let old = match first_look(copilot::source_in(home, MARKET), asked) {
        Ok(old) => old,
        Err(plan) => return Ok(plan),
    };
    let used = copilot::plugins_from(home, MARKET);
    if used.is_empty() {
        return Ok(Plan::Change(Change {
            old,
            gone: Vec::new(),
            installed: false,
            declared: Vec::new(),
            files: Vec::new(),
        }));
    }
    let others: Vec<String> = used
        .iter()
        .filter(|p| !asked.plugins.contains(p) && *p != OLD_FOLDER)
        .map(|p| shown(p))
        .collect();
    let way = if others.is_empty() {
        "Run \"dfw uninstall --host copilot\", then this command again.".to_string()
    } else {
        format!(
            "Not only dfw comes from it: {} has to go first, or the source stays.",
            others.join(", ")
        )
    };
    Err(format!(
        "{}, and Copilot keeps it while plugins from it are installed. Nothing was changed. {way}",
        comes_from(&old, asked)
    ))
}

/// Whether Copilot has another source than the asked one after dfw added that.
pub fn copilot_kept(h: &Host, source: &str) -> Result<(), DfwError> {
    let asked = Asked {
        source: Some(source),
        scope: scope::USER,
        here: Path::new(""),
        plugins: &[],
    };
    match copilot::source_in(&copilot::home(), MARKET) {
        Some(now) if !asked.is_from(&now) => Err(DfwError::new(format!(
            "{} still has {MARKET} from {}, not from {}.",
            h.name,
            described(&now),
            shown(source)
        ))),
        _ => Ok(()),
    }
}

/// Where dfw comes from, when that is not the release repository.
pub fn kept_line(h: &Host, old: &Source) -> String {
    format!(
        "{}: dfw comes from {}. For the release: dfw install --source {RELEASE_REPO}",
        h.name,
        described(old)
    )
}

impl Change {
    /// What the user must know before the removal.
    fn warnings(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .gone
            .iter()
            .map(|dir| {
                format!(
                    "Claude Code: what is recorded for {} goes with the old source; that folder does not exist (any more, or its drive is not mounted).",
                    folder(dir)
                )
            })
            .collect();
        lines.extend(self.files.iter().map(|file| {
            format!(
                "Claude Code: the declaration of {MARKET} in {} goes too.",
                folder(file)
            )
        }));
        if self.installed {
            lines.push(format!(
                "Claude Code: dfw and its skills are uninstalled from {} and installed again; options saved for them are lost.",
                described(&self.old)
            ));
        }
        lines
    }

    pub fn warn(&self) {
        self.warnings().iter().for_each(|l| out(&warn(l)));
    }

    /// The calls that put the old source back, with dfw from it.
    fn way_back(&self, asked: &Asked) -> Vec<Vec<String>> {
        let call = |args: &[&str]| args.iter().map(|a| a.to_string()).collect();
        let scopes = if self.declared.is_empty() {
            vec![asked.scope]
        } else {
            self.declared.clone()
        };
        let mut calls: Vec<Vec<String>> = scopes
            .iter()
            .map(|s| {
                call(&[
                    "plugin",
                    "marketplace",
                    "add",
                    &self.old.place,
                    "--scope",
                    s,
                ])
            })
            .collect();
        if self.installed {
            calls.extend(asked.plugins.iter().map(|p| {
                let id = format!("{p}@{MARKET}");
                call(&["plugin", "install", &id, "--scope", asked.scope])
            }));
        }
        calls
    }

    /// After a change that failed with `why`: the old source again, and dfw from it.
    pub fn take_back(&self, run: &Runner, asked: &Asked, why: &DfwError) -> DfwError {
        if is_gone(&self.old) {
            return DfwError::new(format!(
                "{why}\n{MARKET} came from {}, so there is nothing to go back to. Run this command again when that is solved.",
                described(&self.old)
            ));
        }
        // What the new source left behind; a refusal says that there is nothing.
        let _ = run.run(id::CLAUDE, &super::stays::removal(scope::USER), true);
        let calls = self.way_back(asked);
        for call in &calls {
            let args: Vec<&str> = call.iter().map(String::as_str).collect();
            if run.run(id::CLAUDE, &args, false).is_err() {
                let commands: Vec<String> = calls
                    .iter()
                    .map(|c| format!("  claude {}", shown(&c.join(" "))))
                    .collect();
                return DfwError::new(format!(
                    "{why}\nThe old source could not be put back either. By hand:\n{}",
                    commands.join("\n")
                ));
            }
        }
        let dfw = if self.installed {
            ", and dfw is installed from it"
        } else {
            ""
        };
        DfwError::new(format!(
            "{why}\n{MARKET} comes from {} again{dfw}.",
            described(&self.old)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::marketplace::{installed, installed_plugins_file, ENABLED_PLUGINS};
    use crate::core::test_dir::TestDir;
    use crate::core::util::test_dir;
    use serde_json::{json, Value};
    use std::fs;

    const TOOL: &str = "tool";
    const OLD: &str = "old";
    const NEW: &str = "new";
    const SETTINGS: &str = "settings.json";

    /// The home of a host, two clones and the folder dfw runs in.
    struct Setup {
        tmp: TestDir,
        plugins: Vec<String>,
    }

    fn write(file: &Path, value: &Value) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }

    fn from(place: &str) -> Value {
        let kind = if is_path(place) {
            "directory"
        } else {
            "github"
        };
        let key = if is_path(place) { "path" } else { "repo" };
        json!({ (MARKET): { "source": { "source": kind, (key): place } } })
    }

    impl Setup {
        fn new(name: &str) -> Self {
            let tmp = test_dir(name);
            for clone in [OLD, NEW] {
                let dir = tmp.join(clone);
                fs::create_dir_all(dir.join("plugins").join(PLUGIN)).unwrap();
                let plugin = json!({ "name": PLUGIN, "source": "./plugins/dfw" });
                write(
                    &dir.join(".claude-plugin").join("marketplace.json"),
                    &json!({ "name": MARKET, "plugins": [plugin] }),
                );
            }
            let plugins = [PLUGIN, "hallmark"].map(String::from).to_vec();
            Setup { tmp, plugins }
        }

        fn at(&self, name: &str) -> String {
            self.tmp.join(name).display().to_string()
        }

        fn known(&self, place: &str) {
            let file = self.tmp.join("plugins").join("known_marketplaces.json");
            write(&file, &from(place));
        }

        /// The plugins Claude Code has: name, scope and folder.
        fn has(&self, list: &[(&str, &str, Option<&str>)]) {
            let mut ids = json!({});
            for (name, scope, dir) in list {
                let mut entry = json!({ (installed::SCOPE): scope });
                if let Some(dir) = dir {
                    entry[installed::PROJECT_PATH] = json!(self.tmp.join(dir));
                }
                let id = format!("{name}@{MARKET}");
                let entries = ids.as_object_mut().unwrap().entry(id).or_insert(json!([]));
                entries.as_array_mut().unwrap().push(entry);
            }
            let list = json!({ (installed::PLUGINS): ids });
            write(&installed_plugins_file(&self.tmp), &list);
        }

        fn asked<'a>(&'a self, source: Option<&'a str>, scope: &'a str) -> Asked<'a> {
            Asked {
                source,
                scope,
                here: &self.tmp,
                plugins: &self.plugins,
            }
        }

        fn claude(&self, source: Option<&str>) -> Result<Plan, String> {
            look_claude(&self.tmp, &self.asked(source, scope::USER))
        }
    }

    fn refusal(plan: Result<Plan, String>) -> String {
        plan.err().expect("a refusal")
    }

    fn change(plan: Result<Plan, String>) -> Change {
        match plan {
            Ok(Plan::Change(change)) => change,
            Ok(_) => panic!("another plan"),
            Err(why) => panic!("{why}"),
        }
    }

    #[test]
    fn the_source_alone_decides_when_it_does_not_change() {
        let s = Setup::new("source-same");
        assert!(matches!(s.claude(None), Ok(Plan::Unknown)), "no file");
        s.known(&s.at(OLD));
        let same = [s.at(OLD), format!("{}/", s.at(OLD)), s.at("new/../old")];
        for asked in same {
            assert!(matches!(s.claude(Some(&asked)), Ok(Plan::Same)), "{asked}");
        }
        assert!(matches!(s.claude(None), Ok(Plan::Keep(_))));
        s.known(RELEASE_REPO);
        assert!(matches!(s.claude(None), Ok(Plan::Same)));
        let address = format!("https://github.com/{RELEASE_REPO}.git");
        assert!(matches!(s.claude(Some(&address)), Ok(Plan::Same)));
    }

    #[test]
    fn a_source_others_use_does_not_change() {
        let s = Setup::new("source-others");
        s.known(&s.at(OLD));
        let user = (PLUGIN, scope::USER, None);
        let new = s.at(NEW);
        for (other, named) in [
            ((PLUGIN, scope::PROJECT, Some(NEW)), "scope project"),
            ((PLUGIN, scope::MANAGED, None), "your organization uses it"),
            ((TOOL, scope::USER, None), TOOL),
        ] {
            s.has(&[user, other]);
            let why = refusal(s.claude(Some(&new)));
            assert!(why.contains(named), "{why}");
            assert!(why.contains("Nothing was changed"), "{why}");
        }
        fs::write(installed_plugins_file(&s.tmp), "{}").unwrap();
        assert!(refusal(s.claude(Some(&new))).contains("cannot tell"));
        // Without a source it changes only when the old folder is gone, after the same look.
        s.known(&s.at("deleted"));
        s.has(&[user, (PLUGIN, scope::PROJECT, Some(NEW))]);
        let why = refusal(s.claude(None));
        assert!(why.contains("does not exist any more"), "{why}");
        s.has(&[user]);
        assert!(change(s.claude(None)).installed);
    }

    #[test]
    fn what_a_change_takes_along_is_named_before_and_can_come_back() {
        let s = Setup::new("source-change");
        s.known(&s.at(OLD));
        s.has(&[
            (PLUGIN, scope::USER, None),
            (PLUGIN, scope::LOCAL, Some("a\u{1b}gone")),
        ]);
        let shared = s.tmp.join(".claude").join(SETTINGS);
        for file in [&shared, &s.tmp.join(SETTINGS)] {
            write(
                file,
                &json!({ (EXTRA_KNOWN_MARKETPLACES): from(&s.at(OLD)) }),
            );
        }
        let new = s.at(NEW);
        let change = change(s.claude(Some(&new)));
        let said = change.warnings().join("\n");
        for part in ["gone goes with", "settings.json goes too", "are lost"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(!said.contains('\u{1b}'));
        let back = change.way_back(&s.asked(Some(&new), scope::USER));
        let add = |scope: &str| {
            let old = s.at(OLD);
            ["plugin", "marketplace", "add", &old, "--scope", scope].map(String::from)
        };
        assert_eq!(back[0], add(scope::PROJECT));
        assert_eq!(back[1], add(scope::USER));
        assert_eq!(back.len(), 2 + s.plugins.len());
        assert_eq!(back[2][2], format!("{PLUGIN}@{MARKET}"));
    }

    #[test]
    fn a_folder_without_dfw_is_refused_before_dfw_is_lost() {
        let s = Setup::new("source-folder");
        let lacks = |why: String| assert!(why.contains("has no marketplace"), "{why}");
        s.known(&s.at(OLD));
        let missing = s.at("missing");
        s.has(&[]);
        assert!(
            !change(s.claude(Some(&missing))).installed,
            "nothing to lose"
        );
        s.has(&[(PLUGIN, scope::USER, None)]);
        lacks(refusal(s.claude(Some(&missing))));
        fs::remove_dir_all(s.tmp.join(NEW).join("plugins")).unwrap();
        lacks(refusal(s.claude(Some(&s.at(NEW)))));
    }

    #[test]
    fn copilot_keeps_a_source_with_plugins() {
        let s = Setup::new("source-copilot");
        let new = s.at(NEW);
        let command = "dfw uninstall --host copilot";
        let look = || look_copilot(&s.tmp, &s.asked(Some(&new), scope::USER));
        let settings = |on: &[(&str, bool)]| {
            let ids: Value = on
                .iter()
                .map(|(name, on)| (format!("{name}@{MARKET}"), json!(on)))
                .collect::<serde_json::Map<_, _>>()
                .into();
            write(
                &s.tmp.join(SETTINGS),
                &json!({ (ENABLED_PLUGINS): ids, (EXTRA_KNOWN_MARKETPLACES): from(&s.at(OLD)) }),
            );
        };
        assert!(matches!(look(), Ok(Plan::Unknown)), "no settings");
        settings(&[(PLUGIN, false)]);
        assert!(matches!(look(), Ok(Plan::Change(_))), "uninstalled");
        settings(&[(PLUGIN, true)]);
        assert!(refusal(look()).contains(command));
        settings(&[(PLUGIN, true), (TOOL, true)]);
        let why = refusal(look());
        assert!(why.contains("tool has to go first"), "{why}");
        assert!(!why.contains("dfw uninstall"), "{why}");
        // A copy that the settings do not name, also of the old layout.
        settings(&[]);
        let copies = s.tmp.join("installed-plugins").join(MARKET);
        fs::create_dir_all(copies.join(OLD_FOLDER)).unwrap();
        assert!(refusal(look()).contains(command));
    }
}
