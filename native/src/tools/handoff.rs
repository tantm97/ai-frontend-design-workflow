//! The handoff document of an approved design. It is a module of its own so `cli/tools.rs` stays a
//! list of command handlers.

mod media;
pub mod slice;

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_json::{json, Value};

use crate::core::config::key::breakpoint;
use crate::core::config::load_config;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, project_paths, rel, Places, Project};
use crate::core::util::{get_path, list_files, read_json, write_atomic_inside};
use crate::design::manifest::{key, Variant};
use crate::review::comments::all_comments;
use crate::review::status::{self, field as comment, Status};
use crate::workflow::approved_tree::{approved_tree, ApprovedTree};
use crate::workflow::changelog::catch_up;
use crate::workflow::committed::{listed, History};
use crate::workflow::gates::relative;
use crate::workflow::lock::snapshot_dir;
use crate::workflow::lock::{approved_differences, short_hash};
use crate::workflow::stack::{field as stack_key, framework_name, guide, name_of};
use crate::workflow::state::{approved_versions, current_approval, field, require_state};

/// JavaScript's `text.replaceAll(needle, replacement)` with a string pattern: `$$`, `$&`, `` $` ``
/// and `$'` in the replacement mean what JavaScript says (kept from 0.5.x, so a handoff that is
/// written again does not change).
fn js_replace_all(text: &str, needle: &str, replacement: &str) -> String {
    if !replacement.contains('$') {
        return text.replace(needle, replacement);
    }
    let mut result = String::with_capacity(text.len());
    let mut last = 0;
    for (at, _) in text.match_indices(needle) {
        result.push_str(&text[last..at]);
        last = at + needle.len();
        let mut chars = replacement.chars().peekable();
        while let Some(c) = chars.next() {
            let special = match (c, chars.peek()) {
                ('$', Some('$')) => Some("$"),
                ('$', Some('&')) => Some(needle),
                ('$', Some('`')) => Some(&text[..at]),
                ('$', Some('\'')) => Some(&text[last..]),
                _ => None,
            };
            match special {
                Some(piece) => {
                    result.push_str(piece);
                    chars.next();
                }
                None => result.push(c),
            }
        }
    }
    result.push_str(&text[last..]);
    result
}

/// `(value || []).map(...)`: the items of a list that may be missing.
fn items<'a>(value: Option<&'a Value>, what: &str) -> Result<&'a [Value], DfwError> {
    match js::truthy_value(value) {
        None => Ok(&[]),
        Some(Value::Array(list)) => Ok(list),
        Some(_) => Err(DfwError::internal(format!(
            "({what} || []).map is not a function"
        ))),
    }
}

/// The names of a list of the stack. A file an earlier version took may hold plain text for it;
/// what has no name is left out.
fn names(value: Option<&Value>, fallback: &str) -> String {
    let names: Vec<&str> = match value {
        Some(Value::Array(list)) => list.iter().filter_map(name_of).collect(),
        Some(one) => name_of(one).into_iter().collect(),
        None => Vec::new(),
    };
    if names.is_empty() {
        fallback.to_string()
    } else {
        names.join(", ")
    }
}

/// `value || fallback` in a template literal.
fn text_or(value: Option<&Value>, fallback: &str) -> String {
    js::truthy_value(value).map_or_else(|| fallback.to_string(), |v| js::to_string(Some(v)))
}

/// `lines.join('\n') || fallback`.
fn or_text(lines: Vec<String>, fallback: &str) -> String {
    if lines.is_empty() {
        fallback.to_string()
    } else {
        lines.join("\n")
    }
}

/// The table rows of the screens: each with its approved, else recommended, else first variant.
fn screen_rows(places: &Places, m: &Value) -> Result<Vec<String>, DfwError> {
    let mut screens = Vec::new();
    for s in items(m.get(key::SCREENS), "m.screens")? {
        let variants = s
            .get(key::VARIANTS)
            .and_then(Value::as_array)
            .ok_or_else(|| {
                DfwError::new(format!(
                    "{}: screen \"{}\" has no \"variants\" list. The design was approved like that: run \"dfw reopen --reason <why>\" and repair the file.",
                    places.design(in_design::MANIFEST),
                    js::to_string(s.get(key::ID))
                ))
            })?;
        // `v.id === s.approvedVariant` also holds when both are missing.
        let chosen = variants
            .iter()
            .find(|v| v.get(key::ID) == s.get(key::APPROVED_VARIANT))
            .or_else(|| {
                variants
                    .iter()
                    .filter(|v| !Variant(v).is_set_aside())
                    .find(|v| js::truthy_value(v.get(key::RECOMMENDED)).is_some())
            })
            .or_else(|| variants.iter().find(|v| !Variant(v).is_set_aside()))
            .or_else(|| variants.first());
        screens.push(format!(
            "| `{}` | {} | `{}` (`{}/{}`) | {} |",
            js::to_string(s.get(key::ID)),
            text_or(s.get(key::TITLE), ""),
            js::to_string(chosen.and_then(|c| c.get(key::ID))),
            places.folder(),
            js::to_string(chosen.and_then(|c| c.get(key::FILE))),
            text_or(s.get(key::ROUTE), "TBD"),
        ));
    }
    Ok(screens)
}

