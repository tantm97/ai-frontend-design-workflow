//! `dfw verify`: single screens of the app against the approved design. Both are shot at every
//! breakpoint and compared, and the comparison is kept in `design/tracking.json`
//! (`tools::tracking`). It is evidence, not a mark: real data always differs, and a missing error
//! message hardly does, so somebody looks at the images before a screen is `verified`.
//!
//! Everything about the request is checked before a browser starts. The part that shoots is handed
//! in ([`Shooting`]), so the rest is tested without a browser.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::browser::pixeldiff::{decode_rgba, diff_images, Pair, THRESHOLD};
use crate::browser::screenshot::{Job, ShotResult};
use crate::browser::settle::Busy;
use crate::browser::shoot::shoot_breakpoints;
use crate::core::config::Breakpoint;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{file, in_design, project_paths, route, Places, Project};
use crate::core::util::ensure_inside;
use crate::design::manifest::{file_name_of, items, key, Screen};
use crate::design::screen_files::Design;
use crate::design::tokens::relative_path;
use crate::tools::tracking::{self, approved_screens, record_check, Checked, Refusal, Stamp};
use crate::workflow::server::running_studio;

pub mod address;

use address::{Address, Base};

/// The keys of `dfw verify --json`, besides those of the tracking file.
mod field {
    pub const BREAKPOINTS: &str = "breakpoints";
    pub const SIZE: &str = "sizeChanged";
    pub const DESIGN: &str = "design";
    pub const APP: &str = "app";
    pub const DIFF: &str = "diff";
    /// Only when the page of the app never came to rest.
    pub const STILL_BUSY: &str = "stillBusy";
    /// Why a comparison was not kept; only when it was not.
    pub const NOT_RECORDED: &str = "notRecorded";
    pub const STATES: &str = "states";
    pub const THEMES: &str = "themes";
    pub const NOT_COMPARED: &str = "notCompared";
    pub const ERROR: &str = "error";
}

/// Takes the screenshots, one result per job and in their order.
pub type Shooting<'a> = &'a dyn Fn(&[Job]) -> Result<Vec<ShotResult>, DfwError>;

/// What the user asks for.
#[derive(Debug, Clone)]
pub struct Request {
    pub screens: Vec<String>,
    /// The screens are those of an app, which nobody named one by one: one without a page to
    /// compare is reported beside the others, where a named one is refused.
    pub whole_app: bool,
    /// The address the app starts at.
    pub url: String,
    /// The page of the only screen.
    pub route: Option<String>,
}

/// One screen at one breakpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub breakpoint: String,
    /// The share of pixels that differ, 0 to 1.
    pub differs: f64,
    /// `390x800 -> 390x960` when the pages are not of one size.
    pub size_changed: Option<String>,
    /// What the page of the app was still doing when it was shot; the share is then no settled
    /// fact.
    pub busy: Option<Busy>,
    /// The images, from the project's folder.
    pub design: String,
    pub app: String,
    pub diff: String,
}

/// One screen after the run.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared {
    pub id: String,
    /// The approved version it was compared with.
    pub version: String,
    /// The page of the app, without query and fragment. `None` when the screen names no single
    /// page.
    pub page: Option<String>,
    pub route: Option<String>,
    /// The shots, or why this screen was not compared; nothing is recorded then.
    pub outcome: Result<Vec<Shot>, String>,
    /// What the screen has besides its default state and theme. It was not shot.
    pub states: Vec<String>,
    pub themes: Vec<String>,
}

impl Compared {
    /// Why this comparison is not in `design/tracking.json`, when it was made.
    pub fn not_recorded(&self) -> Option<String> {
        unfinished(self.outcome.as_deref().ok()?)
    }

    pub fn to_json(&self) -> Value {
        let shots = self.outcome.as_deref().unwrap_or_default();
        let shots: Vec<Value> = shots
            .iter()
            .map(|shot| {
                let mut one = json!({
                    (tracking::field::ID): shot.breakpoint,
                    (tracking::field::DIFFERS): shot.differs,
                    (field::SIZE): shot.size_changed,
                    (field::DESIGN): shot.design,
                    (field::APP): shot.app,
                    (field::DIFF): shot.diff,
                });
                if let Some(busy) = &shot.busy {
                    one[field::STILL_BUSY] = json!(busy.to_string());
                }
                one
            })
            .collect();
        let mut screen = json!({
            (tracking::field::ID): self.id,
            (tracking::field::VERSION): self.version,
            (tracking::field::ROUTE): self.route,
            (tracking::field::DIFFERS): self.outcome.as_deref().ok().map(largest),
            (field::BREAKPOINTS): shots,
            (field::NOT_COMPARED): { (field::STATES): self.states, (field::THEMES): self.themes },
            (field::ERROR): self.outcome.as_ref().err(),
        });
        if let Some(why) = self.not_recorded() {
            screen[field::NOT_RECORDED] = json!(why);
        }
        screen
    }
}

