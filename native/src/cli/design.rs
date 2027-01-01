//! Design commands: build, tokens, lint, check, system, style, type, palette, icons, fonts,
//! blueprint. `tokens extract` renders through `browser`, `tokens export|import` are in
//! `cli/penpot.rs`, and the accessibility part of `check` is `browser::a11y`.
// Over 800 lines: one function per command of the group, plus the `__debug` helpers.

use std::path::Path;

use serde_json::{json, Map, Value};

use super::word::{command, sub};
use super::{Ctx, Handler};
use crate::browser::a11y::{a11y_check, A11yOptions};
use crate::core::config::env_map;
use crate::core::config::load_config;
use crate::core::error::exit;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::{self, Level};
use crate::core::level::{finding, result as result_key};
use crate::core::paths::{file, in_design, project_paths, resolve, Project};
use crate::core::state::refuse_locked_design;
use crate::core::util::{
    out, to_json_compact, to_json_pretty, write_atomic_inside, write_json_inside, ArgValue, Args,
};
use crate::design::color::{self, Names, Oklch, Ramp, Seeds, Signature};
use crate::design::compose::{
    build_system, compose_html, load_components, parse_component_file, ComposeOptions,
};
use crate::design::dsaudit::audit_design_system;
use crate::design::fonts::font_subsets;
use crate::design::icons::{add_icons, icon_bundle, search_icons, slice_end};
use crate::design::inventory::{inventory_findings, kit_ref, kit_refs, load_inventory};
use crate::design::lint::{
    lint_component_file, lint_css, lint_html, lint_screen, lint_tokens, state_coverage,
};
use crate::design::manifest::{self, blueprint as plan, key};
use crate::design::style::{
    apply_style, format_style, get_style, list_styles, match_styles, search_styles, AXES,
    MOTIF_FILE,
};
use crate::design::system::{
    list_presets, other_fonts, system_choose, system_init, system_options, system_summary,
    InitOptions,
};
use crate::design::tokens::{build_tokens, dir_names, relative_path};
use crate::review::locate::impeccable_engine;
use crate::telemetry;
use crate::telemetry::events::{CheckCount, CheckTool, Event};
use crate::tools::check::{
    check_exit_code, format_report, launch, missing_files, run_checks, setup_engine, CheckOptions,
};
use crate::tools::lighthouse::run_lighthouse;

use super::flag_key;

/// The keys of what `dfw check --json` prints.
mod check_key {
    /// The result of each tool ([`super::result_key`]).
    pub const RESULTS: &str = "results";
    /// The number of findings of each level.
    pub const TALLY: &str = "tally";
    /// The tools that did not run.
    pub const UNVERIFIED: &str = "unverified";
}

/// The keys of what `dfw system inventory --json` prints.
mod inventory_out {
    /// `design/system/inventory.json` as read.
    pub const INVENTORY: &str = "inventory";
    pub const FINDINGS: &str = "findings";
}

/// The keys of the component inventory (`design/system/inventory.json`) and of the component
/// summary (`dfw system list`) that are read here.
mod component {
    /// The components, a list.
    pub const COMPONENTS: &str = "components";
    pub const NAME: &str = "name";
    /// The screens that use a component.
    pub const USED_BY: &str = "usedBy";
    /// What a component is for.
    pub const PURPOSE: &str = "purpose";
}

/// The keys of the design brief and of a style guide that are read here.
mod style_key {
    /// The brief's wanted personality: a value per axis.
    pub const PERSONALITY: &str = "personality";
    /// The guide's decorative motifs.
    pub const MOTIFS: &str = "motifs";
}

/// The DTCG keys and token groups `dfw type scale --write` writes in `design/tokens.json`.
mod token_key {
    /// The font group, and its size group under it.
    pub use crate::design::style::group::{FONT, SIZE};
    pub use crate::design::tokens::key::{AMOUNT, DESCRIPTION, TYPE, UNIT, VALUE};
}

/// The keys of what `__debug color` prints and reads for an OKLCH colour and a type scale.
mod debug_key {
    pub const L: &str = "l";
    pub const C: &str = "c";
    pub const H: &str = "h";
    /// The UI and display steps of a type scale.
    pub const UI: &str = "ui";
    pub const DISPLAY: &str = "display";
    pub const RATIO: &str = "ratio";
    pub const DISPLAY_RATIO: &str = "displayRatio";
    pub const BASE: &str = "base";
}

/// The commands of this group.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![
        (command::BUILD, build as Handler),
        (command::TOKENS, build as Handler),
        (command::LINT, check as Handler),
        (command::CHECK, check as Handler),
        (command::SYSTEM, system as Handler),
        (command::STYLE, style as Handler),
        (command::TYPE, type_scale as Handler),
        (command::PALETTE, palette as Handler),
        (command::ICONS, icons as Handler),
        (command::FONTS, fonts as Handler),
        (command::BLUEPRINT, blueprint as Handler),
    ]
}

// ---------------------------------------------------------------- reading the arguments

/// A value flag's text; `None` when it is missing or empty (`a.x || fallback`). Given alone it
/// never gets here (`require_flag_values`).
fn flag(args: &Args, key: &str) -> Option<String> {
    args.text(key).filter(|t| !t.is_empty()).map(str::to_string)
}

/// `v == null ? undefined : Number(v)` of a value flag.
fn num(args: &Args, key: &str) -> Option<f64> {
    args.text(key).map(js::str_to_number)
}

/// `Number(a.x) || fallback`.
fn num_or(args: &Args, key: &str, fallback: f64) -> f64 {
    num(args, key)
        .filter(|n| *n != 0.0 && !n.is_nan())
        .unwrap_or(fallback)
}

/// `a.fonts === 'latin' ? 'latin' : 'vi'`.
fn fonts_arg(args: &Args) -> &'static str {
    if args.text("fonts") == Some("latin") {
        "latin"
    } else {
        "vi"
    }
}

