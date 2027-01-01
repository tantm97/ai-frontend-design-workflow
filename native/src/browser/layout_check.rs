//! The rendered layout check (`layout_check`, `find_voids`). What a reviewer sees, not what the
//! HTML says: every screen is rendered (composed, CSS inlined) at each breakpoint and state in
//! headless Chrome and measured for
//!   overlap, h-overflow, anchor, example-overflow (MUST); clipped, overflow (a part past its component's box),
//!   example-empty, void, consistency, reflow, variant-cosmetic, touch-target (SHOULD).
//! The measuring itself is JavaScript that runs in the page: `layout_measure.js`. Thresholds are
//! applied here.
// Over 800 lines with its tests: each rule sits next to its message text and the cases that prove
// it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;

use regex::{Captures, Regex};
use serde::Deserialize;
use serde_json::{json, Value};

use super::cdp::lock;
use super::launch::{
    browser_status, fonts_ready, open_renderer_with, BrowserStatus, LaunchOptions, Renderer,
};
use super::settle::at_rest;
use crate::core::config::{load_config, studio_breakpoints, Breakpoint};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::{finding, Level};
use crate::core::paths::{file_url, in_design, project_paths, resolve, to_posix, Places, Project};
use crate::core::util::read_json;
use crate::design::compose::{
    build_composed, build_system, compose_html, load_components, ComposeOptions,
};
use crate::design::layout_cache::{Covered, Snapshot, SystemPage};
use crate::design::manifest::{self, key, Screen, Variant};
use crate::design::system_page::render_system_page;
use crate::design::tokens::relative_path;
use crate::design::window_size::fullscreen_tag;

/// Runs in the page and returns raw measurements.
const MEASURE: &str = include_str!("layout_measure.js");
const SET_STATE: &str = "(st) => document.documentElement.setAttribute('data-state', st)";
const ENLARGE_TEXT: &str = "() => (document.documentElement.style.fontSize = '125%')";

/// The keys of the argument of `MEASURE`: `{ stress, touch }`.
mod measure_arg {
    /// The page holds stress content (long text): only overflow and clipping count.
    pub const STRESS: &str = "stress";
    /// Measure touch targets too (a narrow breakpoint).
    pub const TOUCH: &str = "touch";
}

/// Pages measured at the same time.
const CONCURRENCY: usize = 6;

/// The rules of the SHOULD findings the Stop hook blocks on, besides every MUST.
pub mod rule {
    pub const VOID: &str = "void";
    pub const CONSISTENCY: &str = "consistency";
    pub const CLIPPED: &str = "clipped";
    /// A part of a component that sticks out of its box.
    pub const OVERFLOW: &str = "overflow";
    /// An example that sticks out of its frame on the Design System page.
    pub const EXAMPLE_OVERFLOW: &str = "example-overflow";
    /// An example there that shows nothing.
    pub const EXAMPLE_EMPTY: &str = "example-empty";
    /// The SHOULD rules that block the Stop hook once.
    pub const STOP: [&str; 4] = [VOID, CONSISTENCY, CLIPPED, OVERFLOW];
}

/// States that are short by nature: a loading, empty or error screen holds one message, so
/// the space under it is no void (`layout-patterns.md` rule 3).
pub const SHORT_STATES: [&str; 3] = ["loading", "empty", "error"];

/// One finding in the dfw check format (`{ level, rule, file, line, message, source }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// `error` (MUST), `warn` (SHOULD) or `info`.
    pub level: &'static str,
    pub rule: String,
    /// The design file, relative to the project root (a URL for a live page).
    pub file: String,
    pub message: String,
    /// The check that found it: `layout` or `axe`.
    pub source: &'static str,
}

impl Finding {
    /// The finding as JSON (`line` is always 1).
    pub fn to_json(&self) -> Value {
        json!({ (finding::LEVEL): self.level, (finding::RULE): self.rule, (finding::FILE): self.file, (finding::LINE): 1, (finding::MESSAGE): self.message, (finding::SOURCE): self.source })
    }
}

/// What the page measured (the object `measure` returns).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Measure {
    pub vw: f64,
    pub vh: f64,
    pub overlaps: Vec<Overlap>,
    pub clipped: Vec<Clipped>,
    pub spill: Vec<Spill>,
    pub anchors: Vec<Anchor>,
    pub h_overflow: f64,
    pub blocks: Vec<Block>,
    pub components: Vec<ComponentSig>,
    pub content: Option<Content>,
    pub small: Vec<Small>,
    pub examples: Vec<Example>,
}

/// An example on the Design System page that does not fit its frame or shows nothing.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Example {
    /// The component it is an example of, and the name written on it.
    pub component: String,
    pub name: String,
    /// How far it sticks out, in CSS pixels; 0 when it fits.
    pub out: f64,
    /// The component instance that does.
    pub part: String,
    /// That part is laid over the example (a tooltip, a dialog), not of its flow.
    pub layer: bool,
    /// The component has variants: only some of them may be a whole screen.
    pub variants: bool,
    pub empty: bool,
}

/// Two elements painting over each other.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Overlap {
    pub a: String,
    pub b: String,
    pub area: f64,
}

/// Text cut off by its box.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Clipped {
    pub el: String,
    pub text: String,
}

/// A part of a boxed component that sticks out of the component's box.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Spill {
    /// The component instance.
    pub el: String,
    /// Its master.
    pub c: String,
    /// The part that sticks out.
    pub part: String,
    /// How far, in CSS pixels.
    pub px: f64,
}

/// An element marked `data-dfw-anchor`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Anchor {
    pub name: String,
    pub top: f64,
    pub bottom: f64,
    pub in_view: bool,
}

/// A painted content block, in document coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Block {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Outside the main region: the frame (a header, a footer), not content.
    pub outside: bool,
}

/// A component instance and the computed styles that identify its look.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ComponentSig {
    pub c: String,
    pub v: String,
    pub s: String,
    pub sig: String,
}

/// The main content region.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Content {
    pub x: f64,
    pub w: f64,
    pub top: f64,
    /// The page is a task page (`page` variant `task`): it fits the viewport and gives its
    /// spare height a job, so the space above its footer counts.
    pub task: bool,
}

/// A tappable control under 44x44.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Small {
    pub el: String,
    pub w: f64,
    pub h: f64,
}

/// An empty area [`find_voids`] found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Void {
    /// An empty band between content blocks.
    Gap { from: f64, height: f64 },
    /// Content ends early in the first viewport.
    Tail { height: f64, fill: f64 },
    /// The first viewport is mostly empty.
    Sparse { fill: f64 },
}

