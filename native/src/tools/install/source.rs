//! Where a host has dfw-marketplace from, and whether that may change. A host has one source for a
//! name, and changing it uninstalls what came from the old one, in every scope and folder. So dfw
//! looks before the first change in any host, and leaves the source alone when others use it.

use std::path::{Path, PathBuf};

use crate::core::copilot;
use crate::core::error::DfwError;
use crate::core::host::{id, Host};
use crate::core::host_settings::{Dialect, Settings};
use crate::core::marketplace::{
    folder_in, is_path, known_marketplaces_file, marketplace_source, name_of_folder, plugins_from,
    scope, settings_files, Reach, Source, Used, EXTRA_KNOWN_MARKETPLACES, PLUGIN,
};
use crate::core::paths::{claude_dir, resolve, same_place};
use crate::core::shown::HIDDEN;
use crate::core::util::out;
use crate::tools::binary::{installer, RELEASE_REPO};

use super::stays::{folder, listed, other_dfw, shown};
use super::way::{leave_pin, link_goes_with_copilot, to_source};
use super::{norm, warn, Runner, MARKET, OLD_FOLDER};

/// What `dfw install` does with the source of dfw-marketplace in one host.
pub enum Plan {
    /// The host's files do not say where it is from: its own list decides.
    Unknown,
    /// It is the source that is asked for.
    Same,
    /// No source is asked for, and it is from somewhere else than the release repository, or from one
    /// version of that.
    Keep(Source),
    Change(Box<Change>),
}

/// A source that may change: nothing else comes from it.
pub struct Change {
    old: Source,
    /// Folders that do not exist any more, for which something is still recorded.
    gone: Vec<PathBuf>,
    /// What of dfw and its skills is installed from the old source for what is asked.
    pub installed: Vec<String>,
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

    /// The place without the branch or tag it names: `owner/repo#v1`, `owner/repo@v1`, `<url>#v1`.
    fn pinned(&self) -> (&str, Option<&str>) {
        let asked = self.place();
        let is_url = asked.contains(':');
        let cut = asked
            .split_once('#')
            .or_else(|| asked.split_once('@').filter(|_| !is_url));
        cut.map_or((asked, None), |(place, pin)| (place, Some(pin)))
    }

