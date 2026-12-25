//! What an uninstall leaves: which dfw is still installed, and what still comes from
//! dfw-marketplace. Claude Code uninstalls every plugin of a marketplace, in every scope and folder,
//! when its registration is removed, so that waits until nothing needs it.

use std::path::Path;

use crate::core::copilot;
use crate::core::error::DfwError;
use crate::core::host::{get_host, id, Host};
use crate::core::marketplace::{
    claude_installs, is_known, plugins_from, scope, Install, Owner, Reach, Used, PLUGIN,
};
use crate::core::paths::claude_dir;
use crate::tools::tracking::is_unseen;

use super::MARKET;

/// The host an uninstall for `scope` acts on: `project` and `local` are scopes of Claude Code, so
/// without a named host they mean Claude Code alone.
pub fn host_for<'a>(host: &'a str, scope: &str) -> Result<&'a str, DfwError> {
    if !scope::OF_A_USER.contains(&scope) {
        return Err(DfwError::new(format!(
            "--scope must be user, project or local, not \"{}\". Nothing was removed.",
            shown(scope)
        )));
    }
    if scope == scope::USER {
        return Ok(host);
    }
    match host {
        "auto" => Ok(id::CLAUDE),
        "all" | id::COPILOT => Err(DfwError::new(format!(
            "GitHub Copilot has one installation for the user, so --host {host} does not go with --scope {scope}. Nothing was removed. \
             For this folder: dfw uninstall --host claude --scope {scope}. For Copilot: dfw uninstall --host copilot."
        ))),
        other => Ok(other),
    }
}

/// Text of a file of a host, with what a terminal would act on or not show replaced.
pub fn shown(text: &str) -> String {
    text.replace(is_unseen, "\u{fffd}")
}

pub fn folder(path: &Path) -> String {
    shown(&path.display().to_string())
}

/// What is said of a plugin that went from `scope`: nothing for the user's, as there is one.
pub fn from_where(scope: &str, here: &Path) -> String {
    if scope == scope::USER {
        return String::new();
    }
    format!(" (scope {scope}, {})", folder(here))
}

/// The options of `dfw uninstall`, after `--host`, for a dfw from `market` in `scope`.
pub fn options(scope: &str, market: &str) -> String {
    let mut options = String::new();
    if scope != scope::USER {
        options += &format!(" --scope {scope}");
    }
    if market != MARKET {
        options += &format!(" --marketplace {market}");
    }
    options
}

/// A line for each dfw Claude Code has outside of `reach`, with the command that removes it.
pub fn other_dfw(claude: &Path, reach: Reach) -> Vec<String> {
    let name = get_host(Some(id::CLAUDE)).map_or(id::CLAUDE, |h| h.name);
    claude_installs(claude, PLUGIN)
        .iter()
        .filter(|i| i.owner == Owner::Ours && !i.counts(reach))
        .map(|i| format!("{name}: {}", still_installed(i)))
        .collect()
}

fn still_installed(i: &Install) -> String {
    let dfw = if i.market == MARKET {
        PLUGIN.to_string()
    } else {
        format!("{PLUGIN} from {}", i.market)
    };
    let command = format!(
        "dfw uninstall --host {}{}",
        id::CLAUDE,
        options(&i.scope, &i.market)
    );
    match (i.scope.as_str(), &i.project) {
        (scope::USER, _) => format!("{dfw} is still installed for your user ({command})."),
        (scope::MANAGED, _) => {
            format!(
                "{dfw} is still installed by your organization (managed); dfw cannot remove it."
            )
        }
        (scope::PROJECT | scope::LOCAL, Some(dir)) if dir.is_dir() => format!(
            "{dfw} is still installed in {}, scope {} (there: {command}).",
            folder(dir),
            i.scope
        ),
        (scope, Some(dir)) if !dir.is_dir() => format!(
            "{dfw} is still installed in {}, scope {}, a folder that does not exist any more.",
            folder(dir),
            shown(scope)
        ),
        (scope, _) => format!("{dfw} is still installed, scope {}.", shown(scope)),
    }
}