/// Whitespace analysis on measured blocks (pure). `min_band` is the smallest empty share of the
/// height that counts.
pub fn find_voids(m: &Measure, min_band: f64) -> Vec<Void> {
    let mut res = Vec::new();
    let Some(Content { x, w, top, task }) = m.content else {
        return res;
    };
    let across: Vec<&Block> = m
        .blocks
        .iter()
        .filter(|b| b.x + b.w > x + 4.0 && b.x < x + w - 4.0 && b.y + b.h > top)
        .collect();
    // Outside a task page, the frame below the main region (a footer a sticky-footer layout
    // keeps at the bottom of the window) is not content, and the space above it is the
    // layout's: a short page ends where its content ends.
    let in_main: Vec<&Block> = across
        .iter()
        .copied()
        .filter(|b| task || !b.outside)
        .collect();
    if in_main.is_empty() {
        return res;
    }
    let bottom = in_main
        .iter()
        .map(|b| b.y + b.h)
        .fold(f64::NEG_INFINITY, f64::max);
    let footer = across
        .iter()
        .any(|b| !task && b.outside && b.y >= bottom && b.y < m.vh);
    let screen_end = if footer { bottom.min(m.vh) } else { m.vh };
    // Cells a block covers along one axis: from its start to its end, kept inside 0..count.
    let span = |from: f64, to: f64, cell: f64, count: i64| {
        let first = ((from / cell).floor() as i64).max(0);
        let last = ((to / cell).ceil() as i64).min(count);
        first..last
    };
    // Vertical coverage in 8px rows across the main region.
    let step = 8.0;
    let rows = ((bottom - top) / step).ceil() as i64;
    let mut covered = vec![false; rows.max(0) as usize];
    for b in &in_main {
        for r in span(b.y - top, b.y + b.h - top, step, rows) {
            covered[r as usize] = true;
        }
    }
    let mut run = 0i64;
    for r in 0..=rows {
        if r < rows && !covered[r as usize] {
            run += 1;
            continue;
        }
        let height = run as f64 * step;
        if height > m.vh * min_band {
            res.push(Void::Gap {
                from: js::round(top + (r - run) as f64 * step),
                height,
            });
        }
        run = 0;
    }
    // First-viewport fill: area of the main region covered by blocks.
    let cell = 24.0;
    let cols = (w / cell).ceil() as i64;
    let vrows = ((screen_end - top) / cell).ceil() as i64;
    if cols > 0 && vrows > 0 {
        let mut grid = vec![false; (cols * vrows) as usize];
        for b in &in_main {
            for r in span(b.y - top, b.y + b.h - top, cell, vrows) {
                for c in span(b.x - x, b.x + b.w - x, cell, cols) {
                    grid[(r * cols + c) as usize] = true;
                }
            }
        }
        let fill = grid.iter().filter(|v| **v).count() as f64 / grid.len() as f64;
        // Empty band at the bottom of the first viewport while content ends early.
        let tail = m.vh - m.vh.min(bottom);
        if !footer && bottom < m.vh && tail > m.vh * 0.3 {
            res.push(Void::Tail {
                height: js::round(tail),
                fill: js::round(fill * 100.0),
            });
        } else if fill < 0.35 {
            res.push(Void::Sparse {
                fill: js::round(fill * 100.0),
            });
        }
    }
    res
}

/// One render: a screen variant at a breakpoint, in a state or a mode.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RenderJob {
    screen: String,
    variant: String,
    rel: String,
    bp: Breakpoint,
    state: Option<String>,
    stress: bool,
    reflow: bool,
    system: bool,
}

impl RenderJob {
    /// `j.state` when it is truthy.
    fn state(&self) -> Option<&str> {
        self.state.as_deref().filter(|s| !s.is_empty())
    }
}

fn reflow_bp() -> Breakpoint {
    Breakpoint {
        id: "reflow".into(),
        label: None,
        width: 320,
        height: 640,
    }
}

fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    manifest::items(value.get(key)).iter()
}

/// `s.states || m.states || []`, as text.
pub(crate) fn states_of(screen: &Value, manifest: &Value) -> Vec<String> {
    let own = screen.get(key::STATES).filter(|v| js::truthy(v));
    let states = own.or_else(|| manifest.get(key::STATES).filter(|v| js::truthy(v)));
    states
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|s| js::to_string(Some(s)))
        .collect()
}

/// `m.breakpoints || config.studio.breakpoints`.
pub(crate) fn manifest_breakpoints(manifest: &Value, config: &Value) -> Vec<Breakpoint> {
    match manifest.get(key::BREAKPOINTS).filter(|b| js::truthy(b)) {
        Some(all) => all
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Breakpoint::from_value)
            .collect(),
        None => studio_breakpoints(config),
    }
}

fn screen_jobs(
    places: &Places,
    manifest: &Value,
    bps: &[Breakpoint],
    opts: &LayoutOptions,
) -> Vec<RenderJob> {
    let mut jobs = Vec::new();
    for s in list(manifest, key::SCREENS) {
        let id = js::to_string(s.get(key::ID));
        if opts
            .screens
            .as_ref()
            .is_some_and(|only| !only.contains(&id))
        {
            continue;
        }
        let mut states = vec![None];
        if opts.states {
            states.extend(states_of(s, manifest).into_iter().map(Some));
        }
        for v in Screen(s).counted_variants().map(Variant::value) {
            let job =
                |bp: &Breakpoint, state: Option<String>, stress: bool, reflow: bool| RenderJob {
                    screen: id.clone(),
                    variant: js::to_string(v.get(key::ID)),
                    rel: places.design(&js::to_string(v.get(key::FILE))),
                    bp: bp.clone(),
                    state,
                    stress,
                    reflow,
                    system: false,
                };
            if opts.stress {
                jobs.push(job(&reflow_bp(), None, false, true));
            }
            for bp in bps {
                for st in &states {
                    jobs.push(job(bp, st.clone(), false, false));
                    if opts.stress && st.is_none() {
                        jobs.push(job(bp, None, true, false));
                    }
                }
            }
        }
    }
    jobs
}

/// The render of the Design System page: at the first desktop breakpoint, else the first one.
fn system_job(places: &Places, bps: &[Breakpoint]) -> Option<RenderJob> {
    let bp = bps.iter().find(|b| b.width >= 1280).or(bps.first())?;
    Some(RenderJob {
        screen: "_system".into(),
        variant: "page".into(),
        rel: places.design(in_design::SYSTEM_PAGE),
        bp: bp.clone(),
        state: None,
        stress: false,
        reflow: false,
        system: true,
    })
}