/// Where the page still loaded when it was shot, if anywhere: such a share is that of an unfinished
/// page, and a false number is worse than none. A page that has everything and only goes on
/// changing is not one of these.
fn unfinished(shots: &[Shot]) -> Option<String> {
    let loading = shots.iter().filter_map(|shot| match &shot.busy {
        Some(busy @ Busy::Loading { .. }) => Some(format!("{busy} at {}", shot.breakpoint)),
        _ => None,
    });
    let loading: Vec<String> = loading.collect();
    (!loading.is_empty()).then(|| format!("{APP_PAGE} was {}", loading.join(", ")))
}

/// The largest share over the breakpoints.
pub fn largest(shots: &[Shot]) -> f64 {
    shots.iter().map(|shot| shot.differs).fold(0.0, f64::max)
}

const REFUSAL: Refusal = Refusal {
    unapproved: "there is nothing to compare the app with.",
    changed: "the page in the Studio is not the approved one",
    end: "Nothing was compared.",
};

/// A screen that can be compared.
struct Plan {
    id: String,
    stamp: Stamp,
    /// The file of the approved variant, below `design/`.
    file: String,
    /// The page, or why there is none to compare.
    page: Result<Address, String>,
    /// Where its images go.
    folder: PathBuf,
    states: Vec<String>,
    themes: Vec<String>,
}

/// Compare the screens of `request` with the approved design and record each comparison. An error
/// means that nothing ran; a screen that could not be compared says so in its result.
pub fn verify_screens(
    root: &Project,
    request: &Request,
    shoot: Shooting,
) -> Result<Vec<Compared>, DfwError> {
    let plans = plans(root, request)?;
    let breakpoints = breakpoints(root)?;
    let paged = || {
        plans
            .iter()
            .filter_map(|plan| Some((plan, plan.page.as_ref().ok()?)))
    };
    let studio = running_studio(root)?;
    if studio.is_none() && paged().next().is_some() {
        return Err(DfwError::new(
            "Start the Studio first (dfw studio start): it shows the approved design.",
        ));
    }
    let studio = studio.unwrap_or_default();
    let jobs: Vec<Job> = paged()
        .flat_map(|paged| breakpoints.iter().map(move |at| (paged, at)))
        .flat_map(|((plan, page), at)| {
            let design = format!(
                "{}{}{}",
                studio.trim_end_matches('/'),
                route::DESIGN,
                plan.file
            );
            [
                job(root, plan, at, field::DESIGN, design),
                job(root, plan, at, field::APP, page.url.clone()),
            ]
        })
        .collect();
    // Those of a screen without a page are of a run with `--route`, and stay beside its comparison.
    for (plan, _) in paged() {
        forget_images(root, plan, &breakpoints);
    }
    let results = if jobs.is_empty() {
        Vec::new()
    } else {
        shoot(&jobs)?
    };
    let mut per_screen = results.chunks(2 * breakpoints.len());
    Ok(plans
        .iter()
        .map(|plan| {
            let page = plan.page.as_ref();
            let outcome = page.map_err(String::clone).and_then(|page| {
                let results = per_screen.next().unwrap_or_default();
                let shots = compare(root, plan, page, &breakpoints, results)?;
                // The comparison of before, if there is one, stays.
                if unfinished(&shots).is_none() {
                    record(root, plan, page, &shots)?;
                }
                Ok(shots)
            });
            Compared {
                id: plan.id.clone(),
                version: plan.stamp.version.clone(),
                page: page.ok().map(|page| page.shown.clone()),
                route: page.ok().map(|page| page.route.clone()),
                outcome,
                states: plan.states.clone(),
                themes: plan.themes.clone(),
            }
        })
        .collect())
}

