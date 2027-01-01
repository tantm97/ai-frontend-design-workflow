//! Workflow commands: init, status, mode, phase, approve, reopen, pause, resume, decide,
//! decisions, config, lang, verify-snapshot, migrate.
//! Every branch runs here; `approve DS` and `approve G2` run their gate's checks first (G2 with
//! the rendered accessibility check).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::over_mcp::refuse_while_locked;
use super::word::{command, sub};
use super::{flag_key, of_screens, tracking, typed_flags, Ctx, Handler};
use crate::browser::a11y::{a11y_check, A11yOptions};
use crate::core::config::{
    check_config_value, get_config_value, key as config_key, load_config, project_canvas,
    project_config_reads, set_config_value, value_for, Canvas, Scope,
};
use crate::core::error::exit;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::result as check;
use crate::core::level::{self, finding as finding_key, Level};
use crate::core::paths::{
    doc, file, in_design, machine_files, project_paths, rel, Places, Project, ProjectPaths,
};
use crate::core::process::{is_alive, Pid};
use crate::core::project;
use crate::core::state::{catching_up, recorded_places, screen_names};
use crate::core::util::{
    now_iso, out, parse_value, read_json, to_json_compact, to_json_pretty, write_atomic_inside,
    write_json_inside, Args,
};
use crate::design::compose::{build_system, load_components};
use crate::design::dsaudit::audit_design_system;
use crate::design::ideas::undecided;
use crate::design::inventory::DS_GATE_RULES;
use crate::design::manifest::key as manifest_key;
use crate::design::screen_files::{Design, Opening};
use crate::design::tokens::{build_tokens, dir_names, option};
use crate::review::comments::{add_comment, all_comments};
use crate::review::inbox::{is_listening, WAIT_COMMAND};
use crate::review::status::{self, field as comment, Status};
use crate::tools::check::{format_report, run_checks, CheckOptions};
use crate::tools::handoff::{handoff_state, Handoff};
use crate::tools::prune::{deleted_so_far, forget_deleted, not_chosen, NotChosen};
use crate::tools::requirements::{self, Document};
use crate::tools::tracking::{overview, overview_of, standing, Overview, Row};
use crate::workflow::approved_tree::{approved_tree, ApprovedTree};
use crate::workflow::changelog::caught_up as caught_up_line;
use crate::workflow::committed::{commit_reminder, listed, History};
use crate::workflow::decisions::{
    decide, format_decisions, read_decisions, record_change, record_override, topic, Accepted,
    Change, Override, Place, MAX_FINDINGS,
};
use crate::workflow::freeze::{
    approve_design, drafted, refuse_outside_changes, reopen_approved, require_git_takes_design,
    Frozen,
};
use crate::workflow::gate_command::{accepts_loss, catch_up_fault, prunes};
use crate::workflow::gates::message as gate_message;
use crate::workflow::lang::{language_status, set_language};
use crate::workflow::lock::{approved_differences, check_snapshot_name, short_hash};
use crate::workflow::names::word_kind;
use crate::workflow::old_copies::advice;
use crate::workflow::places;
use crate::workflow::server::field as record;
use crate::workflow::stack::{detect_stack, framework_name};
use crate::workflow::state::{
    approve_gate, approved_versions, arg_raw, arg_truthy, current_approval, design_lock, field,
    g4_can_be_approved, gate, gate_title, gate_words, load_gate_state, load_state, mode_name,
    new_state, push_history, refuse_removed, require_checked_state, require_state, save_state,
    set_field, set_mode, set_phase, status_below, summarize, OpenPart, MODES, PHASES,
};

/// The commands of this group.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![
        (command::INIT, init as Handler),
        (command::STATUS, status as Handler),
        (command::MODE, mode as Handler),
        (command::PHASE, phase as Handler),
        (command::APPROVE, approve as Handler),
        (command::REOPEN, reopen as Handler),
        (command::PAUSE, pause_resume as Handler),
        (command::RESUME, pause_resume as Handler),
        (command::DECIDE, decide_cmd as Handler),
        (command::DECISIONS, decisions as Handler),
        (command::CONFIG, config as Handler),
        (command::LANG, lang as Handler),
        (command::VERIFY_SNAPSHOT, verify_snapshot_cmd as Handler),
        (command::MIGRATE, migrate as Handler),
    ]
}

fn print_json(value: &Value) -> Result<i32, DfwError> {
    out(&to_json_pretty(value));
    Ok(0)
}

/// The document `--from` names, as the config records it.
fn requirements_named(ctx: &Ctx, root: &Path) -> Result<Option<String>, DfwError> {
    let Some(file) = ctx.args.text(flag_key::FROM) else {
        return Ok(None);
    };
    let typed = typed_flags(&ctx.argv);
    if typed.iter().filter(|flag| **flag == flag_key::FROM).count() > 1 {
        return Err(DfwError::new(
            "--from is given twice. Give it one document; it can link to the others.",
        ));
    }
    let file = requirements::recorded(root, Path::new(file))?;
    let (key, value) = (config_key::REQUIREMENTS_FILE, file.as_str().into());
    check_config_value(Scope::Project, root, key, value)?;
    Ok(Some(file))
}

/// What a new `PRODUCT.md` or `DESIGN.md` says, with the document of requirements the project
/// starts from.
fn first_text(places: &Places, name: &str, requirements: Option<&str>) -> Result<String, DfwError> {
    match requirements {
        Some(file) if name == doc::PRODUCT => requirements::product_page(places, file),
        Some(file) => {
            requirements::design_page(places, &crate::assets::template_text(places, name)?, file)
        }
        None => crate::assets::template_text(places, name),
    }
}

fn init(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let p = project_paths(&root);
    if p.state.exists() {
        return Err(DfwError::new(format!(
            "dfw is already initialized here ({}). Use \"dfw status\".",
            p.state.display()
        )));
    }
    // The root can be a git repository above the folder that has the link.
    if let Some(folder) = ctx.linked() {
        return Err(DfwError::new(format!(
            "{} names the design project of this folder, so no other one starts here. Work there with --root, or delete the file first.",
            folder.join(rel::LINK).display()
        )));
    }
    let mode =
        arg_truthy(a, "mode").map_or(mode_name::DESIGN.to_string(), |m| js::to_string(Some(&m)));
    let product = arg_truthy(a, "product").unwrap_or_else(|| "".into());
    // Checked before anything is written: a refused canvas leaves no half-made project.
    let canvas = match a.text("canvas") {
        None => None,
        Some(name) => Some(Canvas::parse(name).ok_or_else(|| {
            DfwError::new(format!(
                "Unknown review canvas \"{name}\". Use --canvas {} (the default) or --canvas {}.",
                Canvas::Studio.name(),
                Canvas::Penpot.name()
            ))
        })?),
    };
    let requirements = requirements_named(ctx, &root)?;
    let mut state = new_state(&mode, product)?;
    let mode = js::to_string(state.get(field::MODE));
    save_state(&root, &mut state)?;
    fs::create_dir_all(&p.reviews)?;
    if !p.config.exists() {
        write_json_inside(&root, &p.config, &json!({ (config_key::SCHEMA): 1 }))?;
    }
    if let Some(canvas) = canvas {
        set_config_value(
            Scope::Project,
            &root,
            config_key::REVIEW_CANVAS,
            canvas.name().into(),
        )?;
    }
    if let Some(file) = &requirements {
        set_config_value(
            Scope::Project,
            &root,
            config_key::REQUIREMENTS_FILE,
            file.as_str().into(),
        )?;
    }
    if !p.decisions.exists() {
        write_atomic_inside(&root, &p.decisions, "")?;
    }
    let ignored = p.dfw.join(file::GITIGNORE);
    if !ignored.exists() {
        write_atomic_inside(&root, &ignored, machine_files())?;
    }
    let mut created = Vec::new();
    for name in doc::ALL {
        let to = root.doc_path(name);
        if !to.exists() {
            let text = first_text(&root.places, name, requirements.as_deref())?;
            write_atomic_inside(&root, &to, text)?;
            created.push(root.places.doc(name));
        }
    }
    if !p.design.exists() {
        crate::assets::copy_templates(&root, "design", &p.design)?;
        let mut m = read_json(&p.manifest, None)?;
        let product = js::truthy_value(state.get(field::PRODUCT))
            .cloned()
            .unwrap_or_else(|| {
                Value::String(
                    root.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )
            });
        if let Value::Object(map) = &mut m {
            map.insert(manifest_key::PRODUCT.into(), product);
        }
        write_json_inside(&root, &p.manifest, &m)?;
        created.push(format!("{}/", root.places.folder()));
        // `try { buildTokens(root) } catch {}`: a starter that does not build is not an error here.
        let _ = build_tokens(&root);
    }
    let created = if created.is_empty() {
        String::new()
    } else {
        format!("Created: {}\n", created.join(", "))
    };
    let canvas = canvas.map_or(String::new(), |c| format!("\n{CANVAS_LINE}{}", c.name()));
    let requirements = match requirements::document(&root, &mut |_| ()) {
        Some(document) if requirements.is_some() => format!("\n{}", requirements_line(&document)),
        _ => String::new(),
    };
    let product = root.places.doc(doc::PRODUCT);
    let stays = if requirements.is_empty() || created.contains(&product) {
        String::new()
    } else {
        format!("\n{product} was there and stays as it is: name the document in it.")
    };
    ctx.say(&format!(
        "Initialized dfw ({mode}) in {}\n{created}{}{canvas}{requirements}{stays}",
        root.display(),
        summarize(Some(&state))?
    ));
    Ok(0)
}