/// What a run covered: the screens whose every render of a full check (all of `bps`, the states,
/// long lists, enlarged text) is among `results` and worked, and the Design System page. A
/// variant without a file has nothing to render. Nothing is covered when a master changed while
/// components.css was rebuilt (not `masters_kept`): the pages may mix the two.
fn coverage(
    places: &Places,
    manifest: &Value,
    bps: &[Breakpoint],
    has_page: bool,
    masters_kept: bool,
    results: &[(RenderJob, Result<Measure, String>)],
    has_file: impl Fn(&str) -> bool,
) -> (Vec<String>, SystemPage) {
    if !masters_kept {
        return (Vec::new(), SystemPage::Missed);
    }
    let full = LayoutOptions {
        states: true,
        ..LayoutOptions::default()
    };
    let worked = |job: &RenderJob| results.iter().any(|(r, m)| m.is_ok() && r == job);
    let mut screens: Ordered<bool> = Vec::new();
    for job in screen_jobs(places, manifest, bps, &full) {
        if !has_file(&job.rel) {
            continue;
        }
        let ok = worked(&job);
        match screens.iter_mut().find(|(id, _)| *id == job.screen) {
            Some((_, covered)) => *covered &= ok,
            None => screens.push((job.screen, ok)),
        }
    }
    let page = if !has_page {
        SystemPage::None
    } else if system_job(places, bps).is_some_and(|job| worked(&job)) {
        SystemPage::Rendered
    } else {
        SystemPage::Missed
    };
    let covered = screens.into_iter().filter(|(_, covered)| *covered);
    (covered.map(|(id, _)| id).collect(), page)
}

/// Write the composed Design System page to `.dfw/build/design/system/index.html` with its
/// local CSS inlined, like `build_composed` does for screens.
fn build_system_page(root: &Project) -> Result<PathBuf, DfwError> {
    let regex = |source| Regex::new(source).map_err(|err| DfwError::internal(err.to_string()));
    let p = project_paths(root);
    let out_dir = p.build.join(root.design(in_design::SYSTEM));
    let sys_out = out_dir.join("index.html");
    fs::create_dir_all(&out_dir)?;
    let page = render_system_page(root, "../")?;
    let opts = ComposeOptions {
        lib: None,
        design_base: Some("../"),
        prop_values: false,
    };
    let html = compose_html(root, &page, opts)?.html;
    let src_dir = &p.system;
    let href = regex(r#"href=["']([^"']+)["']"#)?;
    let mut failed = None;
    let inlined = regex(r#"(?i)<link\b[^>]*rel=["']stylesheet["'][^>]*>"#)?.replace_all(
        &html,
        |tag: &Captures| {
            let tag = &tag[0];
            let local = href
                .captures(tag)
                .map(|c| c[1].to_string())
                .filter(|h| {
                    !["//", "http://", "https://"]
                        .iter()
                        .any(|p| h.starts_with(p))
                })
                .map(|h| resolve(src_dir.join(h)))
                .filter(|f| f.exists());
            match local.map(|f| js::read_text(&f)) {
                Some(Ok(css)) => format!("<style>{css}</style>"),
                Some(Err(err)) => {
                    failed = Some(err);
                    tag.to_string()
                }
                None => tag.to_string(),
            }
        },
    );
    if let Some(err) = failed {
        return Err(err);
    }
    let base = to_posix(&relative_path(&out_dir, src_dir));
    let with_base = regex(r"(?i)<head([^>]*)>")?.replacen(&inlined, 1, |head: &Captures| {
        format!("<head{}><base href=\"{base}/\">", &head[1])
    });
    crate::core::util::write_atomic_inside(root, &sys_out, with_base.as_bytes())?;
    Ok(sys_out)
}

/// What to check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOptions {
    /// Only these screen ids; `None` is every screen of the design.
    pub screens: Option<Vec<String>>,
    /// Only these breakpoint ids.
    pub bp: Option<Vec<String>>,
    /// Also every state of each screen.
    pub states: bool,
    /// Also with long lists and at 320px with text at 125%.
    pub stress: bool,
    /// Also the generated Design System page.
    pub system: bool,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        LayoutOptions {
            screens: None,
            bp: None,
            states: false,
            stress: true,
            system: true,
        }
    }
}

/// The result of [`layout_check`] (`{ status, detail, findings, renders }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutResult {
    /// No browser to render with: reported, never treated as a pass.
    Unavailable { detail: String },
    Ran {
        findings: Vec<Finding>,
        renders: usize,
        /// What the run covered, for `layout_cache::record_checked`.
        covered: Covered,
    },
}

/// Run the rendered layout check.
pub fn layout_check(root: &Project, opts: &LayoutOptions) -> Result<LayoutResult, DfwError> {
    layout_check_with(root, opts, &LaunchOptions::default())
}

/// [`layout_check`] with launch options for the browser.
pub fn layout_check_with(
    root: &Project,
    opts: &LayoutOptions,
    launch: &LaunchOptions,
) -> Result<LayoutResult, DfwError> {
    if let BrowserStatus::Missing { detail } = browser_status() {
        return Ok(LayoutResult::Unavailable {
            detail: detail.to_string(),
        });
    }
    // The hashes are read before the pages are composed, so an edit made while they render
    // is not recorded as checked; after components.css is rebuilt, which is an input too.
    let (snapshot, masters_kept) = Snapshot::after(root, || build_system(root).map(drop))?;
    let has_page = !load_components(root)?.is_empty();
    let manifest = read_json(&project_paths(root).manifest, Some(json!({})))?;
    let all_bps = manifest_breakpoints(&manifest, &load_config(Some(root))?);
    let mut bps = all_bps.clone();
    if let Some(only) = &opts.bp {
        bps.retain(|b| only.contains(&b.id));
    }
    let mut jobs = screen_jobs(&root.places, &manifest, &bps, opts);
    let mut rels: Vec<String> = Vec::new();
    for job in &jobs {
        if !rels.contains(&job.rel) {
            rels.push(job.rel.clone());
        }
    }
    let mut files: Vec<(String, PathBuf)> = build_composed(root, &rels)?
        .into_iter()
        .map(|built| (built.rel, built.out))
        .collect();
    if opts.system && has_page {
        files.push((
            root.design(in_design::SYSTEM_PAGE).to_string(),
            build_system_page(root)?,
        ));
        // The page is rendered at a breakpoint: without any there is nothing to measure. The message
        // is the recorded one of 0.5.x.
        jobs.push(system_job(&root.places, &bps).ok_or_else(|| {
            DfwError::internal("Cannot read properties of undefined (reading 'id')")
        })?);
    }
    let renderer = open_renderer_with(launch)?;
    let slots: Mutex<Vec<Option<Result<Measure, String>>>> = Mutex::new(vec![None; jobs.len()]);
    let next = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..CONCURRENCY.min(jobs.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(job) = jobs.get(i) else {
                    break;
                };
                let file = files.iter().find(|(rel, _)| *rel == job.rel);
                let measured = measure(&renderer, job, file.map(|(_, out)| out.as_path()));
                lock(&slots)[i] = Some(measured.map_err(|e| e.message().to_string()));
            });
        }
    });
    renderer.close();
    let slots = slots
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let results: Vec<(RenderJob, Result<Measure, String>)> = jobs
        .into_iter()
        .zip(slots)
        // A worker that panicked left its job without a result.
        .map(|(job, slot)| {
            let measured = slot.unwrap_or_else(|| Err("render worker stopped".into()));
            (job, measured)
        })
        .collect();
    let has_file = |rel: &str| snapshot.has_screen_file(&root.places, rel);
    let (screens, page) = coverage(
        &root.places,
        &manifest,
        &all_bps,
        has_page,
        masters_kept,
        &results,
        has_file,
    );
    Ok(LayoutResult::Ran {
        findings: findings_of(&root.places, &results),
        renders: results.len(),
        covered: Covered {
            snapshot,
            screens,
            page,
        },
    })
}