/// Every screen of the request, or why one of them cannot be compared.
fn plans(root: &Project, request: &Request) -> Result<Vec<Plan>, DfwError> {
    let base = Base::parse(&request.url)?;
    let mut seen = HashSet::new();
    let ids = request.screens.iter().cloned();
    let ids: Vec<String> = ids.filter(|id| seen.insert(id.clone())).collect();
    if request.route.is_some() && ids.len() > 1 {
        return Err(DfwError::new(
            "--route is the page of one screen. Run dfw verify once for each screen that needs it.",
        ));
    }
    let design = Design::read(root)?;
    let mut stamps = approved_screens(root, &design, &ids, &REFUSAL)?;
    let marked: BTreeMap<String, String> = tracking::routes(root)?;
    let screens: BTreeMap<&str, Screen> = design.screens().collect();
    let themes = texts(design.manifest().get(key::THEMES));
    let shared = texts(design.manifest().get(key::STATES));
    let mut files = HashSet::new();
    let mut plans = Vec::new();
    for id in ids {
        let (Some(screen), Some(stamp)) = (screens.get(id.as_str()), stamps.remove(&id)) else {
            continue;
        };
        let name = file_name_of(&root.places, &id)?;
        if !files.insert(name.to_string_lossy().to_ascii_lowercase()) {
            return Err(DfwError::new(format!(
                "Another screen of this run differs from \"{id}\" only in letter case, so both would have the same images. Compare them one by one."
            )));
        }
        let own = screen.value().get(key::ROUTE).and_then(Value::as_str);
        let route = request.route.as_ref().or_else(|| marked.get(&id));
        let page = match route.map(String::as_str).or(own) {
            Some(route) => base.page(&id, route),
            None => Err(DfwError::new(format!(
                "The screen \"{id}\" has no route. Give the page to compare with --route <path>, one screen at a time."
            ))),
        };
        let page = match page {
            Err(why) if !request.whole_app => return Err(why),
            page => page.map_err(|why| why.message().to_string()),
        };
        let states = texts(screen.value().get(key::STATES));
        plans.push(Plan {
            page,
            file: approved_file(&root.places, &id, *screen)?,
            folder: project_paths(root)
                .shots
                .join(file::SHOTS_VERIFY)
                .join(name),
            states: if states.is_empty() {
                shared.clone()
            } else {
                states
            },
            themes: themes.clone(),
            stamp,
            id,
        });
    }
    Ok(plans)
}

/// The file of the variant the app has to look like: the approved one, or the only one.
fn approved_file(places: &Places, id: &str, screen: Screen) -> Result<String, DfwError> {
    let chosen = screen
        .value()
        .get(key::APPROVED_VARIANT)
        .filter(|chosen| js::truthy(chosen));
    let variants: Vec<_> = screen.variants().collect();
    let found = match chosen {
        Some(chosen) => variants
            .iter()
            .find(|variant| variant.value().get(key::ID) == Some(chosen)),
        None if variants.len() == 1 => variants.first(),
        None => None,
    };
    let file = found.and_then(|variant| variant.file());
    file.filter(|file| !file.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            DfwError::new(format!(
                "The screen \"{id}\" has {} variants in {} and \"{}\" names none of them, so nothing says which one the app should look like.",
                variants.len(),
                places.design(in_design::MANIFEST),
                key::APPROVED_VARIANT
            ))
        })
}

/// The breakpoints of the design; each gives a part of a file name.
fn breakpoints(root: &Project) -> Result<Vec<Breakpoint>, DfwError> {
    let all = shoot_breakpoints(root, None)?;
    let mut seen = HashSet::new();
    let good = |at: &Breakpoint| {
        !at.id.contains('/')
            && file_name_of(&root.places, &at.id).is_ok()
            && seen.insert(at.id.to_lowercase())
    };
    if all.is_empty() || !all.iter().all(good) {
        return Err(DfwError::new(format!(
            "\"{}\" in {} must list at least one breakpoint, each under a plain name of its own (letters, digits, \"-\", \"_\", \".\").",
            key::BREAKPOINTS,
            root.design(in_design::MANIFEST)
        )));
    }
    Ok(all)
}

fn image(plan: &Plan, at: &Breakpoint, what: &str) -> PathBuf {
    plan.folder.join(format!("{}-{what}.png", at.id))
}

/// How long a page of the app may go on loading before it is shot all the same: a dev server
/// builds a page when it is asked for the first time.
const APP_SETTLES: Duration = Duration::from_secs(10);
/// How a reason names the page of the app.
const APP_PAGE: &str = "the app";

