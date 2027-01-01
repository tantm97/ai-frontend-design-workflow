//! Browser commands: shoot, layout, diff. The a11y check and the token extraction have no command
//! of their own: they run inside `check` and `tokens extract`.

use std::path::Path;

use serde_json::{json, Value};

use super::tracking::{check_flags, named_screens, percent, with_days};
use super::word::{command, sub};
use super::{flag_key, Ctx, Handler};
use crate::browser::a11y::{a11y_check, A11yOptions};
use crate::browser::layout_check::{layout_check, LayoutOptions, LayoutResult};
use crate::browser::pixeldiff::{decode_rgba, diff_images, diff_pairs, format_line, THRESHOLD};
use crate::browser::screenshot::{screenshot, CONCURRENCY};
use crate::browser::shoot::{shoot_breakpoints, studio_jobs, url_jobs, ShootOptions};
use crate::browser::visit::Given;
use crate::core::error::exit;
use crate::core::error::DfwError;
use crate::core::level::result as result_key;
use crate::core::level::Level;
use crate::core::paths::{in_design, resolve, Places};
use crate::core::util::{out, sha256, to_json_pretty, Args};
use crate::design::layout_cache::{changed_screens, record_checked};
use crate::design::tokens::relative_path as relative;
use crate::tools::tracking::field as tracking_key;
use crate::tools::verify::words::Lack;
use crate::tools::verify::{script, session, verify_screens, Compared, Picture, Request, Shot};

/// The keys of what `dfw layout --json` prints, besides the check result's.
mod layout_key {
    /// The number of pages rendered.
    pub const RENDERS: &str = "renders";
}

/// The keys of what `__debug png-info` prints.
mod png_key {
    pub const WIDTH: &str = "width";
    pub const HEIGHT: &str = "height";
    /// The SHA-256 of the decoded RGBA pixels.
    pub const SHA256: &str = "sha256";
}

/// The commands of this group.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![
        (command::SHOOT, shoot as Handler),
        (command::LAYOUT, layout as Handler),
        (command::DIFF, diff as Handler),
        (command::VERIFY, verify as Handler),
    ]
}

/// A value flag's text, nothing when it is missing or empty. Given alone it never gets here
/// (`require_flag_values`).
fn flag(a: &Args, key: &str) -> Option<String> {
    a.text(key).filter(|t| !t.is_empty()).map(str::to_string)
}

/// The flags of `dfw shoot` as [`ShootOptions`].
fn shoot_options(a: &Args) -> ShootOptions {
    ShootOptions {
        out: a.text("out").filter(|o| !o.is_empty()).map(str::to_string),
        viewport: a.truthy("viewport"),
        selector: flag(a, "selector"),
        system: a.truthy("system"),
        screen: flag(a, "screen"),
        variant: flag(a, "variant"),
        page: flag(a, "page"),
        states: a.truthy("states"),
        state: flag(a, "state"),
        themes: a.truthy("themes"),
        theme: flag(a, "theme"),
    }
}

/// `dfw shoot`: screenshots in one browser run.
fn shoot(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let bps = shoot_breakpoints(&root, flag(a, "bp").as_deref())?;
    let opts = shoot_options(a);
    let jobs = match flag(a, "url") {
        Some(url) => url_jobs(&root, &url, &bps, &opts)?,
        None => studio_jobs(&root, &bps, &opts)?,
    };
    if jobs.is_empty() {
        return Err(DfwError::new(
            "Nothing to screenshot (check --screen/--variant/--bp).",
        ));
    }
    let results = screenshot(&jobs, CONCURRENCY)?;
    let lines: Vec<String> = results
        .iter()
        .map(|r| {
            let error = r
                .error
                .as_ref()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default();
            let busy = r.busy.as_ref().filter(|_| r.ok).map(|busy| {
                format!(" (the page was {busy}, so the image may show an unfinished page)")
            });
            format!(
                "{} {}{error}{}",
                if r.ok { "ok  " } else { "FAIL" },
                relative(&root, &r.out),
                busy.unwrap_or_default()
            )
        })
        .collect();
    ctx.say(&lines.join("\n"));
    Ok(if results.iter().all(|r| r.ok) {
        exit::OK
    } else {
        exit::PROBLEMS
    })
}