/// Render one job and measure the page.
fn measure(renderer: &Renderer, job: &RenderJob, file: Option<&Path>) -> Result<Measure, DfwError> {
    let page = renderer.page(job.bp.width, job.bp.height, 1.0)?;
    let measured = (|| {
        // A design file that does not exist was not composed.
        let file = file.ok_or_else(|| {
            DfwError::internal("The \"path\" argument must be of type string. Received undefined")
        })?;
        page.goto(&file_url(file), 30_000)?;
        if let Some(state) = job.state() {
            page.evaluate(SET_STATE, Some(&json!(state)))?;
        }
        if job.reflow {
            page.evaluate(ENLARGE_TEXT, None)?;
        }
        fonts_ready(&page, 3000)?;
        at_rest(&page)?;
        page.wait_for_timeout(40);
        let touch = !job.stress && !job.reflow && !job.system && job.bp.width < 1024;
        let arg = json!({ (measure_arg::STRESS): job.stress, (measure_arg::TOUCH): touch });
        let raw = page.evaluate(MEASURE.trim_end(), Some(&arg))?;
        serde_json::from_value(raw).map_err(|e| DfwError::internal(e.to_string()))
    })();
    page.close();
    measured
}

/// `text.slice(0, n)`, by characters.
pub(crate) fn head(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// Keys in the order of first use, like a JavaScript `Map`.
type Ordered<T> = Vec<(String, T)>;

/// The entry of `key` in an [`Ordered`] map, added when it is new.
fn entry<'a, T: Default>(map: &'a mut Ordered<T>, key: &str) -> &'a mut T {
    let at = match map.iter().position(|(k, _)| k == key) {
        Some(at) => at,
        None => {
            map.push((key.to_string(), T::default()));
            map.len() - 1
        }
    };
    &mut map[at].1
}

fn where_of(r: &RenderJob) -> String {
    let target = if r.screen == "_system" {
        "Design System page".to_string()
    } else {
        format!("{}/{}", r.screen, r.variant)
    };
    let at = if r.reflow {
        "320px, text 125%"
    } else {
        &r.bp.id
    };
    let state = r.state().map(|s| format!(" [{s}]")).unwrap_or_default();
    let stress = if r.stress {
        " [stress: long lists]"
    } else {
        ""
    };
    format!("{target} @ {at}{state}{stress}")
}

/// The first spill of each master, with how many other instances of it spill: one finding per
/// master, since a fix in the master fixes them all.
fn spill_by_master(spill: &[Spill]) -> Vec<(&Spill, usize)> {
    let mut out: Vec<(&Spill, usize)> = Vec::new();
    for s in spill {
        match out.iter_mut().find(|(first, _)| first.c == s.c) {
            Some((_, more)) => *more += 1,
            None => out.push((s, 0)),
        }
    }
    out
}

/// ` (and in N more instances of its master)`, or nothing.
fn more_instances(more: usize) -> String {
    match more {
        0 => String::new(),
        n => format!(" (and in {n} more instance(s) of its master)"),
    }
}

/// What the examples of the Design System page say: one that sticks out of its frame, and those
/// that show nothing.
fn of_examples(examples: &[Example]) -> Vec<(Level, &'static str, String)> {
    let n = js::number;
    let mut out = Vec::new();
    for e in examples.iter().filter(|e| e.out > 1.0) {
        let advice = if e.layer {
            "This part is laid over the example: give it a greatest width, width: min(560px, 100%), or open it to the side that has room.".to_string()
        } else {
            format!("Size the component by what holds it: width: 100% or max-width: 100%, no 100vw and no negative margin. Is it a whole screen? Say so on the master, {}, and the page draws it as a scaled screen.", fullscreen_tag(e.variants))
        };
        let part = if e.part.is_empty() {
            String::new()
        } else {
            format!(" (\"{}\")", e.part)
        };
        out.push((Level::Error, rule::EXAMPLE_OVERFLOW, format!("the example \"{}\" of \"{}\" sticks out of its frame by {}px{part}, so a part of it is cut off. {advice}", e.name, e.component, n(e.out))));
    }
    let empty: Vec<String> = examples
        .iter()
        .filter(|e| e.empty)
        .map(|e| format!("\"{}\" of \"{}\"", e.name, e.component))
        .collect();
    if !empty.is_empty() {
        out.push((Level::Warn, rule::EXAMPLE_EMPTY, format!("{} example(s) show nothing: {}. Write each with its content and open (a panel, a dialog), in <dfw-examples> of the master.", empty.len(), empty.join(", "))));
    }
    out
}