/// Remove the images of the run before: beside a page that is not seen now they would look like its.
fn forget_images(root: &Path, plan: &Plan, breakpoints: &[Breakpoint]) {
    for at in breakpoints {
        for what in [field::DESIGN, field::APP, field::DIFF] {
            let file = image(plan, at, what);
            if ensure_inside(root, &file).is_ok() {
                let _ = fs::remove_file(file);
            }
        }
    }
}

/// Whether an image shows nothing: every pixel has the colour of the first.
fn is_blank(file: &Path) -> bool {
    decode_rgba(file).is_ok_and(|image| {
        let pixels = image.rgba.as_chunks::<4>().0;
        pixels.iter().all(|pixel| *pixel == pixels[0])
    })
}

fn job(root: &Path, plan: &Plan, at: &Breakpoint, what: &str, url: String) -> Job {
    Job {
        url,
        width: at.width,
        height: at.height,
        out: image(plan, at, what),
        full_page: true,
        selector: None,
        scale: 1.0,
        inside: Some(root.to_path_buf()),
        stays: true,
        settles: (what == field::APP).then_some(APP_SETTLES),
    }
}

/// Compare the shots of one screen: `results` has the design and the app for each breakpoint.
fn compare(
    root: &Path,
    plan: &Plan,
    page: &Address,
    breakpoints: &[Breakpoint],
    results: &[ShotResult],
) -> Result<Vec<Shot>, String> {
    let pairs = breakpoints.iter().zip(results.chunks(2));
    let mut failed: Vec<(String, Vec<&str>)> = Vec::new();
    for (at, pair) in pairs {
        for (what, result) in ["the design", APP_PAGE].iter().zip(pair) {
            // An empty page hardly differs from a mostly white design.
            let blank = result.ok && *what == APP_PAGE && is_blank(&result.out);
            if !result.ok || blank {
                let why = if blank {
                    "the page is one plain colour: it is empty, or was still loading"
                } else {
                    result.error.as_deref().unwrap_or("no screenshot")
                };
                // The browser names the address it could not open, with its query.
                let why = why.replace(&page.url, &page.shown);
                let why = format!("{what}: {why}");
                match failed.iter_mut().find(|(known, _)| *known == why) {
                    Some((_, at_all)) => at_all.push(&at.id),
                    None => failed.push((why, vec![&at.id])),
                }
            }
        }
    }
    if !failed.is_empty() {
        let lines = failed
            .iter()
            .map(|(why, at)| format!("{why} ({})", at.join(", ")));
        return Err(lines.collect::<Vec<_>>().join("; "));
    }
    let pairs: Vec<Pair> = breakpoints
        .iter()
        .map(|at| Pair {
            a: image(plan, at, field::DESIGN),
            b: image(plan, at, field::APP),
            out: Some(image(plan, at, field::DIFF)),
            inside: Some(root.to_path_buf()),
        })
        .collect();
    let shown = |at: &Breakpoint, what: &str| relative_path(root, &image(plan, at, what));
    breakpoints
        .iter()
        .zip(diff_images(&pairs, THRESHOLD))
        .zip(results.chunks(2))
        .map(|((at, result), pair)| {
            let diff = result
                .outcome
                .map_err(|why| format!("the images of {} cannot be compared: {why}", at.id))?;
            Ok(Shot {
                breakpoint: at.id.clone(),
                differs: diff.ratio,
                size_changed: diff.size_changed,
                busy: pair.last().and_then(|app| app.busy.clone()),
                design: shown(at, field::DESIGN),
                app: shown(at, field::APP),
                diff: shown(at, field::DIFF),
            })
        })
        .collect()
}

/// Keep the comparison, unless the design of the screen is another one by now.
fn record(root: &Project, plan: &Plan, page: &Address, shots: &[Shot]) -> Result<(), String> {
    let checked = Checked {
        stamp: plan.stamp.clone(),
        route: page.route.clone(),
        differs: largest(shots),
    };
    match record_check(root, &plan.id, &checked) {
        Ok(true) => Ok(()),
        Ok(false) => Err("the design changed while it was compared".into()),
        Err(err) => Err(err.message().to_string()),
    }
}

fn texts(list: Option<&Value>) -> Vec<String> {
    let list = items(list).iter();
    list.filter_map(|text| text.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests;
