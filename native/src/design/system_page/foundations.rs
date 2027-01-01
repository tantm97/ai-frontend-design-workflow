//! The foundations of the page, from the tokens: palette ramps, colour roles with their
//! contrast checks, status colours, type families and styles, spacing, shape and elevation.

use serde_json::Value;

use super::components::sign;
use super::describe::describe_parts;
use super::text::{cut_note, dim, DOT};
use super::tokens::{Tokens, Vars};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::with_js_classes;
use crate::design::color::contrast;
use crate::design::compose::ComponentDef;
use crate::design::html::escape_html as esc;
use crate::design::tokens::TokenEntry;
use crate::design::tokens::{css_var_name, key as dtcg_key};

/// The token of the eyebrow label size.
const EYEBROW_SIZE: &str = "font.eyebrow.size";
/// The tokens of the type sizes start with this.
const SIZES: &str = "font.size.";

const ROLE_GROUPS: [(&str, &[&str]); 5] = [
    (
        "Surfaces",
        &["canvas", "surface", "surface-sunken", "surface-hover"],
    ),
    ("Text", &["ink", "muted", "subtle", "accent-text"]),
    (
        "Lines and focus",
        &["rule", "border", "border-strong", "focus", "focus-ring"],
    ),
    (
        "Action",
        &["accent", "accent-hover", "accent-soft", "on-accent"],
    ),
    ("Brand and signature", &["brand", "on-brand", "signature"]),
];

/// What each role is checked against, and the WCAG target.
const ROLE_CHECK: [(&str, &str, f64); 10] = [
    ("ink", "surface", 7.0),
    ("muted", "surface", 4.5),
    ("subtle", "surface", 4.5),
    ("accent-text", "accent-soft", 4.5),
    ("border", "surface", 3.0),
    ("border-strong", "surface", 3.0),
    ("focus", "surface", 3.0),
    ("accent", "surface", 4.5),
    ("on-accent", "accent", 4.5),
    ("on-brand", "brand", 4.5),
];

const TEXT_STYLES: [(&str, &str, &str); 11] = [
    ("display-xl", "Display XL", "Hero numbers, one per screen"),
    (
        "display-lg",
        "Display L",
        "Page titles on marketing/overview",
    ),
    ("display-md", "Display M", "Section titles, key figures"),
    ("display-sm", "Display S", "Screen titles, names to confirm"),
    ("title", "Title", "Card and dialog titles"),
    ("subtitle", "Subtitle", "Emphasised lines"),
    ("body", "Body", "Default reading text"),
    ("body-sm", "Body S", "Dense UI, tables"),
    ("caption", "Caption", "Labels, meta, timestamps"),
    ("eyebrow", "Eyebrow", "Section openers"),
    ("mono", "Mono", "IDs, codes, numbers to compare"),
];

/// Palette: one compact strip per ramp, with a dot on the steps a role uses.
pub(super) fn palette(all: &[TokenEntry], tokens: &Tokens) -> Result<String, DfwError> {
    struct Step<'a> {
        step: String,
        key: String,
        token: &'a TokenEntry,
    }
    let step_re = with_js_classes(&format!(r"^({DOT}*)-(\d+)$"))?;
    let mut ramps: Vec<(String, Vec<Step>)> = Vec::new();
    for t in all
        .iter()
        .filter(|t| t.is_type("color") && t.name.starts_with("color.palette."))
    {
        let key = t.name.replacen("color.palette.", "", 1);
        let (ramp, step) = match step_re.captures(&key) {
            Some(m) => (m[1].to_string(), m[2].to_string()),
            None => (key.clone(), String::new()),
        };
        let at = match ramps.iter().position(|(name, _)| *name == ramp) {
            Some(at) => at,
            None => {
                ramps.push((ramp, Vec::new()));
                ramps.len() - 1
            }
        };
        ramps[at].1.push(Step {
            step,
            key,
            token: t,
        });
    }
    let mut used_steps: Vec<(String, Vec<&str>)> = Vec::new();
    for (_, roles) in ROLE_GROUPS {
        for r in roles {
            let a = tokens.alias_of(&format!("color.{r}"));
            if a.is_empty() {
                continue;
            }
            match used_steps.iter_mut().find(|(k, _)| *k == a) {
                Some((_, list)) => list.push(r),
                None => used_steps.push((a, vec![r])),
            }
        }
    }
    let mut palette_html = String::new();
    for (name, list) in &ramps {
        let intent = list
            .iter()
            .find(|x| x.step == "500")
            .map(|x| js::or_empty(x.token.description.as_ref()))
            .unwrap_or_default();
        let intent = cut_note(&cut_note(&intent, "Used for:")?, "Reserve step")?;
        let mut chips = String::new();
        for x in list {
            let hex = tokens.hex_of(&x.token.value).unwrap_or_default();
            let used = used_steps
                .iter()
                .find(|(k, _)| *k == x.key)
                .map(|(_, roles)| roles);
            let dark = contrast(&hex, "#ffffff") > contrast(&hex, "#000000");
            let title = format!(
                "{} {hex}{}",
                x.key,
                used.map_or(String::new(), |roles| format!(" · {}", roles.join(", ")))
            );
            // A colour alone has room for its value.
            let text = match (list.len(), x.step.is_empty()) {
                (1, true) => hex.clone(),
                (1, false) => format!("{} {hex}", x.step),
                _ => x.step.clone(),
            };
            chips.push_str(&format!(
                "<div class=\"ds-chip{}\" style=\"background:var({});color:{}\" title=\"{}\"><span>{}</span>{}</div>",
                if used.is_some() { " is-used" } else { "" },
                x.token.var(),
                if dark { "#fff" } else { "#000" },
                esc(&title),
                esc(&text),
                if used.is_some() { "<i></i>" } else { "" }
            ));
        }
        palette_html.push_str(&format!(
            "<div class=\"ds-ramp\" data-dfw-id=\"system.palette.{name}\">
  <div class=\"ds-ramp__head\"><b>{name}</b><span>{intent}</span></div>
  <div class=\"ds-ramp__chips\">{chips}</div>
</div>",
            name = esc(name),
            intent = esc(&intent),
        ));
    }
    let palette = if ramps.is_empty() {
        String::new()
    } else {
        format!("<h3>Palette</h3><p class=\"ds-note\">The colours the roles are made from, 50 the lightest and 950 the darkest. A dot marks a step that a role uses; the others are kept for states and charts.</p>{palette_html}")
    };
    Ok(palette)
}