/// Apply the thresholds to what each render measured.
// Over 120 lines: the per-render rules, then the two cross-screen comparisons, in the order they
// are reported, each next to its message text.
#[rustfmt::skip]
fn findings_of(places: &Places, results: &[(RenderJob, Result<Measure, String>)]) -> Vec<Finding> {
    let n = js::number;
    let mut findings = Vec::new();
    let layout = |level, rule: &str, file: &str, message: String| Finding { level, rule: rule.to_string(), file: file.to_string(), message, source: "layout" };
    for (r, measured) in results {
        let mut add = |level, rule: &str, message: String| findings.push(layout(level, rule, &r.rel, format!("{}: {message}", where_of(r))));
        let mm = match measured {
            Ok(mm) => mm,
            Err(error) => {
                add(Level::Warn.as_str(), "render", format!("could not render ({})", head(error, 120)));
                continue;
            }
        };
        if r.reflow {
            // Two-dimensional content (data tables, toolbars) is exempt from reflow in WCAG: a SHOULD, not a MUST.
            if mm.h_overflow > 1.0 {
                add(Level::Warn.as_str(), "reflow", format!("page scrolls sideways by {}px. Content should reflow to one column at 320px (WCAG 1.4.10); scroll only inside data tables.", n(mm.h_overflow)));
            }
            for o in mm.overlaps.iter().take(3) {
                add(Level::Warn.as_str(), "reflow", format!("\"{}\" overlaps \"{}\" when text is enlarged.", o.a, o.b));
            }
            for c in mm.clipped.iter().take(3) {
                add(Level::Warn.as_str(), "reflow", format!("text clipped in \"{}\" when text is enlarged (\"{}…\"). Let boxes grow with their text.", c.el, c.text));
            }
            for (o, more) in spill_by_master(&mm.spill).into_iter().take(3) {
                add(Level::Warn.as_str(), "reflow", format!("\"{}\" sticks out of \"{}\" by {}px{} when text is enlarged. Let boxes grow with their text.", o.part, o.el, n(o.px), more_instances(more)));
            }
            continue;
        }
        if mm.h_overflow > 1.0 {
            add(Level::Error.as_str(), "h-overflow", format!("page is {}px wider than the viewport.", n(mm.h_overflow)));
        }
        for o in mm.overlaps.iter().take(5) {
            add(Level::Error.as_str(), "overlap", format!("\"{}\" overlaps \"{}\" ({}px²).", o.a, o.b, n(o.area)));
        }
        for a in mm.anchors.iter().filter(|a| !a.in_view && r.screen != "_system") {
            let grow = if r.stress { " even when lists grow: scroll the list inside its container" } else { "" };
            add(Level::Error.as_str(), "anchor", format!("anchored \"{}\" is not fully visible (top {}, bottom {}, viewport {}). Anchored feedback and primary actions must stay on screen{grow}.", a.name, n(a.top), n(a.bottom), n(mm.vh)));
        }
        for c in mm.clipped.iter().take(3) {
            add(Level::Warn.as_str(), rule::CLIPPED, format!("text clipped in \"{}\" (\"{}…\").", c.el, c.text));
        }
        for (o, more) in spill_by_master(&mm.spill).into_iter().take(3) {
            add(Level::Warn.as_str(), rule::OVERFLOW, format!("\"{}\" sticks out of \"{}\" by {}px{}. Let the parts shrink with the box: minmax(0, 1fr) grid tracks, min-width: 0 on flex and grid items, wrapping text.", o.part, o.el, n(o.px), more_instances(more)));
        }
        for (level, rule, message) in of_examples(&mm.examples) {
            add(level.as_str(), rule, message);
        }
        if !mm.small.is_empty() {
            // `new Map(small.map((x) => [x.el, x]))`: the place of the first, the sizes of the last.
            let mut uniq: Ordered<Small> = Vec::new();
            for x in &mm.small {
                *entry(&mut uniq, &x.el) = x.clone();
            }
            let shown: Vec<String> = uniq.iter().take(5).map(|(_, x)| format!("\"{}\" {}x{}", x.el, n(x.w), n(x.h))).collect();
            let more = if uniq.len() > 5 { ", …" } else { "" };
            add(Level::Warn.as_str(), "touch-target", format!("{} tappable element(s) smaller than 44x44px on a touch screen: {}{more}. Size controls with var(--size-target-touch) (44px); var(--size-target-wcag) (24px) is only the legal floor.", mm.small.len(), shown.join(", ")));
        }
        let short = r.state().is_some_and(|s| SHORT_STATES.contains(&s));
        if !r.stress && !short {
            for v in find_voids(mm, 0.22) {
                match v {
                    Void::Gap { from, height } => add(Level::Warn.as_str(), rule::VOID, format!("empty band of {}px between content blocks (from y={}). Close it, or let the block above fill the space.", n(height), n(from))),
                    Void::Tail { height, fill } if r.screen != "_system" => add(Level::Warn.as_str(), rule::VOID, format!("content ends early: {}px empty at the bottom of the first screen ({}% of the view filled). Fill the height (task layouts) or tighten the layout.", n(height), n(fill))),
                    Void::Tail { .. } => {}
                    Void::Sparse { fill } => add(Level::Warn.as_str(), rule::VOID, format!("only {}% of the first screen holds content.", n(fill))),
                }
            }
        }
    }
    let plain = results.iter().filter_map(|(r, m)| match m {
        Ok(m) if !r.stress && !r.reflow && r.screen != "_system" => Some((r, m)),
        _ => None,
    });
    // Cross-screen consistency: component key -> computed signature -> screens.
    let mut sigs: Ordered<Ordered<Vec<String>>> = Vec::new();
    for (r, m) in plain.clone() {
        for c in &m.components {
            let key = format!("{}/{}/{}@{}", c.c, c.v, c.s, r.bp.id);
            let screens = entry(entry(&mut sigs, &key), &c.sig);
            if !screens.contains(&r.screen) {
                screens.push(r.screen.clone());
            }
        }
    }
    let before_at = |key: &str| key.split('@').next().unwrap_or_default().to_string();
    for (key, by_sig) in sigs.iter().filter(|(_, by_sig)| by_sig.len() > 1) {
        let variants: Vec<String> = by_sig.iter().map(|(sig, screens)| format!("{}: {sig}", screens.join(", "))).collect();
        findings.push(layout(Level::Warn.as_str(), rule::CONSISTENCY, &places.design(in_design::MANIFEST), format!("Component {} renders differently across screens ({}). A screen is overriding the master; fix the master or the screen.", before_at(key), variants.join(" | "))));
    }
    // Variants that only restyle the same structure should be themes (compare at the same breakpoint, default state).
    struct Shape<'a> {
        variant: &'a str,
        sig: String,
        n: usize,
        rel: &'a str,
    }
    let mut structure: Ordered<Vec<Shape>> = Vec::new();
    for (r, m) in plain.filter(|(r, _)| r.state().is_none()) {
        let names: Vec<String> = m.components.iter().map(|c| format!("{}/{}", c.c, c.v)).collect();
        entry(&mut structure, &format!("{}@{}", r.screen, r.bp.id)).push(Shape { variant: &r.variant, sig: names.join("|"), n: names.len(), rel: &r.rel });
    }
    let mut seen_pairs: Vec<String> = Vec::new();
    for (key, shapes) in &structure {
        let screen = before_at(key);
        for (i, a) in shapes.iter().enumerate() {
            for b in &shapes[i + 1..] {
                let pair = format!("{screen}:{}:{}", a.variant, b.variant);
                if a.n < 3 || a.sig != b.sig || a.rel == b.rel || seen_pairs.contains(&pair) {
                    continue;
                }
                seen_pairs.push(pair);
                findings.push(layout(Level::Warn.as_str(), "variant-cosmetic", b.rel, format!("{screen}: variants \"{}\" and \"{}\" have the same component structure ({} components in the same order). A variant should be a different layout or flow; a restyle belongs in a theme ({}/).", a.variant, b.variant, a.n, places.design(in_design::THEMES))));
            }
        }
    }
    findings
}

