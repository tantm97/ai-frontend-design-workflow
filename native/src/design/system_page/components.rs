//! The card of a component: what its description says (summary, rules, the meaning of a variant),
//! and the folded part for developers with its props, measures and tokens.

use super::describe::{describe_parts, root_rule, Inline, Parts};
use super::examples::{examples_of, figures, not_shown};
use super::tokens::Vars;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::js_re;
use crate::design::compose::ComponentDef;
use crate::design::html::escape_html as esc;
js_re!(SPACE, r"\s+");
js_re!(FONT_TAIL, r#""[^"]*",.*$"#);

/// Every constant expression of this file, for the test that compiles them.
#[cfg(test)]
pub(super) fn patterns() -> Vec<&'static regex::Regex> {
    vec![&SPACE, &FONT_TAIL]
}

/// The key declarations of a component's root class, with resolved values and token names.
pub(super) fn measures(def: &ComponentDef, vars: &Vars) -> Result<String, DfwError> {
    const WANT: [&str; 9] = [
        "min-height",
        "height",
        "width",
        "padding",
        "gap",
        "border-radius",
        "font",
        "font-size",
        "border",
    ];
    let Some(rule) = root_rule(def) else {
        return Ok(String::new());
    };
    let mut rows = String::new();
    for d in rule.split(';') {
        let Some((prop, val)) = d.split_once(':') else {
            continue;
        };
        let (prop, val) = (js::trim(prop), js::trim(val));
        if !WANT.contains(&prop) {
            continue;
        }
        let resolved = vars.resolve(val, 0);
        let resolved = FONT_TAIL.replace(&resolved, "");
        let resolved = SPACE.replace_all(&resolved, " ");
        let links: Vec<String> = vars.names_in(val).iter().map(|n| token_link(n)).collect();
        rows.push_str(&format!(
            "<tr><th scope=\"row\">{}</th><td>{}</td><td>{}</td></tr>",
            esc(prop),
            esc(&js::slice16(js::trim(&resolved), 0, 48)),
            links.join(" ")
        ));
    }
    if rows.is_empty() {
        return Ok(rows);
    }
    Ok(format!(
        "<table class=\"ds-spec\"><thead><tr><th scope=\"col\">Property</th><th scope=\"col\">Value</th><th scope=\"col\">Tokens</th></tr></thead><tbody>{rows}</tbody></table>"
    ))
}

/// The name of a token as a link to its row in the list of all tokens.
fn token_link(name: &str) -> String {
    let name = esc(name);
    format!("<a href=\"#t-{name}\"><code>{name}</code></a>")
}

/// Every token the styles of a master use: a swatch for a colour, a bar for a length, its value.
fn tokens_used(def: &ComponentDef, vars: &Vars) -> (usize, String) {
    let names = vars.names_in(&def.styles);
    let items: String = names
        .iter()
        .map(|name| {
            let value = vars.resolve(&format!("var(--{name})"), 0);
            format!(
                "<li>{}{}<span>{}</span></li>",
                sign(name, &value),
                token_link(name),
                esc(&js::slice16(&value, 0, 40))
            )
        })
        .collect();
    let html = if items.is_empty() {
        items
    } else {
        format!("<ul class=\"ds-uses\">{items}</ul>")
    };
    (names.len(), html)
}

/// What a token looks like, small: a swatch, a bar of its length (up to 48px), or nothing.
pub(super) fn sign(name: &str, value: &str) -> String {
    let value = js::trim(value);
    if name.starts_with("color-") {
        return format!(
            "<i class=\"ds-sign\" style=\"background:var(--{})\"></i>",
            esc(name)
        );
    }
    let px = value.strip_suffix("px").and_then(|n| n.parse::<f64>().ok());
    match px {
        Some(n) if n > 0.0 && !name.starts_with("font-") => format!(
            "<i class=\"ds-sign ds-sign--bar\" style=\"--n:{}px\"></i>",
            js::number(n.min(48.0))
        ),
        _ => "<i class=\"ds-sign ds-sign--none\"></i>".to_string(),
    }
}

/// The names of variants, sizes or props with what they mean and, for a prop, its default.
fn names_table(title: &str, list: &[String], parts: &Parts, def: &ComponentDef) -> String {
    if list.is_empty() {
        return String::new();
    }
    let has_default = |name: &String| {
        let mut defaults = def.prop_defaults.iter();
        defaults.any(|(k, v)| k == name && !v.is_empty())
    };
    // Names alone are one line; a table is for what they mean.
    if !list
        .iter()
        .any(|name| parts.meaning_of(name).is_some() || has_default(name))
    {
        let names: Vec<String> = list.iter().map(|name| esc(name)).collect();
        return format!("<div><h5>{title}</h5><p>{}</p></div>", names.join(", "));
    }
    let rows: String = list
        .iter()
        .map(|name| {
            let default = def.prop_defaults.iter().find(|(k, _)| k == name);
            let default = default
                .filter(|(_, v)| !v.is_empty())
                .map(|(_, v)| format!("<small>default: {}</small>", esc(v)));
            format!(
                "<tr><th scope=\"row\">{}</th><td>{} {}</td></tr>",
                esc(name),
                esc(parts.meaning_of(name).unwrap_or_default()),
                default.unwrap_or_default()
            )
        })
        .collect();
    format!("<div><h5>{title}</h5><table class=\"ds-names\"><tbody>{rows}</tbody></table></div>")
}

