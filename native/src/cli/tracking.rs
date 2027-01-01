//! `dfw screen link|unlink|mark` and the table of `dfw status --screens`: the tickets of a screen
//! and where its implementation stands (`tools::tracking`).

use serde_json::{json, Value};

use super::word::{command, sub};
use super::{flag_key, typed_flags, Ctx};
use crate::core::error::DfwError;
use crate::core::paths::{in_design, Places, Project};
pub use crate::core::util::listed;
use crate::core::util::{out, to_json_pretty};
use crate::design::pages::Apps;
use crate::design::screen_files::Design;
use crate::tools::tracking::{edit, field, standing, Check, Edit, Overview, Progress, Row};

/// The flags of a link by key, each with the kind it stands for.
const LINK_FLAGS: [(&str, &str); 3] = [
    ("requirement", field::REQUIREMENTS),
    ("ticket", field::TICKETS),
    ("change", field::CHANGES),
];
const LINK_USAGE: &str =
    "<id>[,<id>...] [--requirement <r>[,...]] [--ticket <t>[,...]] [--change <c>[,...]] [--json]";
const MARK_USAGE: &str = "Usage: dfw screen mark <id>[,<id>...] --status in-progress|implemented|verified|none [--route <path>] [--json]";
/// The word that removes a mark.
const NONE: &str = "none";

/// The flags of the two forms, for the strict check of the command line.
pub const FLAGS_OF_LINK: [&str; 5] = ["requirement", "ticket", "change", "json", "root"];
pub const FLAGS_OF_MARK: [&str; 4] = ["status", "route", "json", "root"];

/// The name given with `--app`; one of spaces is none.
pub fn app_name(ctx: &Ctx) -> Result<Option<&str>, DfwError> {
    match ctx.args.text(flag_key::APP).map(str::trim) {
        Some("") => Err(DfwError::new(format!("--{} needs a value.", flag_key::APP))),
        name => Ok(name),
    }
}

/// The screens a command names: `--screens <id>[,<id>...]`, or those of the app of `--app <name>`.
/// None when it names none; both at once are refused.
pub fn named_screens(ctx: &Ctx, root: &Project) -> Result<Vec<String>, DfwError> {
    let ids = ctx.args.text(flag_key::SCREENS);
    let Some(app) = app_name(ctx)? else {
        return Ok(listed(ids.unwrap_or_default()));
    };
    if ctx.args.get(flag_key::SCREENS).is_some() {
        return Err(DfwError::new(
            "--app stands for the screens of the app. Give --app or --screens, not both.",
        ));
    }
    let design = Design::read(root)?;
    let apps = Apps::read(&root.places, design.manifest())?;
    Ok(apps.screens_of(app)?.to_vec())
}

/// A flag without a value that got one, and a flag given twice: the command line reader takes the
/// word that follows, and the last one, without a sound.
pub fn check_flags(ctx: &Ctx, alone: &[&str]) -> Result<(), DfwError> {
    if let Some(key) = alone.iter().find(|key| ctx.args.text(key).is_some()) {
        return Err(DfwError::new(format!("--{key} takes no value.")));
    }
    let typed = typed_flags(&ctx.argv);
    let twice = typed
        .iter()
        .enumerate()
        .find(|(i, key)| typed[..*i].contains(key));
    match twice {
        Some((_, key)) => Err(DfwError::new(format!(
            "--{key} is given twice. Give it once, several values separated by commas."
        ))),
        None => Ok(()),
    }
}

/// `dfw screen link|unlink|mark`.
pub fn run(ctx: &Ctx) -> Result<i32, DfwError> {
    check_flags(ctx, &[flag_key::JSON])?;
    let word = ctx.args.pos(1).unwrap_or_default();
    let ids = listed(ctx.args.pos(2).unwrap_or_default());
    let change = if word == sub::MARK {
        mark(ctx)
    } else {
        link(ctx, word)
    };
    let change = match change {
        Ok(change) if !ids.is_empty() => change,
        Ok(_) => return Err(usage(word)),
        Err(err) => return Err(err),
    };
    let rows = edit(&ctx.project()?, &ids, &change)?;
    if ctx.args.truthy(flag_key::JSON) {
        let rows: Vec<Value> = rows.iter().map(Row::to_json).collect();
        out(&to_json_pretty(&json!({ (field::SCREENS): rows })));
    } else {
        ctx.say(&table(&rows).join("\n"));
    }
    Ok(0)
}

fn usage(word: &str) -> DfwError {
    if word == sub::MARK {
        return DfwError::new(MARK_USAGE);
    }
    DfwError::new(format!(
        "Usage: dfw {} {word} {LINK_USAGE}",
        command::SCREEN
    ))
}

fn link(ctx: &Ctx, word: &str) -> Result<Edit, DfwError> {
    let values: Vec<(&str, Vec<String>)> = LINK_FLAGS
        .iter()
        .filter_map(|(flag, kind)| Some((*kind, listed(ctx.args.text(flag)?))))
        .collect();
    if values.is_empty() || values.iter().any(|(_, list)| list.is_empty()) {
        return Err(usage(word));
    }
    Ok(if word == sub::LINK {
        Edit::Link(values)
    } else {
        Edit::Unlink(values)
    })
}

fn mark(ctx: &Ctx) -> Result<Edit, DfwError> {
    let status = ctx.args.text("status").unwrap_or_default();
    let route = ctx.args.text("route").map(|route| route.trim().to_string());
    let progress = Progress::parse(status);
    if !status.is_empty() && progress.is_none() && status != NONE {
        return Err(DfwError::new(format!(
            "{status:?} is no status. {MARK_USAGE}"
        )));
    }
    if (progress.is_none() && status != NONE) || (status == NONE && route.is_some()) {
        return Err(usage(sub::MARK));
    }
    Ok(Edit::Mark { progress, route })
}