/// Roles by group: a swatch with its name, what it is for, where it comes from and whether its
/// contrast is enough, in words.
pub(super) fn roles(tokens: &Tokens) -> Result<String, DfwError> {
    let role_card = |r: &str| -> Result<String, DfwError> {
        let Some(hex) = tokens.role(r) else {
            return Ok(String::new());
        };
        let mut check = String::new();
        let target = ROLE_CHECK.iter().find(|(role, _, _)| *role == r);
        if let Some((_, against, min)) = target {
            if let Some(other) = tokens.role(against) {
                let c = contrast(&hex, &other);
                let ok = c >= *min;
                check = format!(
                    "<span class=\"ds-pass {}\">{} {}:1 on {}, {} {}:1</span>",
                    if ok { "ok" } else { "bad" },
                    if ok { "✓" } else { "✕" },
                    js::to_fixed(c, 1),
                    esc(against),
                    if ok { "needs" } else { "too low, needs" },
                    js::number(*min)
                );
            }
        }
        let name = format!("color.{r}");
        let step = tokens.alias_of(&name);
        let usage = cut_note(&tokens.description(&name), "Used for:")?;
        Ok(format!(
            "<li data-dfw-id=\"system.token.color.{r}\"><i class=\"ds-swatch\" style=\"background:var({})\"></i><b>{r}</b>{}<code>{}</code>{check}</li>",
            css_var_name(&name),
            if usage.is_empty() { String::new() } else { format!("<span>{}</span>", esc(&usage)) },
            esc(if step.is_empty() { &hex } else { &step }),
            r = esc(r),
        ))
    };
    let mut roles_html = String::new();
    for (group, roles) in ROLE_GROUPS {
        let cards = roles
            .iter()
            .map(|r| role_card(r))
            .collect::<Result<String, _>>()?;
        if !cards.is_empty() {
            roles_html.push_str(&format!(
                "<h3>{}</h3><ul class=\"ds-roles\">{cards}</ul>",
                esc(group)
            ));
        }
    }
    Ok(roles_html)
}

/// Status: four previews, not twelve swatches.
pub(super) fn status(tokens: &Tokens) -> String {
    let mut status_html = String::new();
    for (k, label) in [
        ("ok", "Success"),
        ("info", "Info"),
        ("warn", "Warning"),
        ("err", "Error"),
    ] {
        if tokens.get(&format!("color.status.{k}")).is_none() {
            continue;
        }
        status_html.push_str(&format!(
            "<div class=\"ds-status__item\" data-dfw-id=\"system.status.{k}\">
  <div class=\"ds-status__fill\" style=\"background:var(--color-status-{k});color:var({on})\">{label} fill</div>
  <div class=\"ds-status__tint\" style=\"background:var(--color-status-{k}-tint);color:var(--color-status-{k}-text)\">{label} message text</div>
</div>",
            on = if k == "warn" { "--color-on-warn" } else { "--color-on-fill" },
        ));
    }
    if status_html.is_empty() {
        return status_html;
    }
    format!("<h3>Status</h3><div class=\"ds-status\">{status_html}</div>")
}