/// The breakpoints of the design, else those of the settings: `mobile 390px`.
fn breakpoints(root: &Path, m: &Value) -> Result<Vec<String>, DfwError> {
    let config;
    let list = match js::truthy_value(m.get(key::BREAKPOINTS)) {
        Some(own) => Some(own),
        None => {
            config = load_config(Some(root))?;
            get_path(&config, "studio.breakpoints")
        }
    };
    sizes(list)
}

/// A list of breakpoints in words: `mobile 390px`.
fn sizes(list: Option<&Value>) -> Result<Vec<String>, DfwError> {
    let shown = items(list, "m.breakpoints")?.iter().map(|b| {
        format!(
            "{} {}px",
            js::to_string(b.get(breakpoint::ID)),
            js::to_string(b.get(breakpoint::WIDTH))
        )
    });
    Ok(shown.collect())
}

/// The recorded stack in one line, with the skill's guide for it when there is one.
fn stack_line(stack: &Value) -> String {
    if js::truthy_value(Some(stack)).is_none() {
        return "not recorded (\"dfw stack set\" records it)".to_string();
    }
    let framework = framework_name(stack).unwrap_or("TBD");
    let guide = guide(framework).map_or(String::new(), |g| {
        format!("; guide: `{g}` in the dfw skill")
    });
    format!(
        "{framework}; styling: {}; UI libraries: {}{guide}",
        names(stack.get(stack_key::STYLING), "TBD"),
        names(stack.get(stack_key::UI_LIBRARIES), "none"),
    )
}

/// How the stack line of the template starts.
const STACK_LINE: &str = "- Stack: ";

/// What a handoff of dfw 0.6 says for a project without a stack.
const NO_STACK_0_6: &str = "NOT SET";

/// The stack line of the handoff `text`: where its value stands, and the value it should have when
/// that is another one. A line someone wrote by hand stays while no stack is recorded.
fn stack_change(text: &str, stack: &Value) -> Option<(Range<usize>, String)> {
    let start = text
        .match_indices(STACK_LINE)
        .map(|(at, _)| at)
        .find(|at| *at == 0 || text[..*at].ends_with('\n'))?
        + STACK_LINE.len();
    let end = text[start..]
        .find(['\r', '\n'])
        .map_or(text.len(), |n| start + n);
    let (old, new) = (&text[start..end], stack_line(stack));
    let recorded = js::truthy_value(Some(stack)).is_some();
    ((recorded || old.starts_with(NO_STACK_0_6)) && old != new).then_some((start..end, new))
}

/// Where the handoff of an approved design stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handoff {
    Missing,
    /// Written; its stack line is not the recorded stack.
    StackChanged,
    Current,
}

/// Where the handoff of the approval `appr` stands with the recorded `stack`.
pub fn handoff_state(root: &Project, appr: &Value, stack: &Value) -> Result<Handoff, DfwError> {
    let p = project_paths(root);
    let version = js::to_string(appr.get(field::VERSION));
    let file = p.handoff.join(format!("{version}.md"));
    if snapshot_dir(&p, &version).is_err() || !file.exists() {
        return Ok(Handoff::Missing);
    }
    let text = fs::read_to_string(&file)?;
    Ok(match stack_change(&text, stack) {
        Some(_) => Handoff::StackChanged,
        None => Handoff::Current,
    })
}

/// A handoff that is there: people fill in its sections, so only its stack line is ever written
/// again.
fn renew_stack(root: &Path, file: &Path, stack: &Value) -> Result<String, DfwError> {
    let rel = relative(root, file);
    let mut text = fs::read_to_string(file)?;
    let Some((place, new)) = stack_change(&text, stack) else {
        return Err(DfwError::new(format!(
            "{rel} already exists; dfw writes only its stack line again, and that needs no change. Edit the file for anything else."
        )));
    };
    let old = text[place.clone()].to_string();
    text.replace_range(place, &new);
    write_atomic_inside(root, file, text)?;
    Ok(format!(
        "Updated the stack line of {rel}; the rest is as it was.\nbefore: {old}\nnow:    {new}"
    ))
}