/// A line for each option that keeps the fonts it was made with, when `--fonts` asks for others.
fn kept_fonts(root: &Project, names: &[String], args: &Args) -> Vec<String> {
    if args.text("fonts").is_none() {
        return Vec::new();
    }
    let asked = fonts_arg(args);
    let line = |(option, own): (String, String)| {
        format!("Option \"{option}\" was made with the fonts \"{own}\" and keeps them; --fonts {asked} counts for a new option.")
    };
    other_fonts(root, names, asked)
        .into_iter()
        .map(line)
        .collect()
}

/// `a._[1] || fallback`.
fn sub(ctx: &Ctx, fallback: &'static str) -> String {
    ctx.args
        .pos(1)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// `a._.slice(2)`.
fn rest(ctx: &Ctx) -> Vec<String> {
    ctx.args.positionals.iter().skip(2).cloned().collect()
}

fn usage(text: &str) -> Result<i32, DfwError> {
    Err(DfwError::new(text))
}

fn level_label(finding: &Value) -> String {
    level::of(finding)
        .map_or("undefined", Level::label)
        .to_string()
}

fn has_error(findings: &[Value]) -> bool {
    findings.iter().any(|f| level::of(f) == Some(Level::Error))
}

// ---------------------------------------------------------------- build, tokens

/// `dfw tokens extract --url <u> [--out <file>]`: a token seed from a rendered page.
fn tokens_extract(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    // `--url` alone never gets here (`require_flag_values`).
    let url = match a.text("url") {
        Some(url) if !url.is_empty() => url,
        _ => {
            return usage(&format!(
                "Usage: dfw tokens extract --url <reference site or running app> [--out {}]",
                ctx.project()?.design(in_design::EXTRACTED_TOKENS)
            ))
        }
    };
    let file = a.text("out").filter(|f| !f.is_empty());
    // Before the browser: a page is not rendered for a file that is refused.
    crate::browser::extract::refuse_locked_target(&ctx.project()?, file)?;
    if !crate::browser::launch::browser_status().installed() {
        return Err(DfwError::new(crate::browser::launch::needs_a_browser(
            "dfw tokens extract",
            crate::core::platform::system_libc(),
        )));
    }
    ctx.say(&crate::browser::extract::extract_tokens_to_file(
        &ctx.project()?,
        url,
        file,
    )?);
    Ok(0)
}

/// `dfw build` and `dfw tokens build`: write tokens.css and components.css.
fn build(ctx: &Ctx) -> Result<i32, DfwError> {
    if ctx.args.pos(0) == Some("tokens") {
        match ctx.args.pos(1) {
            Some(sub::EXTRACT) => return tokens_extract(ctx),
            // The Penpot bridge.
            Some(sub::EXPORT) => return super::penpot::tokens_export(ctx),
            Some(sub::IMPORT) => return super::penpot::tokens_import(ctx),
            Some("build") => {}
            _ => return usage("Usage: dfw tokens build | extract --url <u> | export --format penpot [--out <file>] | import <file> [--from penpot] [--dry-run]"),
        }
    }
    let root = ctx.project()?;
    let built = build_tokens(&root)?;
    let sys = build_system(&root)?;
    let themes = if built.themes.is_empty() {
        String::new()
    } else {
        format!(" (themes: {})", built.themes.join(", "))
    };
    let components = if sys.components > 0 {
        format!(
            "; {} component(s) -> {}",
            sys.components,
            root.design(in_design::COMPONENTS_CSS)
        )
    } else {
        String::new()
    };
    ctx.say(&format!(
        "Wrote {}{themes}{components}",
        relative_path(&root, &built.out)
    ));
    Ok(0)
}

/// `dfw system audit [--json]`: the senior review of tokens, DESIGN.md and the inventory.
fn system_audit(ctx: &Ctx, root: &Project) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let findings = audit_design_system(root)?;
    if a.truthy("json") {
        out(&to_json_pretty(&Value::Array(findings)));
        return Ok(0);
    }
    if findings.is_empty() {
        ctx.say("Design system audit: no findings.");
        return Ok(0);
    }
    let lines: Vec<String> = findings
        .iter()
        .map(|f| {
            format!(
                "- [{}] ({}) {}",
                level_label(f),
                js::to_string(f.get(finding::RULE)),
                js::to_string(f.get(finding::MESSAGE))
            )
        })
        .collect();
    ctx.say(&lines.join("\n"));
    Ok(if has_error(&findings) {
        exit::PROBLEMS
    } else {
        exit::OK
    })
}

// ---------------------------------------------------------------- lint, check

/// The page `dfw check --setup` hands to the upstream launcher so it has something to detect.
const SETUP_PAGE: &str = "<!doctype html><html lang=\"en\"><title>x</title><p>x</p></html>";

/// A file named on the command line that does not exist: nothing was checked, so it must not look
/// like a pass.
fn no_missing_file(root: &Path, targets: &[String]) -> Result<(), DfwError> {
    let missing = missing_files(root, targets);
    if missing.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(format!(
        "No such file: {}. Nothing was checked.",
        missing.join(", ")
    )))
}