/// The 60/30/10 proportion bar.
pub(super) fn proportion(tokens: &Tokens) -> String {
    if tokens.role("canvas").is_some() && tokens.role("accent").is_some() {
        format!(
            "<div class=\"ds-prop\" aria-label=\"Colour proportion\"><span style=\"flex:6;background:var(--color-canvas);color:var(--color-ink)\">60 · canvas + surfaces</span><span style=\"flex:3;background:var(--color-ink);color:var(--color-canvas)\">30 · ink + text</span><span style=\"flex:1;background:var(--color-accent);color:var(--color-on-accent)\">10 · accent</span>{}</div>",
            if tokens.role("signature").is_some() {
                "<span style=\"flex:.4;background:var(--color-signature)\" title=\"signature\"></span>"
            } else {
                ""
            }
        )
    } else {
        String::new()
    }
}

/// The type families, each in its own font.
pub(super) fn families(all: &[TokenEntry], tokens: &Tokens) -> String {
    let has_families = all.iter().any(|t| t.is_type("fontFamily"));
    let mut family_html = String::new();
    if has_families {
        family_html.push_str("<div class=\"ds-fams\">");
        for (n, note) in [
            ("display", "Display: titles and key numbers"),
            ("body", "UI and reading text"),
            ("mono", "Identifiers and codes"),
        ] {
            let Some(fam) = tokens.get(&format!("font.family.{n}")) else {
                continue;
            };
            let name = match &fam.value {
                Value::Array(list) => js::to_string(list.first()),
                other => js::or_empty(Some(other)),
            };
            family_html.push_str(&format!(
                "<div class=\"ds-fam\"><span class=\"ds-fam__aa\" style=\"font-family:var(--font-family-{n})\">Aa</span><b>{}</b><small>{}</small></div>",
                esc(&name),
                esc(note)
            ));
        }
        family_html.push_str("</div>");
    }
    family_html
}

/// The text styles of the project's `text` master in their real font: the named styles dfw
/// knows (in [`TEXT_STYLES`] order, with their usage) that the master has, then the master's own
/// variants with the meaning its description gives them. A style the master lacks is not shown:
/// `<dfw-use c="text" variant="...">` of a missing variant renders as the default style.
pub(super) fn text_styles(
    text: Option<&ComponentDef>,
    all: &[TokenEntry],
    tokens: &Tokens,
    sample: &str,
) -> Result<String, DfwError> {
    let Some(def) = text else {
        return Ok(sizes(all, sample));
    };
    let parts = describe_parts(def)?;
    let has = |v: &str| def.variants.iter().any(|own| own == v);
    let known = TEXT_STYLES
        .iter()
        .filter(|(v, ..)| has(v))
        .map(|&(v, label, usage)| (v, label.to_string(), usage.to_string()));
    let own = def
        .variants
        .iter()
        .filter(|v| !TEXT_STYLES.iter().any(|(k, ..)| k == v))
        .map(|v| {
            let usage = parts.meaning_of(v).unwrap_or_default().to_string();
            (v.as_str(), v.clone(), usage)
        });
    let mut html = String::from("<div class=\"ds-types\">");
    for (v, label, usage) in known.chain(own) {
        html.push_str(&text_style_row(v, &label, &usage, tokens, sample));
    }
    html.push_str("</div>");
    Ok(html)
}

/// One row of the type table: name, usage and size, then the sample in the style.
fn text_style_row(v: &str, label: &str, usage: &str, tokens: &Tokens, sample: &str) -> String {
    let size = match v {
        _ if v.starts_with("display") => tokens.size_of(v),
        "title" => tokens.size_of("xl"),
        "subtitle" => tokens.size_of("lg"),
        "body" => tokens.size_of("md"),
        "body-sm" | "mono" => tokens.size_of("sm"),
        "caption" => tokens.size_of("xs"),
        "eyebrow" => tokens
            .get(EYEBROW_SIZE)
            .and_then(|t| t.value.get(dtcg_key::AMOUNT)),
        _ => None,
    };
    let size = if js::truthy(size) {
        format!(" · {}px", js::to_string(size))
    } else {
        String::new()
    };
    let shown = if v.starts_with("display") {
        first_part(sample).to_string()
    } else if v == "mono" {
        "TP-TOOL-00421 · 20417".to_string()
    } else {
        sample.to_string()
    };
    format!(
        "<div class=\"ds-type\"><div class=\"ds-type__sample ds-live\"><dfw-use c=\"text\" variant=\"{v}\" as=\"div\">{}</dfw-use></div><p><b>{}</b><span>{}</span><code>text {}{size}</code></p></div>",
        esc(&shown),
        esc(label),
        esc(usage),
        esc(v),
    )
}