#[cfg(test)]
#[rustfmt::skip]
mod tests {
    use super::*;
    use crate::core::fixture::{rel, variant_page, COMPOSED_PAGE, SCREEN, SCREEN_PAGE_B};

    /// The breakpoints the jobs render at.
    const DESKTOP: &str = "desktop";
    const MOBILE: &str = "mobile";

    fn job(screen: &str, variant: &str, bp: &str, width: u32) -> RenderJob {
        RenderJob {
            screen: screen.into(),
            variant: variant.into(),
            rel: rel::screen(&variant_page(screen, variant)),
            bp: Breakpoint { id: bp.into(), label: None, width, height: 700 },
            state: None,
            stress: false,
            reflow: false,
            system: false,
        }
    }

    fn measured(value: Value) -> Result<Measure, String> {
        Ok(serde_json::from_value(value).unwrap())
    }

    /// The way out for a whole screen is one that can be written as it stands.
    #[test]
    fn an_example_without_variants_is_told_the_bare_attribute() {
        let told = |variants: bool| {
            let e = Example {
                out: 40.0,
                variants,
                ..Example::default()
            };
            of_examples(&[e]).remove(0).2
        };
        assert!(told(false).contains("the master, <dfw-component fullscreen>, and"));
        assert!(told(true).contains("the master, <dfw-component fullscreen=\"<variant>\">, and"));
    }

    fn lines(results: &[(RenderJob, Result<Measure, String>)]) -> Vec<String> {
        findings_of(&Places::default(), results).iter().map(|f| format!("{} {} {} {}", f.level, f.rule, f.file, f.message)).collect()
    }

    /// The JavaScript that runs in the page is one self-contained function, and the two helpers
    /// are arrow functions passed to `evaluate`.
    #[test]
    fn page_script_is_one_function() {
        assert!(MEASURE.starts_with("function measure(opts) {\n"));
        for arrow in [SET_STATE, ENLARGE_TEXT] {
            assert!(arrow.contains("=>"), "{arrow}");
        }
    }

    /// layout: void detection on measured blocks
    #[test]
    fn layout_void_detection_on_measured_blocks() {
        let base = |blocks: Value| -> Measure {
            serde_json::from_value(json!({ "vw": 1366, "vh": 768, "content": { "x": 0, "w": 1366, "top": 56, "docH": 768 }, "blocks": blocks })).unwrap()
        };
        // Content ends at y=300 on a 768px screen: a tail void.
        let tail = find_voids(&base(json!([{ "x": 100, "y": 80, "w": 900, "h": 220 }])), 0.22);
        assert!(matches!(tail[0], Void::Tail { .. }), "{tail:?}");
        // Two blocks with a 400px empty band between them.
        let gap = find_voids(&base(json!([{ "x": 100, "y": 80, "w": 900, "h": 200 }, { "x": 100, "y": 700, "w": 900, "h": 500 }])), 0.22);
        assert!(gap.iter().any(|v| matches!(v, Void::Gap { height, .. } if *height >= 400.0)), "{gap:?}");
        // A filled screen: no voids.
        assert_eq!(find_voids(&base(json!([{ "x": 0, "y": 56, "w": 1366, "h": 712 }])), 0.22), []);
    }

    /// A sticky-footer layout: the footer (outside `main`) is the frame, and the space above it
    /// is the layout's, not a void; on a task page it still is one.
    #[test]
    fn the_space_above_a_sticky_footer_is_no_void_outside_a_task_page() {
        let page = |task: bool| -> Measure {
            serde_json::from_value(json!({ "vw": 1366, "vh": 768, "content": { "x": 0, "w": 1366, "top": 56, "docH": 768, "task": task }, "blocks": [
                { "x": 100, "y": 80, "w": 1100, "h": 200 },
                { "x": 0, "y": 700, "w": 1366, "h": 68, "outside": true },
            ] })).unwrap()
        };
        assert_eq!(find_voids(&page(false), 0.22), []);
        let task = find_voids(&page(true), 0.22);
        assert!(task.iter().any(|v| matches!(v, Void::Gap { height, .. } if *height >= 400.0)), "{task:?}");
        // Without a footer, content that ends early is still a void.
        let mut bare = page(false);
        bare.blocks.pop();
        assert!(matches!(find_voids(&bare, 0.22)[..], [Void::Tail { .. }]));
    }

    /// The loading, empty and error states are short by nature: no void; another state is
    /// measured. A part that sticks out of its box is one finding per master.
    #[test]
    fn short_states_have_no_voids_and_spills_are_one_finding_per_master() {
        /// The master two instances of which spill, and the part that does.
        const CARD: &str = "card";
        const CARD_IMG: &str = "div.card__img";
        let short = json!({ "vw": 1366, "vh": 768, "content": { "x": 0, "w": 1366, "top": 56 }, "blocks": [{ "x": 100, "y": 80, "w": 900, "h": 100 }],
            "spill": [
                { "el": "c1", "c": CARD, "part": CARD_IMG, "px": 4 },
                { "el": "c2", "c": CARD, "part": CARD_IMG, "px": 4 },
                { "el": "b1", "c": "banner", "part": "span.banner__cta", "px": 12 },
            ] });
        let in_state = |state: &str| {
            let mut j = job("s", "a", DESKTOP, 1366);
            j.state = Some(state.into());
            (j, measured(short.clone()))
        };
        let results: Vec<_> = SHORT_STATES.iter().map(|s| in_state(s)).chain([in_state("offline")]).collect();
        let found = lines(&results);
        let f = &rel::screen(COMPOSED_PAGE);
        let rules: Vec<&str> = found.iter().map(|l| l.split(' ').nth(1).unwrap()).collect();
        assert_eq!(rules, [rule::OVERFLOW, rule::OVERFLOW].repeat(3).into_iter().chain([rule::OVERFLOW, rule::OVERFLOW, rule::VOID]).collect::<Vec<_>>(), "{found:#?}");
        assert_eq!(found[0], format!("warn overflow {f} s/a @ desktop [loading]: \"div.card__img\" sticks out of \"c1\" by 4px (and in 1 more instance(s) of its master). Let the parts shrink with the box: minmax(0, 1fr) grid tracks, min-width: 0 on flex and grid items, wrapping text."));
        assert!(found[1].ends_with("\"span.banner__cta\" sticks out of \"b1\" by 12px. Let the parts shrink with the box: minmax(0, 1fr) grid tracks, min-width: 0 on flex and grid items, wrapping text."), "{}", found[1]);
    }

