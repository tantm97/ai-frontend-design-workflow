//! The "Concept" section: the style guide of the project (`design/system/style.json`) with
//! the project's own reasoning from DESIGN.md, which wins over the generic style-guide text.

use serde_json::Value;

use super::components::Inline;
use super::text::{bullets, has_heading, md_parts, part_body};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::with_js_classes;
use crate::design::html::{escape_html as esc, without_comments};
use crate::design::style::key as style_key;

/// The strings of a JSON array (`(list || []).map(...)`); anything else is no list.
fn items(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|v| js::to_string(Some(v))).collect())
        .unwrap_or_default()
}

/// The section for style guide `style`; `md` is the text of DESIGN.md (empty without one).
pub(super) fn concept(style: &Value, md: &str, inline: &Inline) -> Result<String, DfwError> {
    let section = |h: &str| -> String {
        match md_parts(md)
            .into_iter()
            .find(|part| has_heading(part, &[h]))
        {
            Some(part) => js::trim(&without_comments(part_body(part))).to_string(),
            None => String::new(),
        }
    };
    // `split(/\n\s*\n/)[0]`: the first paragraph.
    let direction = section("Direction");
    let blank_line = with_js_classes(r"\n\s*\n")?;
    let direction = blank_line.split(&direction).next().unwrap_or_default();
    let rationale = section("Rationale");
    let project_why = bullets(&rationale, 1);
    let lead = if !direction.is_empty() && !direction.starts_with("TODO") {
        inline.md(direction)
    } else {
        esc(&js::to_string(style.get(style_key::CONCEPT)))
    };
    let why: Vec<String> = if project_why.is_empty() {
        items(style.get(style_key::RATIONALE))
    } else {
        project_why.iter().map(|s| s.to_string()).collect()
    };
    // The advice below is the guide's, which was written for some kinds of product: a project of
    // another kind chose it for its looks.
    let fits = items(style.get(style_key::FITS));
    let made_for = if fits.is_empty() {
        String::new()
    } else {
        format!(
            "\n  <p>The style guide was made for {}. Where DESIGN.md says otherwise, DESIGN.md decides.</p>",
            esc(&fits.join(", "))
        )
    };
    let card = |title: &str, key: &str| {
        let list = items(style.get(key));
        if list.is_empty() {
            return String::new();
        }
        let lines: String = list
            .iter()
            .map(|x| format!("<li>{}</li>", inline.lead(x)))
            .collect();
        format!("<div class=\"ds-card\"><h4>{title}</h4><ul>{lines}</ul></div>")
    };
    let why_card = if why.is_empty() {
        String::new()
    } else {
        let rows: String = why.iter().map(|x| inline.why(x)).collect();
        format!(
            "<div class=\"ds-card ds-card--wide\"><h4>Why{}</h4><table class=\"ds-why\"><thead><tr><th>Decision</th><th>Because</th></tr></thead><tbody>{rows}</tbody></table></div>",
            if project_why.is_empty() { " (style guide)" } else { " (DESIGN.md)" }
        )
    };
    let layout = if js::truthy(style.get(style_key::LAYOUT)) {
        format!(
            "<div class=\"ds-card\"><h4>Layout and grid</h4><p>{}</p></div>",
            esc(&js::to_string(style.get(style_key::LAYOUT)))
        )
    } else {
        String::new()
    };
    let motifs = style
        .get(style_key::MOTIFS)
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty())
        .map_or(String::new(), |list| {
            let rows: String = list
                .iter()
                .map(|m| {
                    format!(
                        "<dt>{}</dt><dd>{}</dd>",
                        esc(&js::to_string(m.get(style_key::NAME))),
                        esc(&js::to_string(m.get(style_key::USE)))
                    )
                })
                .collect();
            format!("<div class=\"ds-card\"><h4>Signature motifs</h4><dl>{rows}</dl></div>")
        });
    Ok(format!(
        "<section data-dfw-id=\"system.style\"><h2>Concept</h2>
  <p class=\"ds-lead\">{lead}</p>{made_for}
  <div class=\"ds-cards\">
  {why_card}
  {}
  {}
  {layout}
  {motifs}
  {}
  </div>
  </section>",
        card("Do (style guide)", "do"),
        card("Don't (style guide)", "dont"),
        card("Component rules (style guide)", "components"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The lead paragraph of the Concept section for DESIGN.md text `md`.
    fn lead(md: &str) -> String {
        let style = json!({ (style_key::CONCEPT): "fallback" });
        let html = concept(&style, md, &Inline::new().unwrap()).unwrap();
        let open = "ds-lead\">";
        let start = html.find(open).unwrap() + open.len();
        html[start..start + html[start..].find("</p>").unwrap()].to_string()
    }

    #[test]
    fn comments_of_a_section_are_dropped() {
        assert_eq!(
            lead("# T\n## Direction\n<!-- TODO -->Calm\r\n<!-- a\nb -->"),
            "Calm"
        );
        // A section that is only a comment falls back to the style guide.
        assert_eq!(
            lead("# T\n## Direction\n<!-- Write the direction -->"),
            "fallback"
        );
    }

    #[test]
    fn a_comment_in_a_quoted_attribute_or_unclosed_stays() {
        assert_eq!(
            lead("# T\n## Direction\n<i title='<!-- x -->'>Bold</i>"),
            "&lt;i title='&lt;!-- x --&gt;'&gt;Bold&lt;/i&gt;"
        );
        assert_eq!(
            lead("# T\n## Direction\nCalm <!-- open"),
            "Calm &lt;!-- open"
        );
    }
}