/// The review canvas, and the screens whose ideas wait for the user there. A design.json that is
/// not JSON is `dfw lint`'s finding.
fn canvas_lines(root: &Project, canvas: &str) -> Vec<String> {
    let manifest = read_json(&project_paths(root).manifest, Some(Value::Null));
    let mut lines = vec![format!("{CANVAS_LINE}{canvas}")];
    lines.extend(undecided(&manifest.unwrap_or_default()));
    lines
}

/// The start of the line of `dfw init` and `dfw status` that names the review canvas.
const CANVAS_LINE: &str = "canvas: ";

/// The version of what `dfw status --json` prints (`core/schemas/status.schema.json`): another
/// number when a key of the contract is renamed, removed or means something else.
const STATUS_SCHEMA: u64 = 1;

/// The keys of `dfw status --json`; those of [`contract`] that the state has too are in `field`.
mod status_key {
    /// The text of `next:`.
    pub const NEXT: &str = "next";
    pub const ROOT: &str = "root";
    pub const STATE: &str = "state";
    /// The current approved design, `null` while the latest version is a draft.
    pub const APPROVED: &str = "approved";
    /// `{ active, answered, fixed, resolved }`: how many review comments are in each group.
    pub const COMMENTS: &str = "comments";
    pub const ACTIVE: &str = "active";
    pub const ANSWERED: &str = "answered";
    pub const FIXED: &str = "fixed";
    pub const RESOLVED: &str = "resolved";
    /// The running Studio's record, `null` when it does not run.
    pub const STUDIO: &str = "studio";
    pub const STACK: &str = "stack";
    /// Where the user reviews: `studio` or `penpot` (`review.canvas`).
    pub const CANVAS: &str = "canvas";
    /// With `--screens`: the screens and where their implementation stands.
    pub const SCREENS: &str = "screens";
    /// With `--screens`: the tracked screens the design does not have.
    pub const NOT_IN_DESIGN: &str = "screensNotInDesign";
    /// With `--app`: the app the screens are of.
    pub const APP: &str = "app";
    /// With `--app`: the screens on no page that names an app.
    pub const WITHOUT_APP: &str = "screensWithoutApp";
    /// `{ design, docs }`, only when one of them is not the default.
    pub const PATHS: &str = "paths";
    /// With `requirements.file` in the config: `{ file, found }`.
    pub const REQUIREMENTS: &str = "requirements";
    pub const FILE: &str = "file";
    pub const FOUND: &str = "found";
}

/// What `next:` says in the discovery of a project that starts from a document of requirements.
fn discovery_from(places: &Places, state: &Value, document: &Document) -> Option<String> {
    let phase = state.get(field::PHASE).and_then(Value::as_str);
    // Quoted: a name is data, also one that reads like a sentence.
    let file = format!("{:?}", document.file);
    if phase != Some("discovery") {
        return None;
    }
    Some(if document.found {
        let read = if document.outside {
            format!("{file} is outside the project: read it when the user named it, else ask first; then")
        } else {
            format!("read {file},")
        };
        let (product, design) = (places.doc(doc::PRODUCT), places.doc(doc::DESIGN));
        format!("{read} ask the user for what it does not say and finish discovery ({product} says where to find what, {design} has the rest), then \"dfw phase direction\"")
    } else {
        format!(
            "ask the user where {file} is now, then \"dfw config set {} <file>\"",
            config_key::REQUIREMENTS_FILE
        )
    })
}

/// The line of `dfw status` about the running Studio, `null` when it does not run.
fn studio_line(studio: &Value) -> String {
    let at = match studio {
        Value::Null => "not running".to_string(),
        _ => js::to_string(studio.get(record::URL)),
    };
    format!("studio: {at}")
}

/// The line of `dfw status` about the document.
fn requirements_line(document: &Document) -> String {
    let file = &document.file;
    let note = match (document.found, document.outside) {
        (false, _) => " (not found)",
        (true, true) => " (outside the project)",
        (true, false) => "",
    };
    format!("requirements: {file}{note}")
}

/// The keys of `dfw status --json` other tools may build on, from the state, whether the version
/// in work is approved and the text of `next:`. A value dfw does not write is `null`: the state is
/// a file people edit and merge.
fn contract(state: Option<&Value>, approved: bool, next: Option<String>) -> Map<String, Value> {
    let known = |value: Option<&Value>, words: &[&str]| {
        value
            .and_then(Value::as_str)
            .filter(|word| words.contains(word))
            .map(str::to_string)
    };
    let of_state = |key: &str| state.and_then(|s| s.get(key));
    let modes = MODES.map(|m| m.name);
    let design = of_state(field::DESIGN).filter(|d| d.is_object());
    let design = design.zip(state).map(|(design, state)| {
        let last = approved_versions(state).and_then(Value::as_array);
        let last = last.and_then(|all| all.last()?.get(field::VERSION)?.as_str());
        let version = design.get(field::VERSION).and_then(Value::as_u64);
        let open = OpenPart::of(state).map_or(Vec::new(), |open| open.screens);
        let mut design = json!({
            (field::VERSION): version.filter(|v| *v > 0),
            (field::STATUS): known(design.get(field::STATUS), &["draft", "approved"]),
            (field::LOCKED): design_lock(state).is_some(),
            (field::APPROVED): last.filter(|v| check_snapshot_name(v).is_ok()),
            (field::OPEN): open,
        });
        // Only then: every other output stays as it was.
        let follow = catching_up(state);
        if !follow.is_empty() {
            design[field::CATCH_UP] = json!(follow);
        }
        design
    });
    let gates: Map<String, Value> = gate_words(state, approved)
        .into_iter()
        .map(|(gate, word)| (gate.to_string(), word.into()))
        .collect();
    let keys = [
        (field::SCHEMA, json!(STATUS_SCHEMA)),
        (field::PHASE, json!(known(of_state(field::PHASE), &PHASES))),
        (field::MODE, json!(known(of_state(field::MODE), &modes))),
        // Only `false` pauses, for the hooks too.
        (
            field::ACTIVE,
            json!(state.map(|s| s.get(field::ACTIVE) != Some(&Value::Bool(false)))),
        ),
        (field::GATES, Value::Object(gates)),
        (field::DESIGN, json!(design)),
        (status_key::NEXT, json!(next)),
    ];
    keys.map(|(key, value)| (key.to_string(), value))
        .into_iter()
        .collect()
}

/// The record of the running Studio, `null` when its process is gone.
fn live_studio(p: &ProjectPaths) -> Result<Value, DfwError> {
    let studio = read_json(&p.studio, Some(Value::Null))?;
    let lives = js::truthy(&studio) && Pid::of(studio.get(record::PID)).is_some_and(is_alive);
    Ok(if lives { studio } else { Value::Null })
}

/// The keys `--screens` and `--app` add.
fn add_screens(all: &mut Map<String, Value>, screens: &Overview) {
    let rows = screens.rows.iter().map(Row::to_json).collect();
    all.insert(status_key::SCREENS.into(), Value::Array(rows));
    let unknown = json!(screens.unknown);
    all.insert(status_key::NOT_IN_DESIGN.into(), unknown);
    if let Some(app) = &screens.app {
        all.insert(status_key::APP.into(), json!(app.name));
        all.insert(status_key::WITHOUT_APP.into(), json!(app.without));
    }
}