/// `dfw lint [files...]` (dfw's own lint only) and `dfw check [files...|--url <u>]` (every tool).
fn check(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let is_check = a.pos(0) == Some(command::CHECK);
    let root = ctx.project()?;
    // `--url` alone never gets here (`require_flag_values`).
    let url = a.text("url").filter(|u| !u.is_empty()).map(str::to_string);
    let mut files: Vec<String> = a.positionals.iter().skip(1).cloned().collect();
    // "--strict <file>": the file is a target, not the flag's value.
    if let Some(ArgValue::Text(file)) = a.get(flag_key::STRICT) {
        files.push(file.clone());
    }
    if url.is_none() {
        no_missing_file(&root, &files)?;
    }
    let targets: Option<Vec<String>> = match url.clone() {
        Some(u) => Some(vec![u]),
        None if !files.is_empty() => Some(files),
        None => None,
    };
    let setup = a.truthy("setup");
    let config = load_config(Some(&root))?;
    if setup {
        let page = project_paths(&root).checks.join(file::SETUP_PAGE);
        write_atomic_inside(&root, &page, SETUP_PAGE)?;
        let done = setup_engine(
            &env_map(&config),
            &page.to_string_lossy(),
            &impeccable_engine,
            &launch,
        )?;
        // A setup that was refused or failed is not a success.
        if !done.ok {
            return Err(DfwError::new(done.text));
        }
        ctx.say(&done.text);
        return Ok(0);
    }
    let opts = CheckOptions {
        timeout_ms: Some(num_or(a, "timeout", 60000.0) as u64),
        tools: if is_check { None } else { Some(&["dfw"]) },
    };
    let mut results = run_checks(&root, targets.as_deref(), &config, opts)?;
    // Rendered accessibility (axe) on the whole design or a URL; per-file runs stay fast and static.
    if is_check && !a.truthy("no-a11y") && (url.is_some() || targets.is_none()) {
        let a11y = A11yOptions {
            url: url.clone(),
            screens: None,
            states: a.truthy("states"),
            themes: a.truthy("themes"),
        };
        results.push(a11y_check(&root, &a11y)?.to_json());
    }
    if is_check && a.truthy("lighthouse") {
        let Some(url) = &url else {
            return usage("--lighthouse needs --url <running app> (verify phase).");
        };
        results.push(run_lighthouse(url, 240_000));
    }
    record_checks(&results);
    let report = format_report(&results, num_or(a, "max", 60.0) as usize);
    if a.truthy("json") {
        out(&to_json_pretty(
            &json!({ (check_key::RESULTS): results, (check_key::TALLY): report.tally(), (check_key::UNVERIFIED): report.unverified }),
        ));
    } else {
        ctx.say(&report.text);
    }
    Ok(check_exit_code(&report, a.truthy("strict")))
}

/// The `dfw.checks` telemetry event: the number of findings of each tool that ran (a tool off
/// the telemetry list is left out).
pub(super) fn record_checks(results: &[Value]) {
    let tools = results
        .iter()
        .filter_map(|r| {
            let tool = CheckTool::new(r.get(result_key::TOOL).and_then(Value::as_str)?)?;
            let findings = r
                .get(result_key::FINDINGS)
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            Some(CheckCount {
                tool,
                findings: u32::try_from(findings).unwrap_or(u32::MAX),
            })
        })
        .collect();
    telemetry::record(Event::Checks { tools });
}

/// `__debug lint <file> [--as html|screen|component|css|tokens|states] [--rel <path>]
/// [--root <project>] [--base <tokens.json>]`: the findings of one lint function as compact
/// JSON (`--as tokens` on text that is not JSON prints `{"error":true}`).
pub(super) fn debug_lint(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let Some(file) = a.pos(2) else {
        return usage("Usage: dfw __debug lint <file> [--as html|screen|component|css|tokens|states] [--rel <path>] [--root <project>] [--base <tokens.json>]");
    };
    let text = js::read_text(Path::new(file))?;
    let rel = a.text("rel").unwrap_or(file);
    let findings = match a.text("as").unwrap_or("html") {
        "html" => lint_html(&ctx.project()?.places, rel, &text),
        "component" => lint_component_file(&ctx.project()?.places, rel, &text),
        "css" => lint_css(rel, &text),
        "screen" => {
            let root = ctx.project()?;
            lint_screen(&root, rel, &text, &load_components(&root)?)?
        }
        "states" => state_coverage(&ctx.project()?, rel, &text)?,
        "tokens" => {
            let Ok(tree) = serde_json::from_str::<Value>(&text) else {
                out("{\"error\":true}");
                return Ok(0);
            };
            let base = match a.text("base") {
                Some(base) => Some(js::read_json(Path::new(base), None)?),
                None => None,
            };
            lint_tokens(rel, &tree, base.as_ref())
        }
        other => return usage(&format!("Unknown lint \"{other}\"")),
    };
    out(&to_json_compact(&Value::Array(findings)));
    Ok(0)
}

// ---------------------------------------------------------------- system

/// `dfw system <subcommand>`: one function per subcommand.
fn system(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let a = &ctx.args;
    match sub(ctx, "list").as_str() {
        "presets" => system_presets(ctx),
        sub::INIT => system_init_cmd(ctx, &root),
        "ref" => system_ref(ctx),
        sub::INVENTORY => system_inventory(ctx, &root),
        "options" => {
            let kept = kept_fonts(&root, &rest(ctx), a);
            let themes = system_options(&root, &rest(ctx), fonts_arg(a))?;
            kept.iter().for_each(|line| ctx.say(line));
            ctx.say(&format!("Option themes: {}. Compare them in the studio (theme menu / \"Themes\" toggle), then: dfw system choose <preset>.", themes.join(", ")));
            Ok(0)
        }
        "choose" => {
            let name = a.pos(2).unwrap_or("undefined");
            let kept = kept_fonts(&root, &[name.to_string()], a);
            let chosen = system_choose(&root, name, fonts_arg(a), a.truthy("force"))?;
            kept.iter().for_each(|line| ctx.say(line));
            ctx.say(&format!("Tokens now come from \"{chosen}\". Adapt {} to the direction, then review the Design System page.", root.design(in_design::TOKENS_JSON)));
            Ok(0)
        }
        "audit" => system_audit(ctx, &root),
        "list" => system_list(ctx, &root),
        _ => usage("Usage: dfw system init|inventory|ref|presets|options|choose|audit|list"),
    }
}

/// `dfw system presets`: each preset with its short description.
fn system_presets(ctx: &Ctx) -> Result<i32, DfwError> {
    let lines: Vec<String> = list_presets()?
        .iter()
        .map(|(name, description)| {
            format!(
                "{} {}",
                js::pad_end(name, 12),
                short_description(description)
            )
        })
        .collect();
    ctx.say(&lines.join("\n"));
    Ok(0)
}