/// Why dfw-marketplace has to stay in Claude Code; `None` when nothing comes from it. `ours` are dfw
/// and its skills, which are not listed one by one.
pub fn needed(claude: &Path, ours: &[String]) -> Option<String> {
    let used = match plugins_from(claude, MARKET) {
        Ok(used) => used,
        Err(why) => {
            return Some(format!(
                "{MARKET} stays registered: {}, so dfw cannot tell what still comes from it.",
                shown(&why)
            ))
        }
    };
    if used.is_empty() {
        return None;
    }
    Some(format!(
        "{MARKET} stays registered. Still installed from it: {}.",
        listed(&used, ours)
    ))
}

/// What is installed, by the place it is installed for; `ours` are not listed one by one beside dfw.
pub fn listed(used: &[Used], ours: &[String]) -> String {
    let mut places: Vec<(String, Vec<&str>)> = Vec::new();
    for plugin in used {
        let place = match (plugin.scope.as_str(), &plugin.project) {
            (scope::USER, _) => "your user".to_string(),
            (scope::MANAGED, _) => "your organization".to_string(),
            (scope, Some(dir)) => format!("{}, scope {}", folder(dir), shown(scope)),
            (scope, None) => format!("scope {}", shown(scope)),
        };
        match places.iter_mut().find(|(p, _)| *p == place) {
            Some((_, names)) => names.push(&plugin.name),
            None => places.push((place, vec![&plugin.name])),
        }
    }
    let of_place = |(place, names): (String, Vec<&str>)| {
        let whole = names.contains(&PLUGIN);
        let others = names
            .into_iter()
            .filter(|n| !(whole && ours.iter().any(|o| o == n)));
        let all: Vec<String> = whole
            .then(|| "dfw and its skills".to_string())
            .into_iter()
            .chain(others.map(shown))
            .collect();
        format!("{} ({place})", all.join(", "))
    };
    let list: Vec<String> = places.into_iter().map(of_place).collect();
    list.join("; ")
}

/// Whether `h` has dfw-marketplace registered; a file that cannot be read does not deny it.
pub fn is_registered(h: &Host) -> bool {
    if h.id == id::CLAUDE {
        is_known(&claude_dir(), MARKET)
    } else {
        copilot::is_known(MARKET)
    }
}

/// The call that removes the registration: from one scope for `project` and `local`.
pub fn removal(scope: &str) -> Vec<&str> {
    let mut args = vec!["plugin", "marketplace", "remove", MARKET];
    if scope != scope::USER {
        args.extend(["--scope", scope]);
    }
    args
}

/// What became of the registration of dfw-marketplace.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Registration {
    /// Nobody asked, or the host has none.
    #[default]
    Untouched,
    Removed,
    /// Removed from one scope; another one has it too.
    RemovedHere,
    /// It stays, and why.
    Kept(String),
}

impl Registration {
    /// After the call of [`removal`]: whether the host had it before and has it now, and its words
    /// when it refused.
    pub fn after(scope: &str, was_there: bool, is_there: bool, refusal: Option<String>) -> Self {
        let of_a_scope = scope != scope::USER;
        match refusal {
            None if !was_there => Self::Untouched,
            None if is_there && of_a_scope => Self::RemovedHere,
            None => Self::Removed,
            Some(words) if is_there && of_a_scope => Self::Kept(format!(
                "{MARKET} stays registered: {} {TO_REMOVE}",
                without_advice(&words)
            )),
            Some(_) => Self::Untouched,
        }
    }

    pub fn is_removed(&self) -> bool {
        matches!(self, Self::Removed | Self::RemovedHere)
    }

    /// ` from scope <scope>`, when it is not gone altogether.
    pub fn only_in(&self, scope: &str) -> String {
        if *self == Self::RemovedHere {
            format!(" from scope {scope}")
        } else {
            String::new()
        }
    }

    /// That it stays, and why.
    pub fn stays(&self) -> Option<String> {
        match self {
            Self::Untouched | Self::Removed => None,
            Self::RemovedHere => Some(format!(
                "{MARKET} stays registered in another scope. {TO_REMOVE}"
            )),
            Self::Kept(why) => Some(why.clone()),
        }
    }
}