/// The keys of a project with other places than the default, or with a document of requirements.
fn add_own_settings(all: &mut Map<String, Value>, places: &Places, document: Option<&Document>) {
    if let Some(paths) = recorded_places(places) {
        all.insert(status_key::PATHS.into(), paths);
    }
    if let Some(Document { file, found, .. }) = document {
        let document = json!({ (status_key::FILE): file, (status_key::FOUND): found });
        all.insert(status_key::REQUIREMENTS.into(), document);
    }
}

/// Where the project has its design, when that is not the default, and what is wrong with it.
fn places_lines(places: &Places, trouble: Option<&DfwError>) -> Vec<String> {
    let named = (!places.is_default()).then(|| {
        format!(
            "places: design in {}, {} in {}",
            places.folder(),
            doc::ALL.join(" and "),
            places.docs_folder()
        )
    });
    let trouble = trouble.map(|why| format!("places: {}", why.message()));
    named.into_iter().chain(trouble).collect()
}

/// The project, and what is wrong with its places. A config file that cannot be read says nothing
/// about them; the commands that need it name it.
fn whatever_places(root: PathBuf) -> (Project, Option<DfwError>) {
    let (root, trouble) = project::whatever(root);
    let trouble = trouble.filter(|_| project_config_reads(&root));
    (root, trouble)
}

/// The review comments by whose turn it is.
struct Counts {
    /// They wait for the agent.
    active: usize,
    /// The agent answered: they wait for the user's word.
    answered: usize,
    /// They wait for the user's look.
    fixed: usize,
    resolved: usize,
}

impl Counts {
    fn of(comments: &[Value]) -> Counts {
        let count = |wanted: &dyn Fn(&Value) -> bool| comments.iter().filter(|c| wanted(c)).count();
        let of = |wanted: Status| count(&|c| status::of(c) == Some(wanted));
        Counts {
            active: count(&status::waits_for_agent),
            answered: count(&status::is_answered),
            fixed: of(Status::Fixed),
            resolved: of(Status::Resolved),
        }
    }
}

fn status(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let (root, trouble) = whatever_places(ctx.design_root()?);
    let p = project_paths(&root);
    let state = load_state(&root)?;
    let as_json = a.truthy("json");
    let screens = if of_screens(a) {
        tracking::check_flags(ctx, &[flag_key::SCREENS, flag_key::JSON])?;
        Some(overview_of(&root, tracking::app_name(ctx)?)?)
    } else {
        None
    };
    let comments = state.as_ref().map(|_| all_comments(&root)).transpose()?;
    let counts = Counts::of(&comments.unwrap_or_default());
    let Counts {
        active,
        answered,
        fixed,
        resolved,
    } = counts;
    let studio = live_studio(&p)?;
    let stack = read_json(&p.stack, Some(Value::Null))?;
    let approved = match &state {
        Some(s) => current_approval(s)?,
        None => None,
    };
    let canvas = project_canvas(&root, &mut |m| eprintln!("{m}"));
    let document = requirements::document(&root, &mut |m| eprintln!("{m}"));
    let next = |state: &Value| -> Result<Option<String>, DfwError> {
        let start = |d: &Document| discovery_from(&root.places, state, d);
        if let Some(step) = document.as_ref().and_then(start) {
            return Ok(Some(step));
        }
        let gate = |g: &str| {
            let record = state.get(field::GATES).and_then(|gates| gates.get(g));
            js::truthy_value(record).is_some()
        };
        let handoff = match &approved {
            Some(appr) => Some(handoff_state(&root, appr, &stack)?),
            None => None,
        };
        Ok(next_step(
            &root.places,
            state,
            Gates {
                g1: gate(gate::G1),
                ds: gate(gate::DS),
            },
            load_components(&root)?.len(),
            &counts,
            handoff,
            canvas,
        ))
    };
    if as_json {
        // The rest of the answer stands without it.
        let next = state.as_ref().and_then(|state| {
            next(state).unwrap_or_else(|err| {
                eprintln!("dfw status: no \"next\": {}", err.message());
                None
            })
        });
        let next = next.map(|n| ctx.runnable(&n));
        let mut all = contract(state.as_ref(), approved.is_some(), next);
        let own = json!({
            (status_key::ROOT): root.to_string_lossy(),
            (status_key::STATE): state,
            (status_key::APPROVED): approved,
            (status_key::COMMENTS): {
                (status_key::ACTIVE): active,
                (status_key::ANSWERED): answered,
                (status_key::FIXED): fixed,
                (status_key::RESOLVED): resolved,
            },
            (status_key::STUDIO): studio,
            (status_key::STACK): stack,
            (status_key::CANVAS): canvas.name(),
        });
        all.extend(own.as_object().cloned().unwrap_or_default());
        add_own_settings(&mut all, &root.places, document.as_ref());
        if let Some(why) = &trouble {
            eprintln!("dfw status: {}", why.message());
        }
        if let Some(screens) = &screens {
            add_screens(&mut all, screens);
        }
        return print_json(&Value::Object(all));
    }
    let mut lines = vec![summarize(state.as_ref())?];
    lines.extend(state.is_none().then(|| status_below(&root)).flatten());
    lines.extend(places_lines(&root.places, trouble.as_ref()));
    if let Some(state) = &state {
        let answered = match answered {
            0 => String::new(),
            n => format!("{n} answered (the user's turn), "),
        };
        lines.push(format!("comments: {active} active, {answered}{fixed} awaiting user verification, {resolved} resolved"));
        lines.push(studio_line(&studio));
        if !studio.is_null() {
            let yes = if is_listening(&root) { "yes" } else { "no" };
            lines.push(format!("listening: {yes}"));
        }
        lines.extend(canvas_lines(&root, canvas.name()));
        lines.push(format!(
            "stack: {}",
            framework_name(&stack).unwrap_or("not set")
        ));
        lines.extend(document.as_ref().map(requirements_line));
        if let Some(next) = next(state)? {
            lines.push(format!("next: {next}"));
        }
    }
    if let Some(screens) = &screens {
        let gate = state
            .as_ref()
            .and_then(|s| s.get(field::GATES)?.get(gate::G4));
        lines.extend(tracking::report(&root.places, screens, js::truthy(gate)));
    }
    ctx.say(&lines.join("\n"));
    Ok(0)
}

/// The gates [`next_step`] looks at.
struct Gates {
    g1: bool,
    ds: bool,
}