/// `dfw system init [--preset <p>] [--style <s>] [--fonts ...] [--force]`.
fn system_init_cmd(ctx: &Ctx, root: &Project) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.truthy("only") {
        return usage(&format!("--only was removed: components are no longer copied from the kit. List what the product needs in {} and design each master; read a kit master for its states with \"dfw system ref <name>\".", root.design(in_design::INVENTORY)));
    }
    let r = system_init(
        root,
        &InitOptions {
            preset: flag(a, "preset"),
            style: flag(a, "style"),
            fonts: fonts_arg(a).to_string(),
            force: a.truthy("force"),
        },
    )?;
    ctx.say(&format!("Design system from \"{}\": tokens {}; {}. No components were copied. Next: list every component the product needs (name, purpose, usedBy, states) in {}, then design each master for this product (\"dfw system ref <name>\" shows a kit master as a states checklist).",
        r.preset,
        if r.tokens_written { "written" } else { "kept (pass --force to replace)" },
        if r.inventory_created { format!("{} created", root.design(in_design::INVENTORY)) } else { "inventory kept".to_string() },
        root.design(in_design::INVENTORY)));
    Ok(0)
}

/// `dfw system ref [<name>] [--json]`: one kit master, or the list of them.
fn system_ref(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if let Some(name) = a.pos(2).filter(|n| !n.is_empty()) {
        ctx.say(&kit_ref(name)?);
        return Ok(0);
    }
    let refs = kit_refs()?;
    if a.truthy("json") {
        out(&to_json_pretty(&Value::Array(
            refs.iter().map(|r| r.to_json()).collect(),
        )));
        return Ok(0);
    }
    let lines: Vec<String> = refs
        .iter()
        .map(|r| {
            let mut parts = Vec::new();
            if !r.variants.is_empty() {
                parts.push(format!("variants: {}", r.variants));
            }
            if !r.sizes.is_empty() {
                parts.push(format!("sizes: {}", r.sizes));
            }
            if !r.states.is_empty() {
                parts.push(format!("states: {}", r.states.join(", ")));
            }
            format!("{} {}", js::pad_end(&r.name, 14), parts.join("  "))
        })
        .collect();
    ctx.say(&format!("Starter-kit references (read-only; design your own master, never copy):\n{}\nRead one: dfw system ref <name>", lines.join("\n")));
    Ok(0)
}

/// `dfw system list [--json]`: the components and their variants, sizes and props.
fn system_list(ctx: &Ctx, root: &Project) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let summary = system_summary(root)?;
    if a.truthy("json") {
        out(&to_json_pretty(&summary));
        return Ok(0);
    }
    let strings = |c: &Value, key: &str| -> Vec<String> {
        c[key]
            .as_array()
            .map(|l| l.iter().map(|v| js::to_string(Some(v))).collect())
            .unwrap_or_default()
    };
    let lines: Vec<String> = summary["components"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let mut parts = Vec::new();
            for (key, label, sep) in [
                ("variants", "variants", "|"),
                ("sizes", "sizes", "|"),
                ("props", "props", ", "),
            ] {
                let values = strings(c, key);
                if !values.is_empty() {
                    parts.push(format!("{label}: {}", values.join(sep)));
                }
            }
            format!(
                "{} {}",
                js::pad_end(&js::to_string(c.get(component::NAME)), 14),
                parts.join("  ")
            )
        })
        .collect();
    let text = lines.join("\n");
    ctx.say(if text.is_empty() {
        "No components yet (dfw system init)."
    } else {
        &text
    });
    Ok(0)
}

/// A preset description without its fixed opening and its "Generated by" tail.
fn short_description(description: &str) -> &str {
    let mut text = description;
    if let Some(after) = text.strip_prefix("dfw starter preset \"") {
        if let Some(end) = after.find('"').filter(|end| *end > 0) {
            if let Some(tail) = after[end..].strip_prefix("\". ") {
                text = tail;
            }
        }
    }
    match text.find(" Generated by") {
        Some(cut) => &text[..cut],
        None => text,
    }
}

fn system_inventory(ctx: &Ctx, root: &Project) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let inv = load_inventory(root)?;
    let findings = inventory_findings(root)?;
    if a.truthy("json") {
        out(&to_json_pretty(
            &json!({ (inventory_out::INVENTORY): inv, (inventory_out::FINDINGS): findings }),
        ));
        return Ok(0);
    }
    let components = inv
        .as_ref()
        .and_then(|i| i.get(component::COMPONENTS))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let rows: Vec<String> = components
        .iter()
        .map(|c| {
            let used_by = c
                .get(component::USED_BY)
                .and_then(Value::as_array)
                .map_or(String::new(), |u| js::join(u, ", "));
            let purpose = c
                .get(component::PURPOSE)
                .filter(|p| js::truthy(Some(p)))
                .map_or(String::new(), |p| js::to_string(Some(p)));
            format!(
                "{} {} {purpose}",
                js::pad_end(&js::to_string(c.get(component::NAME)), 16),
                js::pad_end(&used_by, 28)
            )
        })
        .collect();
    let table = if rows.is_empty() {
        format!("Inventory is empty: {}", root.design(in_design::INVENTORY))
    } else {
        rows.join("\n")
    };
    let notes = if findings.is_empty() {
        "\n\nInventory and masters agree.".to_string()
    } else {
        let lines: Vec<String> = findings
            .iter()
            .map(|x| {
                format!(
                    "- [{}] ({}) {}: {}",
                    level_label(x),
                    js::to_string(x.get(finding::RULE)),
                    js::to_string(x.get(finding::FILE)),
                    js::to_string(x.get(finding::MESSAGE))
                )
            })
            .collect();
        format!("\n\n{}", lines.join("\n"))
    };
    ctx.say(&format!("{table}{notes}"));
    Ok(if has_error(&findings) {
        exit::PROBLEMS
    } else {
        exit::OK
    })
}

// ---------------------------------------------------------------- style