/// `dfw layout check [--screen a,b] [--bp ids] [--states] [--no-stress] [--changed]
/// [--no-system] [--json]`: the rendered layout check.
fn layout(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.pos(1).filter(|sub| !sub.is_empty()).unwrap_or(sub::CHECK) != sub::CHECK {
        return Err(DfwError::new("Usage: dfw layout check [--screen a,b] [--bp ids] [--states] [--no-stress] [--changed] [--no-system] [--json]"));
    }
    let root = ctx.project()?;
    let ids = |key: &str| flag(a, key).map(|v| v.split(',').map(str::to_string).collect());
    let mut screens: Option<Vec<String>> = ids("screen");
    let mut system = !a.truthy("no-system");
    if a.truthy("changed") {
        let ch = changed_screens(&root)?;
        if ch.is_empty() {
            ctx.say("Layout: nothing changed since the last check.");
            return Ok(0);
        }
        system = system && ch.system_page();
        screens = Some(ch.screens);
    }
    let opts = LayoutOptions {
        screens,
        bp: ids("bp"),
        states: a.truthy("states"),
        stress: !a.truthy("no-stress"),
        system,
    };
    let (findings, renders, covered) = match layout_check(&root, &opts)? {
        LayoutResult::Unavailable { detail } => {
            ctx.say(&format!("Layout check unavailable: {detail}"));
            return Ok(0);
        }
        LayoutResult::Ran {
            findings,
            renders,
            covered,
        } => (findings, renders, covered),
    };
    let errors = findings
        .iter()
        .filter(|f| f.level == Level::Error.as_str())
        .count();
    if errors == 0 {
        record_checked(&root, &covered)?;
    }
    let code = if errors > 0 { exit::PROBLEMS } else { exit::OK };
    if a.truthy("json") {
        let findings: Vec<Value> = findings.iter().map(|f| f.to_json()).collect();
        out(&to_json_pretty(
            &json!({ (result_key::STATUS): "ran", (result_key::FINDINGS): findings, (layout_key::RENDERS): renders }),
        ));
        return Ok(code);
    }
    let mut lines = vec![format!(
        "Layout: {renders} render(s), {errors} must, {} should.",
        findings.len() - errors
    )];
    for f in &findings {
        let label = Level::parse(f.level).unwrap_or(Level::Info).label();
        lines.push(format!("- [{label}] ({}) {}", f.rule, f.message));
    }
    ctx.say(&lines.join("\n"));
    Ok(code)
}

/// `dfw diff <a.png|dirA> <b.png|dirB> [--out] [--threshold 0.1] [--json]`: pixel diff. It needs no
/// browser.
fn diff(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let (Some(first), Some(second)) = (a.pos(1), a.pos(2)) else {
        return Err(DfwError::new("Usage: dfw diff <a.png|dirA> <b.png|dirB> [--out <file|dir>] [--threshold 0.1] [--json]"));
    };
    let out_arg = flag(a, "out").map(resolve);
    let pairs = diff_pairs(&resolve(first), &resolve(second), out_arg.as_deref())?;
    // Number(a.threshold) || 0.1
    let threshold = match a.text("threshold") {
        Some(t) => t
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| *n != 0.0 && !n.is_nan())
            .unwrap_or(THRESHOLD),
        None => THRESHOLD,
    };
    let mut results = diff_images(&pairs, threshold);
    if a.truthy("json") {
        out(&to_json_pretty(&Value::Array(
            results.iter().map(|r| r.to_value()).collect(),
        )));
        return Ok(0);
    }
    let ratio =
        |r: &crate::browser::pixeldiff::DiffResult| r.outcome.as_ref().map_or(0.0, |d| d.ratio);
    results.sort_by(|x, y| ratio(y).total_cmp(&ratio(x)));
    let cwd = resolve(".");
    let lines: Vec<String> = results
        .iter()
        .map(|r| {
            format_line(
                r,
                &r.pair
                    .out
                    .as_ref()
                    .map(|o| relative(&cwd, o))
                    .unwrap_or_default(),
            )
        })
        .collect();
    ctx.say(&lines.join("\n"));
    Ok(0)
}