    #[test]
    fn voids_without_content_or_blocks_are_none() {
        assert_eq!(find_voids(&Measure::default(), 0.22), []);
        let no_blocks = Measure { content: Some(Content::default()), ..Measure::default() };
        assert_eq!(find_voids(&no_blocks, 0.22), []);
    }

    #[test]
    fn jobs_cover_variants_breakpoints_states_stress_and_reflow() {
        let manifest = json!({ "states": ["empty"], "screens": [
            { "id": "a", "states": ["error", "loading"], "variants": [{ "id": "v1", "file": "screens/a/v1.html" }] },
            { "id": "b", "variants": [{ "id": "v1", "file": "screens/b/v1.html" }, { "id": "v2", "file": "screens/b/v2.html" }] },
        ] });
        let bps = [job("", "", DESKTOP, 1280).bp, job("", "", MOBILE, 390).bp];
        // The plain renders of the first variants.
        const A_DESKTOP: &str = "a/v1@desktop";
        const A_MOBILE: &str = "a/v1@mobile";
        const B_DESKTOP: &str = "b/v1@desktop";
        let name = |j: &RenderJob| {
            let mode = if j.reflow { " reflow" } else if j.stress { " stress" } else { "" };
            format!("{}/{}@{}{}{mode}", j.screen, j.variant, j.bp.id, j.state.as_ref().map(|s| format!("[{s}]")).unwrap_or_default())
        };
        let names = |opts: &LayoutOptions| screen_jobs(&Places::default(), &manifest, &bps, opts).iter().map(name).collect::<Vec<_>>();
        let only_a = LayoutOptions { screens: Some(vec!["a".into()]), states: true, ..LayoutOptions::default() };
        assert_eq!(names(&only_a), [
            "a/v1@reflow reflow", A_DESKTOP, "a/v1@desktop stress", "a/v1@desktop[error]", "a/v1@desktop[loading]",
            A_MOBILE, "a/v1@mobile stress", "a/v1@mobile[error]", "a/v1@mobile[loading]",
        ]);
        let plain = LayoutOptions { stress: false, ..LayoutOptions::default() };
        assert_eq!(names(&plain), [A_DESKTOP, A_MOBILE, B_DESKTOP, "b/v1@mobile", "b/v2@desktop", "b/v2@mobile"]);
        let b_states = LayoutOptions { screens: Some(vec!["b".into()]), states: true, stress: false, ..LayoutOptions::default() };
        assert_eq!(names(&b_states)[..2], [B_DESKTOP, "b/v1@desktop[empty]"]);
        let none = LayoutOptions { screens: Some(vec![]), ..LayoutOptions::default() };
        assert_eq!(names(&none), Vec::<String>::new());
        assert_eq!(screen_jobs(&Places::default(), &manifest, &bps, &plain)[0].rel, rel::screen(&variant_page("a", "v1")));
    }

    /// A screen is covered by a run that rendered all a full check renders of it, and only then.
    #[test]
    fn a_screen_is_covered_by_every_render_of_a_full_check() {
        /// `plain` has no state of its own and the design declares none.
        const PLAIN: &str = "plain";
        const STATEFUL: &str = "stateful";
        let manifest = json!({ "screens": [
            { "id": PLAIN, "variants": [{ "id": "a", "file": "screens/plain/a.html" }, { "id": "b", "file": "screens/plain/b.html" }] },
            { "id": STATEFUL, "states": ["empty"], "variants": [{ "id": "a", "file": "screens/stateful/a.html" }] },
        ] });
        let bps = [job("", "", MOBILE, 390).bp, job("", "", DESKTOP, 1280).bp];
        let missing = rel::screen(&variant_page(PLAIN, "b"));
        // The jobs of a run; those `fails` picks did not render.
        let run = |opts: &LayoutOptions, fails: &dyn Fn(&RenderJob) -> bool| {
            let mut bps = bps.to_vec();
            if let Some(only) = &opts.bp {
                bps.retain(|b| only.contains(&b.id));
            }
            let mut jobs = screen_jobs(&Places::default(), &manifest, &bps, opts);
            jobs.extend(system_job(&Places::default(), &bps).filter(|_| opts.system));
            jobs.into_iter().map(|j| {
                let failed = j.rel == missing || fails(&j);
                (j, if failed { Err("no".into()) } else { Ok(Measure::default()) })
            }).collect::<Vec<_>>()
        };
        let covered = |opts: &LayoutOptions, fails: &dyn Fn(&RenderJob) -> bool| {
            coverage(&Places::default(), &manifest, &bps, true, true, &run(opts, fails), |rel| rel != missing)
        };
        let all_work = |_: &RenderJob| false;
        let ids = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let full = LayoutOptions { states: true, ..LayoutOptions::default() };
        let bp = |ids: &[&str]| Some(ids.iter().map(|s| s.to_string()).collect());
        assert_eq!(covered(&full, &all_work), (ids(&[PLAIN, STATEFUL]), SystemPage::Rendered), "a missing file holds nothing back");
        assert_eq!(covered(&LayoutOptions::default(), &all_work).0, ids(&[PLAIN]), "no --states");
        assert_eq!(covered(&LayoutOptions { bp: bp(&[MOBILE]), ..full.clone() }, &all_work), (ids(&[]), SystemPage::Missed), "--bp mobile");
        assert_eq!(covered(&LayoutOptions { bp: bp(&[DESKTOP]), ..full.clone() }, &all_work), (ids(&[]), SystemPage::Rendered), "--bp desktop: the page's own breakpoint");
        assert_eq!(covered(&LayoutOptions { bp: bp(&[MOBILE, DESKTOP]), ..full.clone() }, &all_work).0, ids(&[PLAIN, STATEFUL]), "--bp with every breakpoint");
        assert_eq!(covered(&LayoutOptions { stress: false, ..full.clone() }, &all_work).0, ids(&[]), "--no-stress");
        assert_eq!(covered(&LayoutOptions { system: false, ..full.clone() }, &all_work).1, SystemPage::Missed, "--no-system");
        assert_eq!(covered(&LayoutOptions { screens: Some(ids(&[STATEFUL])), ..full.clone() }, &all_work).0, ids(&[STATEFUL]), "--screen");
        assert_eq!(covered(&LayoutOptions { screens: Some(ids(&["nope"])), ..full.clone() }, &all_work).0, ids(&[]), "--screen nope");
        let one_state = |j: &RenderJob| j.state().is_some() && j.bp.id == MOBILE;
        assert_eq!(covered(&full, &one_state).0, ids(&[PLAIN]), "one render failed");
        assert_eq!(covered(&full, &|j| j.system).1, SystemPage::Missed, "the page failed");
        assert_eq!(coverage(&Places::default(), &manifest, &bps, false, true, &run(&full, &all_work), |_| true).1, SystemPage::None, "no component");
        assert_eq!(coverage(&Places::default(), &manifest, &bps, true, false, &run(&full, &all_work), |_| true), (ids(&[]), SystemPage::Missed), "a master changed meanwhile");
    }