/// The type scale from the tokens, for a project without a `text` master: the sample at the true
/// size of every step, the largest first.
fn sizes(all: &[TokenEntry], sample: &str) -> String {
    let mut steps = dimension(all, SIZES);
    steps.sort_by(|a, b| amount(b).total_cmp(&amount(a)));
    let rows: String = steps
        .iter()
        .map(|t| {
            let step = t.name.replacen(SIZES, "", 1);
            let display = step.starts_with("display");
            format!(
                "<div class=\"ds-type\"><div class=\"ds-type__sample\" style=\"font-family:var(--font-family-{}, inherit);font-size:var({})\">{}</div><p><b>{}</b><code>{}</code></p></div>",
                if display { "display" } else { "body" },
                t.var(),
                esc(if display { first_part(sample) } else { sample }),
                esc(&step),
                esc(&dim(&t.value))
            )
        })
        .collect();
    if rows.is_empty() {
        return "<p class=\"ds-empty\">No type sizes yet. Add font.size tokens, or a text component with the styles.</p>".to_string();
    }
    format!("<div class=\"ds-types\">{rows}</div>")
}

/// The sample up to its first `·`: a large size shows a few words only.
fn first_part(sample: &str) -> &str {
    js::trim(sample.split('·').next().unwrap_or_default())
}

/// The number of a dimension; 0 for anything else.
fn amount(t: &TokenEntry) -> f64 {
    let v = t.value.get(dtcg_key::AMOUNT);
    if js::truthy(v) {
        js::to_number(v)
    } else {
        0.0
    }
}

fn dimension<'a>(all: &'a [TokenEntry], prefix: &str) -> Vec<&'a TokenEntry> {
    all.iter()
        .filter(|t| t.is_type("dimension") && t.name.starts_with(prefix))
        .collect()
}

/// The spacing scale, smallest first.
pub(super) fn spacing(all: &[TokenEntry]) -> String {
    let mut spaces = dimension(all, "space.");
    spaces.sort_by(|a, b| amount(a).total_cmp(&amount(b)));
    let mut spacing: String = spaces
        .iter()
        .map(|s| {
            format!(
                "<div data-dfw-id=\"system.token.{}\"><b>{}</b><span>{}</span><i style=\"width:var({})\"></i></div>",
                esc(&s.name),
                esc(&s.name.replacen("space.", "", 1)),
                esc(&dim(&s.value)),
                s.var()
            )
        })
        .collect();
    if spacing.is_empty() {
        spacing.push_str("<p class=\"ds-empty\">No spacing tokens yet.</p>");
    }
    spacing
}

/// Radii (the pill aside) and shadows.
pub(super) fn shapes(all: &[TokenEntry]) -> String {
    let radii = dimension(all, "radius.");
    let mut shapes = String::new();
    for r in radii.iter().filter(|r| !r.name.contains("pill")) {
        shapes.push_str(&format!(
            "<div><i style=\"border-radius:var({})\"></i><b>{}</b><span>{}</span></div>",
            r.var(),
            esc(&r.name.replacen("radius.", "radius ", 1)),
            esc(&dim(&r.value))
        ));
    }
    for s in all.iter().filter(|t| t.is_type("shadow")) {
        shapes.push_str(&format!(
            "<div><i class=\"sh\" style=\"border-radius:var(--radius-md, 4px);box-shadow:var({})\"></i><b>{}</b></div>",
            s.var(),
            esc(&s.name.replacen("shadow.", "shadow ", 1))
        ));
    }
    shapes
}

/// Every token with its value and its rule, folded; a component's tokens link to the rows.
pub(super) fn all_tokens(all: &[TokenEntry], vars: &Vars) -> String {
    let mut seen = std::collections::HashSet::new();
    let rows: String = all
        .iter()
        .filter(|t| seen.insert(t.var()))
        .map(|t| {
            let name = t.var().trim_start_matches('-').to_string();
            let value = vars.resolve(&format!("var({})", t.var()), 0);
            format!(
                "<tr id=\"t-{name}\"><td>{}</td><th scope=\"row\"><code>{name}</code></th><td>{}</td><td>{}</td></tr>",
                sign(&name, &value),
                esc(&js::slice16(&value, 0, 64)),
                esc(&js::or_empty(t.description.as_ref())),
                name = esc(&name),
            )
        })
        .collect();
    if rows.is_empty() {
        return "<p class=\"ds-empty\">No tokens yet.</p>".to_string();
    }
    format!(
        "<details class=\"ds-dev\" data-dfw-own=\"open\"><summary><b>Every token</b> <span>{} names with their values</span></summary><div class=\"ds-dev__body\"><table class=\"ds-tokens\"><thead><tr><td></td><th scope=\"col\">Token</th><th scope=\"col\">Value</th><th scope=\"col\">What it is for</th></tr></thead><tbody>{rows}</tbody></table></div></details>",
        seen.len()
    )
}
