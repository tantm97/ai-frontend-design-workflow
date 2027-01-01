//! The "Concept" section: the style guide of the project (`design/system/style.json`) with
//! the project's own reasoning from DESIGN.md, which wins over the generic style-guide text.

use serde_json::Value;

use super::describe::Inline;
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

/// Whose the advice on the page is, for a reader who would take it for the project's own: the guide
/// was written for some kinds of product, and a project of another kind chose it for its looks.
fn origin(style: &Value, dos: &[String], donts: &[String]) -> String {
    let of_guide = |own: &[String], key: &str| own.is_empty() && !items(style.get(key)).is_empty();
    let [guide_dos, guide_donts] = [of_guide(dos, "do"), of_guide(donts, "dont")];
    let fits = items(style.get(style_key::FITS));
    let mut parts = Vec::new();
    if (guide_dos || guide_donts || of_guide(&[], "components")) && !fits.is_empty() {
        parts.push(format!(
            "The style guide was made for {}. Where DESIGN.md says otherwise, DESIGN.md decides.",
            esc(&fits.join(", "))
        ));
    }
    let other = match (guide_dos, guide_donts) {
        (true, false) if !donts.is_empty() => Some("Do"),
        (false, true) if !dos.is_empty() => Some("Don't"),
        _ => None,
    };
    parts.extend(other.map(|other| {
        format!("{other}: from the style guide, DESIGN.md has no section of that name with a list.")
    }));
    if parts.is_empty() {
        return String::new();
    }
    format!("\n  <p class=\"ds-note\">{}</p>", parts.join(" "))
}

/// The heading of a part of DESIGN.md without what people write in different ways: letter case,
/// apostrophes, a colon at the end. `Do's:` is `dos`; empty for a part without a heading.
fn plain_heading(part: &str) -> String {
    let first = part.lines().next().unwrap_or_default();
    let name = first.strip_prefix("## ").unwrap_or_default().trim();
    let name = name.strip_suffix(':').unwrap_or(name).trim_end();
    let name = name.replace(['\'', '\u{2018}', '\u{2019}'], "");
    name.to_lowercase()
}