    #[test]
    fn findings_per_render_carry_the_messages_of_layout_mjs() {
        /// A tap target found twice, at two sizes.
        const TINY: &str = "tiny";
        let m = json!({ "vw": 390, "vh": 700, "hOverflow": 24, "blocks": [], "content": null,
            "overlaps": [{ "a": "title", "b": "badge", "area": 1200 }],
            "clipped": [{ "el": "card", "text": "Long text" }],
            "anchors": [{ "name": "save", "top": 720, "bottom": 764, "left": 0, "right": 90, "inView": false }, { "name": "ok", "top": 1, "bottom": 2, "inView": true }],
            "small": [{ "el": TINY, "w": 120, "h": 30 }, { "el": "x", "w": 20, "h": 20 }, { "el": TINY, "w": 121, "h": 31 }],
            "components": [] });
        let anchors = &m["anchors"];
        let mut stressed = job("s", "a", MOBILE, 390);
        stressed.stress = true;
        let mut state = job("s", "a", MOBILE, 390);
        state.state = Some("empty".into());
        let mut reflow = job("s", "a", "reflow", 320);
        reflow.reflow = true;
        let mut system = job("_system", "page", DESKTOP, 1280);
        system.system = true;
        let results = vec![
            (job("s", "a", MOBILE, 390), measured(m.clone())),
            (stressed, measured(json!({ "vh": 700, "anchors": anchors }))),
            (state, Err("x".repeat(130))),
            (reflow, measured(m.clone())),
            (system, measured(json!({ "vh": 900, "anchors": anchors, "content": { "x": 0, "w": 1280, "top": 0 }, "blocks": [{ "x": 0, "y": 0, "w": 1280, "h": 300 }] }))),
        ];
        let f = &rel::screen(COMPOSED_PAGE);
        assert_eq!(lines(&results), [
            format!("error h-overflow {f} s/a @ mobile: page is 24px wider than the viewport."),
            format!("error overlap {f} s/a @ mobile: \"title\" overlaps \"badge\" (1200px²)."),
            format!("error anchor {f} s/a @ mobile: anchored \"save\" is not fully visible (top 720, bottom 764, viewport 700). Anchored feedback and primary actions must stay on screen."),
            format!("warn clipped {f} s/a @ mobile: text clipped in \"card\" (\"Long text…\")."),
            format!("warn touch-target {f} s/a @ mobile: 3 tappable element(s) smaller than 44x44px on a touch screen: \"tiny\" 121x31, \"x\" 20x20. Size controls with var(--size-target-touch) (44px); var(--size-target-wcag) (24px) is only the legal floor."),
            format!("error anchor {f} s/a @ mobile [stress: long lists]: anchored \"save\" is not fully visible (top 720, bottom 764, viewport 700). Anchored feedback and primary actions must stay on screen even when lists grow: scroll the list inside its container."),
            format!("warn render {f} s/a @ mobile [empty]: could not render ({})", "x".repeat(120)),
            format!("warn reflow {f} s/a @ 320px, text 125%: page scrolls sideways by 24px. Content should reflow to one column at 320px (WCAG 1.4.10); scroll only inside data tables."),
            format!("warn reflow {f} s/a @ 320px, text 125%: \"title\" overlaps \"badge\" when text is enlarged."),
            format!("warn reflow {f} s/a @ 320px, text 125%: text clipped in \"card\" when text is enlarged (\"Long text…\"). Let boxes grow with their text."),
        ]);
    }

    #[test]
    fn findings_across_screens_consistency_and_cosmetic_variants() {
        /// The signature of the components that render the same everywhere.
        const SAME: &str = "sig";
        /// The second screen, and the button padding of each screen.
        const LIST: &str = "list";
        const HOME_PAD: &str = "8px";
        const LIST_PAD: &str = "12px";
        let comps = |pad: &str| json!({ "vh": 700, "components": [
            { "c": "button", "v": "primary", "s": "", "sig": format!("14px 600 normal {pad} 16px 6px") },
            { "c": "card", "v": "", "s": "", "sig": SAME },
            { "c": "stat", "v": "", "s": "", "sig": SAME },
        ] });
        let results = vec![
            (job(SCREEN, "a", DESKTOP, 1280), measured(comps(HOME_PAD))),
            (job(SCREEN, "b", DESKTOP, 1280), measured(comps(HOME_PAD))),
            (job(LIST, "a", DESKTOP, 1280), measured(comps(LIST_PAD))),
            (job(LIST, "a", MOBILE, 390), measured(comps(LIST_PAD))),
        ];
        assert_eq!(lines(&results), [
            format!("warn consistency {} Component button/primary/ renders differently across screens (home: 14px 600 normal 8px 16px 6px | list: 14px 600 normal 12px 16px 6px). A screen is overriding the master; fix the master or the screen.", rel::MANIFEST),
            format!("warn variant-cosmetic {} home: variants \"a\" and \"b\" have the same component structure (3 components in the same order). A variant should be a different layout or flow; a restyle belongs in a theme ({}/).", rel::screen(SCREEN_PAGE_B), rel::THEMES),
        ]);
        assert_eq!(
            crate::core::util::to_json_compact(&findings_of(&Places::default(), &results)[1].to_json()).split("\"message\"").next().unwrap(),
            format!("{{\"level\":\"warn\",\"rule\":\"variant-cosmetic\",\"file\":\"{}\",\"line\":1,", rel::screen(SCREEN_PAGE_B))
        );
    }

}