fn style(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let a = &ctx.args;
    let text = |v: &Value, key: &str| js::to_string(v.get(key));
    let limit = |list: Vec<Value>| -> Vec<Value> {
        let end = slice_end(list.len(), num_or(a, "limit", 5.0));
        list.into_iter().take(end).collect()
    };
    match sub(ctx, "list").as_str() {
        "list" => {
            let lines: Vec<String> = list_styles()?
                .iter()
                .map(|g| format!("{} {}", js::pad_end(&text(g, "id"), 20), text(g, "concept")))
                .collect();
            ctx.say(&lines.join("\n"));
        }
        "search" => {
            let lines: Vec<String> = limit(search_styles(&rest(ctx).join(" "))?)
                .iter()
                .map(|g| {
                    format!(
                        "{} score {}  {}",
                        js::pad_end(&text(g, "id"), 20),
                        text(g, "score"),
                        text(g, "concept")
                    )
                })
                .collect();
            let found = lines.join("\n");
            ctx.say(if found.is_empty() { "No match." } else { &found });
        }
        "show" => {
            let g = get_style(a.pos(2).unwrap_or("undefined"))?;
            if a.truthy("json") {
                out(&to_json_pretty(&g));
            } else {
                ctx.say(&format_style(&g));
            }
        }
        "match" => {
            let brief_arg = flag(a, "brief").unwrap_or_else(|| root.design(in_design::BRIEF));
            let file = resolve(root.join(brief_arg));
            let brief = js::read_json(&file, Some(Value::Null))?;
            if !js::truthy(Some(&brief)) {
                return usage(&format!("Brief not found: {} (template: dfw init creates {}).", relative_path(&root, &file), root.design(in_design::BRIEF)));
            }
            let res = limit(match_styles(&brief)?);
            if a.truthy("json") {
                out(&to_json_pretty(&Value::Array(res)));
                return Ok(0);
            }
            let wanted: Vec<String> = brief
                .get(style_key::PERSONALITY)
                .and_then(Value::as_object)
                .map(js::entries)
                .unwrap_or_default()
                .into_iter()
                .map(|(k, v)| {
                    let ends = AXES.iter().find(|(axis, _)| axis == k).map(|(_, e)| *e);
                    let end = |i: usize| ends.map_or("undefined", |e| e[i]);
                    format!("{k} {} ({}→{})", js::to_string(Some(v)), end(0), end(1))
                })
                .collect();
            let mut lines = vec![format!("Personality wanted: {}", wanted.join(", "))];
            for r in &res {
                let list = |key: &str| r[key].as_array().cloned().unwrap_or_default();
                let (mismatches, matches, notes) =
                    (list("mismatches"), list("matches"), list("notes"));
                let mut line = format!(
                    "{}%  {} {}",
                    js::pad_start(&text(r, "fit"), 3),
                    js::pad_end(&text(r, "id"), 20),
                    if mismatches.is_empty() {
                        "close on every axis".to_string()
                    } else {
                        format!("differs: {}", js::join(&mismatches, "; "))
                    }
                );
                if !matches.is_empty() {
                    line.push_str(&format!(" · keywords: {}", js::join(&matches, ", ")));
                }
                if !notes.is_empty() {
                    line.push_str(&format!(" · {}", js::join(&notes, ", ")));
                }
                lines.push(line);
            }
            ctx.say(&lines.join("\n"));
        }
        "apply" => {
            let id = a.pos(2).unwrap_or("undefined");
            let r = apply_style(&root, id, fonts_arg(a), a.truthy("force"))?;
            build_tokens(&root)?;
            build_system(&root)?;
            // The argument, not the guide's own id: a project guide file is not in the library.
            let has_motifs = get_style(id)?
                .get(style_key::MOTIFS)
                .and_then(Value::as_array)
                .is_some_and(|m| !m.is_empty());
            ctx.say(&format!("Applied style \"{}\" (fonts: {} / {} / {}). Wrote {}, {}, {}{}.",
                r.id, text(&r.fonts, "display"), text(&r.fonts, "body"), text(&r.fonts, "mono"),
                root.design(in_design::TOKENS_JSON), root.design(in_design::HEAD), root.design(in_design::STYLE),
                if has_motifs { format!(", {}", root.places.component(MOTIF_FILE)) } else { String::new() }));
        }
        _ => return usage("Usage: dfw style list | search <words> | match [--brief f] | show <id> [--json] | apply <id|file.json> [--fonts latin] [--force]"),
    }
    Ok(0)
}

// ---------------------------------------------------------------- type, palette

fn type_scale(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.pos(1) != Some("scale") {
        return usage("Usage: dfw type scale --base 16 --ratio 1.2 --display-ratio 1.333 [--from 28] [--write]");
    }
    let root = ctx.project()?;
    let from = if a.truthy("from") {
        num(a, "from")
    } else {
        None
    };
    let ts = color::type_scale(
        num_or(a, "base", 16.0),
        num_or(a, "ratio", 1.2),
        num_or(a, "display-ratio", 1.333),
        from,
    );
    let write = a.truthy("write");
    if write {
        refuse_locked_design(&root)?;
        let file = project_paths(&root).tokens_json;
        let mut t = js::read_json(&file, None)?;
        let old_font = t
            .get(token_key::FONT)
            .filter(|f| js::truthy(Some(f)))
            .cloned();
        let mut font = old_font
            .and_then(|f| f.as_object().cloned())
            .unwrap_or_default();
        let mut size = Map::new();
        size.insert(token_key::TYPE.into(), json!("dimension"));
        if let Some(old) = font.get(token_key::SIZE).and_then(Value::as_object) {
            for (k, v) in js::entries(old) {
                size.insert(k.clone(), v.clone());
            }
        }
        for (k, v) in ts.ui.iter().chain(&ts.display) {
            size.insert(
                (*k).into(),
                json!({ (token_key::VALUE): { (token_key::AMOUNT): js::num(*v), (token_key::UNIT): "px" } }),
            );
        }
        size["md"][token_key::DESCRIPTION] = json!(format!(
            "Body. Scale: base {}, UI ratio {}, display ratio {}.",
            js::number(ts.base),
            js::number(ts.ratio),
            js::number(ts.display_ratio)
        ));
        font.insert(token_key::SIZE.into(), Value::Object(size));
        match t.as_object_mut() {
            Some(tree) => tree.insert(token_key::FONT.into(), Value::Object(font)),
            None => {
                return Err(DfwError::internal(format!(
                    "{} is not a JSON object.",
                    root.design(in_design::TOKENS_JSON)
                )))
            }
        };
        write_json_inside(&root, &file, &js::key_order(t))?;
        build_tokens(&root)?;
    }
    let row = |steps: &[(&str, f64)]| -> String {
        let parts: Vec<String> = steps
            .iter()
            .map(|(k, v)| format!("{k} {}", js::number(*v)))
            .collect();
        parts.join(" · ")
    };
    ctx.say(&format!(
        "UI: {}\nDisplay: {}{}",
        row(&ts.ui),
        row(&ts.display),
        if write {
            format!("\nWritten to {}.", root.design(in_design::TOKENS_JSON))
        } else {
            String::new()
        }
    ));
    Ok(0)
}