/// Safe advice, other than the host's: this command looks first whether something comes from it.
const TO_REMOVE: &str = "To remove it: dfw uninstall --host claude.";

/// The words of a host that refused to remove a registration from one scope, without its advice to
/// remove it from every scope: that would take the dfw of others along.
fn without_advice(words: &str) -> &str {
    let kept = words.split("Omit --scope").next().unwrap_or_default();
    kept.trim_end()
}

/// What Copilot, which an uninstall for a project leaves alone, still has of dfw.
pub fn copilot_line() -> Option<String> {
    let name = get_host(Some(id::COPILOT)).ok()?.name;
    if let Some(why) = copilot::user_settings().and_then(|s| s.unreadable()) {
        return Some(format!(
            "{name}: dfw cannot tell whether it is installed there, {}.",
            shown(&why)
        ));
    }
    // What its settings do not name counts when Copilot has a copy, not when a clone is there.
    let there = |i: &copilot::Install| {
        i.on.unwrap_or_else(|| i.dir.is_dir() && i.dir.starts_with(copilot::home()))
    };
    let own = copilot::installs(PLUGIN)
        .into_iter()
        .find(|i| i.owner == Owner::Ours && there(i))?;
    Some(format!(
        "{name}: dfw is still installed (dfw uninstall --host {}{}).",
        id::COPILOT,
        options(scope::USER, &own.market)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::marketplace::{installed, installed_plugins_file};
    use crate::core::test_dir::TestDir;
    use crate::core::util::test_dir;
    use serde_json::{json, Value};
    use std::fs;

    const HALLMARK: &str = "hallmark";
    const AUTO: &str = "auto";
    const ALL: &str = "all";

    /// The entry of one install, without a folder for `user` and `managed`.
    fn entry(scope: &str, project: Option<&Path>) -> Value {
        let mut entry = json!({ (installed::SCOPE): scope });
        if let Some(dir) = project {
            entry[installed::PROJECT_PATH] = json!(dir);
        }
        entry
    }

    fn list(tmp: &TestDir, plugins: &[(&str, Vec<Value>)]) {
        let mut ids = json!({});
        for (name, entries) in plugins {
            ids[format!("{name}@{MARKET}")] = json!(entries);
        }
        let file = installed_plugins_file(tmp);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, json!({ (installed::PLUGINS): ids }).to_string()).unwrap();
    }

    fn ours() -> Vec<String> {
        [PLUGIN, HALLMARK].map(String::from).to_vec()
    }

    #[test]
    fn a_scope_picks_the_host_or_is_refused() {
        for host in [AUTO, ALL, id::COPILOT, id::CLAUDE] {
            assert_eq!(host_for(host, scope::USER).unwrap(), host);
        }
        for scope in [scope::PROJECT, scope::LOCAL] {
            assert_eq!(host_for(AUTO, scope).unwrap(), id::CLAUDE);
            assert_eq!(host_for(id::CLAUDE, scope).unwrap(), id::CLAUDE);
            for host in [ALL, id::COPILOT] {
                let why = host_for(host, scope).unwrap_err().to_string();
                assert!(why.contains("one installation for the user"), "{why}");
            }
        }
        for bad in ["", "projekt", "Project", scope::MANAGED, "a\u{1b}b"] {
            let why = host_for(AUTO, bad).unwrap_err().to_string();
            assert!(why.contains("user, project or local"), "{why}");
            assert!(!why.contains('\u{1b}'));
        }
    }

    #[test]
    fn every_other_dfw_is_named_with_its_command() {
        let tmp = test_dir("stays-dfw");
        let there = tmp.join("there");
        fs::create_dir_all(&there).unwrap();
        let gone = tmp.join("gone");
        let all = vec![
            entry(scope::USER, None),
            entry(scope::PROJECT, Some(&tmp)),
            entry(scope::LOCAL, Some(&tmp)),
            entry(scope::PROJECT, Some(&there)),
            entry(scope::LOCAL, Some(&gone)),
            entry(scope::MANAGED, None),
        ];
        list(&tmp, &[(PLUGIN, all)]);
        let lines = other_dfw(&tmp, Reach::Scope(scope::PROJECT, &tmp));
        let at = |dir: &Path, scope: &str| {
            let command = format!("dfw uninstall --host claude --scope {scope}");
            format!("in {}, scope {scope} (there: {command}).", dir.display())
        };
        let expected = [
            "for your user (dfw uninstall --host claude).".to_string(),
            at(&tmp, scope::LOCAL),
            at(&there, scope::PROJECT),
            format!(
                "in {}, scope local, a folder that does not exist any more.",
                gone.display()
            ),
            "by your organization (managed); dfw cannot remove it.".to_string(),
        ]
        .map(|end| format!("Claude Code: dfw is still installed {end}"));
        assert_eq!(lines, expected);
    }

    #[test]
    fn the_marketplace_is_needed_while_anything_comes_from_it() {
        let tmp = test_dir("stays-market");
        assert_eq!(needed(&tmp, &ours()), None, "no list");
        list(&tmp, &[(PLUGIN, vec![])]);
        assert_eq!(needed(&tmp, &ours()), None, "no entry");
        let odd = tmp.join("a\u{1b}[31mb");
        let user = || entry(scope::USER, None);
        list(
            &tmp,
            &[
                (PLUGIN, vec![user()]),
                (HALLMARK, vec![user(), entry(scope::LOCAL, Some(&odd))]),
                ("tool", vec![user(), entry(scope::MANAGED, None)]),
            ],
        );
        let line = needed(&tmp, &ours()).unwrap();
        for part in [
            "dfw and its skills, tool (your user)",
            "[31mb, scope local)",
            "tool (your organization)",
        ] {
            assert!(line.contains(part), "{part}: {line}");
        }
        assert!(!line.contains('\u{1b}'), "{line}");
        fs::write(installed_plugins_file(&tmp), "{").unwrap();
        let line = needed(&tmp, &ours()).unwrap();
        assert!(
            line.contains("installed_plugins.json cannot be read"),
            "{line}"
        );
    }

    #[test]
    fn the_advice_to_remove_it_everywhere_is_left_out() {
        let said = "'m' is not declared in local settings.";
        let advised = format!("{said} Omit --scope to remove it from all scopes.");
        assert_eq!(without_advice(&advised), said);
        let unknown = "unknown option '--scope'";
        assert_eq!(without_advice(unknown), unknown);
    }

    #[test]
    fn only_a_project_is_removed_with_its_scope() {
        let call = ["plugin", "marketplace", "remove", MARKET];
        assert_eq!(removal(scope::USER), call);
        for scope in [scope::PROJECT, scope::LOCAL] {
            assert_eq!(removal(scope), [&call[..], &["--scope", scope]].concat());
        }
    }

    #[test]
    fn a_registration_is_gone_only_when_the_host_has_it_no_more() {
        use Registration::{Removed, RemovedHere, Untouched};
        let after = Registration::after;
        let refused = || Some("Marketplace not declared.".to_string());
        for scope in scope::OF_A_USER {
            assert_eq!(after(scope, true, false, None), Removed);
            assert_eq!(after(scope, false, false, None), Untouched);
            assert_eq!(after(scope, false, false, refused()), Untouched);
        }
        assert_eq!(after(scope::USER, true, true, refused()), Untouched);
        let here = after(scope::PROJECT, true, true, None);
        assert_eq!(here, RemovedHere);
        assert!(here.is_removed());
        assert_eq!(here.only_in(scope::PROJECT), " from scope project");
        assert!(here.stays().unwrap().contains("in another scope"));
        let kept = after(scope::LOCAL, true, true, refused());
        assert!(!kept.is_removed());
        let said = format!("{MARKET} stays registered: Marketplace not declared. {TO_REMOVE}");
        assert_eq!(kept.stays(), Some(said));
        assert_eq!(Removed.stays(), None);
    }
}
