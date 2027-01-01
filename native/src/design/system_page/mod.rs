//! The generated "Design System" page: foundations (from the DTCG tokens) and every component
//! master with its variants and examples. The page still contains `<dfw-use>`/`<dfw-icon>`; callers
//! compose it like any other design file.
//!
//! Split by job: `foundations` (tokens as palette, roles, type, spacing, shape), `concept` (the
//! style guide and DESIGN.md), `components` (one card per master), `describe` (what a master says), `examples` (the live examples
//! on it), `assets` (pictures and icons), `contents` (the list beside the page), `tokens` (lookups),
//! `text` (the JavaScript text rules the page depends on).

mod assets;
mod components;
mod concept;
mod contents;
mod describe;
mod examples;
mod foundations;
#[cfg(test)]
mod tests;
mod text;
mod tokens;

use serde_json::{json, Value};

use self::components::comp_section;
use self::describe::Inline;
use self::tokens::{load_tokens, Tokens, Vars};
use super::compose::{list_icons, load_components, ComponentDef, Library};
use super::html::escape_html as esc;
use super::tokens::TokenEntry;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::finding;
use crate::core::paths::{doc, file, in_design, project_paths, Places, Project};
use crate::design::dsaudit::audit_design_system;
use crate::design::style::key as style_key;

/// The page's own styles.
const CSS: &str = include_str!("../system_page.css");
/// What the page does by itself: the place in the contents, the search, the notes on examples that
/// do not fit or show nothing. Without it the page is complete and its links work.
const SCRIPT: &str = include_str!("../system_page.js");

/// The Design System page of a project. `design_base` is the URL prefix under which `design/` is
/// served (`../` from `design/system/`).
pub fn render_system_page(root: &Project, design_base: &str) -> Result<String, DfwError> {
    let p = project_paths(root);
    let manifest = js::read_json(&p.manifest, Some(json!({})))?;
    let all = load_tokens(root)?;
    let tokens = Tokens::new(&all);
    let lib = load_components(root)?;
    let icons = list_icons(root)?;
    let head_file = &p.head;
    let head = if head_file.exists() {
        js::read_text(head_file)?.replace("{{base}}", design_base)
    } else {
        String::new()
    };
    let vars = Vars::load(root)?;
    let inline = Inline::new()?;
    let style_file = &p.style;
    let style = if style_file.exists() {
        js::read_json(style_file, Some(Value::Null))?
    } else {
        Value::Null
    };
    let style = Some(&style).filter(|s| js::truthy(Some(s)));
    let files = assets::assets(&p.design.join(file::ASSETS))?;
    let groups = component_groups(&lib);
    let design_md = root.doc_path(doc::DESIGN);
    let md = if design_md.exists() {
        js::read_text(&design_md)?
    } else {
        String::new()
    };
    let audit = audit_design_system(root)?;

    // The base styles of the project, as every screen has them; not every project has the file.
    let base_css = p.design.join(file::STYLES).join(file::BASE_CSS);
    let mut sheets = vec![in_design::TOKENS_CSS];
    sheets.extend(base_css.exists().then_some(in_design::BASE_CSS));
    sheets.push(in_design::COMPONENTS_CSS);
    let sheets: Vec<String> = sheets
        .into_iter()
        .map(|sheet| format!("<link rel=\"stylesheet\" href=\"{design_base}{sheet}\">"))
        .collect();

    let product = manifest_text(&manifest, "product", "");
    let sample = manifest_text(&manifest, "sampleText", "The quick brown fox · 0123456789");
    let concept = match style {
        Some(style) => concept::concept(style, &md, &inline)?,
        None => String::new(),
    };
    let chapters = chapters(&all, &tokens, &vars, lib.get(Some("text")), &sample)?;
    let (audit_title, audit_html) = audit_html(&audit);
    let assets_html = assets::assets_html(&root.places, &files, design_base);
    let icons_html = assets::icons_html(&icons);
    let mut sections = chapters;
    sections.push(Chapter {
        id: "icons",
        title: "Icons",
        note: count_note(icons.len(), "icon", "from Lucide"),
        html: icons_html,
    });
    sections.push(Chapter {
        id: "assets",
        title: "Assets",
        note: count_note(files.len(), "file", ""),
        html: assets_html,
    });
    sections.push(Chapter {
        id: "audit",
        title: "Senior review",
        note: audit_title.clone(),
        html: audit_html,
    });
    let mut links: Vec<contents::Chapter> = Vec::new();
    if !concept.is_empty() {
        links.push(("concept", "Concept"));
    }
    links.extend(sections.iter().map(|c| (c.id, c.title)));
    let styles = sheets.join("\n") + "\n" + &examples::window_styles(lib.iter());
    let style_name = style.map(|s| js::to_string(s.get(style_key::NAME)));
    let facts = facts(&groups, style_name.as_deref(), &audit_title);
    Ok([
        page_head(&manifest, &head, &styles),
        contents::contents(&product, &links, &groups),
        page_header(&product, &facts),
        "<div class=\"ds-part\" id=\"foundations\"><h2>Foundations</h2><p>What every screen is made from: colour, type, space and shape.</p></div>\n".to_string(),
        concept,
        sections.iter().map(Chapter::html).collect(),
        components_html(&root.places, &groups, lib.len(), &vars, &inline)?,
        format!("\n</main>\n<script data-dfw-page>\n{SCRIPT}</script>\n</body>\n</html>\n"),
    ]
    .concat())
}

