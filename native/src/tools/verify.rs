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
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::browser::pixeldiff::{decode_rgba, diff_images, Pair, THRESHOLD};
use crate::browser::screenshot::{Job, ShotResult, ENDED_AT};
use crate::browser::settle::Busy;
use crate::browser::shoot::{query, shoot_breakpoints};
use crate::browser::visit::{origin_and_host, Given, Session, Step, Visit};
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
pub mod script;
pub mod session;
pub mod words;

use address::{Address, Base};
use script::{Script, Way};
use words::Lack;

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
    /// Only when the page of the app lacks much of the drawing's text ([`super::words`]).
    pub const LACKS_TEXT: &str = "lacksText";
    pub const EMPTY: &str = "empty";
    pub const WORDS: &str = "words";
    pub const MISSING: &str = "missing";
    /// The states `--steps` says how to get into; only when there are any.
    pub const COMPARED_STATES: &str = "comparedStates";
    pub const STATE: &str = "state";
    /// The states of `--steps` that are not in the drawing; only when there are any.
    pub const UNDRAWN_STATES: &str = "undrawnStates";
    /// The states that were not in this run and have a share of an earlier one, each with its time;
    /// only when there are any.
    pub const EARLIER: &str = "fromEarlierRun";
    /// Of a way into a state whose steps do not end with a `wait`.
    pub const NO_WAIT: &str = "noWait";
    /// Of a breakpoint: where the steps led, and that they opened another window.
    pub const LED_TO: &str = "ledTo";
    pub const OTHER_WINDOW: &str = "otherWindow";
    /// Of a breakpoint: the answers of `--steps` that went out; only when there are any.
    pub const ANSWERS: &str = "answers";
    pub const ANSWER: &str = "answer";
    pub const INDEX: &str = "index";
    pub const TIMES: &str = "times";
    pub const DURING: &str = "duringSteps";
}

/// Takes the screenshots, one result per job and in their order.
pub type Shooting<'a> = &'a dyn Fn(&[Job]) -> Result<Vec<ShotResult>, DfwError>;

/// What the user asks for.
#[derive(Debug, Clone)]
pub struct Request {
    pub screens: Vec<String>,
    /// The screens are those of an app, which nobody named one by one. One of them without a page to
    /// compare is reported, as is one of several named screens; a single named one is refused.
    pub whole_app: bool,
    /// The address the app starts at.
    pub url: String,
    /// The page of the only screen.
    pub route: Option<String>,
    /// Who is signed in (`--session`).
    pub session: Option<Session>,
    /// How the app gets into the other states (`--steps`).
    pub script: Script,
}

/// What the app showed at one breakpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub breakpoint: String,
    /// What the page was still doing when it was shot; a share is then no settled fact.
    pub busy: Option<Busy>,
    /// Another page of the app than the one asked for, to which a click led.
    pub led_to: Option<String>,
    /// The app opened another window or tab, which the image does not show.
    pub other_window: bool,
    /// The answers of `--steps` that went out, and when.
    pub given: Vec<Given>,
    /// The image, from the project's folder.
    pub app: String,
}

/// One screen at one breakpoint, compared.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub picture: Picture,
    /// The share of pixels that differ, 0 to 1.
    pub differs: f64,
    /// `390x800 -> 390x960` when the pages are not of one size.
    pub size_changed: Option<String>,
    /// The page shows much less text than the drawing, or other text: the share is then no sign of
    /// a match.
    pub lack: Option<Lack>,
    /// The other two images, from the project's folder.
    pub design: String,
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
    /// As [`InState::no_wait`], when `--steps` has a way into the default state.
    pub no_wait: bool,
    /// The states the app was brought into (`--steps`), in the order of the design.
    pub in_states: Vec<InState>,
    /// The states of the app that the design does not draw (`"drawn": false`).
    pub undrawn: Vec<Undrawn>,
    /// What the screen has besides that and was not compared.
    pub states: Vec<String>,
    pub themes: Vec<String>,
    /// The states of the design that this run left out and an earlier one compared, with the time.
    pub earlier: Vec<(String, String)>,
}

/// A state of a screen after the run.
#[derive(Debug, Clone, PartialEq)]
pub struct InState {
    pub state: String,
    pub page: String,
    pub route: String,
    /// As [`Compared::outcome`].
    pub outcome: Result<Vec<Shot>, String>,
    /// Nothing says that the app had drawn the state when it was shot: its steps do not end with a
    /// `wait`.
    pub no_wait: bool,
}