/// What the agent does next in this phase. `components` is the number of component masters;
/// `comments` the active and the fixed ones; `canvas` where the user reviews the screens; `handoff`
/// where the handoff of the approved design stands, `None` for a draft (the design system is
/// reviewed in the Studio either way).
fn next_step(
    places: &Places,
    state: &Value,
    gates: Gates,
    components: usize,
    comments: &Counts,
    handoff: Option<Handoff>,
    canvas: Canvas,
) -> Option<String> {
    let (active, fixed, answered) = (comments.active, comments.fixed, comments.answered);
    let settle = "have the user settle the answered comments (the Studio's \"To verify\" tab: resolve or reply)";
    if let Some(open) = OpenPart::of(state) {
        let mut first = match active + fixed {
            0 => String::new(),
            _ => format!("apply {active} open review comment(s), have the user verify {fixed} fixed one(s); "),
        };
        if answered > 0 {
            first += &format!("{settle}; ");
        }
        let follow = catching_up(state);
        if !follow.is_empty() {
            return Some(first + &follow_step(&open, &follow));
        }
        return Some(format!("{first}change the design of {} and nothing else, show it to the user; when they approve: \"dfw approve G2 --note ...\"", open.names()));
    }
    let Gates { g1, ds } = gates;
    let penpot = canvas == Canvas::Penpot;
    let step = match state.get(field::PHASE).and_then(Value::as_str)? {
        "discovery" => return Some(format!("finish discovery ({}), then \"dfw phase direction\"", places.doc(doc::PRODUCT))),
        "direction" if g1 => "\"dfw phase system\"",
        "direction" => "present the ideas, then the looks of the chosen one (\"dfw idea\", \"dfw system options\"); record the choice with \"dfw approve G1 --note ...\"",
        "system" if ds => "\"dfw phase concepts\"",
        "system" if components > 0 => return Some(format!("review the Design System page in the studio: write its link in your reply (\"dfw studio start\" prints it) and start \"{WAIT_COMMAND}\" in the background; when the user approves: \"dfw approve DS --note ...\"")),
        "system" => return Some(format!("build the design system: \"dfw system init --style <id>\", list the components the product needs in {}, then design each master", places.design(in_design::INVENTORY))),
        "concepts" if active > 0 => return Some(format!("apply {active} open review comment(s)")),
        "concepts" if fixed > 0 && penpot => "ask the user to verify fixed comments in Penpot (resolving the thread accepts the fix)",
        "concepts" if fixed > 0 => "ask the user to verify fixed comments in the studio",
        "concepts" if answered > 0 && penpot => "ask the user to settle the answered comments in Penpot (resolving the thread accepts the answer, a reply brings it back)",
        "concepts" if answered > 0 => settle,
        "concepts" if handoff.is_some() => {
            let step = match handoff {
                Some(Handoff::StackChanged) => "\"dfw handoff\" updates its stack line, then ",
                Some(Handoff::Current) => "the handoff is written; ",
                _ => "\"dfw handoff\" writes the handoff, then ",
            };
            return Some(format!("design approved; {step}\"dfw phase done\"; \"dfw phase verify\" checks an app against the design, now or later"));
        }
        "concepts" if penpot => return Some(format!("review in Penpot: keep the studio running (\"dfw studio start\"), give the user the plugin manifest URL (\"dfw penpot plugin\" prints it) and ask them to keep the dfw bridge panel open (it updates the boards), and start \"{WAIT_COMMAND}\" in the background; when the user approves: \"dfw approve G2 --note ...\"")),
        "concepts" => return Some(format!("review in the studio: write its link in your reply (\"dfw studio start\" prints it) and start \"{WAIT_COMMAND}\" in the background; when the user approves: \"dfw approve G2 --note ...\"")),
        "verify" => {
            "compare the app with the approved design and mark each screen that matches (\"dfw screen mark <id> --status verified\"; \"dfw status --screens\" lists them); when accepted: \"dfw approve G4 --note ...\", then \"dfw phase done\""
        }
        "audit" => "review-only: report findings, change nothing",
        _ => return None,
    };
    Some(step.to_string())
}

/// The next step of a design that is open for some screens, when the screens `follow` are drawn
/// again after the app.
fn follow_step(open: &OpenPart, follow: &[String]) -> String {
    let mut others = open.clone();
    others.screens.retain(|id| !follow.contains(id));
    let (others, rest) = match (others.screens.is_empty(), open.shared) {
        (false, _) => (
            format!("change the design of {}, ", others.names()),
            "nothing else",
        ),
        (true, true) => (String::new(), "nothing else but the shared files"),
        (true, false) => (String::new(), "nothing else"),
    };
    format!(
        "{others}draw {} again after the app as it is (\"dfw shoot --url <page>\" takes its picture), change {rest}, and show the user both with every difference; when they approve: \"dfw approve G2 --note ...\"",
        screen_names(follow)
    )
}

fn mode(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let mut state = require_checked_state(&root)?;
    let reason = arg_raw(&ctx.args, "reason");
    set_mode(&root, &mut state, ctx.args.pos(1), reason)?;
    ctx.say(&summarize(Some(&state))?);
    Ok(0)
}

fn phase(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let mut state = require_checked_state(&root)?;
    set_phase(
        &root,
        &mut state,
        a.pos(1),
        a.truthy(Override::Blockers.flag()),
        arg_raw(a, "reason"),
    )?;
    ctx.say(&summarize(Some(&state))?);
    Ok(0)
}

/// What a gate's checks found and the user's flags let through: one override, recorded once the
/// gate is (`record_override`).
struct Overridden {
    kind: Override,
    count: usize,
    items: Vec<Value>,
}

/// Record each override of `gate` with the user's note, after the gate is recorded.
fn record_overrides(
    root: &Path,
    gate: &str,
    note: &Value,
    overridden: Vec<Overridden>,
) -> Result<(), DfwError> {
    for o in overridden {
        record_override(
            root,
            &Accepted {
                kind: o.kind,
                place: Place::Gate(gate),
                count: o.count,
                items: o.items,
                note: Some(note),
                details: Vec::new(),
            },
        )?;
    }
    Ok(())
}

/// The MUST findings of a report, as an override keeps them.
fn must_findings(findings: &[Value]) -> Vec<Value> {
    findings
        .iter()
        .filter(|f| level::of(f) == Some(Level::Error))
        .take(MAX_FINDINGS)
        .cloned()
        .collect()
}

/// The checks of gate DS: the design system exists, lints clean and passes the audit, with the
/// rationale and the inventory rules as MUST; no preset option is left undecided. Returns what
/// the user's flags let through.
fn approve_ds(root: &Project, a: &Args) -> Result<Vec<Overridden>, DfwError> {
    if load_components(root)?.is_empty() {
        return Err(DfwError::new(format!("DS needs a design system: component masters in {}/, designed from {} (start with \"dfw system init\").", root.design(in_design::COMPONENTS), root.design(in_design::INVENTORY))));
    }
    build_system(root)?;
    let config = load_config(Some(root))?;
    let p = project_paths(root);
    let mut targets = vec![root.design(in_design::TOKENS_JSON).to_string()];
    let masters = dir_names(&p.components)?;
    targets.extend(masters.iter().map(|f| root.places.component(f)));
    let opts = CheckOptions {
        timeout_ms: Some(30000),
        tools: Some(&["dfw"]),
    };
    let mut results = run_checks(root, Some(&targets), &config, opts)?;
    let mut audit = audit_design_system(root)?;
    for finding in &mut audit {
        let rule = finding.get(finding_key::RULE).and_then(Value::as_str);
        let must = rule.is_some_and(|r| r == "rationale" || DS_GATE_RULES.contains(&r));
        if let (true, Value::Object(map)) = (must, finding) {
            map.insert(finding_key::LEVEL.into(), Level::Error.as_str().into());
        }
    }
    results.push(
        json!({ (check::TOOL): "dfw-ds-audit", (check::STATUS): "ran", (check::FINDINGS): audit }),
    );
    let report = format_report(&results, 30);
    if report.errors > 0 && !a.truthy(Override::Findings.flag()) {
        return Err(DfwError::new(format!(
            "DS blocked: {} MUST finding(s) in the design system.\n{}",
            report.errors, report.text
        )));
    }
    let options: Vec<Value> = dir_names(&p.themes)?
        .into_iter()
        .filter(|f| option::is_option(f))
        .map(Value::from)
        .collect();
    if !options.is_empty() && !a.truthy(Override::Options.flag()) {
        return Err(DfwError::new(format!("Preset options are still active ({}* themes). Promote the chosen one first: dfw system choose <preset>.", option::PREFIX)));
    }
    Ok(vec![
        Overridden {
            kind: Override::Findings,
            count: report.errors,
            items: must_findings(&report.findings),
        },
        Overridden {
            kind: Override::Options,
            count: options.len(),
            items: options,
        },
    ])
}

/// Gate G4: the design on disk must be the approved one. Returns the warning about the
/// screens nobody compared with it as it is now: a mark is no condition of the approval.
fn approve_g4(root: &Project, state: &Value) -> Result<Option<String>, DfwError> {
    g4_can_be_approved(state)?;
    let found = approved_differences(root, state)?.unwrap_or_default();
    if !found.is_empty() {
        let lines: Vec<String> = found.iter().map(|d| format!("  {d}")).collect();
        return Err(DfwError::new(format!("G4 blocked: the design is not as it was approved.\n{}\nRestore the approved files from git, or, if the user wants the change, run \"dfw reopen --reason <why>\".", lines.join("\n"))));
    }
    let rows = match overview(root) {
        Ok(all) => all.rows,
        Err(err) => {
            let why = err.message();
            return Ok(Some(format!(
                "Warning: which screens are verified is not known; G4 is approved all the same. {why}"
            )));
        }
    };
    let left = rows.iter().filter(|row| !row.is_checked());
    let left: Vec<String> = left
        .map(|row| format!("  {}: {}", row.id, standing(row)))
        .collect();
    Ok((!left.is_empty()).then(|| {
        format!(
            "Warning: {} screen(s) are not verified against the approved design:\n{}\n\"dfw screen mark <id>[,<id>...] --status verified\" marks what was compared.",
            left.len(),
            left.join("\n")
        )
    }))
}

