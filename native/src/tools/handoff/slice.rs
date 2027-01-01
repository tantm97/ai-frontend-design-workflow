//! `dfw handoff --screens`: one generated file per screen, `design/handoff/screens/<id>.md`, with
//! what a ticket needs of it. Nobody fills it in, so each run writes it whole; the handoff of a
//! version, which people do fill in, stays as it is.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use regex::{Captures, Regex};
use serde_json::{json, Value};

use super::media::facts;
use super::sizes;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{file, in_design, rel, Places, Project};
use crate::core::shown::is_unseen;
use crate::core::util::{ensure_unlinked, write_atomic_unlinked};
use crate::design::manifest::{blueprint, file_name_of, items, key, Manifest, Screen, Variant};
use crate::design::screen_files::{is_shared, Design};
use crate::tools::tracking::{approved_screens, Refusal};
use crate::workflow::lock::short_hash;
use crate::workflow::state::{approved_versions, field, require_state};

/// The keys of a slice in the output of `--json`.
mod slice_key {
    pub const ID: &str = "id";
    pub const VERSION: &str = "version";
    pub const FILE: &str = "file";
}

const REFUSAL: Refusal = Refusal {
    unapproved: "there is nothing to hand over.",
    changed: "a handoff would not say what was approved",
    end: "Nothing was written, and a file from before is of the design it names.",
};

/// What an empty list says, and a text the design does not have.
const NONE: &str = "none";
const NOT_THERE: &str = "not in the design";
/// The settings can have breakpoints, a person's own ones too: nobody approved them.
const NO_SIZES: &str = "none are approved (the design names none)";

/// The file written for one screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice {
    pub id: String,
    /// The approved version it is of.
    pub version: String,
    /// Relative to the project.
    pub file: String,
}

impl Slice {
    pub fn to_json(&self) -> Value {
        json!({
            (slice_key::ID): self.id,
            (slice_key::VERSION): self.version,
            (slice_key::FILE): self.file,
        })
    }
}

/// Write the files of the screens `ids`. A refusal comes before the first one is written; a disk that
/// fails at a later one leaves those before it.
pub fn write_slices(root: &Project, ids: &[String]) -> Result<Vec<Slice>, DfwError> {
    let design = Design::read(root)?;
    let stamps = approved_screens(root, &design, ids, &REFUSAL)?;
    let state = require_state(root)?;
    let last = approved_versions(&state).and_then(|all| all.as_array()?.last());
    let mut slices = Vec::new();
    let mut texts = Vec::new();
    for (id, screen) in design.screens() {
        let Some(stamp) = stamps.get(id) else {
            continue;
        };
        if screen.is_left_out() {
            return Err(DfwError::new(format!(
                "The screen \"{id}\" is archived or an exploration (\"_\"), and nobody builds it. {}",
                REFUSAL.end
            )));
        }
        check_name(&root.places, id, &design)?;
        // Its parts are plain names, so the id is the path.
        let path = format!("{}/{id}.md", root.design(in_design::HANDOFF_SCREENS));
        ensure_unlinked(root, &root.design(in_design::HANDOFF), &path)?;
        texts.push(text_of(&root.places, &design, id, screen, last)?);
        slices.push(Slice {
            id: id.to_string(),
            version: stamp.version.clone(),
            file: path,
        });
    }
    for (slice, text) in slices.iter().zip(texts) {
        write_atomic_unlinked(root, &root.design(in_design::HANDOFF), &slice.file, text)?;
    }
    Ok(slices)
}