/// A state of the app that is not in the drawing: a picture of it, or why there is none. It is no
/// comparison, so it neither fails the run nor counts for the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Undrawn {
    pub state: String,
    pub page: String,
    pub route: String,
    pub outcome: Result<Vec<Picture>, String>,
    /// As [`InState::no_wait`].
    pub no_wait: bool,
}

/// Why the comparison of the default state is not kept, for the other states: they are kept with it.
const WITHOUT_DEFAULT: &str =
    "the default state of the screen was not kept, and the states are kept with it";

impl Compared {
    /// Why this comparison is not in `design/tracking.json`, when it was made.
    pub fn not_recorded(&self) -> Option<String> {
        unfinished(self.outcome.as_deref().ok()?)
    }

    /// The same for one of its states.
    pub fn state_not_recorded(&self, state: &InState) -> Option<String> {
        let shots = state.outcome.as_deref().ok()?;
        let default_is_kept = self.outcome.is_ok() && self.not_recorded().is_none();
        unfinished(shots).or_else(|| (!default_is_kept).then(|| WITHOUT_DEFAULT.into()))
    }

    /// Move the states that have a share in `check` from those nobody compared to the earlier ones.
    fn take_earlier(&mut self, check: Option<&tracking::Check>) {
        let of_page = check.filter(|check| Some(&check.route) == self.route.as_ref());
        let Some(check) = of_page else {
            return;
        };
        let shared = |state: &String| check.states.iter().any(|(name, _)| name == state);
        let (earlier, rest) = std::mem::take(&mut self.states)
            .into_iter()
            .partition(shared);
        self.states = rest;
        let at = |state: String| {
            let own = check.states_at.iter().find(|(name, _)| *name == state);
            let at = own.map_or(&check.at, |(_, at)| at).clone();
            (state, at)
        };
        self.earlier = Vec::into_iter(earlier).map(at).collect();
    }

    /// Everything that can be compared was compared and kept.
    pub fn is_kept(&self) -> bool {
        let kept = |state: &InState| state.outcome.is_ok() && unfinished_of(state).is_none();
        self.outcome.is_ok() && self.not_recorded().is_none() && self.in_states.iter().all(kept)
    }

    pub fn to_json(&self) -> Value {
        let mut screen = json!({
            (tracking::field::ID): self.id,
            (tracking::field::VERSION): self.version,
            (tracking::field::ROUTE): self.route,
            (tracking::field::DIFFERS): self.outcome.as_deref().ok().map(largest),
            (field::BREAKPOINTS): shots_json(&self.outcome),
            (field::NOT_COMPARED): { (field::STATES): self.states, (field::THEMES): self.themes },
            (field::ERROR): self.outcome.as_ref().err(),
        });
        if !self.earlier.is_empty() {
            let states = self.earlier.iter();
            let states = states.map(|(state, at)| (state.clone(), json!(at)));
            screen[field::EARLIER] = Value::Object(states.collect());
        }
        if let Some(why) = self.not_recorded() {
            screen[field::NOT_RECORDED] = json!(why);
        }
        if self.no_wait {
            screen[field::NO_WAIT] = json!(true);
        }
        if !self.in_states.is_empty() {
            let states = self.in_states.iter().map(|state| {
                let mut one = json!({
                    (field::STATE): state.state,
                    (tracking::field::ROUTE): state.route,
                    (tracking::field::DIFFERS): state.outcome.as_deref().ok().map(largest),
                    (field::BREAKPOINTS): shots_json(&state.outcome),
                    (field::ERROR): state.outcome.as_ref().err(),
                });
                if let Some(why) = self.state_not_recorded(state) {
                    one[field::NOT_RECORDED] = json!(why);
                }
                if state.no_wait {
                    one[field::NO_WAIT] = json!(true);
                }
                one
            });
            screen[field::COMPARED_STATES] = Value::Array(states.collect());
        }
        if !self.undrawn.is_empty() {
            let states = self.undrawn.iter().map(|state| {
                let pictures = state.outcome.as_deref().unwrap_or_default().iter();
                let pictures = pictures.map(|picture| {
                    let mut one = json!({
                        (tracking::field::ID): picture.breakpoint,
                        (field::APP): picture.app,
                    });
                    add_notes(&mut one, picture);
                    one
                });
                let mut one = json!({
                    (field::STATE): state.state,
                    (tracking::field::ROUTE): state.route,
                    (field::BREAKPOINTS): pictures.collect::<Vec<_>>(),
                    (field::ERROR): state.outcome.as_ref().err(),
                });
                if state.no_wait {
                    one[field::NO_WAIT] = json!(true);
                }
                one
            });
            screen[field::UNDRAWN_STATES] = Value::Array(states.collect());
        }
        screen
    }
}