/// A share as a percentage; one that is not nothing never reads as nothing.
pub fn percent(share: f64) -> String {
    if share > 0.0 && share < 0.0001 {
        return "<0.01%".into();
    }
    format!("{:.2}%", share * 100.0)
}

/// The day of a time.
fn day(at: &str) -> String {
    at.chars().take(10).collect()
}

/// States with the day of their shares: `error (2026-01-07), empty (2026-01-08)`.
pub fn with_days(states: &[(String, String)]) -> String {
    let states = states
        .iter()
        .map(|(state, at)| format!("{state} ({})", day(at)));
    states.collect::<Vec<_>>().join(", ")
}

/// The last comparison in words: `compared at v1: 2.13% different`, and that it is of an earlier
/// run when the page was not seen since.
fn comparison(check: &Check) -> String {
    let stale = if check.stale {
        ", before its design changed"
    } else {
        ""
    };
    let not_seen = check.not_seen_at.as_ref();
    let not_seen = not_seen.map_or(String::new(), |tried| {
        format!(
            ", from an earlier run ({}): the last try ({}) did not see or record the page",
            day(&check.at),
            day(tried)
        )
    });
    let share = percent(check.differs);
    let older = with_days(&check.states_at);
    // Of another design they are told as not compared.
    let older = if older.is_empty() || check.stale {
        String::new()
    } else {
        format!("; states from an earlier run: {older}")
    };
    format!(
        "compared at {}: {share} different{stale}{not_seen}{older}",
        check.version
    )
}

/// One line per screen: id, where it stands, route, links, the last comparison.
fn table(rows: &[Row]) -> Vec<String> {
    let cells: Vec<[String; 2]> = rows.iter().map(|r| [r.id.clone(), standing(r)]).collect();
    let width = |i: usize| {
        cells
            .iter()
            .map(|c| c[i].chars().count())
            .max()
            .unwrap_or(0)
    };
    let (ids, states) = (width(0), width(1));
    let line = |(row, [id, state]): (&Row, &[String; 2])| {
        let mut rest: Vec<String> = row.route.iter().cloned().collect();
        for (kind, values) in &row.links {
            if !values.is_empty() {
                rest.push(format!("{kind}: {}", values.join(", ")));
            }
        }
        rest.extend(row.check.as_ref().map(comparison));
        if !row.not_compared.is_empty() {
            rest.push(format!(
                "states not compared: {}",
                row.not_compared.join(", ")
            ));
        }
        let line = format!("  {id:ids$}  {state:states$}  {}", rest.join("; "));
        line.trim_end().to_string()
    };
    rows.iter().zip(&cells).map(line).collect()
}

/// The lines `dfw status --screens` adds. `g4`: the app is approved.
pub fn report(places: &Places, all: &Overview, g4: bool) -> Vec<String> {
    let count = |p: Progress| all.rows.iter().filter(|r| r.progress == Some(p)).count();
    let stale = all.rows.iter().filter(|r| r.stale).count();
    let counts = Progress::ALL.map(|p| format!("{} {}", count(p), p.name()));
    let of_app = all.app.as_ref();
    let of_app = of_app.map_or(String::new(), |app| format!(" of {:?}", app.name));
    let mut lines = vec![format!(
        "screens{of_app}: {} ({}; {stale} with a changed design)",
        all.rows.len(),
        counts.join(", ")
    )];
    lines.extend(table(&all.rows));
    if all.rows.iter().any(|row| row.check.is_some()) {
        lines.push(
            "A small share is no proof that a screen looks right: look at the images (dfw verify)."
                .into(),
        );
    }
    if g4 && !all.rows.iter().all(Row::is_checked) {
        lines.push("G4 is approved, but not every screen is verified as it is now.".into());
    }
    let without = all.app.as_ref().map(|app| &app.without);
    if let Some(without) = without.filter(|ids| !ids.is_empty()) {
        lines.push(format!(
            "on no page that names an app: {}",
            without.join(", ")
        ));
    }
    if !all.unknown.is_empty() {
        lines.push(format!(
            "in {} but not in {}: {}",
            places.design(in_design::TRACKING),
            places.design(in_design::MANIFEST),
            all.unknown.join(", ")
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A share that is older than the comparison must not look as new.
    #[test]
    fn the_day_of_an_older_share_is_told() {
        const ERROR: &str = "error";
        let mut check = Check {
            version: "v1".into(),
            at: "2026-01-09T10:00:00.000Z".into(),
            route: "/".into(),
            differs: 0.5,
            states: vec![("empty".into(), 0.5), (ERROR.into(), 0.5)],
            states_at: vec![(ERROR.into(), "2026-01-07T10:00:00.000Z".into())],
            not_seen_at: None,
            stale: false,
        };
        let told = comparison(&check);
        assert!(
            told.ends_with("; states from an earlier run: error (2026-01-07)"),
            "{told}"
        );
        // With another design by now the state is one nobody compared, and is told as such.
        check.stale = true;
        let told = comparison(&check);
        assert!(told.ends_with("before its design changed"), "{told}");
        check.stale = false;
        check.states_at.clear();
        assert_eq!(comparison(&check), "compared at v1: 50.00% different");
        check.not_seen_at = Some("2026-01-10T10:00:00.000Z".into());
        assert_eq!(
            comparison(&check),
            "compared at v1: 50.00% different, from an earlier run (2026-01-09): the last try (2026-01-10) did not see or record the page"
        );
    }
}