/// A text of design.json, or `fallback` when it is missing or empty.
fn manifest_text(manifest: &Value, key: &str, fallback: &str) -> String {
    let v = manifest.get(key);
    if js::truthy(v) {
        js::to_string(v)
    } else {
        fallback.to_string()
    }
}

/// The masters by group, groups in the order they first appear.
fn component_groups(lib: &Library) -> Vec<(&str, Vec<&ComponentDef>)> {
    let mut groups: Vec<(&str, Vec<&ComponentDef>)> = Vec::new();
    for d in lib.iter() {
        match groups.iter_mut().find(|(g, _)| *g == d.group) {
            Some((_, list)) => list.push(d),
            None => groups.push((&d.group, vec![d])),
        }
    }
    groups
}

/// The document up to the start of the body.
fn page_head(manifest: &Value, head: &str, sheets: &str) -> String {
    format!(
        "<!doctype html>
<html lang=\"{lang}\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>Design System - {title}</title>
<meta name=\"description\" content=\"Foundations and components of the {product} design system.\">
{head}
{sheets}<style>
{CSS}</style>
</head>
<body class=\"ds\" data-dfw-id=\"system\">
<a class=\"ds-skip\" href=\"#main\">Skip the list of contents</a>
",
        lang = esc(&manifest_text(manifest, "lang", "en")),
        title = esc(&manifest_text(manifest, "product", "Product")),
        product = esc(&manifest_text(manifest, "product", "")),
    )
}

/// `12 icons, from Lucide`.
fn count_note(n: usize, what: &str, more: &str) -> String {
    let plural = if n == 1 { "" } else { "s" };
    let more = if more.is_empty() {
        String::new()
    } else {
        format!(", {more}")
    };
    format!("{n} {what}{plural}{more}")
}

/// The line under the title: how much there is, the style guide, the state of the review.
fn facts(groups: &[(&str, Vec<&ComponentDef>)], style: Option<&str>, audit: &str) -> String {
    let n: usize = groups.iter().map(|(_, list)| list.len()).sum();
    let mut facts = vec![format!(
        "<a href=\"#components\">{}</a>",
        count_note(n, "component", "")
    )];
    facts.extend(style.map(|name| format!("<span>Style guide: {}</span>", esc(name))));
    facts.push(format!("<a href=\"#audit\">Review: {audit}</a>"));
    facts.join("")
}

/// The start of the content, with the title of the page.
fn page_header(product: &str, facts: &str) -> String {
    let title = if product.is_empty() {
        "Design System".to_string()
    } else {
        format!("{} design system", esc(product))
    };
    format!("\n<main class=\"ds-main\" id=\"main\">\n<header data-dfw-id=\"system.header\"><h1>{title}</h1><p>{facts}</p></header>\n")
}

/// A chapter of the foundations.
struct Chapter {
    /// The id it is linked by, also the end of its `data-dfw-id`.
    id: &'static str,
    title: &'static str,
    /// A short fact beside the title; may be empty.
    note: String,
    html: String,
}

impl Chapter {
    fn html(&self) -> String {
        let Chapter {
            id,
            title,
            note,
            html,
        } = self;
        let note = if note.is_empty() {
            String::new()
        } else {
            format!(" <small>{note}</small>")
        };
        format!("\n<section class=\"ds-chapter\" id=\"{id}\" data-dfw-id=\"system.{id}\"><h2>{title}{note}</h2>\n{html}\n</section>\n")
    }
}