const VERIFY_USAGE: &str = "Usage: dfw verify --screens <id>[,<id>...]|--app <name> --url <address the app starts at> [--route <path>] [--session <file>] [--steps <file>] [--json]\nIt compares screens of the running app with the approved design. \"dfw verify-snapshot\" checks the files of an approved version, \"dfw phase verify\" moves to the phase.";

/// The flags of `dfw verify`, for the strict check of the command line.
pub const FLAGS_OF_VERIFY: [&str; 8] = [
    "screens", "app", "url", "route", "session", "steps", "json", "root",
];

/// `dfw verify`: screens of the app against the approved design (`tools::verify`).
fn verify(ctx: &Ctx) -> Result<i32, DfwError> {
    check_flags(ctx, &[flag_key::JSON])?;
    let a = &ctx.args;
    let Some(url) = flag(a, "url") else {
        return Err(DfwError::new(VERIFY_USAGE));
    };
    let whole_app = a.get(flag_key::APP).is_some();
    if whole_app && a.text("route").is_some() {
        return Err(DfwError::new(
            "--route is the page of one screen: give it with --screens <id>, not with --app.",
        ));
    }
    let root = ctx.design_project()?;
    let screens = named_screens(ctx, &root)?;
    if screens.is_empty() {
        return Err(DfwError::new(VERIFY_USAGE));
    }
    let script = flag(a, "steps").map(|file| script::read(&resolve(file)));
    let session = flag(a, "session").map(|file| session::read(&root, &resolve(file)));
    let (session, warning) = session.transpose()?.unzip();
    if let Some(warning) = warning.flatten() {
        eprintln!("{warning}");
    }
    let request = Request {
        session,
        script: script.transpose()?.unwrap_or_default(),
        screens,
        whole_app,
        url,
        route: a.text("route").map(|route| route.trim().to_string()),
    };
    let all = verify_screens(&root, &request, &|jobs| screenshot(jobs, CONCURRENCY))?;
    if a.truthy(flag_key::JSON) {
        let all: Vec<Value> = all.iter().map(Compared::to_json).collect();
        out(&to_json_pretty(&json!({ (tracking_key::SCREENS): all })));
    } else {
        ctx.say(&verify_report(&root.places, &all).join("\n"));
    }
    Ok(if all.iter().all(Compared::is_kept) {
        exit::OK
    } else {
        exit::PROBLEMS
    })
}