fn palette(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.pos(1) != Some("build") {
        return usage("Usage: dfw palette build --brand <hex|hue> [--chroma 0.14] --neutral-hue <h> --tint 0.01 [--signature <hue>|--harmony analogous|complementary|split-complementary|triadic] [--accent brand|signature|neutral] [--names brand,neutral,signature] [--dark] [--json]");
    }
    let brand = flag(a, "brand").unwrap_or_default();
    let mut seeds = Seeds {
        neutral_hue: num(a, "neutral-hue"),
        neutral_tint: Some(num(a, "tint").unwrap_or(0.01)),
        accent_from: a
            .get(flag_key::ACCENT)
            .map(|_| flag(a, flag_key::ACCENT).unwrap_or_default()),
        dark: a.truthy("dark"),
        warm_surface: a.truthy("warm-surface"),
        ..Seeds::default()
    };
    if brand.starts_with('#') {
        seeds.brand_hex = Some(brand);
        seeds.brand_chroma = num(a, "chroma");
    } else {
        seeds.brand_hue = num(a, "brand");
        seeds.brand_chroma = Some(num(a, "chroma").unwrap_or(0.14));
        if seeds.brand_hue.is_none_or(f64::is_nan) {
            return usage("--brand needs a hex colour or an OKLCH hue (0-360).");
        }
    }
    let chroma = num(a, "signature-chroma");
    if a.get(flag_key::SIGNATURE).is_some() {
        seeds.signature = Some(Signature {
            hue: num(a, "signature"),
            chroma,
            ..Signature::default()
        });
    } else if let Some(harmony) = flag(a, "harmony") {
        seeds.signature = Some(Signature {
            harmony: Some(harmony),
            chroma,
            ..Signature::default()
        });
    }
    let names_arg = flag(a, "names").unwrap_or_else(|| "brand,neutral,signature".to_string());
    let mut names = names_arg.split(',').map(str::to_string);
    let names = Names {
        brand: names.next(),
        neutral: names.next(),
        signature: names.next(),
    };
    let pal = color::build_palette(&seeds, &names);
    if a.truthy("json") {
        out(&to_json_pretty(&pal));
        return Ok(0);
    }
    let pairs = |v: &Value, sep: &str| -> String {
        let parts: Vec<String> = v
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| format!("{k} {}", js::to_string(Some(v))))
            .collect();
        parts.join(sep)
    };
    let mut lines: Vec<String> = Vec::new();
    for (name, ramp) in pal["ramps"].as_object().into_iter().flatten() {
        lines.push(format!("{} {}", js::pad_end(name, 14), pairs(ramp, "  ")));
    }
    lines.push("Roles:".into());
    for (k, v) in pal["roles"].as_object().into_iter().flatten() {
        lines.push(format!(
            "  {} {}",
            js::pad_end(k, 14),
            js::to_string(Some(v))
        ));
    }
    lines.push("Status:".into());
    lines.push(format!("  {}", pairs(&pal["status"], "  ")));
    for n in pal["notes"].as_array().into_iter().flatten() {
        lines.push(format!("Note: {}", js::to_string(Some(n))));
    }
    lines.push("Next: put the ramps in color.palette.* with usage rules, roles as aliases, then \"dfw system audit\".".into());
    ctx.say(&lines.join("\n"));
    Ok(0)
}

// ---------------------------------------------------------------- blueprint, icons, fonts

fn blueprint(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let a = &ctx.args;
    let m = js::read_json(&project_paths(&root).manifest, Some(json!({})))?;
    let wanted = a.pos(1).filter(|w| !w.is_empty() && *w != "list");
    let screens: Vec<&Value> = manifest::items(m.get(key::SCREENS))
        .iter()
        .filter(|x| match wanted {
            Some(id) => x.get(key::ID).and_then(Value::as_str) == Some(id),
            None => !js::to_string(x.get(key::ID)).starts_with('_'),
        })
        .collect();
    if a.truthy("json") {
        let list: Vec<Value> = screens
            .iter()
            .map(|x| {
                let mut item = Map::new();
                for key in [key::ID, key::TITLE] {
                    if let Some(v) = x.get(key) {
                        item.insert(key.into(), v.clone());
                    }
                }
                let blueprint = x.get(key::BLUEPRINT).filter(|b| js::truthy(Some(b)));
                item.insert(
                    key::BLUEPRINT.into(),
                    blueprint.cloned().unwrap_or(Value::Null),
                );
                Value::Object(item)
            })
            .collect();
        out(&to_json_pretty(&Value::Array(list)));
        return Ok(0);
    }
    let blocks: Vec<String> = screens.iter().map(|x| blueprint_text(x)).collect();
    let text = blocks.join("\n\n");
    ctx.say(if text.is_empty() {
        "No screens."
    } else {
        &text
    });
    Ok(0)
}

/// One region of a blueprint as text: `<priority> <name>: <content>`, each part only when it is
/// there (a region written as a text is its name; `dfw lint` asks for the object).
fn region_text(r: &Value) -> String {
    if !r.is_object() {
        return js::to_string(Some(r));
    }
    let text = |k: &str| {
        js::present(r.get(k))
            .map(|v| js::to_string(Some(v)))
            .filter(|t| !t.is_empty())
    };
    let head: Vec<String> = [plan::PRIORITY, plan::NAME]
        .iter()
        .filter_map(|k| text(k))
        .collect();
    let head = if head.is_empty() {
        UNSET.to_string()
    } else {
        head.join(" ")
    };
    match text(plan::CONTENT) {
        Some(content) => format!("{head}: {content}"),
        None => head,
    }
}

/// What `dfw blueprint` shows for a part the blueprint does not have.
const UNSET: &str = "?";