/// A rule that says what not to do, in the languages the masters were seen to be written in.
fn is_dont(rule: &str) -> bool {
    let rule = rule.to_lowercase();
    // "Use it with a text, never colour alone" says first what to do.
    if rule.starts_with("use ") {
        return false;
    }
    let starts = [
        "no ",
        "not ",
        "don't",
        "don\u{2019}t",
        "dont:",
        "avoid",
        "tránh",
        "đừng",
    ];
    let holds = [
        "never",
        "do not",
        "don't ",
        "don\u{2019}t ",
        "must not",
        "không bao giờ",
        "không được",
    ];
    starts.iter().any(|w| rule.starts_with(w)) || holds.iter().any(|w| rule.contains(w))
}

/// The rules of a component in two columns: how to use it, and what not to do.
fn rules(notes: &[String], inline: &Inline) -> String {
    let (donts, dos): (Vec<&String>, Vec<&String>) = notes.iter().partition(|n| is_dont(n));
    let column = |class: &str, title: &str, list: &[&String]| {
        if list.is_empty() {
            return String::new();
        }
        let items: String = list
            .iter()
            .map(|n| format!("<li>{}</li>", inline.lead(n)))
            .collect();
        format!("<div class=\"ds-rule {class}\"><h5>{title}</h5><ul>{items}</ul></div>")
    };
    let columns =
        column("ds-rule--do", "Use it", &dos) + &column("ds-rule--dont", "Do not", &donts);
    if columns.is_empty() {
        return columns;
    }
    format!("<div class=\"ds-rules\">{columns}</div>")
}

/// `1 prop`, `3 props`; nothing for none.
fn count(n: usize, what: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} {what}{}", if n == 1 { "" } else { "s" }))
}

/// What only a developer looks up, folded.
fn developer_part(def: &ComponentDef, parts: &Parts, vars: &Vars) -> Result<String, DfwError> {
    let (used, tokens) = tokens_used(def, vars);
    let block = |title: &str, html: String| {
        if html.is_empty() {
            html
        } else {
            format!("<div><h5>{title}</h5>{html}</div>")
        }
    };
    let counts: Vec<String> = [
        count(def.variants.len(), "variant"),
        count(def.sizes.len(), "size"),
        count(def.props.len(), "prop"),
        count(used, "token"),
    ]
    .into_iter()
    .flatten()
    .collect();
    Ok(format!(
        "<details class=\"ds-dev\" data-dfw-own=\"open\"><summary><b>For developers</b> <span>{}</span></summary><div class=\"ds-dev__body\">{}{}{}{}{}{}</div></details>",
        counts.join(", "),
        names_table("Variants", &def.variants, parts, def),
        names_table("Sizes", &def.sizes, parts, def),
        names_table("Props", &def.props, parts, def),
        block("Measures", measures(def, vars)?),
        block("Tokens", tokens),
        block("Master", format!("<p><code>{}</code></p>", esc(&def.file))),
    ))
}

/// The card of one component: name, one sentence, examples, rules, and the developer's part folded.
pub(super) fn comp_section(
    def: &ComponentDef,
    vars: &Vars,
    inline: &Inline,
) -> Result<String, DfwError> {
    let parts = describe_parts(def)?;
    let name = esc(def.display_name());
    let examples = examples_of(def);
    let missing = not_shown(def, &examples);
    let missing = if missing.is_empty() {
        String::new()
    } else {
        let names: Vec<String> = missing
            .iter()
            .map(|n| match parts.meaning_of(n) {
                Some(meaning) => format!("<b>{}</b> ({})", esc(n), inline.md(meaning)),
                None => format!("<b>{}</b>", esc(n)),
            })
            .collect();
        format!(
            "<p class=\"ds-missing\">No example yet: {}</p>",
            names.join(", ")
        )
    };
    let summary = if parts.summary.is_empty() {
        String::new()
    } else {
        format!("<p>{}</p>", inline.md(&parts.summary))
    };
    Ok(format!(
        "<section class=\"ds-comp\" data-dfw-id=\"system.component.{name}\" id=\"c-{name}\">
  <header><h4>{name}</h4>{summary}</header>
  {figures}
  {missing}{rules}
  {developer}
</section>",
        figures = figures(def, &examples, &parts, inline),
        rules = rules(&parts.notes, inline),
        developer = developer_part(def, &parts, vars)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_is_sorted_by_what_it_says_first() {
        for dont in [
            "Never two in a row.",
            "No shadow.",
            "It must not move.",
            "Tránh dùng hai lần.",
        ] {
            assert!(is_dont(dont), "{dont}");
        }
        for rule in [
            "Use it with a text; never colour alone.",
            "One for each view.",
        ] {
            assert!(!is_dont(rule), "{rule}");
        }
    }
}