fn unfinished_of(state: &InState) -> Option<String> {
    unfinished(state.outcome.as_deref().ok()?)
}

fn shots_json(outcome: &Result<Vec<Shot>, String>) -> Vec<Value> {
    let shots = outcome.as_deref().unwrap_or_default().iter();
    shots
        .map(|shot| {
            let mut one = json!({
                (tracking::field::ID): shot.picture.breakpoint,
                (tracking::field::DIFFERS): shot.differs,
                (field::SIZE): shot.size_changed,
                (field::DESIGN): shot.design,
                (field::APP): shot.picture.app,
                (field::DIFF): shot.diff,
            });
            if let Some(lack) = &shot.lack {
                one[field::LACKS_TEXT] = json!({
                    (field::EMPTY): lack.empty,
                    (field::WORDS): lack.words,
                    (field::MISSING): lack.missing,
                });
            }
            add_notes(&mut one, &shot.picture);
            one
        })
        .collect()
}

/// What there is to say of a picture; each key only when there is something.
fn add_notes(one: &mut Value, picture: &Picture) {
    if let Some(busy) = &picture.busy {
        one[field::STILL_BUSY] = json!(busy.to_string());
    }
    if let Some(place) = &picture.led_to {
        one[field::LED_TO] = json!(place);
    }
    if picture.other_window {
        one[field::OTHER_WINDOW] = json!(true);
    }
    if !picture.given.is_empty() {
        let given = picture.given.iter().map(|given| {
            json!({
                (field::INDEX): given.index + 1,
                (field::ANSWER): given.answer,
                (field::DURING): given.during,
                (field::TIMES): given.times,
            })
        });
        one[field::ANSWERS] = Value::Array(given.collect());
    }
}