/// The id is a file name, and no other screen of the design has the same one, on any disk.
fn check_name(places: &Places, id: &str, design: &Design) -> Result<(), DfwError> {
    if design.screens().filter(|(other, _)| *other == id).count() > 1 {
        return Err(DfwError::new(format!(
            "{} has the screen \"{id}\" twice, and there is one file for an id. Give one of them another id, or remove it.",
            places.design(in_design::MANIFEST)
        )));
    }
    let same = |other: &&str| *other != id && other.eq_ignore_ascii_case(id);
    if let Some(other) = design.screens().map(|(other, _)| other).find(same) {
        return Err(DfwError::new(format!(
            "The screens \"{id}\" and \"{other}\" differ only in letter case, and many disks have one file for both. Give one of them another id in {}.",
            places.design(in_design::MANIFEST)
        )));
    }
    file_name_of(places, id).map(|_| ())
}

/// The file for one screen; `approval` is the entry of the approved version.
fn text_of(
    places: &Places,
    design: &Design,
    id: &str,
    screen: Screen,
    approval: Option<&Value>,
) -> Result<String, DfwError> {
    let m = design.manifest();
    let of_approval = |key: &str| js::to_string(approval.and_then(|a| a.get(key)));
    let written = |entry: Option<&Value>, key: &str| {
        let text = entry?.get(key)?.as_str()?;
        (!text.trim().is_empty()).then(|| text.to_string())
    };
    let entry = Some(screen.value());
    let plan = screen.value().get(key::BLUEPRINT);
    let or_not = |text: Option<String>| text.map_or(NOT_THERE.to_string(), |t| line(&t));

    let files = design.files_of(screen)?.files;
    let (shared, own): (Vec<&String>, Vec<&String>) = files.iter().partition(|f| is_shared(f));
    let masters = rel::join(file::SYSTEM, file::COMPONENTS);
    let pages: BTreeSet<&str> = screen.variants().filter_map(Variant::file).collect();
    let used = own.iter().filter(|f| !pages.contains(f.as_str()));
    let (components, others): (Vec<&String>, Vec<&String>) =
        used.partition(|f| rel::under(&masters, f));
    let others = others.iter().map(|f| {
        let facts = facts(&design.folder().join(f));
        let facts = facts.map_or(String::new(), |facts| format!(" ({facts})"));
        format!("- {}{facts}", code(&places.design(f)))
    });
    let others: Vec<String> = others.collect();
    let others = or_none(&others);
    let of_design = |files: &[&String]| listed(files.iter().map(|f| places.design(f)));

    let sizes = js::truthy_value(m.get(key::BREAKPOINTS))
        .map(|list| sizes(Some(list)))
        .transpose()?
        .filter(|list| !list.is_empty())
        .map(|list| list.join(", "));

    let values = BTreeMap::from([
        ("id", id.to_string()),
        (
            "title",
            line(&written(entry, key::TITLE).unwrap_or(id.to_string())),
        ),
        ("version", line(&of_approval(field::VERSION))),
        ("hash", line(short_hash(&of_approval(field::HASH)))),
        ("approvedAt", line(&of_approval(field::AT))),
        ("pages", pages_line(places, screen)),
        ("goal", or_not(written(plan, blueprint::GOAL))),
        (
            "primaryAction",
            or_not(written(plan, blueprint::PRIMARY_ACTION)),
        ),
        (
            "route",
            written(entry, key::ROUTE).map_or(NOT_THERE.to_string(), |r| code(&r)),
        ),
        (
            "states",
            words(screen.declared_states_checked(places, Manifest(m))?),
        ),
        (
            "breakpoints",
            sizes.map_or(NO_SIZES.to_string(), |s| line(&s)),
        ),
        ("themes", words(items(m.get(key::THEMES)))),
        ("components", of_design(&components)),
        ("files", others),
        ("tokens", listed(tokens(design.folder(), &own)?.into_iter())),
        ("shared", of_design(&shared)),
    ]);
    fill(
        &crate::assets::template_text(places, "handoff-screen.md")?,
        &values,
    )
}