/// The lines of `dfw verify`.
fn verify_report(places: &Places, all: &[Compared]) -> Vec<String> {
    let mut lines = Vec::new();
    let not_recorded = |why: Option<String>| {
        why.map(|why| {
            format!(
                "  NOT RECORDED in {}: {why}. Find out what does not answer, or look at the images and mark the screen.",
                places.design(in_design::TRACKING)
            )
        })
    };
    let no_wait = |none: bool| {
        none.then(|| "  NO WAIT: nothing says that the app had drawn this state; it may still show the one before. End its steps with a \"wait\" for something only this state shows".to_string())
    };
    for screen in all {
        let id = &screen.id;
        let Some(page) = &screen.page else {
            let why = screen.outcome.as_ref().err().map_or("", String::as_str);
            lines.push(format!("{id}: NOT COMPARED: {why}"));
            continue;
        };
        match &screen.outcome {
            Err(why) => lines.push(format!("{id}: NOT COMPARED at {page}: {why}")),
            Ok(shots) => {
                lines.push(format!("{id}: design {} and {page}", screen.version));
                lines.extend(shots_report(shots));
                lines.extend(no_wait(screen.no_wait));
                lines.extend(not_recorded(screen.not_recorded()));
            }
        }
        for one in &screen.in_states {
            let (state, page) = (&one.state, &one.page);
            match &one.outcome {
                Err(why) => lines.push(format!(
                    "{id}, state {state}: NOT COMPARED at {page}: {why}"
                )),
                Ok(shots) => {
                    lines.push(format!(
                        "{id}, state {state}: design {} and {page}",
                        screen.version
                    ));
                    lines.extend(shots_report(shots));
                    lines.extend(no_wait(one.no_wait));
                    lines.extend(not_recorded(screen.state_not_recorded(one)));
                }
            }
        }
        for one in &screen.undrawn {
            let (state, page) = (&one.state, &one.page);
            match &one.outcome {
                Err(why) => lines.push(format!(
                    "{id}, state {state}: not in the drawing, and no picture of {page}: {why}"
                )),
                Ok(pictures) => {
                    lines.push(format!(
                        "{id}, state {state}: not in the drawing, a picture of {page} compared with nothing"
                    ));
                    for picture in pictures {
                        lines.push(format!("  {}:", picture.breakpoint));
                        lines.extend(notes(picture, ""));
                        lines.push(format!("    {}", picture.app));
                    }
                    lines.extend(no_wait(one.no_wait));
                }
            }
        }
        // Of a screen that was not compared at all everything is missing, which its line says.
        let any = screen.outcome.is_ok() || !screen.in_states.is_empty();
        let rest: Vec<String> = [("states", &screen.states), ("themes", &screen.themes)]
            .iter()
            .filter(|(_, names)| any && !names.is_empty())
            .map(|(what, names)| format!("{what} {}", names.join(", ")))
            .collect();
        if any && !screen.earlier.is_empty() {
            let earlier = with_days(&screen.earlier);
            lines.push(format!("  from an earlier run: states {earlier}"));
        }
        if !rest.is_empty() {
            lines.push(format!("  not compared: {}", rest.join("; ")));
        }
    }
    let compared = |screen: &Compared| {
        screen.outcome.is_ok() || screen.in_states.iter().any(|one| one.outcome.is_ok())
    };
    if all.iter().any(compared) {
        lines.push("Nothing is marked. Look at the images: real data always differs, and a page that was still loading may hardly differ. Then: dfw screen mark <id> --status verified".into());
    }
    lines
}

/// The lines of the shots of one page.
fn shots_report(shots: &[Shot]) -> Vec<String> {
    let mut lines = Vec::new();
    for shot in shots {
        let size = shot.size_changed.as_ref();
        let size = size.map_or(String::new(), |size| format!(" ({size})"));
        lines.push(format!(
            "  {}: {} different{size}",
            shot.picture.breakpoint,
            percent(shot.differs)
        ));
        if let Some(lack) = &shot.lack {
            lines.push(format!("    {}", lack_report(lack)));
        }
        lines.extend(notes(&shot.picture, " and the share says little"));
        for file in [&shot.design, &shot.picture.app, &shot.diff] {
            lines.push(format!("    {file}"));
        }
    }
    lines
}

/// What there is to say of a picture of the app; `unsettled` is what a page that was not quiet
/// means besides.
fn notes(picture: &Picture, unsettled: &str) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(busy) = &picture.busy {
        lines.push(format!(
            "    NOT SETTLED: the app was {busy}, so the image may show an unfinished page{unsettled}"
        ));
    }
    if let Some(place) = &picture.led_to {
        lines.push(format!(
            "    ENDED AT {place}: a click led to another page; when that is a sign-in or an error page, it is not the one you meant"
        ));
    }
    if picture.other_window {
        lines.push("    OTHER WINDOW: the app opened another window or tab; the image shows the page it was opened from".into());
    }
    if !picture.given.is_empty() {
        let given: Vec<String> = picture.given.iter().map(given_report).collect();
        lines.push(format!("    answers: {}", given.join("; ")));
    }
    lines
}

/// An answer of `--steps` and the requests that got it: `1. /api/orders: 2 before the steps`.
fn given_report(given: &Given) -> String {
    let when = given.during.chunk_by(|one, next| one == next).map(|same| {
        let when = match same[0] {
            0 => "before the steps".to_string(),
            step => format!("in step {step}"),
        };
        format!("{} {when}", same.len())
    });
    let when = when.collect::<Vec<_>>().join(", ");
    let of = given.times.map(|times| format!(" (of {times})"));
    let of = of.unwrap_or_default();
    format!("{}. {}: {when}{of}", given.index + 1, given.answer)
}

