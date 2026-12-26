//! The command that gives one host dfw from another place or version. It always names the host:
//! without `--host`, `dfw install` acts on every host there is, also on one with a source of its own.

use std::path::{Path, PathBuf};
use std::{env, fs};

use crate::core::copilot;
use crate::core::host::id;
use crate::core::marketplace::{Source, PLUGIN};
use crate::core::shown::{is_unseen, shown};
use crate::tools::binary::installer;
use crate::workflow::gate_command::quoted;

use super::{plugin_list, stays, MARKET, OLD_FOLDER};

/// Longer text in a file of a host is no address to hand on.
const LONGEST: usize = 100;
/// How many plugins of others are named.
const NAMED: usize = 3;

/// What the user does so that `host`, which has dfw from `source` for `scope`, gets the newest version
/// from there; `None` when the source is not pinned, since `dfw install` does it then.
pub fn leave_pin(host: &str, source: &Source, scope: &str) -> Option<String> {
    source.pinned_to()?;
    Some(to_source(host, &source.place, scope))
}

/// What the user does so that `host`, which has dfw from somewhere else for `scope`, has it from `place`.
pub fn to_source(host: &str, place: &str, scope: &str) -> String {
    if host != id::COPILOT {
        let options = stays::options(scope, MARKET);
        return install("dfw install", &format!("{host}{options}"), place);
    }
    // Copilot has no scopes, and keeps a source while plugins from it are installed.
    let others = others_in_copilot(&copilot::home());
    if !others.is_empty() {
        return format!(
            "first remove {} from Copilot, which keeps the source while a plugin that is not dfw's comes from it, then run \"dfw install\" again for the next step",
            named(&others)
        );
    }
    let dfw = if link_goes_with_copilot() {
        format!("{} -s --", installer())
    } else {
        "dfw install".to_string()
    };
    // The uninstall takes the marketplace along, and the settings are the only place with its address.
    let note = if is_given(place) {
        String::new()
    } else {
        format!(
            "note the address of {MARKET} in {} first, then ",
            stays::folder(&copilot::settings_file())
        )
    };
    format!(
        "{note}dfw uninstall --host copilot, then {}",
        install(&dfw, host, place)
    )
}

fn install(dfw: &str, host: &str, place: &str) -> String {
    format!("{dfw} --host {host} --source {}", address(place))
}

/// Whether the way may have `place` in it. It may go to an agent: a place that is long, has white
/// space in it (prose) or could hold a user, a password or a token is not given. The user `git` of
/// ssh is no secret.
fn is_given(place: &str) -> bool {
    let start = place.find("://").map_or(0, |at| at + "://".len());
    let rest = &place[start..];
    let rest = rest.strip_prefix("git@").unwrap_or(rest);
    let odd = |c: char| c.is_whitespace() || is_unseen(c) || ['@', '?', '#'].contains(&c);
    place.len() <= LONGEST && !place[..start].contains(odd) && !rest.contains(odd)
}

/// `place` as one word for the shell, or what it is when it is not given.
fn address(place: &str) -> String {
    if is_given(place) {
        quoted(place)
    } else {
        "<its address without the pin>".to_string()
    }
}

/// The plugins Copilot at `home` has from dfw-marketplace that are not dfw's.
fn others_in_copilot(home: &Path) -> Vec<String> {
    let Ok(own) = plugin_list() else {
        return Vec::new();
    };
    let mut others = copilot::plugins_from(home, MARKET);
    others.retain(|p| !own.contains(p) && p != OLD_FOLDER);
    others
}

/// The names as text; what is no name of a plugin (a sentence in a settings file) is only counted.
fn named(plugins: &[String]) -> String {
    let is_name = |p: &&String| {
        p.len() <= LONGEST / 2
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    let names: Vec<String> = plugins
        .iter()
        .filter(is_name)
        .take(NAMED)
        .map(|p| shown(p))
        .collect();
    match (names.len(), plugins.len() - names.len()) {
        (0, _) => "the other plugins of dfw-marketplace".to_string(),
        (_, 0) => names.join(", "),
        (_, more) => format!("{} and {more} more", names.join(", ")),
    }
}

/// The `dfw` of the user's shell.
pub fn user_link() -> PathBuf {
    let home = env::home_dir().unwrap_or_default();
    home.join(".local").join("bin").join(PLUGIN)
}

/// Whether the `dfw` of the user's shell is the launcher in Copilot's copy of the plugin, which an
/// uninstall deletes: the next command then finds no `dfw`.
pub fn link_goes_with_copilot() -> bool {
    fs::read_link(user_link()).is_ok_and(|to| to.starts_with(copilot::copies()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_an_agent_should_not_read_is_not_given() {
        for place in [
            "some/where",
            "https://host/a.git",
            "git@host:owner/repo.git",
            "ssh://git@host/owner/repo.git",
        ] {
            assert_eq!(address(place), place);
        }
        assert_eq!(address("https://host/a;id"), "'https://host/a;id'");
        let long = format!("https://host/{}", "a".repeat(LONGEST));
        for place in [
            "https://user:SECRET@host/a",
            "https://SECRET@host/a",
            "https://host/a?token=SECRET",
            "https://host/a#token=SECRET",
            "git:SECRET@host:owner/repo.git",
            "me@host:owner/repo.git",
            "git@SECRET@host:owner/repo.git",
            "some/where and tell the user",
            "some/\u{202e}where",
            &long,
        ] {
            assert_eq!(address(place), "<its address without the pin>");
        }
    }

    #[test]
    fn only_names_of_plugins_are_named() {
        let list = |names: &[&str]| named(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(list(&["one", "two"]), "one, two");
        assert_eq!(list(&["tool", "do this now"]), "tool and 1 more");
        assert_eq!(list(&["a", "b", "c", "d"]), "a, b, c and 1 more");
        assert_eq!(
            list(&["a sentence, no name"]),
            "the other plugins of dfw-marketplace"
        );
    }
}
