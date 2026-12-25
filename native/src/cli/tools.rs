//! Tooling commands of `core/lib/cli.mjs`: inspector, mcp, install, uninstall, setup, doctor, stack, handoff
//! (`cmdInspector`, `cmdDoctor`, `cmdHandoff`). Lighthouse has no command of its own: it runs inside `check`.

use std::path::Path;

use serde_json::{json, Value};

use super::word::{self, command};
use super::{flag_key, of_screens, tracking, typed_flags, Ctx, Handler};
use crate::browser::download::install_browser;
use crate::core::config::{set_config_value, Scope};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::marketplace::scope;
use crate::core::paths::{dfw_paths, rel, resolve, Project};
use crate::core::project;
use crate::core::util::{out, read_json, to_json_compact, to_json_pretty, ArgValue, Args};
use crate::tools::binary::install_binary;
use crate::tools::doctor::doctor_checks;
use crate::tools::inspector::{
    format_plan, insp_key, inspector_setup, parse_insp_path, plan_key, PACKAGE, VERSION,
};
use crate::tools::install::{install, uninstall, InstallOptions};

/// The commands of this group. `mcp`, `stack` and `handoff` are at the end of the file.
pub fn commands() -> Vec<(&'static str, Handler)> {
    vec![
        (command::INSPECTOR, inspector as Handler),
        (command::MCP, mcp as Handler),
        (command::INSTALL, cmd_install as Handler),
        (command::UNINSTALL, cmd_uninstall as Handler),
        (command::SETUP, setup as Handler),
        (command::DOCTOR, doctor as Handler),
        (command::STACK, stack as Handler),
        (command::HANDOFF, handoff as Handler),
    ]
}