/// Where the page still loaded when it was shot, if anywhere: such a share is that of an unfinished
/// page, and a false number is worse than none. A page that has everything and only goes on
/// changing is not one of these.
fn unfinished(shots: &[Shot]) -> Option<String> {
    let loading = shots.iter().filter_map(|shot| match &shot.picture.busy {
        Some(busy @ Busy::Loading { .. }) => Some(format!("{busy} at {}", shot.picture.breakpoint)),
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
    /// The page in the default state and then in each state of `--steps`, or why there is no page
    /// to compare.
    views: Result<Vec<View>, String>,
    /// Where its images go.
    folder: PathBuf,
    /// The states nobody said how to get into.
    states: Vec<String>,
    themes: Vec<String>,
}

/// One page of the app beside the drawing of one state.
struct View {
    /// `None`: the default state.
    state: Option<String>,
    /// There is a drawing to compare it with.
    drawn: bool,
    page: Address,
    visit: Visit,
}

impl View {
    /// The pages that are shot for it at each breakpoint, in this order.
    fn sides(&self) -> &'static [&'static str] {
        if self.drawn {
            &[field::DESIGN, field::APP]
        } else {
            &[field::APP]
        }
    }

    /// There is a way into it that does not end with a `wait`.
    fn no_wait(&self) -> bool {
        let Visit { answers, steps, .. } = &self.visit;
        let is_led = self.state.is_some() || !answers.is_empty() || !steps.is_empty();
        is_led && !matches!(steps.last(), Some(Step::Wait(_)))
    }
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
        let all = plans
            .iter()
            .filter_map(|plan| Some((plan, plan.views.as_ref().ok()?)));
        all.flat_map(|(plan, views): (&Plan, &Vec<View>)| views.iter().map(move |v| (plan, v)))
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
        .flat_map(|((plan, view), at)| {
            let state = view.state.as_deref();
            let state = state.map_or(String::new(), |state| {
                format!("?{}", query(None, Some(state)))
            });
            let design = format!(
                "{}{}{}{state}",
                studio.trim_end_matches('/'),
                route::DESIGN,
                plan.file
            );
            let app = Job {
                visit: view.visit.clone(),
                ..job(root, plan, view, at, field::APP, view.page.url.clone())
            };
            let design = view
                .drawn
                .then(|| job(root, plan, view, at, field::DESIGN, design));
            design.into_iter().chain([app])
        })
        .collect();
    // Those of a screen without a page are of a run with `--route`, and stay beside its comparison.
    for (plan, view) in paged() {
        forget_images(root, plan, view, &breakpoints);
    }
    for plan in plans.iter().filter(|plan| plan.views.is_ok()) {
        let kept = tracking::compared_states(root, &plan.id, &plan.stamp)?;
        forget_states(root, plan, &kept);
    }
    let results = if jobs.is_empty() {
        Vec::new()
    } else {
        shoot(&jobs)?
    };
    let mut left = results.as_slice();
    let compared = plans.iter().map(|plan| {
        let mut one = Compared {
            id: plan.id.clone(),
            version: plan.stamp.version.clone(),
            page: None,
            route: None,
            outcome: Ok(Vec::new()),
            no_wait: false,
            in_states: Vec::new(),
            undrawn: Vec::new(),
            states: plan.states.clone(),
            themes: plan.themes.clone(),
            earlier: Vec::new(),
        };
        let views = match &plan.views {
            Ok(views) => views,
            Err(why) => {
                one.outcome = Err(why.clone());
                return one;
            }
        };
        for view in views {
            let own = view.sides().len() * breakpoints.len();
            let (results, others) = left.split_at(own.min(left.len()));
            left = others;
            if let (Some(state), false) = (&view.state, view.drawn) {
                one.undrawn.push(Undrawn {
                    state: state.clone(),
                    page: view.page.shown.clone(),
                    route: view.page.route.clone(),
                    outcome: pictures(root, plan, view, &breakpoints, results),
                    no_wait: view.no_wait(),
                });
                continue;
            }
            let outcome = compare(root, plan, view, &breakpoints, results);
            match &view.state {
                None => {
                    one.page = Some(view.page.shown.clone());
                    one.route = Some(view.page.route.clone());
                    one.outcome = outcome;
                    one.no_wait = view.no_wait();
                }
                Some(state) => one.in_states.push(InState {
                    state: state.clone(),
                    page: view.page.shown.clone(),
                    route: view.page.route.clone(),
                    outcome,
                    no_wait: view.no_wait(),
                }),
            }
        }
        record(root, plan, &mut one);
        if let Ok(check) = tracking::last_check(root, &plan.id, &plan.stamp) {
            // Images without a share would look like those of a state that was compared.
            let states = check.iter().flat_map(|check| &check.states);
            let mut kept: Vec<String> = states.map(|(name, _)| name.clone()).collect();
            kept.extend(views.iter().filter_map(|view| view.state.clone()));
            forget_states(root, plan, &kept);
            one.take_earlier(check.as_ref());
        }
        one
    });
    Ok(compared.collect())
}

/// Every screen of the request, or why one of them cannot be compared.
fn plans(root: &Project, request: &Request) -> Result<Vec<Plan>, DfwError> {
    let base = Base::parse(&request.url)?;
    let mut seen = HashSet::new();
    let ids = request.screens.iter().cloned();
    let ids: Vec<String> = ids.filter(|id| seen.insert(id.clone())).collect();
    let several = ids.len() > 1;
    if request.route.is_some() && several {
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
    if let Some(id) = request
        .script
        .0
        .keys()
        .find(|id| !screens.contains_key(id.as_str()))
    {
        return Err(DfwError::new(format!(
            "The file of --steps has the screen {id:?}, which {} does not have.",
            root.design(in_design::MANIFEST)
        )));
    }
    let visit = Visit {
        session: request.session.clone().map(Arc::new),
        ..Visit::default()
    };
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
            Err(why) if !request.whole_app && !several => return Err(why),
            page => page.map_err(|why| why.message().to_string()),
        };
        let states = texts(screen.value().get(key::STATES));
        let mut states = if states.is_empty() {
            shared.clone()
        } else {
            states
        };
        let ways = request.script.0.get(&id).map_or(&[][..], Vec::as_slice);
        let views = match page {
            Ok(page) => Ok(views(root, &base, &id, page, &visit, &states, ways)?),
            // The states of a screen without a page are not compared either.
            Err(why) => Err(why),
        };
        if views.is_ok() {
            states.retain(|state| !ways.iter().any(|way| way.state == *state));
        }
        plans.push(Plan {
            views,
            file: approved_file(&root.places, &id, *screen)?,
            folder: project_paths(root)
                .shots
                .join(file::SHOTS_VERIFY)
                .join(name),
            states,
            themes: themes.clone(),
            stamp,
            id,
        });
    }
    Ok(plans)
}