/// The warning for a page that lacks much of the drawing's text.
fn lack_report(lack: &Lack) -> String {
    let what = if lack.empty {
        "the app shows no text that dfw can read".to_string()
    } else {
        format!(
            "the app shows {:.0}% of the drawing's words, or much less text",
            lack.words * 100.0
        )
    };
    let missing: Vec<String> = lack
        .missing
        .iter()
        .map(|text| format!("{text:?}"))
        .collect();
    let missing = if missing.is_empty() {
        String::new()
    } else {
        format!(" (missing, among others: {})", missing.join(", "))
    };
    format!("LITTLE TEXT: {what}{missing}. A small share is no match then: the page may be empty, or have other data")
}

/// `__debug png-info <file>`: size and a hash of the decoded pixels of a PNG, so the golden
/// tests can compare images whatever encoder wrote them.
pub(super) fn debug_png_info(ctx: &Ctx) -> Result<i32, DfwError> {
    let file = ctx.args.pos(2).unwrap_or_default();
    let image = decode_rgba(Path::new(file)).map_err(DfwError::new)?;
    out(&json!({ (png_key::WIDTH): image.w, (png_key::HEIGHT): image.h, (png_key::SHA256): sha256(&image.rgba) }).to_string());
    Ok(0)
}

/// `__debug a11y [--url <u>] [--screen a,b] [--states] [--themes]`: the result of the accessibility
/// check as JSON. The check has no command of its own: it runs inside `dfw check`.
pub(super) fn debug_a11y(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let opts = A11yOptions {
        url: flag(a, "url"),
        screens: flag(a, "screen").map(|v| v.split(',').map(str::to_string).collect()),
        states: a.truthy("states"),
        themes: a.truthy("themes"),
    };
    out(&to_json_pretty(
        &a11y_check(&ctx.project()?, &opts)?.to_json(),
    ));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::word::flag;
    use crate::core::util::parse_args;

    /// The file `--out` names.
    const OUT_FILE: &str = "a.png";
    /// The screen `--screen` names.
    const SCREEN: &str = "cart";
    /// The theme `--theme` names.
    const THEME: &str = "dark";
    /// The folder paths are made relative to.
    const BASE: &str = "/a/b";

    #[test]
    fn shoot_flags_become_options() {
        let opts = shoot_options(&parse_args(&[
            command::SHOOT,
            flag::OUT,
            OUT_FILE,
            "--viewport",
            "--selector",
            "#a",
            flag::SCREEN,
            SCREEN,
            "--page",
            "--states",
            "--theme",
            THEME,
        ]));
        assert_eq!(
            opts,
            ShootOptions {
                out: Some(OUT_FILE.into()),
                viewport: true,
                selector: Some("#a".into()),
                screen: Some(SCREEN.into()),
                // `--page` alone is refused before (`require_flag_values`); here it reads as none.
                page: None,
                states: true,
                theme: Some(THEME.into()),
                ..ShootOptions::default()
            }
        );
        assert_eq!(
            shoot_options(&parse_args(&[
                command::SHOOT,
                flag::OUT,
                "",
                flag::SCREEN,
                ""
            ])),
            ShootOptions::default()
        );
    }

    /// Whether a list was read once or twice is seen here, and what was left over.
    #[test]
    fn the_answers_that_went_out_are_told_with_their_steps() {
        let given = |times, during: &[usize]| {
            given_report(&Given {
                index: 1,
                answer: "/api/orders".into(),
                times,
                during: during.to_vec(),
            })
        };
        assert_eq!(
            given(None, &[0, 0, 2]),
            "2. /api/orders: 2 before the steps, 1 in step 2"
        );
        let left = given(Some(2), &[1]);
        assert!(left.ends_with(": 1 in step 1 (of 2)"), "{left}");
    }

    #[test]
    fn relative_paths() {
        assert_eq!(
            relative(Path::new(BASE), Path::new("/a/b/c/d.png")),
            "c/d.png"
        );
        assert_eq!(
            relative(Path::new(BASE), Path::new("/a/x/d.png")),
            "../x/d.png"
        );
        assert_eq!(relative(Path::new(BASE), Path::new(BASE)), "");
    }
}