/// `a.<key> || fallback` for a value flag (alone it never gets here: `require_flag_values`).
fn flag_or(a: &Args, key: &str, fallback: &str) -> String {
    a.text(key)
        .filter(|t| !t.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// The value of a flag, when it has one.
fn text_of(a: &Args, key: &str) -> Option<String> {
    a.text(key).filter(|t| !t.is_empty()).map(str::to_string)
}

/// `dfw inspector setup [--write] [--json]` (`cmdInspector`).
fn inspector(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    if a.pos(1).filter(|s| !s.is_empty()).unwrap_or("setup") != "setup" {
        return Err(DfwError::new(
            "Usage: dfw inspector setup [--write] [--json]",
        ));
    }
    let write = a.truthy("write");
    let (mut plan, written) = inspector_setup(&ctx.project()?, write)?;
    if a.truthy("json") {
        if let Some(map) = plan.as_object_mut() {
            map.insert(plan_key::WRITTEN.into(), json!(written));
        }
        out(&to_json_pretty(&plan));
    } else if !write {
        out(&format_plan(&plan));
    } else if written.is_empty() {
        out(&format!("{PACKAGE}@{VERSION} is already set up."));
    } else {
        let pm = plan
            .get(plan_key::PACKAGE_MANAGER)
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .unwrap_or("npm");
        out(&format!(
            "Wrote {} ({PACKAGE}@{VERSION}, dev-only). Now run: {pm} install, restart the dev server, then \"dfw review start --url <dev server>\".",
            written.join(", ")
        ));
    }
    Ok(0)
}

/// `dfw install [--host ...] [--scope ...] [--source ...] [--no-runtime] [--quiet]`.
/// `--no-binary` (an option of the 0.5 installers) is still accepted and changes nothing.
fn cmd_install(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    install(&InstallOptions {
        host: flag_or(a, "host", "auto"),
        scope: flag_or(a, "scope", "user"),
        source: text_of(a, "source"),
        marketplace: a.text("marketplace").map(str::to_string),
        runtime: !a.truthy("no-runtime"),
        quiet: a.truthy("quiet"),
    })?;
    Ok(0)
}

/// `dfw uninstall [--host ...] [--scope ...] [--quiet]`.
fn cmd_uninstall(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    uninstall(
        &flag_or(a, "host", "auto"),
        // An empty one is a mistake, not the default, which reaches further.
        a.text("scope").unwrap_or(scope::USER),
        a.text("marketplace"),
        a.truthy("quiet"),
    )?;
    Ok(0)
}

/// `dfw setup --browser | --a11y | --binary | --marketplace-repo <path>`.
fn setup(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let log = |m: &str| eprintln!("{m}");
    if a.truthy("browser") || a.truthy("playwright") {
        out(&to_json_pretty(&install_browser(&log)?));
    } else if a.truthy("a11y") {
        out(&to_json_pretty(
            &crate::browser::a11y::install_axe(&log)?.to_json(),
        ));
    } else if a.truthy("binary") {
        out(&to_json_pretty(&install_binary(&log)?));
    } else if let Some(repo) = a.text("marketplace-repo").filter(|r| !r.is_empty()) {
        let repo = resolve(repo).display().to_string();
        let file = set_config_value(
            Scope::Global,
            &ctx.project()?,
            "marketplaceRepo",
            json!(repo),
        )?;
        out(&format!("Recorded marketplace repo in {}", file.display()));
    } else {
        return Err(DfwError::new(
            "Usage: dfw setup --browser | --a11y | --binary | --marketplace-repo <path>",
        ));
    }
    Ok(0)
}

/// `__debug insp-path <value> [root]`: `JSON.stringify(parseInspPath(value, root))`.
pub(super) fn debug_insp_path(ctx: &Ctx) -> Result<i32, DfwError> {
    let parsed = parse_insp_path(ctx.args.pos(2).unwrap_or_default(), ctx.args.pos(3));
    out(&to_json_compact(&parsed.map_or(Value::Null, |p| {
        json!({ (insp_key::FILE): p.file, (insp_key::LINE): p.line, (insp_key::COLUMN): p.column, (insp_key::TAG): p.tag, (insp_key::SOURCE): p.source })
    })));
    Ok(0)
}

/* ---------------------------------------------------------------- doctor */

/// `dfw doctor`: environment and installation checks (`cmdDoctor`), one line each.
fn doctor(ctx: &Ctx) -> Result<i32, DfwError> {
    let (root, trouble) = project::whatever(ctx.root());
    let mut lines: Vec<String> = doctor_checks(&root)?
        .iter()
        .map(|c| doctor_line(&c.name, c.ok, &c.detail))
        .collect();
    if let Some(why) = trouble {
        lines.push(doctor_line("places of the design", false, why.message()));
    }
    lines.push(doctor_line(
        "telemetry",
        true,
        &crate::telemetry::status_line(),
    ));
    out(&lines.join("\n"));
    Ok(0)
}

/// `ok  <name> - <detail>` or `WARN <name> - <detail>`; no dash without a detail.
fn doctor_line(name: &str, good: bool, detail: &str) -> String {
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!(" - {detail}")
    };
    format!("{} {name}{detail}", if good { "ok  " } else { "WARN" })
}

/* ---------------------------------------------------------------- mcp, stack, handoff */

use crate::core::util::write_json_inside;
use crate::tools::handoff::slice::{write_slices, Slice};
use crate::tools::handoff::{handoff_state, write_handoff, Handoff};
use crate::tools::mcp::serve_mcp;
use crate::tools::mcp_install::{mcp_install, which_tool};
use crate::workflow::stack::{
    check_stack, detect_stack, field as stack_key, framework_name, guide_note, named,
};
use crate::workflow::state::{current_approval, load_state};

/// `dfw mcp`: the server on stdio; `dfw mcp install|uninstall <tool|all> [--print]`.
fn mcp(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let Some(sub) = a.pos(1).filter(|s| !s.is_empty()) else {
        serve_mcp()?;
        return Ok(0);
    };
    if sub != word::sub::INSTALL && sub != word::sub::UNINSTALL {
        return Err(DfwError::new(
            "Usage: dfw mcp | dfw mcp install|uninstall <opencode|codex|cursor|all> [--print]",
        ));
    }
    let Some(tool) = a.pos(2).filter(|t| !t.is_empty()) else {
        return Err(DfwError::new(which_tool()));
    };
    out(&mcp_install(
        tool,
        sub == word::sub::UNINSTALL,
        a.truthy("print"),
    )?);
    Ok(0)
}

/// The usage of `dfw stack`.
const STACK_USAGE: &str =
    "Usage: dfw stack detect [--write] | dfw stack set <name>|--json <json>|--file <f>";

/// The stack `dfw stack set --json <json>|--file <f>` was given.
fn given_stack(a: &Args) -> Result<Value, DfwError> {
    // `--file` alone never gets here (`require_flag_values`).
    let given = match (
        a.text("file").filter(|f| !f.is_empty()),
        a.get(flag_key::JSON),
    ) {
        (Some(f), _) => read_json(&resolve(f), None)?,
        // `--json` alone is `true`, and JSON.parse(true) is true.
        (None, Some(ArgValue::Flag)) => json!(true),
        (None, Some(ArgValue::Text(t))) if !t.is_empty() => serde_json::from_str(t)?,
        _ => json!({}),
    };
    check_stack(&given)?;
    let mut data = js::spread(Some(&given));
    // The approval words of 0.6: the stack is information, nothing approves it.
    for word in [
        stack_key::STATUS,
        stack_key::PROPOSED_AT,
        stack_key::APPROVED_AT,
    ] {
        data.shift_remove(word);
    }
    Ok(Value::Object(data))
}

/// The stack `dfw stack set <name>` was given. Any other word or flag would be lost, so it is
/// refused.
fn named_stack(ctx: &Ctx, name: &str) -> Result<Value, DfwError> {
    let words = ctx.args.positionals.get(2..).unwrap_or_default();
    if words.len() > 1 {
        return Err(DfwError::new(format!(
            "The stack was not written: a name is one word. Put one with a space in quotes: dfw stack set \"{}\"",
            words.join(" ")
        )));
    }
    let flags = typed_flags(&ctx.argv);
    if let Some(flag) = flags.iter().find(|flag| **flag != flag_key::ROOT) {
        return Err(DfwError::new(format!(
            "The stack was not written: a name and --{flag} do not go together.\n{STACK_USAGE}"
        )));
    }
    named(name)
}

/// What `dfw stack set <name>` says of the record that was there, so that nothing is lost without a
/// word: a merge can leave one that cannot be read.
fn replaced(before: Result<Value, DfwError>, now: &Value) -> Option<String> {
    match before {
        Ok(before) if !js::truthy(&before) || before == *now => None,
        Ok(before) => Some(format!("Replaced: {}", to_json_compact(&before))),
        Err(_) => Some(format!(
            "Replaced a {0} that could not be read (\"git diff {0}\" shows what was in it, when it was committed).",
            rel::STACK
        )),
    }
}

/// `dfw stack set`: write the stack, and say what a reader of the handoff has to know.
fn stack_set(ctx: &Ctx, root: &Project, file: &Path) -> Result<(), DfwError> {
    let name = ctx.args.pos(2);
    let data = match name {
        Some(name) => named_stack(ctx, name)?,
        None => given_stack(&ctx.args)?,
    };
    let before = read_json(file, Some(Value::Null));
    write_json_inside(root, file, &data)?;
    out(&format!("Stack written to {}.", rel::STACK));
    if name.is_some() {
        if let Some(line) = replaced(before, &data) {
            out(&line);
        }
        out(&guide_note(framework_name(&data).unwrap_or_default()));
    }
    // The stack is written; a state that cannot be read has its own commands to say so.
    if let Ok(Some(appr)) =
        load_state(root).and_then(|s| s.as_ref().map_or(Ok(None), current_approval))
    {
        if handoff_state(root, &appr, &data)? == Handoff::StackChanged {
            out("The handoff names another stack: \"dfw handoff\" updates that line.");
        }
    }
    Ok(())
}

/// `dfw stack detect [--write] | dfw stack set <name>|--json <json>|--file <f>`.
fn stack(ctx: &Ctx) -> Result<i32, DfwError> {
    let a = &ctx.args;
    let root = ctx.project()?;
    let file = dfw_paths(&root).stack;
    match a.pos(1) {
        Some("detect") => {
            let detected = detect_stack(&root)?;
            if a.truthy("write") {
                let mut data = js::spread(Some(&detected));
                data.insert(stack_key::SOURCE.into(), json!("detected"));
                write_json_inside(&root, &file, &Value::Object(data))?;
            }
            out(&to_json_pretty(&detected));
        }
        Some("set") => stack_set(ctx, &root, &file)?,
        _ => return Err(DfwError::new(STACK_USAGE)),
    }
    Ok(0)
}

fn handoff_of_screens(ctx: &Ctx) -> Result<i32, DfwError> {
    tracking::check_flags(ctx, &[flag_key::JSON])?;
    let root = ctx.design_project()?;
    let ids = tracking::named_screens(ctx, &root)?;
    if ids.is_empty() {
        return Err(DfwError::new(
            "Usage: dfw handoff --screens <id>[,<id>...]|--app <name> [--json]",
        ));
    }
    let slices = write_slices(&root, &ids)?;
    if ctx.args.truthy(flag_key::JSON) {
        let slices: Vec<Value> = slices.iter().map(Slice::to_json).collect();
        out(&to_json_pretty(&json!({ (flag_key::SCREENS): slices })));
    } else {
        let lines: Vec<String> = slices
            .iter()
            .map(|s| format!("Wrote {} (design {}).", s.file, s.version))
            .collect();
        out(&lines.join("\n"));
    }
    Ok(0)
}

/// `dfw handoff [<version>]` (`cmdHandoff`), `dfw handoff --screens <id>[,<id>...]|--app <name> [--json]`.
fn handoff(ctx: &Ctx) -> Result<i32, DfwError> {
    if of_screens(&ctx.args) {
        return handoff_of_screens(ctx);
    }
    let named = ctx.args.pos(1).filter(|v| !v.is_empty());
    out(&write_handoff(&ctx.design_project()?, named)?);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::word::{flag, sub};
    use crate::core::util::{parse_args, test_dir, write_json};

    /// `dfw stack set <args>` in `root`.
    fn set(root: &Path, args: &[&str]) -> Result<i32, DfwError> {
        let root = root.to_string_lossy();
        let head = [command::STACK, sub::SET];
        let argv: Vec<String> = [&head[..], args, &[flag::ROOT, &root]]
            .concat()
            .iter()
            .map(ToString::to_string)
            .collect();
        let args = parse_args(&argv);
        stack(&Ctx::new(argv, args))
    }

    /// The short form writes the name alone; what it would lose is refused and changes nothing.
    #[test]
    fn a_stack_is_set_by_its_name() {
        const VUE: &str = "Vue";
        let root = test_dir("stack-set-name");
        let file = dfw_paths(&root).stack;
        let read = || read_json(&file, None).unwrap();
        write_json(
            &file,
            &json!({ "framework": { "name": "Qwik" }, "styling": ["less"] }),
        )
        .unwrap();
        let before = read();
        for refused in [
            &["Plain", "HTML"][..],
            &[VUE, flag::JSON, "{}"],
            &[VUE, "--file=x.json"],
            &[VUE, "--styling", "css"],
            &["  "],
            &["a\nb"],
        ] {
            assert!(set(&root, refused).is_err(), "{refused:?}");
            assert_eq!(read(), before);
        }
        assert_eq!(set(&root, &[VUE]).unwrap(), 0);
        assert_eq!(read(), named(VUE).unwrap());
        // Nothing goes without a word, also what a merge left behind.
        std::fs::write(&file, "<<<<<<< HEAD").unwrap();
        let broken = read_json(&file, Some(Value::Null));
        assert!(replaced(broken, &before)
            .unwrap()
            .contains("could not be read"));
        assert_eq!(set(&root, &[VUE]).unwrap(), 0);
        assert!(replaced(Ok(before), &read())
            .unwrap()
            .starts_with("Replaced: {"));
        assert_eq!(replaced(Ok(read()), &read()), None);
        assert_eq!(replaced(Ok(Value::Null), &read()), None);
    }
}