/// The chapters that show the tokens by what they are.
fn chapters(
    all: &[TokenEntry],
    tokens: &Tokens,
    vars: &Vars,
    text_master: Option<&ComponentDef>,
    sample: &str,
) -> Result<Vec<Chapter>, DfwError> {
    let chapter = |id, title, html| Chapter {
        id,
        title,
        note: String::new(),
        html,
    };
    let scale_note = tokens.description("font.size.md");
    let scale_note = if scale_note.is_empty() {
        scale_note
    } else {
        format!("<p class=\"ds-note\">{}</p>", esc(&scale_note))
    };
    Ok(vec![
        chapter(
            "colors",
            "Colour",
            [
                foundations::proportion(tokens),
                foundations::roles(tokens)?,
                foundations::status(tokens),
                foundations::palette(all, tokens)?,
            ]
            .concat(),
        ),
        chapter(
            "typography",
            "Typography",
            [
                foundations::families(all, tokens),
                scale_note,
                foundations::text_styles(text_master, all, tokens, sample)?,
            ]
            .concat(),
        ),
        chapter(
            "spacing",
            "Spacing",
            format!(
                "<div class=\"ds-space\">{}</div>",
                foundations::spacing(all)
            ),
        ),
        chapter(
            "shape",
            "Shape and elevation",
            format!(
                "<div class=\"ds-shapes\">{}</div>",
                foundations::shapes(all)
            ),
        ),
        chapter("tokens", "All tokens", foundations::all_tokens(all, vars)),
    ])
}

/// The findings of the review that are shown at once; the others are folded.
const FINDINGS_SHOWN: usize = 6;

/// The audit section's title and list, what must change first.
fn audit_html(audit: &[Value]) -> (String, String) {
    let level = |x: &Value| js::to_string(x.get(finding::LEVEL));
    let count = |name: &str| audit.iter().filter(|x| level(x) == name).count();
    let audit_title = if audit.is_empty() {
        "clean".to_string()
    } else {
        format!("{} must, {} should", count("error"), count("warn"))
    };
    let audit_html = if audit.is_empty() {
        "<p>Contrast, semantic colours, neutral temperature, type rhythm and rationale all pass.</p>".to_string()
    } else {
        let mut audit: Vec<&Value> = audit.iter().collect();
        audit.sort_by_key(|x| level(x) != "error");
        let rows: Vec<String> = audit
            .iter()
            .map(|x| {
                let level = level(x);
                let label = match level.as_str() {
                    "error" => "MUST",
                    "warn" => "SHOULD",
                    "info" => "NOTE",
                    _ => "undefined",
                };
                format!(
                    "<li class=\"lv-{level}\"><b>{label}</b>{}</li>",
                    esc(&js::to_string(x.get(finding::MESSAGE)))
                )
            })
            .collect();
        let (first, rest) = rows.split_at(rows.len().min(FINDINGS_SHOWN));
        let more = if rest.is_empty() {
            String::new()
        } else {
            format!("<details class=\"ds-dev\" data-dfw-own=\"open\"><summary><b>{} more</b></summary><ul class=\"ds-audit ds-dev__body\">{}</ul></details>", rest.len(), rest.concat())
        };
        format!("<ul class=\"ds-audit\">{}</ul>{more}", first.concat())
    };
    (audit_title, audit_html)
}

/// The components by group, or how to make the first one.
fn components_html(
    places: &Places,
    groups: &[(&str, Vec<&ComponentDef>)],
    count: usize,
    vars: &Vars,
    inline: &Inline,
) -> Result<String, DfwError> {
    let mut components = String::new();
    for (i, (group, list)) in groups.iter().enumerate() {
        components.push_str(&format!(
            "\n<section class=\"ds-group\" id=\"{}\"><h3>{} <small>{}</small></h3>",
            contents::group_id(i),
            esc(group),
            count_note(list.len(), "component", "")
        ));
        for d in list {
            components.push_str(&comp_section(d, vars, inline)?);
        }
        components.push_str("</section>");
    }
    if components.is_empty() {
        components.push_str(&format!("<p class=\"ds-empty\">No components yet. Create {}/&lt;name&gt;.html (see the design-format reference).</p>", places.design(in_design::COMPONENTS)));
    }
    Ok(format!("\n<section id=\"components\" data-dfw-id=\"system.components\"><div class=\"ds-part\"><h2>Components</h2><p>{}. Every name on an example is a variant, a size or a state to ask for.</p></div>{components}\n</section>", count_note(count, "component", "")))
}