/// The name `--steps` has for the state a screen opens in.
const DEFAULT: &str = "default";

/// The views of the screen `id`: its default state at `page`, and those `ways` lead to.
fn views(
    root: &Project,
    base: &Base,
    id: &str,
    page: Address,
    visit: &Visit,
    states: &[String],
    ways: &[Way],
) -> Result<Vec<View>, DfwError> {
    let manifest = || root.design(in_design::MANIFEST);
    // A design can have a state of that name; it is then one like the others.
    let is_default = |way: &&Way| way.state == DEFAULT && !states.contains(&way.state);
    let unknown = |way: &&Way| way.drawn && !states.contains(&way.state) && !is_default(way);
    let hidden = |way: &&Way| !way.drawn && (states.contains(&way.state) || is_default(way));
    if let Some(way) = ways.iter().find(hidden) {
        return Err(DfwError::new(format!(
            "The file of --steps says \"drawn\": false for the state {:?} of the screen \"{id}\", but the design has it. Take \"drawn\" away, so that the two are compared.",
            way.state
        )));
    }
    let default = ways.iter().find(is_default);
    if default.is_some_and(|way| way.route.is_some()) {
        return Err(DfwError::new(format!(
            "The file of --steps gives a route for the default state of the screen \"{id}\". Its page is the route of the screen; give another one with --route <path>."
        )));
    }
    if let Some(way) = ways.iter().find(unknown) {
        return Err(DfwError::new(format!(
            "The file of --steps has the state {:?} of the screen \"{id}\", which {} does not have. Its states: {}. A state of the app that is not in the drawing needs \"drawn\": false; it is then pictured, not compared.",
            way.state,
            manifest(),
            if states.is_empty() { "none".into() } else { states.join(", ") }
        )));
    }
    let led = |way: &Way| Visit {
        answers: way.answers.clone(),
        steps: way.steps.clone(),
        ..visit.clone()
    };
    let mut views = vec![View {
        state: None,
        drawn: true,
        page: page.clone(),
        visit: default.map_or_else(|| visit.clone(), led),
    }];
    let drawn = states
        .iter()
        .filter_map(|state| ways.iter().find(|way| way.state == *state));
    let undrawn = ways.iter().filter(|way| !way.drawn);
    let mut names = HashSet::new();
    let of_design: HashSet<String> = states.iter().map(|state| state.to_lowercase()).collect();
    for way in drawn.chain(undrawn) {
        let state = &way.state;
        // It becomes a part of the names of the images.
        let good = !state.contains('/') && file_name_of(&root.places, state).is_ok();
        // Beside a drawn state of the same letters its images would take the place of that one's.
        let taken = !way.drawn && of_design.contains(&state.to_lowercase());
        if !good || taken || !names.insert(state.to_lowercase()) {
            let place = if way.drawn {
                manifest()
            } else {
                "the file of --steps".into()
            };
            return Err(DfwError::new(format!(
                "The state {state:?} of the screen \"{id}\" cannot be a part of the name of an image: it needs a plain name of its own in {place} (letters, digits, \"-\", \"_\", \".\").",
            )));
        }
        let page = match &way.route {
            Some(route) => base.page(id, route)?,
            None => page.clone(),
        };
        views.push(View {
            state: Some(state.clone()),
            drawn: way.drawn,
            page,
            visit: led(way),
        });
    }
    Ok(views)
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

/// Between the breakpoint and the state in the name of an image.
const OF_STATE: &str = "__";

fn image(plan: &Plan, view: &View, at: &Breakpoint, what: &str) -> PathBuf {
    let state = view.state.as_ref();
    let state = state.map_or(String::new(), |state| format!("{OF_STATE}{state}"));
    plan.folder.join(format!("{}{state}-{what}.png", at.id))
}

/// How long a page of the app may go on loading before it is shot all the same: a dev server
/// builds a page when it is asked for the first time.
const APP_SETTLES: Duration = Duration::from_secs(10);
/// How a reason names the page of the app.
const APP_PAGE: &str = "the app";

/// Remove the images of the run before: beside a page that is not seen now they would look like its.
fn forget_images(root: &Path, plan: &Plan, view: &View, breakpoints: &[Breakpoint]) {
    for at in breakpoints {
        for what in [field::DESIGN, field::APP, field::DIFF] {
            let file = image(plan, view, at, what);
            if ensure_inside(root, &file).is_ok() {
                let _ = fs::remove_file(file);
            }
        }
    }
}

/// Remove the images of all states of the screen but `kept`, whose shares are still true: also of
/// those that are not compared now.
fn forget_states(root: &Path, plan: &Plan, kept: &[String]) {
    let ends = [field::DESIGN, field::APP, field::DIFF].map(|what| format!("-{what}.png"));
    let is_kept = |name: &str| {
        let state = ends.iter().find_map(|end| name.strip_suffix(end.as_str()));
        let ends_with = |kept: &String| {
            let state = state.and_then(|state| state.strip_suffix(kept.as_str()));
            state.is_some_and(|before| before.ends_with(OF_STATE))
        };
        kept.iter().any(ends_with)
    };
    let files = fs::read_dir(&plan.folder).into_iter().flatten().flatten();
    for file in files.map(|entry| entry.path()) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let is_state = name.contains(OF_STATE) && ends.iter().any(|end| name.ends_with(end));
        if is_state && !is_kept(&name) && ensure_inside(root, &file).is_ok() {
            let _ = fs::remove_file(&file);
        }
    }
}