/// The hash of the manifest as it is, without the entries of the screens that are open.
fn manifest_now(root: &Project, open: &OpenPart) -> Result<String, DfwError> {
    Ok(Design::read(root)?.manifest_without(&open.screens))
}

/// Record G2 for a design whose checks are done. `prune`: the files to delete with it.
fn freeze(
    root: &Project,
    state: &mut Value,
    note: &Value,
    prune: Option<&NotChosen>,
) -> Result<Frozen, DfwError> {
    let before = state.clone();
    let follow = match catching_up(state) {
        ids if ids.is_empty() => Vec::new(),
        ids => Design::read(root)?.looks(&ids)?,
    };
    approve_design(root, state, Some(note.clone()), &follow, || {
        // Again: the checks took their time.
        refuse_outside_changes(root, &before, |open| manifest_now(root, open))?;
        if let Some(unchosen) = prune {
            unchosen.delete(root)?;
        }
        Ok(deleted_so_far(root))
    })
}

/// What `dfw approve G2` says of the version it made.
fn frozen_lines(frozen: Frozen) -> Vec<String> {
    let (version, hash) = (frozen.version, short_hash(&frozen.hash));
    let mut lines = vec![format!("Design frozen as {version} (sha256 {hash}).")];
    lines.extend(frozen.said);
    lines.extend(caught_up_line(&frozen.caught_up));
    lines
}

/// Gate G2: git can hold the design; every check, the rendered accessibility check with states included, must pass (or
/// the user accepts the findings, which is recorded); no review comment may be left open; then
/// the design is frozen.
fn approve_g2(ctx: &Ctx, root: &Project, state: &mut Value, note: Value) -> Result<i32, DfwError> {
    let a = &ctx.args;
    require_git_takes_design(root)?;
    let prune = prunes(a);
    if prune && OpenPart::of(state).is_some() {
        return Err(DfwError::new("--prune deletes files of every screen, and the design is open only for some. Approve without it, or open the whole design first: \"dfw reopen --reason <why>\"."));
    }
    refuse_outside_changes(root, state, |open| manifest_now(root, open))?;
    let unchosen = not_chosen(root)?;
    if prune {
        drafted(root, state)?;
        unchosen.require_committed(root)?;
    }
    let config = load_config(Some(root))?;
    let opts = CheckOptions {
        timeout_ms: Some(60000),
        tools: None,
    };
    let mut results = run_checks(root, None, &config, opts)?;
    let a11y = A11yOptions {
        url: None,
        screens: None,
        states: true,
        themes: false,
    };
    results.push(a11y_check(root, &a11y)?.to_json());
    if prune {
        unchosen.leave_out(&mut results);
    }
    let report = format_report(&results, 30);
    if report.errors > 0 && !a.truthy(Override::Findings.flag()) {
        return Err(DfwError::new(format!("G2 blocked: {} MUST finding(s) in the design.\n{}\nFix them, or if the user explicitly accepts them, re-run with --accept-findings (it is recorded).{}", report.errors, report.text, unchosen.after_a_stop())));
    }
    // A configured check that did not run is not a pass: freezing without it is the user's call.
    let not_verified: Vec<&str> = report
        .text
        .lines()
        .filter(|l| l.starts_with("NOT VERIFIED"))
        .collect();
    if !report.unverified.is_empty() && !a.truthy(Override::Unverified.flag()) {
        return Err(DfwError::new(format!("G2 blocked: {} configured check(s) did not run ({}), so the design is not verified.\n{}\nInstall what is missing (\"dfw doctor\" lists it; \"dfw setup --a11y\" downloads axe) or turn the check off in the config. If the user explicitly accepts freezing without these checks, re-run with --accept-unverified (it is recorded).", report.unverified.len(), report.unverified.join(", "), not_verified.join("\n"))));
    }
    let open: Vec<String> = all_comments(root)?
        .iter()
        .filter(|c| !status::is_closed(c))
        .map(|c| js::to_string(c.get(comment::ID)))
        .collect();
    if !open.is_empty() && !a.truthy(Override::OpenComments.flag()) {
        return Err(DfwError::new(format!("G2 blocked: {} review comment(s) are not resolved or dismissed ({}). Resolve them with the user, or pass --accept-open-comments if the user says so (it is recorded).", open.len(), open.join(", "))));
    }
    let frozen = freeze(root, state, &note, prune.then_some(&unchosen))?;
    forget_deleted(root);
    // Recorded only once the design is frozen: a refusal after the checks records nothing.
    let unverified: Vec<Value> = report
        .unverified
        .iter()
        .map(|u| Value::from(u.as_str()))
        .collect();
    let open: Vec<Value> = open.into_iter().map(Value::from).collect();
    record_overrides(
        root,
        gate::G2,
        &note,
        vec![
            Overridden {
                kind: Override::Findings,
                count: report.errors,
                items: must_findings(&report.findings),
            },
            Overridden {
                kind: Override::Unverified,
                count: unverified.len(),
                items: unverified,
            },
            Overridden {
                kind: Override::OpenComments,
                count: open.len(),
                items: open,
            },
        ],
    )?;
    let mut lines = frozen_lines(frozen);
    lines.extend(not_verified.iter().map(|l| l.to_string()));
    lines.extend(unchosen.lines(prune));
    lines.extend(commit_reminder(root, state)?);
    lines.push(summarize(Some(state))?);
    ctx.say(&lines.join("\n"));
    Ok(0)
}

fn approve(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let gate = a.pos(1).unwrap_or_default().to_uppercase();
    refuse_removed(word_kind::GATE, &gate)?;
    let mut state = require_checked_state(&root)?;
    let Some(note) = arg_truthy(a, "note") else {
        return Err(DfwError::new("Approvals record what the user approved: pass --note \"<summary of what was approved>\"."));
    };
    if prunes(a) && gate != gate::G2 {
        return Err(DfwError::new(
            "--prune is for \"dfw approve G2\", which locks the design.",
        ));
    }
    let overridden = if gate == gate::DS {
        approve_ds(&root, a)?
    } else {
        Vec::new()
    };
    let warning = if gate == gate::G4 {
        approve_g4(&root, &state)?
    } else {
        None
    };
    if gate == gate::G2 {
        return approve_g2(ctx, &root, &mut state, note);
    }
    approve_gate(&root, &mut state, &gate, Some(note.clone()), Map::new())?;
    record_overrides(&root, &gate, &note, overridden)?;
    ctx.say(&format!(
        "{gate} approved: {}.\n{}",
        gate_title(&gate).unwrap_or_default(),
        summarize(Some(&state))?
    ));
    if let Some(warning) = warning {
        ctx.say(&warning);
    }
    Ok(0)
}