/// Refuse a design that is not the approved one any more.
fn refuse_changed(root: &Project, state: &Value, version: &str) -> Result<(), DfwError> {
    let found = approved_differences(root, state)?.unwrap_or_default();
    if found.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = found.iter().map(ToString::to_string).collect();
    Err(DfwError::new(format!(
        "Design {version} is not as it was approved, so no handoff can be made of it:\n{}\nRestore the approved files from git, or, if the user wants the change, run \"dfw reopen --reason <why>\".",
        lines.join("\n")
    )))
}

/// The folder, laid out like a project, that has the design approved as `appr`; `current` when that
/// is the design folder's own version.
fn tree_of(
    root: &Project,
    state: &Value,
    history: &History,
    appr: &Value,
    current: bool,
) -> Result<PathBuf, DfwError> {
    if current {
        // The document names this version and lists the files of `design/`: they must be the same.
        refuse_changed(root, state, &js::to_string(appr.get(field::VERSION)))?;
        catch_up(root, state)?;
        return Ok(root.to_path_buf());
    }
    // Nothing is written, so this fails like any command that could not do its job.
    let failed = |err: DfwError| DfwError::new(err.message());
    let (source, lock) = history.read_back(appr).map_err(failed)?;
    let links = history.links(&source)?;
    if !links.is_empty() {
        return Err(DfwError::new(format!(
            "Design {} had links, and the approval does not cover what they lead to, so no handoff can be made of it:\n{}",
            lock.version,
            listed(&links)
        )));
    }
    match approved_tree(root, history, &source, &lock)? {
        ApprovedTree::At(folder) => Ok(folder),
        ApprovedTree::Filtered(message) => Err(DfwError::new(message)),
    }
}

/// How many custom properties the token file has.
fn custom_properties(css: &Path) -> Result<usize, DfwError> {
    if !css.exists() {
        return Ok(0);
    }
    // `--[\w-]+(?=:)`: the colon cannot start another match, so counting it in is the same.
    let property =
        Regex::new(r"--[A-Za-z0-9_-]+:").map_err(|err| DfwError::internal(err.to_string()))?;
    Ok(property.find_iter(&fs::read_to_string(css)?).count())
}

/// What to add while the design folder is a draft: which version the handoff is of.
fn draft_note(state: &Value, draft: bool, version: &str) -> String {
    if !draft {
        return String::new();
    }
    let next = js::to_string(get_path(state, "design.version"));
    format!("\nv{next} is a draft: this handoff is of {version}, and the paths in it are relative to the folder \"dfw verify-snapshot {version}\" prints.")
}