/// One screen's blueprint as text.
fn blueprint_text(x: &Value) -> String {
    let s =
        |v: Option<&Value>| js::present(v).map_or(UNSET.to_string(), |v| js::to_string(Some(v)));
    let or = |v: Option<&Value>, fallback: &str| {
        v.filter(|v| js::truthy(Some(v)))
            .map_or(fallback.to_string(), |v| js::to_string(Some(v)))
    };
    let id = s(x.get(key::ID));
    let Some(b) = x.get(key::BLUEPRINT).filter(|b| js::truthy(Some(b))) else {
        return format!("{id}: NO BLUEPRINT");
    };
    let list = |key: &str| {
        b.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let data = |key: &str| or(b.get(plan::DATA).and_then(|d| d.get(key)), UNSET);
    let mut lines = vec![
        format!(
            "{id} · {} · layout {}",
            or(x.get(key::TITLE), ""),
            s(b.get(plan::LAYOUT))
        ),
        format!("  goal: {}", s(b.get(plan::GOAL))),
    ];
    if js::truthy(b.get(plan::PRIMARY_ACTION)) {
        lines.push(format!(
            "  primary action: {}",
            s(b.get(plan::PRIMARY_ACTION))
        ));
    }
    lines.push(format!(
        "  above the fold: {}",
        js::join(&list(plan::ABOVE_FOLD), "; ")
    ));
    for r in list(plan::REGIONS) {
        lines.push(format!("  region {}", region_text(&r)));
    }
    lines.push(format!(
        "  data: empty → {} | typical → {} | max → {}",
        data("empty"),
        data("typical"),
        data("max")
    ));
    lines.push(format!("  feedback: {}", s(b.get(plan::FEEDBACK))));
    lines.join("\n")
}

fn icons(ctx: &Ctx) -> Result<i32, DfwError> {
    let root = ctx.project()?;
    let a = &ctx.args;
    match sub(ctx, "list").as_str() {
        "search" => {
            let hits = search_icons(
                &icon_bundle()?,
                &rest(ctx).join(" "),
                num_or(a, "limit", 20.0),
            );
            let lines: Vec<String> = hits
                .iter()
                .map(|i| format!("{} {}", js::pad_end(&i.name, 24), i.tags.join(", ")))
                .collect();
            let text = lines.join("\n");
            ctx.say(if text.is_empty() { "No match." } else { &text });
        }
        "add" => {
            let r = add_icons(&root, &rest(ctx))?;
            let mut lines = vec![format!(
                "Added {} icon(s) to {}/.",
                r.added.len(),
                root.design(in_design::ICONS)
            )];
            for m in &r.missing {
                let similar = r
                    .suggestions
                    .iter()
                    .find(|(name, _)| name == m)
                    .map(|(_, names)| names.join(", "))
                    .filter(|names| !names.is_empty());
                lines.push(format!(
                    "  {m}: not found{}",
                    similar.map_or(String::new(), |names| format!(" (try: {names})"))
                ));
            }
            ctx.say(&lines.join("\n"));
            if !r.missing.is_empty() {
                return Ok(exit::PROBLEMS);
            }
        }
        "list" => {
            let dir = project_paths(&root).icons;
            let names: Vec<String> = dir_names(&dir)?
                .iter()
                .filter_map(|f| f.strip_suffix(".svg").map(str::to_string))
                .collect();
            let text = names.join(" ");
            ctx.say(if text.is_empty() { "(none)" } else { &text });
        }
        _ => return usage("Usage: dfw icons search <words> | add <names...> | list"),
    }
    Ok(0)
}

fn fonts(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.pos(1) != Some(sub::CHECK) || a.positionals.len() < 3 {
        return usage("Usage: dfw fonts check <family...>  (quote names with spaces)");
    }
    let mut res = Vec::new();
    for family in rest(ctx) {
        res.push(font_subsets(&family)?);
    }
    if a.truthy("json") {
        out(&to_json_pretty(&Value::Array(
            res.iter().map(|r| r.to_json()).collect(),
        )));
        return Ok(0);
    }
    let lines: Vec<String> = res
        .iter()
        .map(|r| {
            if r.ok {
                let vietnamese = r.subsets.iter().any(|s| s == "vietnamese");
                format!(
                    "{}: {}{}",
                    r.family,
                    r.subsets.join(", "),
                    if vietnamese {
                        ""
                    } else {
                        "  (NO vietnamese subset)"
                    }
                )
            } else {
                let why = r.error.as_ref().filter(|e| !e.is_empty());
                format!(
                    "{}: not found on Google Fonts{}",
                    r.family,
                    why.map_or(String::new(), |e| format!(" ({e})"))
                )
            }
        })
        .collect();
    ctx.say(&lines.join("\n"));
    Ok(0)
}

// ---------------------------------------------------------------- __debug helpers

/// `__debug compose <file> [--base <path to design/>] [--root <project>]`:
/// `JSON.stringify(composeHtml(root, text, { designBase }))`. With `--parse`:
/// `JSON.stringify(parseComponentFile(text, file))`.
pub(super) fn debug_compose(ctx: &Ctx) -> Result<i32, DfwError> {
    let file = ctx.args.pos(2).ok_or_else(|| {
        DfwError::new("Usage: dfw __debug compose <file> [--base <path>] [--parse]")
    })?;
    let text = js::read_text(&resolve(file))?;
    if ctx.args.truthy("parse") {
        let defs: Vec<Value> = parse_component_file(&text, file)
            .iter()
            .map(|d| d.to_json())
            .collect();
        out(&to_json_compact(&Value::Array(defs)));
        return Ok(0);
    }
    let composed = compose_html(
        &ctx.project()?,
        &text,
        ComposeOptions {
            lib: None,
            design_base: ctx.args.text("base"),
            prop_values: false,
        },
    )?;
    out(&to_json_compact(&composed.to_json()));
    Ok(0)
}

/// Numbers rounded to nine decimals, so the last bits of a float (which differ between math
/// libraries) do not show; the golden test rounds the recorded result the same way.
fn rounded(value: Value) -> Value {
    match value {
        Value::Number(n) => {
            let fixed = js::to_fixed(n.as_f64().unwrap_or(f64::NAN), 9);
            js::num(fixed.parse().unwrap_or(f64::NAN))
        }
        Value::Array(items) => Value::Array(items.into_iter().map(rounded).collect()),
        Value::Object(map) => {
            Value::Object(map.into_iter().map(|(k, v)| (k, rounded(v))).collect())
        }
        other => other,
    }
}

fn ramp_from(value: &Value) -> Ramp {
    let mut steps: [String; 11] = Default::default();
    for (slot, step) in steps.iter_mut().zip(color::STEPS) {
        *slot = js::to_string(value.get(step.to_string()));
    }
    Ramp(steps)
}

/// `__debug color <function> <args...>`: call a function of design/color with the arguments
/// (each JSON, or a plain string) and print the result as JSON.
pub(super) fn debug_color(ctx: &Ctx) -> Result<i32, DfwError> {
    let name = ctx.args.pos(2).unwrap_or_default();
    let args: Vec<Value> = ctx
        .args
        .positionals
        .iter()
        .skip(3)
        .map(|a| serde_json::from_str(a).unwrap_or_else(|_| Value::String(a.clone())))
        .collect();
    let arg = |i: usize| args.get(i);
    let text = |i: usize| js::to_string(arg(i));
    let number = |v: Option<&Value>| js::to_number(v);
    let field = |i: usize, key: &str| arg(i).and_then(|v| v.get(key));
    let field_or = |i: usize, key: &str, fallback: f64| {
        js::present(field(i, key)).map_or(fallback, |v| number(Some(v)))
    };
    let floats = |values: &[f64]| Value::Array(values.iter().map(|v| js::num(*v)).collect());
    let steps = |list: &[(&str, f64)]| -> Value {
        Value::Object(
            list.iter()
                .map(|(k, v)| (k.to_string(), js::num(*v)))
                .collect(),
        )
    };
    let result = match name {
        "hexToRgb" => floats(&color::hex_to_rgb(&text(0))),
        "rgbToHex" => {
            let c = |i: usize| number(arg(0).and_then(|v| v.get(i)));
            json!(color::rgb_to_hex([c(0), c(1), c(2)]))
        }
        "hexToOklch" => {
            let o = color::hex_to_oklch(&text(0));
            json!({ (debug_key::L): js::num(o.l), (debug_key::C): js::num(o.c), (debug_key::H): js::num(o.h) })
        }
        "oklchToHex" => json!(color::oklch_to_hex(Oklch {
            l: number(field(0, debug_key::L)),
            c: number(field(0, debug_key::C)),
            h: number(field(0, debug_key::H)),
        })),
        "luminance" => js::num(color::luminance(&text(0))),
        "contrast" => js::num(color::contrast(&text(0), &text(1))),
        "hueDistance" => js::num(color::hue_distance(number(arg(0)), number(arg(1)))),
        "ramp" => color::ramp(
            number(field(0, "hue")),
            number(field(0, "chroma")),
            field_or(0, "hueShift", 0.0),
        )
        .to_json(),
        "neutralRamp" => {
            color::neutral_ramp(number(field(0, "hue")), field_or(0, "tint", 0.01)).to_json()
        }
        "stepFor" => {
            let ramp = ramp_from(arg(0).unwrap_or(&Value::Null));
            let from_light = field(3, "from").and_then(Value::as_str) != Some("dark");
            js::num(color::step_for(&ramp, &text(1), number(arg(2)), from_light))
        }
        "buildPalette" => {
            let seeds = Seeds::from_value(arg(0).unwrap_or(&Value::Null));
            let name = |key: &str| field(1, key).map(|v| js::to_string(Some(v)));
            color::build_palette(
                &seeds,
                &Names {
                    brand: name("brand"),
                    neutral: name("neutral"),
                    signature: name("signature"),
                },
            )
        }
        "auditColors" => {
            let exceptions: Vec<String> = field(1, "exceptions")
                .and_then(Value::as_array)
                .map(|l| l.iter().map(|v| js::to_string(Some(v))).collect())
                .unwrap_or_default();
            Value::Array(color::audit_colors(
                arg(0).unwrap_or(&Value::Null),
                &exceptions,
            ))
        }
        "typeScale" => {
            let ts = color::type_scale(
                field_or(0, "base", 16.0),
                field_or(0, "ratio", 1.2),
                field_or(0, "displayRatio", 1.333),
                field(0, "displayFrom").map(|v| number(Some(v))),
            );
            json!({ (debug_key::UI): steps(&ts.ui), (debug_key::DISPLAY): steps(&ts.display), (debug_key::RATIO): js::num(ts.ratio), (debug_key::DISPLAY_RATIO): js::num(ts.display_ratio), (debug_key::BASE): js::num(ts.base) })
        }
        "auditTypeScale" => {
            let surface = field(1, "surface").map_or("product".to_string(), |v| js::to_string(Some(v)));
            Value::Array(color::audit_type_scale(
                arg(0).unwrap_or(&Value::Null),
                field_or(1, "body", 16.0),
                &surface,
            ))
        }
        _ => return usage("Usage: dfw __debug color <hexToRgb|rgbToHex|hexToOklch|oklchToHex|luminance|contrast|hueDistance|ramp|neutralRamp|stepFor|buildPalette|auditColors|typeScale|auditTypeScale> <args...>"),
    };
    out(&to_json_compact(&rounded(result)));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_blueprint_never_shows_undefined() {
        let x = json!({
            "id": "search",
            "blueprint": {
                "goal": "find",
                "regions": ["query", { "name": "intro", "priority": 1 }, { "priority": 2, "name": "grid", "content": "items" }, {}],
                "aboveFold": ["top"]
            }
        });
        let text = blueprint_text(&x);
        assert!(!text.contains("undefined"), "{text}");
        for line in [
            "search ·  · layout ?",
            "  region query",
            "  region 1 intro",
            "  region 2 grid: items",
            "  region ?",
            "  feedback: ?",
        ] {
            assert!(text.lines().any(|l| l == line), "{line:?} in {text}");
        }
    }
}