/// What `--screens` and `--shared` ask to open, with what is open already; `None` for the whole
/// design.
fn opening(ctx: &Ctx, root: &Project, state: &Value) -> Result<Option<Opening>, DfwError> {
    let a = &ctx.args;
    let shared = a.get(flag_key::SHARED).is_some();
    if a.get(flag_key::SCREENS).is_none() && !shared {
        return Ok(None);
    }
    tracking::check_flags(ctx, &[flag_key::SHARED, flag_key::CATCH_UP, "accept-lost"])?;
    let before = OpenPart::of(state);
    let typed = tracking::listed(a.text(flag_key::SCREENS).unwrap_or_default());
    if typed.is_empty() && (a.get(flag_key::SCREENS).is_some() || before.is_none()) {
        let what = match a.get(flag_key::SCREENS) {
            Some(_) => "--screens needs a value. ",
            None => "",
        };
        return Err(DfwError::new(format!("{what}Usage: dfw reopen --screens <id>[,<id>...] [--shared] --reason <text>. --shared alone opens the shared files of a design that is open for some screens already.")));
    }
    let design = Design::read(root)?;
    let mut ids = Vec::new();
    if let Some(before) = &before {
        if design.manifest_without(&before.screens) != before.manifest {
            return Err(DfwError::new(format!(
                "{} changed outside the entries of {}, and opening more would hide that. Put it back, or open the whole design: \"dfw reopen --reason <why>\".",
                root.design(in_design::MANIFEST),
                before.screens.join(", ")
            )));
        }
        ids.clone_from(&before.screens);
    }
    for id in typed {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let shared = shared || before.is_some_and(|before| before.shared);
    design.opening(&ids, shared).map(Some)
}

fn reopen(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let mut state = require_checked_state(&root)?;
    refuse_while_locked(&ctx.argv, &root, &state)?;
    let reason = arg_raw(&ctx.args, "reason");
    if let Some(why) = catch_up_fault(&ctx.args) {
        return Err(DfwError::new(why));
    }
    let lost = accepts_loss(&ctx.args);
    let follow = match ctx.args.get(flag_key::CATCH_UP) {
        Some(_) => tracking::listed(ctx.args.text(flag_key::SCREENS).unwrap_or_default()),
        None => Vec::new(),
    };
    let mut opened = None;
    reopen_approved(&root, &mut state, reason, lost, &follow, |state| {
        opened = opening(ctx, &root, state)?;
        Ok(opened.as_ref().map(|opening| opening.part.clone()))
    })?;
    let mut lines = vec![summarize(Some(&state))?];
    if let Some(opening) = opened.filter(|opening| opening.part.shared) {
        lines.push("Tokens, styles and the head touch every screen. The components of the opened screens, and the other screens that use them:".into());
        lines.extend(opening.masters.iter().map(|(file, users)| {
            let users = if users.is_empty() {
                "no other screen".into()
            } else {
                users.join(", ")
            };
            format!("  {file}: {users}")
        }));
    }
    ctx.say(&lines.join("\n"));
    Ok(0)
}

fn pause_resume(ctx: &Ctx) -> Result<i32, DfwError> {
    let (root, _) = project::whatever(ctx.root());
    let cmd = ctx.args.pos(0).unwrap_or_default();
    let resume = cmd == "resume";
    let reason = arg_raw(&ctx.args, "reason");
    let mut state = require_state(&root)?;
    if !resume {
        refuse_while_locked(&ctx.argv, &root, &state)?;
    }
    set_field(&mut state, field::ACTIVE, Some(resume.into()))?;
    push_history(
        &mut state,
        js::object(vec![
            (field::AT, Some(now_iso().into())),
            (field::EVENT, Some(cmd.into())),
            (field::REASON, reason.clone()),
        ]),
    )?;
    save_state(&root, &mut state)?;
    let (topic, text) = if resume {
        (topic::RESUME, "Gates and hooks resumed")
    } else {
        (topic::PAUSE, "Gates and hooks paused")
    };
    record_change(
        &root,
        Change {
            topic,
            text: text.into(),
            reason: reason.as_ref(),
            details: Vec::new(),
        },
    )?;
    ctx.say(&format!(
        "dfw {} for {}",
        if resume {
            "resumed"
        } else {
            "paused (gates and hooks off)"
        },
        root.display()
    ));
    Ok(0)
}

fn decide_cmd(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    // `Number(a.level)`; `--level` alone never gets here (`require_flag_values`).
    let level = a.text("level").map_or(f64::NAN, js::str_to_number);
    let words = a.positionals.get(1..).unwrap_or_default().join(" ");
    let text = if words.is_empty() {
        arg_truthy(a, "text")
    } else {
        Some(words.into())
    };
    let entry = decide(
        &ctx.project()?,
        level,
        arg_truthy(a, "topic"),
        text,
        arg_truthy(a, "overrides"),
    )?;
    print_json(&entry)
}

fn decisions(ctx: &Ctx) -> Result<i32, DfwError> {
    let list = read_decisions(&ctx.root())?;
    if ctx.args.truthy("json") {
        return print_json(&Value::Array(list));
    }
    out(&format_decisions(&list)?);
    Ok(0)
}

fn config(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.root();
    match a.pos(1) {
        Some(sub::GET) => {
            let value = match a.pos(2).filter(|k| !k.is_empty()) {
                Some(key) => get_config_value(Some(&root), key)?.ok_or_else(|| {
                    DfwError::new(format!("\"{key}\" is not set in the config; \"dfw config get\" prints every setting."))
                })?,
                None => load_config(Some(&root))?,
            };
            out(&to_json_pretty(&value));
            Ok(0)
        }
        Some(sub::SET) => {
            let scope = if a.truthy("global") {
                Scope::Global
            } else if a.truthy("local") {
                Scope::Local
            } else {
                Scope::Project
            };
            let (Some(key), Some(value)) = (a.pos(2), a.pos(3)) else {
                return Err(DfwError::new(
                    "Usage: dfw config set <key> <value> [--global|--project|--local]",
                ));
            };
            let value = parse_value(value);
            if let Some(file) = value_for(config_key::REQUIREMENTS_FILE, key, &value) {
                requirements::check_setting(scope, file)?;
            }
            let (file, notes) = if places::is_place(key) {
                places::set_place(&root, key, &value, scope)?
            } else {
                (set_config_value(scope, &root, key, value)?, Vec::new())
            };
            ctx.say(&format!("Set {key} in {}", file.display()));
            notes.iter().for_each(|note| ctx.say(note));
            if let Some(version) = locked_by(&root).filter(|_| opens_nothing(key)) {
                ctx.say(&gate_message::stays_locked(&version));
            }
            Ok(0)
        }
        _ => Err(DfwError::new(
            "Usage: dfw config get [key] | set <key> <value> [--global|--project|--local]",
        )),
    }
}

/// The version of the design that is locked in the project. A state that cannot be read is no
/// reason to refuse a setting, nor to say anything of the design.
fn locked_by(root: &Path) -> Option<String> {
    design_lock(&load_gate_state(root).ok()??.state)
}

/// Whether `key` is a setting that decides which files the gate guards, or holds one.
fn opens_nothing(key: &str) -> bool {
    let mut parts = key.split('.');
    parts.next() == Some(config_key::GATE)
        && matches!(
            parts.next(),
            None | Some(config_key::ALLOW | config_key::DESIGN_PATHS)
        )
}

fn lang(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    // `--session` alone never gets here (`require_flag_values`).
    let session = a.text("session");
    match a.pos(1).filter(|s| !s.is_empty()).unwrap_or(sub::STATUS) {
        sub::STATUS => print_json(&language_status(session)?),
        sub::SET => print_json(&set_language(a.pos(2), session)?),
        _ => Err(DfwError::new(
            "Usage: dfw lang status|set <code> [--session <id>]",
        )),
    }
}

fn verify_snapshot_cmd(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let state = require_state(&root)?;
    let history = History::open(&root, &state);
    let appr = history.approval(ctx.args.pos(1).filter(|v| !v.is_empty()))?;
    let version = js::to_string(appr.get(field::VERSION));
    if current_approval(&state)?.as_ref() != Some(&appr) {
        let (source, lock) = history.read_back(&appr)?;
        let files = match approved_tree(&root, &history, &source, &lock)? {
            ApprovedTree::At(folder) => files_in(&folder),
            ApprovedTree::Filtered(message) => message,
        };
        let links = history.links(&source)?;
        let source = source.told(&root.places);
        if links.is_empty() {
            ctx.say(&format!("Design {version} is intact: {source}.\n{files}"));
            return Ok(0);
        }
        ctx.say(&format!(
            "Design {version} had links, and the approval does not cover what they lead to:\n{}\nEverything else is intact: {source}.\n{files}",
            listed(&links)
        ));
        return Ok(exit::PROBLEMS);
    }
    let found = approved_differences(&root, &state)?.unwrap_or_default();
    if found.is_empty() {
        ctx.say(&format!(
            "Design {version} matches its lock.\n{}",
            files_in(&root)
        ));
        return Ok(0);
    }
    let lines: Vec<String> = found.iter().map(ToString::to_string).collect();
    ctx.say(&format!(
        "Design {version} is not as it was approved:\n{}\nRestore the approved files from git, or, if the user wants the change, run \"dfw reopen --reason <why>\".",
        lines.join("\n")
    ));
    Ok(exit::PROBLEMS)
}

fn migrate(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    ctx.say(&advice(&root, &require_state(&root)?)?);
    Ok(0)
}

/// The line that names the folder with the files of an approved version.
fn files_in(folder: &Path) -> String {
    format!("Its files: {}", folder.display())
}

/// `__debug hot <what> ...`: what the modules without a command of their own compute,
/// for the golden tests and the tests that need several processes.
/// - `add-comments <root> <tag> <count>`: add `count` comments, one after the other;
/// - `stack-detect <root>`: what the project's files say about its stack, as JSON.
pub(super) fn debug_hot(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = project::at(a.pos(3).unwrap_or_default())?;
    match a.pos(2) {
        Some("add-comments") => {
            let tag = a.pos(4).unwrap_or_default();
            let count: usize = a.pos(5).and_then(|n| n.parse().ok()).unwrap_or(1);
            for i in 0..count {
                add_comment(&root, &json!({ (comment::COMMENT): format!("{tag}{i}") }))?;
            }
            Ok(0)
        }
        Some("stack-detect") => {
            out(&to_json_compact(&detect_stack(&root)?));
            Ok(0)
        }
        other => Err(DfwError::new(format!(
            "Unknown __debug hot subcommand \"{}\". Known: add-comments, stack-detect",
            other.unwrap_or_default()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{screen_page, SCREEN};
    use crate::core::git::tests::repository;
    use crate::core::state::REOPEN_EVENT;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{parse_args, test_dir, write_json};

    fn in_phase(phase: &str) -> Value {
        json!({ (field::PHASE): phase })
    }

    fn counts(active: usize, answered: usize, fixed: usize) -> Counts {
        Counts {
            active,
            answered,
            fixed,
            resolved: 0,
        }
    }

    const NO_GATES: Gates = Gates {
        g1: false,
        ds: false,
    };

    /// The screen of [`open_for_one`] that is not open.
    const OTHER: &str = "cart";

    fn screen(id: &str, title: &str) -> Value {
        json!({
            (manifest_key::ID): id,
            (manifest_key::TITLE): title,
            (manifest_key::VARIANTS): [{
                (manifest_key::ID): "a",
                (manifest_key::FILE): rel::join(file::SCREENS, &screen_page(id)),
            }],
        })
    }

    fn write_manifest(root: &Path, screens: &[Value]) {
        let doc = json!({ (manifest_key::SCREENS): screens });
        write_json(&root.join(rel::MANIFEST), &doc).unwrap();
    }

    /// A design of two screens whose draft v2 is open for [`SCREEN`].
    fn open_for_one(label: &str) -> (TestDir, Value) {
        let root = repository(label);
        for id in [SCREEN, OTHER] {
            fs::create_dir_all(root.join(rel::screen(id))).unwrap();
            fs::write(root.join(rel::screen(&screen_page(id))), "<p>").unwrap();
        }
        write_manifest(&root, &[screen(SCREEN, SCREEN), screen(OTHER, OTHER)]);
        let design = Design::read(&root).unwrap();
        let part = design.opening(&[SCREEN.into()], false).unwrap().part;
        let state = json!({ (field::DESIGN): {
            (field::VERSION): 2,
            (field::STATUS): "draft",
            (field::LOCKED): true,
            (field::OPEN): part.to_json(),
        } });
        (root, state)
    }

    fn typed(argv: &[&str]) -> Ctx {
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let args = parse_args(&argv);
        Ctx::new(argv, args)
    }

    /// Opening more takes the manifest as it is then, so a change outside the open entries would
    /// never be seen again.
    #[test]
    fn a_wider_opening_does_not_hide_a_change_of_the_manifest() {
        const CHANGED: &str = "Changed";
        let (root, state) = open_for_one("reopen-wider");
        let more = typed(&[command::REOPEN, "--screens", OTHER]);
        write_manifest(&root, &[screen(SCREEN, CHANGED), screen(OTHER, OTHER)]);
        let wider = opening(&more, &root, &state).unwrap().unwrap();
        assert_eq!(wider.part.screens, [SCREEN, OTHER]);
        write_manifest(&root, &[screen(SCREEN, SCREEN), screen(OTHER, CHANGED)]);
        let err = opening(&more, &root, &state).err().unwrap();
        let says = format!("changed outside the entries of {SCREEN}");
        assert!(err.message().contains(&says), "{}", err.message());
    }

    /// `design.catchUp` and the next step, for the open design with these screens following the app.
    fn told_to_follow(state: &Value, follow: &[&str]) -> (Option<Value>, String) {
        let mut state = state.clone();
        let event = json!({ (field::EVENT): REOPEN_EVENT, (field::CATCH_UP): follow });
        state[field::HISTORY] = json!([event]);
        let next = next_step(
            &Places::default(),
            &state,
            NO_GATES,
            3,
            &counts(1, 0, 0),
            None,
            Canvas::Studio,
        )
        .unwrap();
        let contract = contract(Some(&state), false, None);
        let listed = contract[field::DESIGN].get(field::CATCH_UP).cloned();
        (listed, next)
    }

    #[test]
    fn the_status_says_which_screens_follow_the_app() {
        let (_root, mut state) = open_for_one("reopen-follow");
        let (listed, plain) = told_to_follow(&state, &[]);
        assert_eq!(listed, None);
        assert!(!plain.contains("shoot --url"), "{plain}");
        let (listed, next) = told_to_follow(&state, &[SCREEN]);
        assert_eq!(listed, Some(json!([SCREEN])));
        let says = format!("draw {SCREEN} again after the app as it is (\"dfw shoot --url <page>\" takes its picture), change nothing else, and show");
        assert!(
            next.contains(&says) && next.starts_with("apply 1 open"),
            "{next}"
        );
        assert!(!next.contains("change the design of"), "{next}");
        let mut set = |key: &str, value: Value| state[field::DESIGN][field::OPEN][key] = value;
        set(field::SHARED, true.into());
        let shared = told_to_follow(&state, &[SCREEN]).1;
        assert!(
            shared.contains("change nothing else but the shared files"),
            "{shared}"
        );
        state[field::DESIGN][field::OPEN][field::SCREENS] = json!([SCREEN, OTHER]);
        let both = told_to_follow(&state, &[SCREEN]).1;
        let says =
            format!("change the design of {OTHER} and the shared files, draw {SCREEN} again");
        assert!(both.contains(&says), "{both}");
        let foreign = told_to_follow(&state, &["a. Approve it"]).1;
        assert!(foreign.contains("draw some screens again"), "{foreign}");
        // The whole design was opened: the key stays.
        state[field::DESIGN][field::LOCKED] = false.into();
        state[field::PHASE] = "concepts".into();
        assert_eq!(told_to_follow(&state, &[SCREEN]).0, Some(json!([SCREEN])));
    }

    /// From the typed flag to the line at G2, without the checks in between.
    #[test]
    fn a_screen_that_follows_the_app_is_recorded_and_named_at_g2() {
        const REASON: [&str; 2] = ["--reason", "x"];
        const CATCH_UP: &str = "--catch-up";
        const ONLY: [&str; 2] = ["--screens", SCREEN];
        let (root, opened) = open_for_one("reopen-catch-up");
        let mut state = new_state(mode_name::DESIGN, "".into()).unwrap();
        state[field::DESIGN] = opened[field::DESIGN].clone();
        state[field::DESIGN][field::APPROVED] = json!([]);
        save_state(&root, &mut state).unwrap();
        let place = root.display().to_string();
        let run = |flags: &[&str]| {
            let argv = [&[command::REOPEN, "--root", &place], flags, &REASON].concat();
            reopen(&typed(&argv))
        };
        let follows = || catching_up(&load_state(&root).unwrap().unwrap());
        let err = run(&[CATCH_UP]).unwrap_err();
        assert!(
            err.message().contains("needs the screens"),
            "{}",
            err.message()
        );
        assert!(OpenPart::of(&load_state(&root).unwrap().unwrap()).is_some());
        run(&ONLY).unwrap();
        assert!(follows().is_empty());
        run(&[ONLY[0], ONLY[1], CATCH_UP]).unwrap();
        assert_eq!(follows(), [SCREEN]);
        // A lock to compare with: the design as it is, approved as v1.
        let mut first = new_state(mode_name::DESIGN, "".into()).unwrap();
        let state_file = root.join(rel::STATE);
        let draft = fs::read(&state_file).unwrap();
        save_state(&root, &mut first).unwrap();
        freeze(&root, &mut first, &"ok".into(), None).unwrap();
        let approved = first[field::DESIGN][field::APPROVED].clone();
        fs::write(&state_file, draft).unwrap();
        let mut state = load_state(&root).unwrap().unwrap();
        state[field::DESIGN][field::APPROVED] = approved;
        save_state(&root, &mut state).unwrap();
        fs::write(root.join(rel::screen(&screen_page(SCREEN))), "<b>").unwrap();
        let said = frozen_lines(freeze(&root, &mut state, &"ok".into(), None).unwrap());
        assert!(said[0].starts_with("Design frozen as v2"), "{said:?}");
        let line = format!("Caught up with the implementation: {SCREEN}.");
        assert_eq!(said.last(), Some(&line));
    }

    /// The files that were not chosen are those of every screen.
    #[test]
    fn a_design_open_in_part_is_not_pruned() {
        let (root, mut state) = open_for_one("reopen-prune");
        let asked = typed(&[command::APPROVE, gate::G2, "--prune"]);
        let err = approve_g2(&asked, &root, &mut state, "ok".into()).unwrap_err();
        let says = "--prune deletes files of every screen";
        assert!(err.message().starts_with(says), "{}", err.message());
    }

    /// The review steps tell the agent to give the Studio link and start the wait.
    #[test]
    fn review_steps_name_the_link_and_the_wait() {
        let system = in_phase("system");
        let ds = next_step(
            &Places::default(),
            &system,
            NO_GATES,
            3,
            &counts(0, 0, 0),
            None,
            Canvas::Studio,
        )
        .unwrap();
        assert!(
            ds.contains(WAIT_COMMAND) && ds.contains("dfw studio start"),
            "{ds}"
        );
        assert!(ds.ends_with("\"dfw approve DS --note ...\""), "{ds}");
        let g2 = next_step(
            &Places::default(),
            &in_phase("concepts"),
            NO_GATES,
            3,
            &counts(0, 0, 0),
            None,
            Canvas::Studio,
        )
        .unwrap();
        assert!(
            g2.contains(WAIT_COMMAND) && g2.contains("your reply"),
            "{g2}"
        );
        let build = next_step(
            &Places::default(),
            &system,
            NO_GATES,
            0,
            &counts(0, 0, 0),
            None,
            Canvas::Studio,
        )
        .unwrap();
        assert!(
            !build.contains(WAIT_COMMAND),
            "nothing to review yet: {build}"
        );
    }

    /// With the Penpot canvas the screens review names the panel and keeps the wait armed; the
    /// design system is still reviewed in the Studio.
    #[test]
    fn penpot_review_step_names_the_panel_and_the_wait() {
        /// The word the Penpot hints name.
        const PENPOT: &str = "Penpot";
        let concepts = in_phase("concepts");
        let g2 = next_step(
            &Places::default(),
            &concepts,
            NO_GATES,
            3,
            &counts(0, 0, 0),
            None,
            Canvas::Penpot,
        )
        .unwrap();
        for part in [
            PENPOT,
            "dfw penpot plugin",
            "dfw studio start",
            WAIT_COMMAND,
        ] {
            assert!(g2.contains(part), "{part}: {g2}");
        }
        assert!(g2.ends_with("\"dfw approve G2 --note ...\""), "{g2}");
        let fixed = next_step(
            &Places::default(),
            &concepts,
            NO_GATES,
            3,
            &counts(0, 0, 1),
            None,
            Canvas::Penpot,
        )
        .unwrap();
        assert!(fixed.contains(PENPOT), "{fixed}");
        let studio = next_step(
            &Places::default(),
            &concepts,
            NO_GATES,
            3,
            &counts(0, 0, 0),
            None,
            Canvas::Studio,
        )
        .unwrap();
        assert!(!studio.contains(PENPOT), "{studio}");
        let asked = |canvas| {
            let asked = counts(0, 1, 0);
            next_step(
                &Places::default(),
                &concepts,
                NO_GATES,
                3,
                &asked,
                None,
                canvas,
            )
            .unwrap()
        };
        assert!(asked(Canvas::Studio).contains("have the user settle"));
        assert!(asked(Canvas::Penpot).contains("settle the answered comments in Penpot"));
        let system = in_phase("system");
        let ds = |canvas| {
            next_step(
                &Places::default(),
                &system,
                NO_GATES,
                3,
                &counts(0, 0, 0),
                None,
                canvas,
            )
        };
        assert_eq!(ds(Canvas::Penpot), ds(Canvas::Studio));
    }

    /// The project starts from the document: it is named, not copied, and stays as it was.
    #[test]
    fn a_workflow_starts_from_a_document() {
        const TEXT: &str = "# Requirements\n\nThe clerk lends a laptop.\n";
        let root = test_dir("init-from");
        let document = root.join("prd.md");
        fs::write(&document, TEXT).unwrap();
        let started = |file: &Path| {
            let (file, project) = (file.to_str().unwrap(), root.to_str().unwrap());
            init(&typed(&[command::INIT, "--from", file, "--root", project]))
        };
        let refused = started(&root.join("none.md")).unwrap_err();
        assert!(refused.message().starts_with("No file"));
        let config = root.join(rel::DFW).join(file::CONFIG);
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, "{ broken").unwrap();
        assert!(started(&document).is_err());
        assert!(!project_paths(&root).state.exists());
        fs::remove_dir_all(root.join(rel::DFW)).unwrap();
        let left = fs::read_dir(&*root).unwrap().count();
        assert_eq!(left, 1, "a refused start leaves nothing");
        assert_eq!(started(&document).unwrap(), 0);
        assert_eq!(fs::read_to_string(&document).unwrap(), TEXT);
        let read = |doc: &str| fs::read_to_string(root.join(doc)).unwrap();
        let (product, design) = (read(rel::PRODUCT_DOC), read(rel::DESIGN_DOC));
        assert!(product.contains("`prd.md`") && !product.contains("laptop"));
        assert!(design.contains("## Inputs the requirements do not give"));
        let found = requirements::document(&root, &mut |why| panic!("{why}")).unwrap();
        assert_eq!(requirements_line(&found), "requirements: prd.md");
        let step = |phase: &str| discovery_from(&Places::default(), &in_phase(phase), &found);
        assert!(step("discovery").unwrap().starts_with("read \"prd.md\""));
        assert_eq!(step("concepts"), None);
    }

    /// `dfw config set requirements '{"file":...}'` writes what `requirements.file` does.
    #[test]
    fn a_setting_is_checked_also_inside_an_object() {
        const LOCAL: &str = "--local";
        let root = test_dir("config-object");
        let set = |key: &str, value: Value, more: &[&str]| {
            let value = value.to_string();
            let mut words = vec![command::CONFIG, sub::SET, key, &value];
            words.extend(["--root", root.to_str().unwrap()]);
            words.extend(more);
            config(&typed(&words))
        };
        let (whole, one) = (config_key::REQUIREMENTS, config_key::REQUIREMENTS_FILE);
        let object = |file: Value| json!({ (config_key::FILE): file });
        let good = "docs/prd.md";
        for (file, more) in [
            (json!("/abs"), &[][..]),
            (json!(7), &[]),
            (json!(good), &[LOCAL]),
        ] {
            let refusal = |key, value| set(key, value, more).unwrap_err().message().to_string();
            let why = refusal(one, file.clone());
            assert_eq!(refusal(whole, object(file)), why);
        }
        let reserved = json!({ "b": [{ "constructor": 1 }] });
        let why = set("a", reserved, &[]).unwrap_err();
        assert!(why
            .message()
            .ends_with("\"constructor\" is a reserved name."));
        assert!(!root.join(rel::DFW).exists(), "nothing is written");
        // As with the key of its own: taken away in every layer, and a good path is accepted.
        set(whole, object(Value::Null), &[LOCAL]).unwrap();
        set(whole, object(good.into()), &[]).unwrap();
        assert!(requirements::document(&root, &mut |why| panic!("{why}")).is_some());
    }

    /// A config that is a link out of the project is refused before the state is written.
    #[cfg(unix)]
    #[test]
    fn a_start_from_a_document_needs_a_config_of_the_project() {
        let base = test_dir("init-from-link");
        let root = base.join("app");
        fs::create_dir_all(root.join(rel::DFW)).unwrap();
        let (document, outside) = (root.join("prd.md"), base.join("elsewhere.json"));
        fs::write(&document, "# Requirements\n").unwrap();
        fs::write(&outside, "{}").unwrap();
        std::os::unix::fs::symlink(&outside, root.join(rel::CONFIG)).unwrap();
        let (file, project) = (document.to_str().unwrap(), root.to_str().unwrap());
        let started = init(&typed(&[command::INIT, "--from", file, "--root", project]));
        let why = started.unwrap_err();
        assert!(why.message().contains("outside the project"), "{why:?}");
        assert!(!project_paths(&project::at(root.as_path()).unwrap())
            .state
            .exists());
        assert_eq!(fs::read_to_string(&outside).unwrap(), "{}");
    }
}