    fn is_from(&self, old: &Source) -> bool {
        let asked = self.place();
        if is_path(asked) {
            return norm(&old.place) == norm(asked)
                || old.is_folder && same_place(Path::new(&old.place), &resolve(asked));
        }
        let (place, pin) = self.pinned();
        let is_pin = pin == old.pin.as_deref().or(old.sha.as_deref());
        norm(&old.place) == norm(place) && is_pin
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
    format!("{}{gone}", shown(&source.written()))
}

/// After commands with the address of `source`: what is not in them.
fn hidden_note(source: &Source) -> String {
    if !hides(source) {
        return String::new();
    }
    format!("\n{HIDDEN} stands for the user, password or query of the address, which dfw does not print: put it in yourself.")
}

/// Whether the address of `source` is not shown as it is.
fn hides(source: &Source) -> bool {
    shown(&source.place).contains(HIDDEN)
}

/// The old source as text when `now` is it again. A host may write the commit it was pinned to as a
/// branch or tag; beside one, `marketplace add` cannot name a commit, and that is said.
fn back(old: &Source, now: Option<&Source>) -> Option<String> {
    let now = now.filter(|now| now.is_folder == old.is_folder && now.written() == old.written())?;
    let lost = old
        .sha
        .as_ref()
        .filter(|_| old.pin.is_some() && now.sha != old.sha);
    let note = lost.map_or(String::new(), |sha| {
        format!(" (not pinned to the commit {} any more)", shown(sha))
    });
    Some(format!("comes from {} again{note}", described(old)))
}

/// The settings files that declare the marketplace, with their scopes.
fn declared_in(claude: &Path, here: &Path) -> Vec<(&'static str, PathBuf)> {
    let declares = |file: &PathBuf| {
        Settings::read(file, Dialect::Json)
            .and_then(|s| s.value.get(EXTRA_KNOWN_MARKETPLACES)?.get(MARKET).cloned())
            .is_some()
    };
    settings_files(claude, here)
        .into_iter()
        .filter(|(_, file)| declares(file))
        .collect()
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
        let lacks: Vec<&str> = own
            .iter()
            .map(|u| u.name.as_str())
            .filter(|name| folder_in(&dir, name).is_none())
            .collect();
        if !lacks.is_empty() {
            return Err(format!(
                "{comes}: {} lacks what you have installed: {}. Nothing was changed.",
                shown(source),
                lacks.join(", ")
            ));
        }
    }
    let declared = declared_in(claude, asked.here);
    let mut gone: Vec<PathBuf> = gone.into_iter().filter_map(|u| u.project).collect();
    gone.dedup();
    Ok(Plan::Change(Box::new(Change {
        old,
        gone,
        installed: own.into_iter().map(|u| u.name).collect(),
        files: declared
            .iter()
            .filter(|(s, _)| *s != scope::USER)
            .map(|(_, file)| file.clone())
            .collect(),
        declared: declared.into_iter().map(|(s, _)| s).collect(),
    })))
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
        return Ok(Plan::Change(Box::new(Change {
            old,
            gone: Vec::new(),
            installed: Vec::new(),
            declared: Vec::new(),
            files: Vec::new(),
        })));
    }
    let others: Vec<String> = used
        .iter()
        .filter(|p| !asked.plugins.contains(p) && *p != OLD_FOLDER)
        .map(|p| shown(p))
        .collect();
    let way = if others.is_empty() {
        let dfw = if link_goes_with_copilot() {
            format!(
                " The dfw of your shell goes with it: write \"{} -s --\" for \"dfw install\" then.",
                installer()
            )
        } else {
            String::new()
        };
        format!("Run \"dfw uninstall --host copilot\", then this command again.{dfw}")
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

/// What Copilot's settings say after dfw added a source; `refusal` is what the host said to that.
/// Copilot drops the old registration before it looks at the new one.
pub fn after_copilot(
    h: &Host,
    run: &Runner,
    asked: &Asked,
    plan: &Plan,
    refusal: Option<String>,
) -> Result<(), DfwError> {
    let now = || copilot::source_in(&copilot::home(), MARKET);
    match (now(), plan) {
        (Some(now), _) if asked.is_from(&now) => Ok(()),
        (Some(now), _) => Err(DfwError::new(format!(
            "{} still has {MARKET} from {}, not from {}.",
            h.name,
            described(&now),
            shown(asked.place())
        ))),
        (None, Plan::Change(change)) => {
            let why = refusal.unwrap_or_else(|| "its settings do not name it".to_string());
            let old = change.old.written();
            let args = ["plugin", "marketplace", "add", &old];
            if !is_gone(&change.old) {
                // Whether it is back, the settings say.
                let _ = run.run(id::COPILOT, &args, true);
            }
            let end = if let Some(back) = back(&change.old, now().as_ref()) {
                format!("It {back}.")
            } else if is_gone(&change.old) {
                format!(
                    "It came from {}, so there is nothing to go back to.",
                    described(&change.old)
                )
            } else {
                format!(
                    "The old source is not back either. By hand:\n  copilot {}{}",
                    shown(&args.join(" ")),
                    hidden_note(&change.old)
                )
            };
            Err(DfwError::new(format!(
                "{} did not take {MARKET} from {}: {why}\n{end}",
                h.name,
                shown(asked.place())
            )))
        }
        (None, _) => {
            // Without settings there is nothing that could say it.
            if copilot::user_settings().is_some() {
                let said = refusal.map_or(String::new(), |why| format!(" It said: {why}"));
                out(&warn(&format!("{}{said}", cannot_tell(h.name, asked))));
            }
            Ok(())
        }
    }
}

/// For a host that does not say where the marketplace is from.
pub fn cannot_tell(host: &str, asked: &Asked) -> String {
    format!(
        "{host}: dfw cannot tell whether {MARKET} comes from {} now, this version does not say where it is from.",
        shown(asked.place())
    )
}

/// Where dfw comes from, when that is not the release repository as it is now.
pub fn kept_line(h: &Host, old: &Source, scope: &str) -> String {
    let from = format!("{}: dfw comes from {}", h.name, described(old));
    match (old.pinned_to(), leave_pin(h.id, old, scope)) {
        // A branch does move, so nothing is said about updates.
        (Some(pin), Some(way)) => format!(
            "{from} and is pinned to {}; to follow the newest version: {way}",
            shown(pin)
        ),
        _ => format!(
            "{from}. For the release: {}",
            to_source(h.id, RELEASE_REPO, scope)
        ),
    }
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
        if hides(&self.old) {
            lines.push(format!(
                "Claude Code: the old address has a user, password or query that dfw does not print. {} has it until now; if you want to go back later, look for it in your own notes or a backup of that file.",
                folder(&known_marketplaces_file(&claude_dir()))
            ));
        }
        if !self.installed.is_empty() {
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

    /// The calls that put the old source back, each with its scope, and those that install what came
    /// from it, each with its plugin.
    fn way_back(&self, asked: &Asked) -> (Vec<Call>, Vec<Call>) {
        let call = |what: &str, args: &[&str]| Call {
            what: what.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
        };
        let scopes = if self.declared.is_empty() {
            vec![asked.scope]
        } else {
            self.declared.clone()
        };
        let old = self.old.written();
        let source = scopes
            .iter()
            .map(|s| call(s, &["plugin", "marketplace", "add", &old, "--scope", s]))
            .collect();
        let plugins = self
            .installed
            .iter()
            .map(|p| {
                let id = format!("{p}@{MARKET}");
                call(p, &["plugin", "install", &id, "--scope", asked.scope])
            })
            .collect();
        (source, plugins)
    }

    /// What of `installed` Claude Code does not have now. A list that cannot be read proves nothing,
    /// so everything counts as missing.
    fn missing(&self, claude: &Path, asked: &Asked) -> Vec<&String> {
        let reach = Reach::Scope(asked.scope, asked.here);
        let has = plugins_from(claude, MARKET).unwrap_or_default();
        let is_there = |p: &str| has.iter().any(|u| u.name == p && u.counts(reach));
        self.installed.iter().filter(|p| !is_there(p)).collect()
    }

    /// After a change that failed with `why`: the old source again, and from it what was installed.
    /// The host's files say afterwards what is back.
    pub fn take_back(&self, run: &Runner, asked: &Asked, why: &DfwError) -> DfwError {
        let claude = claude_dir();
        if is_gone(&self.old) {
            return self.nothing_to_go_back_to(&claude, asked, why);
        }
        // What the new source left behind; a refusal says that there is nothing.
        let _ = run.run(id::CLAUDE, &super::stays::removal(scope::USER), true);
        let (source, plugins) = self.way_back(asked);
        for call in source.iter().chain(&plugins) {
            let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
            let _ = run.run(id::CLAUDE, &args, true);
        }
        DfwError::new(format!("{why}\n{}", self.after(&claude, asked)))
    }

    fn nothing_to_go_back_to(&self, claude: &Path, asked: &Asked, why: &DfwError) -> DfwError {
        let missing: Vec<&str> = self
            .missing(claude, asked)
            .iter()
            .map(|p| p.as_str())
            .collect();
        let lost = if missing.is_empty() {
            String::new()
        } else {
            format!(
                " Not installed in Claude Code any more: {}. For the release: dfw install --host claude{} --source {RELEASE_REPO}",
                missing.join(", "),
                super::stays::options(asked.scope, MARKET)
            )
        };
        DfwError::new(format!(
            "{why}\n{MARKET} came from {}, so there is nothing to go back to.{lost}",
            described(&self.old)
        ))
    }

    /// What is back and what is not, from the host's files.
    fn after(&self, claude: &Path, asked: &Asked) -> String {
        let now = marketplace_source(claude, MARKET);
        let back = back(&self.old, now.as_ref());
        let declared = declared_in(claude, asked.here);
        let is_declared =
            |scope: &str| self.declared.is_empty() || declared.iter().any(|(s, _)| *s == scope);
        let missing = self.missing(claude, asked);
        let (source, plugins) = self.way_back(asked);
        let commands: Vec<String> = source
            .iter()
            .filter(|c| back.is_none() || !is_declared(&c.what))
            .chain(plugins.iter().filter(|c| missing.contains(&&c.what)))
            .map(|c| format!("  claude {}", shown(&c.args.join(" "))))
            .collect();
        let from = if let Some(back) = &back {
            format!("{MARKET} {back}")
        } else {
            let now = now.map_or("nowhere".to_string(), |now| described(&now));
            format!(
                "{MARKET} comes from {now} now, not from {} as before",
                described(&self.old)
            )
        };
        if !commands.is_empty() {
            // Only a command that adds the source has its address.
            let note = if commands.iter().any(|c| c.contains(HIDDEN)) {
                hidden_note(&self.old)
            } else {
                String::new()
            };
            return format!(
                "{from}. What is missing, by hand:\n{}{note}",
                commands.join("\n")
            );
        }
        let dfw = if self.installed.is_empty() {
            ""
        } else {
            ", and what was installed from it is installed again"
        };
        format!("{from}{dfw}.")
    }
}

/// A call of the way back, and the scope or plugin it is for.
struct Call {
    what: String,
    args: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::host::get_host;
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
            Ok(Plan::Change(change)) => *change,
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
    fn a_pinned_source_is_another_one_and_comes_back_pinned() {
        let s = Setup::new("source-pinned");
        let file = s.tmp.join("plugins").join("known_marketplaces.json");
        let known = |pin: &str, value: &str| {
            let mut source = json!({ "source": "github", "repo": RELEASE_REPO, "path": "x" });
            source[pin] = json!(value);
            write(&file, &json!({ (MARKET): { "source": source } }));
        };
        s.has(&[(PLUGIN, scope::USER, None)]);
        let at = |pin: &str| format!("{RELEASE_REPO}#{pin}");
        let address = format!("https://github.com/{RELEASE_REPO}.git#v1");
        let branch = "ref";
        for (key, pin) in [(branch, "v1"), ("sha", "c0ffee")] {
            known(key, pin);
            for same in [at(pin), at(pin).replace('#', "@")] {
                assert!(matches!(s.claude(Some(&same)), Ok(Plan::Same)));
            }
            let Ok(Plan::Keep(old)) = s.claude(None) else {
                panic!("{pin}: it stays")
            };
            let said = kept_line(get_host(None).unwrap(), &old, scope::LOCAL);
            let leave = format!("dfw install --host claude --scope local --source {RELEASE_REPO}");
            assert!(said.contains(&format!("is pinned to {pin};")), "{said}");
            assert!(said.ends_with(&leave), "{said}");
            for other in [RELEASE_REPO.to_string(), at("v2")] {
                let asked = s.asked(Some(&other), scope::USER);
                let change = change(s.claude(Some(&other)));
                assert_eq!(change.way_back(&asked).0[0].args[3], at(pin));
                // The same repository without the pin is not the old source.
                s.known(RELEASE_REPO);
                let said = change.after(&s.tmp, &asked);
                assert!(
                    said.contains(&format!("not from {} as before", at(pin))),
                    "{said}"
                );
                known(key, pin);
            }
        }
        known(branch, "v1");
        assert!(matches!(s.claude(Some(&address)), Ok(Plan::Same)));
    }

    #[test]
    fn a_source_is_back_as_the_host_can_write_it() {
        let source = |pin: Option<&str>, sha: Option<&str>| Source {
            place: RELEASE_REPO.to_string(),
            is_folder: false,
            pin: pin.map(String::from),
            sha: sha.map(String::from),
        };
        let (tag, commit) = (Some("v1"), Some("c0ffee"));
        let is_back = |old: &Source, now: Source| back(old, Some(&now)).expect("back");
        let by_commit = source(None, commit);
        let said = is_back(&by_commit, source(commit, None));
        assert!(said.ends_with("#c0ffee again"), "{said}");
        assert!(back(&by_commit, Some(&source(None, None))).is_none());
        let by_both = source(tag, commit);
        let said = is_back(&by_both, source(tag, None));
        assert!(said.contains("not pinned to the commit c0ffee"), "{said}");
        let said = is_back(&by_both, source(tag, commit));
        assert!(said.ends_with("#v1 again"), "{said}");
        assert!(back(&by_both, None).is_none());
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
        assert_eq!(change(s.claude(None)).installed, [PLUGIN]);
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
        let asked = s.asked(Some(&new), scope::USER);
        let (source, plugins) = change.way_back(&asked);
        let add = |scope: &str| {
            let old = s.at(OLD);
            ["plugin", "marketplace", "add", &old, "--scope", scope].map(String::from)
        };
        assert_eq!(source[0].args, add(scope::PROJECT));
        assert_eq!(source[1].args, add(scope::USER));
        // Only what was installed, not every skill of dfw.
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].args[2], format!("{PLUGIN}@{MARKET}"));
        // The host's files say what is back, not its answers.
        let after = || change.after(&s.tmp, &asked);
        assert!(after().contains("is installed again."), "{}", after());
        s.has(&[(PLUGIN, scope::LOCAL, Some(OLD))]);
        fs::remove_file(&shared).unwrap();
        let said = after();
        assert!(said.contains("old again. What is missing"), "{said}");
        assert_eq!(said.matches("\n  claude plugin").count(), 2, "{said}");
        assert!(said.contains("--scope project\n"), "{said}");
        s.known(&new);
        let said = after();
        assert!(said.contains("new now, not from"), "{said}");
        assert_eq!(said.matches("marketplace add").count(), 2, "{said}");
    }

    #[test]
    fn a_folder_without_dfw_is_refused_before_dfw_is_lost() {
        let s = Setup::new("source-folder");
        let lacks = |why: String| assert!(why.contains("has no marketplace"), "{why}");
        s.known(&s.at(OLD));
        let missing = s.at("missing");
        s.has(&[]);
        let nothing = change(s.claude(Some(&missing))).installed;
        assert!(nothing.is_empty(), "nothing to lose");
        s.has(&[(PLUGIN, scope::USER, None)]);
        lacks(refusal(s.claude(Some(&missing))));
        s.has(&[(PLUGIN, scope::USER, None), ("hallmark", scope::USER, None)]);
        let why = refusal(s.claude(Some(&s.at(NEW))));
        assert!(
            why.contains("lacks what you have installed: hallmark."),
            "{why}"
        );
        s.has(&[(PLUGIN, scope::USER, None)]);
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