/// The section for style guide `style`; `md` is the text of DESIGN.md (empty without one).
pub(super) fn concept(style: &Value, md: &str, inline: &Inline) -> Result<String, DfwError> {
    let body = |is_it: &dyn Fn(&str) -> bool| -> String {
        match md_parts(md).into_iter().find(|part| is_it(part)) {
            Some(part) => js::trim(&without_comments(part_body(part))).to_string(),
            None => String::new(),
        }
    };
    let section = |heading: &str| body(&|part| has_heading(part, &[heading]));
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
    let [dos, donts] = [["do", "dos"], ["dont", "donts"]].map(|names| {
        let text = body(&|part| names.contains(&plain_heading(part).as_str()));
        let own = bullets(&text, 1);
        let own = own.into_iter().filter(|line| !line.starts_with("TODO"));
        own.map(str::to_string).collect::<Vec<_>>()
    });
    let origin = origin(style, &dos, &donts);
    let card = |name: &str, own: &[String], key: &str| {
        let (list, whose) = if own.is_empty() {
            (items(style.get(key)), "style guide")
        } else {
            (own.to_vec(), "DESIGN.md")
        };
        if list.is_empty() {
            return String::new();
        }
        let title = format!("{name} ({whose})");
        let kind = match key {
            "do" => " ds-rule--do",
            "dont" => " ds-rule--dont",
            "components" => " ds-card--wide",
            _ => "",
        };
        let lines: String = list
            .iter()
            .map(|x| format!("<li>{}</li>", inline.lead(x)))
            .collect();
        format!("<div class=\"ds-card{kind}\"><h3>{title}</h3><ul>{lines}</ul></div>")
    };
    let why_card = if why.is_empty() {
        String::new()
    } else {
        let list = if why.iter().any(|x| inline.has_reason(x)) {
            let rows: String = why.iter().map(|x| inline.why(x)).collect();
            format!("<table class=\"ds-why\"><thead><tr><th>Decision</th><th>Because</th></tr></thead><tbody>{rows}</tbody></table>")
        } else {
            let lines = why.iter().map(|x| format!("<li>{}</li>", inline.md(x)));
            format!("<ul>{}</ul>", lines.collect::<String>())
        };
        format!(
            "<div class=\"ds-card ds-card--wide\"><h3>Why{}</h3>{list}</div>",
            if project_why.is_empty() {
                " (style guide)"
            } else {
                " (DESIGN.md)"
            }
        )
    };
    let layout = if js::truthy(style.get(style_key::LAYOUT)) {
        format!(
            "<div class=\"ds-card\"><h3>Layout and grid</h3><p>{}</p></div>",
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
            format!("<div class=\"ds-card\"><h3>Signature motifs</h3><dl>{rows}</dl></div>")
        });
    Ok(format!(
        "<section class=\"ds-chapter\" id=\"concept\" data-dfw-id=\"system.style\"><h2>Concept</h2>
  <p class=\"ds-lead\">{lead}</p>{origin}
  <div class=\"ds-cards\">
  {}
  {}
  {why_card}
  {layout}
  {motifs}
  {}
  </div>
  </section>",
        card("Do", &dos, "do"),
        card("Don't", &donts, "dont"),
        card("Component rules", &[], "components"),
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

    /// The titles of the cards and the words of the guide, for DESIGN.md text `md`.
    fn cards(md: &str) -> String {
        let style = json!({ "fits": ["shops"], "do": ["Guide yes."], "dont": ["Guide no."] });
        concept(&style, md, &Inline::new().unwrap()).unwrap()
    }

    /// As with the reasons: what the project wrote stands in the place of the guide's.
    #[test]
    fn the_projects_own_dos_and_donts_replace_those_of_the_guide() {
        const GUIDE: &str = "Guide";
        const OWN_NO: &str = "<h3>Don't (DESIGN.md)</h3><ul><li>Own no.</li></ul>";
        let both = cards("# T\n## Do\n- Own yes.\n\n## Don't\n- Own no.\n");
        for part in ["<h3>Do (DESIGN.md)</h3><ul><li>Own yes.</li></ul>", OWN_NO] {
            assert!(both.contains(part), "{part}: {both}");
        }
        assert!(!both.contains(GUIDE) && !both.contains("made for"));
        // One of them: the other stays the guide's, and each says whose it is.
        let one = cards("# T\n## Don\u{2019}t\n- Own no.\n");
        for part in [
            "<h3>Do (style guide)</h3><ul><li>Guide yes.</li></ul>",
            OWN_NO,
            "Do: from the style guide, DESIGN.md has no",
            "made for shops",
        ] {
            assert!(one.contains(part), "{part}: {one}");
        }
        for (yes, no) in [
            ("Dos", "Don'ts"),
            ("Do's:", "DON\u{2019}T :"),
            ("do\u{2019}s", "don\u{2018}ts:"),
        ] {
            let own = cards(&format!("## {yes}\n- Own yes.\n## {no}\n- Own no.\n"));
            assert!(!own.contains(GUIDE), "{yes}, {no}: {own}");
        }
        let other = cards("## Do not forget\n- Own yes.\n## Donations\n- Own no.\n");
        assert!(!other.contains("Own"), "{other}");
        // A section without a line says nothing yet.
        for empty in [
            "",
            "## Do\n- TODO\n\n## Don't\n- TODO after G1\n",
            "## Do\n<!-- - an example -->\n\n## Don't\n",
        ] {
            let guide = cards(empty);
            assert!(guide.contains("Guide yes.") && guide.contains("Guide no."));
            assert!(!guide.contains("DESIGN.md has no"));
        }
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