/// What to do when the page ended elsewhere although there is a session: it has ended, or was never
/// for this app.
fn session_hint(session: &Session, url: &str) -> String {
    if session.is_for(url) {
        return " (when that is its sign-in, save the session again)".into();
    }
    let host = origin_and_host(url).1;
    format!(" (nothing in the session file is for {host}, the host of --url: save the session at that address)")
}

/// Whether an image shows nothing: every pixel has the colour of the first.
fn is_blank(file: &Path) -> bool {
    decode_rgba(file).is_ok_and(|image| {
        let pixels = image.rgba.as_chunks::<4>().0;
        pixels.iter().all(|pixel| *pixel == pixels[0])
    })
}

fn job(root: &Path, plan: &Plan, view: &View, at: &Breakpoint, what: &str, url: String) -> Job {
    Job {
        url,
        width: at.width,
        height: at.height,
        out: image(plan, view, at, what),
        full_page: true,
        selector: None,
        scale: 1.0,
        inside: Some(root.to_path_buf()),
        stays: true,
        settles: (what == field::APP).then_some(APP_SETTLES),
        visit: Visit::default(),
        reads: true,
    }
}

/// Whether every page of the view was seen; `results` has its [`View::sides`] for each breakpoint.
fn all_seen(
    root: &Path,
    view: &View,
    breakpoints: &[Breakpoint],
    results: &[ShotResult],
) -> Result<(), String> {
    let sides = view.sides();
    let pairs = breakpoints.iter().zip(results.chunks(sides.len()));
    let mut failed: Vec<(String, Vec<&str>)> = Vec::new();
    let mut pictured = Vec::new();
    for (at, pair) in pairs {
        for (side, result) in sides.iter().zip(pair) {
            let is_app = *side == field::APP;
            let what = if is_app { APP_PAGE } else { "the design" };
            // An empty page hardly differs from a mostly white design.
            let blank = result.ok && is_app && is_blank(&result.out);
            if !result.ok || blank {
                let why = if blank {
                    "the page is one plain colour: it is empty, or was still loading"
                } else {
                    result.error.as_deref().unwrap_or("no screenshot")
                };
                // The browser names the address it could not open, with its query.
                let why = why.replace(&view.page.url, &view.page.shown);
                let session = view.visit.session.as_ref();
                let session = session.filter(|_| why.starts_with(ENDED_AT));
                let hint = session.map(|session| session_hint(session, &view.page.url));
                let hint = hint.unwrap_or_default();
                if result.pictured {
                    pictured.push(relative_path(root, &result.out));
                }
                let why = format!("{what}: {why}{hint}");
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
        let mut why = lines.collect::<Vec<_>>().join("; ");
        if !pictured.is_empty() {
            why.push_str(&format!(
                ". What the app showed then: {}",
                pictured.join(", ")
            ));
        }
        return Err(why);
    }
    Ok(())
}

/// The picture of the app at one breakpoint.
fn picture(root: &Path, plan: &Plan, view: &View, at: &Breakpoint, app: &ShotResult) -> Picture {
    Picture {
        breakpoint: at.id.clone(),
        busy: app.busy.clone(),
        led_to: app.led_to.clone(),
        other_window: app.other_window,
        given: app.given.clone(),
        app: relative_path(root, &image(plan, view, at, field::APP)),
    }
}

/// The pictures of a view that has no drawing.
fn pictures(
    root: &Path,
    plan: &Plan,
    view: &View,
    breakpoints: &[Breakpoint],
    results: &[ShotResult],
) -> Result<Vec<Picture>, String> {
    all_seen(root, view, breakpoints, results)?;
    let all = breakpoints.iter().zip(results);
    Ok(all
        .map(|(at, app)| picture(root, plan, view, at, app))
        .collect())
}

/// Compare the shots of one screen: `results` has the design and the app for each breakpoint.
fn compare(
    root: &Path,
    plan: &Plan,
    view: &View,
    breakpoints: &[Breakpoint],
    results: &[ShotResult],
) -> Result<Vec<Shot>, String> {
    all_seen(root, view, breakpoints, results)?;
    let (pairs, _) = results.as_chunks::<2>();
    let images: Vec<Pair> = breakpoints
        .iter()
        .map(|at| Pair {
            a: image(plan, view, at, field::DESIGN),
            b: image(plan, view, at, field::APP),
            out: Some(image(plan, view, at, field::DIFF)),
            inside: Some(root.to_path_buf()),
        })
        .collect();
    let shown = |at: &Breakpoint, what: &str| relative_path(root, &image(plan, view, at, what));
    breakpoints
        .iter()
        .zip(diff_images(&images, THRESHOLD))
        .zip(pairs)
        .map(|((at, result), [design, app])| {
            let diff = result
                .outcome
                .map_err(|why| format!("the images of {} cannot be compared: {why}", at.id))?;
            Ok(Shot {
                picture: picture(root, plan, view, at, app),
                differs: diff.ratio,
                size_changed: diff.size_changed,
                lack: (design.texts.as_ref().zip(app.texts.as_ref()))
                    .and_then(|(design, app)| words::lack(design, app)),
                design: shown(at, field::DESIGN),
                diff: shown(at, field::DIFF),
            })
        })
        .collect()
}

/// Keep the comparison, unless the design of the screen is another one by now: nothing of the run
/// counts then. The states are kept with the default one, beside those of earlier runs; without it
/// the comparison of before, if there is one, stays, but for the states that were not reached now.
fn record(root: &Project, plan: &Plan, one: &mut Compared) {
    let (mut states, mut lost) = (Vec::new(), Vec::new());
    for state in &one.in_states {
        match state.outcome.as_deref() {
            Ok(shots) if unfinished(shots).is_none() => {
                states.push((state.state.clone(), largest(shots)));
            }
            _ => lost.push(state.state.clone()),
        }
    }
    let default = one.outcome.as_ref().ok().zip(one.route.as_ref());
    let Some((shots, route)) = default.filter(|(shots, _)| unfinished(shots).is_none()) else {
        let route = one.route.as_deref().unwrap_or_default();
        if let Err(err) = tracking::lose_states(root, &plan.id, &plan.stamp, route, &lost) {
            one.outcome = Err(err.message().to_string());
        }
        return;
    };
    let checked = Checked {
        stamp: plan.stamp.clone(),
        route: route.clone(),
        differs: largest(shots),
        states,
        lost,
    };
    let why = match record_check(root, &plan.id, &checked) {
        Ok(true) => return,
        Ok(false) => "the design changed while it was compared".to_string(),
        Err(err) => err.message().to_string(),
    };
    for state in &mut one.in_states {
        state.outcome = Err(why.clone());
    }
    one.outcome = Err(why);
}

fn texts(list: Option<&Value>) -> Vec<String> {
    let list = items(list).iter();
    list.filter_map(|text| text.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests;