/// The approved page, or every page and that none is approved.
fn pages_line(places: &Places, screen: Screen) -> String {
    let id_of = |v: Variant| v.value().get(key::ID).cloned();
    let shown = |v: Variant| {
        let page = v
            .file()
            .map_or(NOT_THERE.to_string(), |page| places.design(page));
        let id = js::to_string(id_of(v).as_ref());
        format!("{} (variant {})", code(&page), code(&id))
    };
    let approved = screen.value().get(key::APPROVED_VARIANT);
    let approved = approved.filter(|id| !id.is_null());
    let mut variants = screen.variants();
    if let Some(v) = variants.find(|v| approved.is_some() && id_of(*v).as_ref() == approved) {
        return format!("{}, the approved one", shown(v));
    }
    let all: Vec<String> = screen.counted_variants().map(shown).collect();
    if all.len() < 2 {
        return all.first().cloned().unwrap_or(NOT_THERE.to_string());
    }
    format!(
        "{}; no variant is marked as the approved one: ask which to build",
        all.join(", ")
    )
}

/// The names of the tokens the files `own` use: custom properties the token stylesheet defines,
/// or all of them while there is none.
fn tokens(folder: &Path, own: &[&String]) -> Result<BTreeSet<String>, DfwError> {
    let names = |pattern: &str, path: &Path| -> Result<BTreeSet<String>, DfwError> {
        let pattern = Regex::new(pattern).map_err(|err| DfwError::internal(err.to_string()))?;
        let text = fs::read(path)?;
        let text = String::from_utf8_lossy(&text);
        let found = pattern.captures_iter(&text).map(|c| c[1].to_string());
        Ok(found.collect())
    };
    let mut used = BTreeSet::new();
    for path in own {
        let small = path.to_ascii_lowercase();
        if [".html", ".css", ".svg"].iter().any(|e| small.ends_with(e)) {
            used.extend(names(r"var\(\s*(--[A-Za-z0-9_-]+)", &folder.join(path))?);
        }
    }
    let css = folder.join(in_design::TOKENS_CSS);
    if css.exists() {
        let defined = names(r"(--[A-Za-z0-9_-]+)\s*:", &css)?;
        used.retain(|name| defined.contains(name));
    }
    Ok(used)
}

/// The words of a text of the design. A character a reader does not see is dropped, so it cuts no
/// word in two; a line break or another control character parts words.
fn seen(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !is_unseen(*c))
        .collect();
    js::words(&text).join(" ")
}

/// Text of the design on one line of Markdown, with nothing in it that Markdown reads.
fn line(text: &str) -> String {
    let mut shown = String::new();
    for c in seen(text).chars() {
        if "\\`|<[*_".contains(c) {
            shown.push('\\');
        }
        shown.push(c);
    }
    shown
}

/// Text of the design as code; a backtick in it would end the span.
fn code(text: &str) -> String {
    format!("`{}`", seen(text).replace('`', "'"))
}

/// The names in a list of the manifest.
fn words(list: &[Value]) -> String {
    let names: Vec<String> = list.iter().filter_map(Value::as_str).map(code).collect();
    if names.is_empty() {
        NONE.to_string()
    } else {
        names.join(", ")
    }
}

/// One entry per line.
fn listed(entries: impl Iterator<Item = String>) -> String {
    let lines: Vec<String> = entries.map(|entry| format!("- {}", code(&entry))).collect();
    or_none(&lines)
}

/// The lines of a list, or that it is empty.
fn or_none(lines: &[String]) -> String {
    if lines.is_empty() {
        format!("- {NONE}")
    } else {
        lines.join("\n")
    }
}

/// The template with its marks filled in one pass: a mark inside a value stays text.
fn fill(template: &str, values: &BTreeMap<&str, String>) -> Result<String, DfwError> {
    let mark = Regex::new(r"\{\{(\w+)\}\}").map_err(|err| DfwError::internal(err.to_string()))?;
    let filled = mark.replace_all(template, |c: &Captures| {
        values.get(&c[1]).cloned().unwrap_or_default()
    });
    Ok(filled.into_owned())
}

#[cfg(test)]
mod tests;