/// Write the `design/handoff/<version>.md` skeleton of the approved version `named` (the last one
/// without a name) and return the lines to print. One that is there gets its stack line renewed.
pub fn write_handoff(root: &Project, named: Option<&str>) -> Result<String, DfwError> {
    let p = project_paths(root);
    let state = require_state(root)?;
    let approved = approved_versions(&state).and_then(Value::as_array);
    if approved.is_none_or(Vec::is_empty) {
        return Err(DfwError::new(
            "Handoff is generated from an approved design (G2).",
        ));
    }
    let history = History::open(root, &state);
    let appr = history.approval(named)?;
    let current = current_approval(&state)?;
    let version = js::to_string(appr.get(field::VERSION));
    // The state is the user's file: its version names folders and files only in the form
    // freeze writes (`v<number>`), never `../x`.
    snapshot_dir(&p, &version).map_err(|_| {
        DfwError::new(format!(
            "{}: a design.approved entry has version \"{version}\", not a snapshot name (v1, v2, ...). Restore the file from version control, or set that version to the folder under {}/, and run the command again.",
            rel::STATE,
            root.design(in_design::APPROVED)
        ))
    })?;
    let tree = tree_of(
        root,
        &state,
        &history,
        &appr,
        current.as_ref() == Some(&appr),
    )?;
    let approved = Project::with(&tree, root.places.clone());
    let of_version = project_paths(&approved);
    let m = read_json(&of_version.manifest, Some(json!({})))?;
    let stack = read_json(&p.stack, Some(Value::Null))?;
    let tokens = custom_properties(&of_version.design.join(in_design::TOKENS_CSS))?;
    let comps: Vec<String> = list_files(&tree.join(root.design(in_design::COMPONENTS)), &[])?
        .into_iter()
        .filter(|f| f.ends_with(".html"))
        .collect();
    let resolved: Vec<Value> = all_comments(root)?
        .into_iter()
        .filter(|c| {
            status::of(c) == Some(Status::Resolved)
                && c.get(comment::DESIGN_VERSION) == appr.get(field::VERSION)
        })
        .collect();
    let file = p.handoff.join(format!("{version}.md"));
    let rel = relative(root, &file);
    if file.exists() {
        return renew_stack(root, &file, &stack);
    }
    let tpl = crate::assets::template_text(&root.places, "handoff.md")?;

    let screens = screen_rows(&root.places, &m)?;
    let stack_text = stack_line(&stack);
    let breakpoints = breakpoints(root, &m)?;
    let components = comps
        .iter()
        .map(|c| format!("- `{}/{c}`", root.design(in_design::COMPONENTS)))
        .collect();
    let tokens_text = if tokens > 0 {
        format!(
            "{tokens} CSS custom properties in `{}/{}` (source: `{}`, W3C DTCG).",
            root.places.folder(),
            in_design::TOKENS_CSS,
            in_design::TOKENS_JSON
        )
    } else {
        "No tokens found.".to_string()
    };
    let resolved_lines = resolved
        .iter()
        .map(|c| {
            format!(
                "- {}: {} -> {}",
                js::to_string(c.get(comment::ID)),
                js::to_string(c.get(comment::COMMENT)),
                text_or(
                    c.get(comment::RESOLUTION)
                        .and_then(|r| r.get(comment::NOTE)),
                    ""
                )
            )
        })
        .collect();
    let product = js::truthy_value(m.get(key::PRODUCT))
        .or_else(|| js::truthy_value(state.get(field::PRODUCT)));
    let mut body = tpl;
    for (mark, value) in [
        ("{{version}}", version.clone()),
        (
            "{{hash}}",
            short_hash(&js::to_string(appr.get(field::HASH))).to_string(),
        ),
        ("{{product}}", text_or(product, "")),
        ("{{approvedAt}}", js::to_string(appr.get(field::AT))),
        ("{{stack}}", stack_text),
        ("{{screens}}", or_text(screens, "| | | | |")),
        ("{{components}}", or_text(components, "- (none extracted)")),
        ("{{tokens}}", tokens_text),
        ("{{breakpoints}}", breakpoints.join(", ")),
        ("{{media}}", media::media_table(&approved)?),
        ("{{resolved}}", or_text(resolved_lines, "- none")),
    ] {
        body = js_replace_all(&body, mark, &value);
    }
    write_atomic_inside(root, &file, body)?;
    let draft = draft_note(&state, current.is_none(), &version);
    Ok(format!("Wrote {rel}. Fill in the sections marked TODO with the user's requirements before implementing.{draft}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_patterns_follow_javascript() {
        /// The placeholder replaced, and a text with one in the middle.
        const MARK: &str = "{{x}}";
        const TEXT: &str = "a {{x}} b";
        assert_eq!(js_replace_all("a {{x}} b {{x}}", MARK, "1"), "a 1 b 1");
        assert_eq!(js_replace_all(TEXT, MARK, "$$5 $& $1"), "a $5 {{x}} $1 b");
        assert_eq!(js_replace_all(TEXT, MARK, "[$`|$']"), "a [a | b] b");
        let price = "cost: 5$";
        assert_eq!(js_replace_all(MARK, MARK, price), price);
    }

    /// The guide a handoff names is a file of the workflow skill.
    #[test]
    fn a_named_guide_is_in_the_skill() {
        for framework in ["React", "Vue", "Angular", "Svelte", "Flutter", "Plain HTML"] {
            let line = stack_line(&json!({ "framework": { "name": framework } }));
            let file = guide(framework).unwrap();
            assert!(
                line.ends_with(&format!("; guide: `{file}` in the dfw skill")),
                "{line}"
            );
            assert!(crate::assets::exists(crate::assets::Folder::Workflow, file));
        }
    }

    /// A version in the state that is not `v<number>` never names a folder or the handoff file
    /// (review RV-1: `../../x` wrote the handoff outside `design/handoff`).
    #[test]
    fn an_approved_version_that_is_not_a_snapshot_name_is_refused() {
        let root = crate::core::util::test_dir("handoff-version");
        crate::core::util::write_json(
            &root.join(rel::STATE),
            &json!({ "design": { "status": "approved", "approved": [{ "version": "../../x", "hash": "h" }] } }),
        )
        .unwrap();
        let err = write_handoff(&root, None).unwrap_err();
        assert!(
            err.message().contains("not a snapshot name"),
            "{}",
            err.message()
        );
        let escaped = "x.md";
        assert!(!root.join(escaped).exists() && !root.parent().unwrap().join(escaped).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
