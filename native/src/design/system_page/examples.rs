//! The live examples of a component: each one in a frame of its own with the name of what it shows
//! (variant, size, state) on it. Whole screens are drawn as scaled screens.

use std::collections::HashSet;

use super::describe::{auto_examples, root_rule, Inline, Parts};
use crate::core::js;
use crate::design::compose::{attrs_of, use_name, Attrs, ComponentDef, USE_TAG};
use crate::design::html::{escape_html as esc, nodes, Node, Token, Tokenizer};
use crate::design::window_size::{fixed_window_rules, is_screen_variant, uses_window};

/// The attribute that names an example, on its outermost element.
const LABEL: &str = "data-dfw-example";
/// The longest comment before an example that is taken as its name.
const MAX_LABEL: usize = 60;
/// The longest prop value shown to tell two examples apart.
const MAX_VALUE: usize = 32;

/// The states an attribute of an instance puts it in.
const STATES: [(&str, &str); 10] = [
    ("disabled", "disabled"),
    ("aria-disabled", "disabled"),
    ("aria-busy", "loading"),
    ("aria-invalid", "invalid"),
    ("aria-pressed", "pressed"),
    ("aria-selected", "selected"),
    ("aria-checked", "checked"),
    ("checked", "checked"),
    ("aria-current", "current"),
    ("aria-expanded", "open"),
];

/// One example of a master, before it is drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Example {
    /// Its source.
    pub(super) html: String,
    /// What it shows.
    pub(super) label: String,
    /// The variant of the component in it; empty when the component is not in it.
    pub(super) variant: String,
    /// The size asked for.
    pub(super) size: String,
    /// The label was written by hand.
    named: bool,
    /// The props of the instance, to tell two examples with one label apart.
    props: Vec<(String, String)>,
}

/// The first instance of `name` in `html`, else the first instance of anything.
fn instance(html: &str, name: &str) -> Option<(bool, Attrs)> {
    let mut first = None;
    for token in Tokenizer::new(html) {
        let Token::Open(tag) = token else { continue };
        if !tag.is(html, USE_TAG) {
            continue;
        }
        let attrs = attrs_of(html, &tag.attrs);
        if use_name(&attrs) == Some(name) {
            return Some((true, attrs));
        }
        first.get_or_insert((false, attrs));
    }
    first
}

/// The text of a comment when it reads as a name.
fn comment_label(comment: &str) -> Option<String> {
    let text = comment.strip_prefix("<!--")?.strip_suffix("-->")?;
    let text = js::trim(text);
    (!text.is_empty() && text.chars().count() <= MAX_LABEL && !text.contains(['<', '{', '\n']))
        .then(|| text.to_string())
}

/// What an example of `def` shows, from the attributes of its instance.
fn read(def: &ComponentDef, html: &str, written: Option<String>) -> Example {
    let mut example = Example {
        html: html.to_string(),
        named: written.is_some(),
        label: written.unwrap_or_default(),
        ..Example::default()
    };
    let Some((own, attrs)) = instance(html, def.display_name()) else {
        if !example.named {
            example.label = "Example".into();
        }
        return example;
    };
    if !own {
        if !example.named {
            let name = use_name(&attrs).unwrap_or_default();
            example.label = format!("With {name}");
        }
        return example;
    }
    let or = |name: &str, default: &str| attrs.nonempty(name).unwrap_or(default).to_string();
    example.variant = or("variant", &def.default_variant);
    example.size = or("size", &def.default_size);
    let mut words = Vec::new();
    if !example.variant.is_empty() {
        words.push(example.variant.clone());
    }
    if attrs.nonempty("size").is_some() && def.sizes.len() > 1 {
        words.push(example.size.clone());
    }
    for (name, state) in STATES {
        let on = attrs.get(name).is_some_and(|v| v != "false");
        if on && !words.iter().any(|w| w == state) {
            words.push(state.to_string());
        }
    }
    if !example.named {
        example.label = if words.is_empty() {
            "default".into()
        } else {
            words.join(", ")
        };
    }
    example.props = def
        .props
        .iter()
        .filter_map(|p| Some((p.clone(), attrs.nonempty(p)?.to_string())))
        .collect();
    example
}

/// Two examples with one label say what else differs: the first prop whose value does, else a number.
fn tell_apart(examples: &mut [Example]) {
    let labels: Vec<String> = examples.iter().map(|e| e.label.clone()).collect();
    let mut done = HashSet::new();
    for label in &labels {
        let same: Vec<usize> = (0..labels.len()).filter(|i| labels[*i] == *label).collect();
        if same.len() < 2 || !done.insert(label.clone()) {
            continue;
        }
        let value = |i: usize, prop: &str| -> Option<String> {
            let found = examples[i].props.iter().find(|(name, _)| name == prop);
            found.map(|(_, v)| v.clone())
        };
        let telling = |prop: &String| {
            let values: HashSet<_> = same.iter().map(|i| value(*i, prop)).collect();
            values.len() == same.len() && values.iter().flatten().all(|v| js::len16(v) <= MAX_VALUE)
        };
        let prop = same
            .iter()
            .flat_map(|i| examples[*i].props.iter().map(|(name, _)| name.clone()))
            .find(telling);
        let suffixes: Vec<String> = same
            .iter()
            .enumerate()
            .map(
                |(n, i)| match prop.as_deref().and_then(|p| Some((p, value(*i, p)?))) {
                    Some((p, v)) => format!("{p}: {v}"),
                    None if prop.is_some() => String::new(),
                    None => (n + 1).to_string(),
                },
            )
            .collect();
        for (i, suffix) in same.iter().zip(suffixes) {
            if !suffix.is_empty() {
                examples[*i].label = format!("{label}, {suffix}");
            }
        }
    }
}

/// The examples of a master: one per outermost element of its `<dfw-examples>`, or one per variant
/// and size when it has none. Text between them stays with the element before it.
pub(super) fn examples_of(def: &ComponentDef) -> Vec<Example> {
    let source = if def.examples.is_empty() {
        auto_examples(def)
    } else {
        def.examples.clone()
    };
    let mut out: Vec<Example> = Vec::new();
    let mut comment = None;
    for node in nodes(&source, 0..source.len()) {
        match node {
            Node::Comment(range) => comment = comment_label(&source[range]),
            Node::Element(el) => {
                let written = attrs_of(&source, &el.open.attrs)
                    .nonempty(LABEL)
                    .map(str::to_string);
                let label = written.or(comment.take());
                out.push(read(def, &source[el.range], label));
            }
            Node::Text(range) => {
                let text = &source[range];
                if js::trim(text).is_empty() {
                    continue;
                }
                match out.last_mut() {
                    Some(last) => last.html.push_str(text),
                    None => out.push(read(def, text, comment.take())),
                }
            }
        }
    }
    tell_apart(&mut out);
    out
}

/// The variants of a master no example shows.
pub(super) fn not_shown<'a>(def: &'a ComponentDef, examples: &[Example]) -> Vec<&'a str> {
    def.variants
        .iter()
        .map(String::as_str)
        .filter(|v| !examples.iter().any(|e| e.variant == *v))
        .collect()
}

/// True when a rule has this declaration.
fn root_has(rule: Option<&str>, pattern: fn(&str, &str) -> bool) -> bool {
    rule.is_some_and(|rule| {
        rule.split(';')
            .filter_map(|d| d.split_once(':'))
            .any(|(p, v)| pattern(js::trim(p), js::trim(v)))
    })
}

/// The examples, drawn: a figure with its name on top, then the component on the product's own ground.
pub(super) fn figures(
    def: &ComponentDef,
    examples: &[Example],
    parts: &Parts,
    inline: &Inline,
) -> String {
    let root = root_rule(def);
    let wide = root_has(root, |p, v| {
        (matches!(p, "width" | "inline-size") && v.starts_with("100")) || p.starts_with("container")
    });
    let layer = root_has(root, |p, v| p == "position" && v == "fixed");
    let mut explained: HashSet<&str> = HashSet::new();
    let mut out = String::from("<div class=\"ds-examples\">");
    for (i, example) in examples.iter().enumerate() {
        let screen = is_screen_variant(def, &example.variant);
        // What a variant or a size is for, at the first example that shows it.
        let names = [&example.variant, &example.size];
        let meanings: Vec<&str> = names
            .into_iter()
            .filter(|n| !n.is_empty() && explained.insert(n.as_str()))
            .filter_map(|n| parts.meaning_of(n))
            .collect();
        let meaning = if meanings.is_empty() {
            String::new()
        } else {
            format!(" <span>{}</span>", inline.md(&meanings.join("; ")))
        };
        let class = match (screen, wide, layer) {
            (true, ..) => " ds-ex--screen",
            (_, _, true) => " ds-ex--layer",
            (_, true, _) => " ds-ex--wide",
            _ => "",
        };
        let html = &example.html;
        let stage = if screen {
            format!("<div class=\"ds-stage ds-stage--screen\" data-dfw-own=\"tabindex\"><div class=\"ds-screen\"><div class=\"ds-screen__inner ds-live\">{html}</div></div></div>")
        } else {
            format!("<div class=\"ds-stage ds-live\" data-dfw-own=\"style tabindex\">{html}</div>")
        };
        let name = esc(def.display_name());
        out.push_str(&format!(
            "<figure class=\"ds-ex{class}\" data-dfw-id=\"system.example.{name}.{n}\" data-ds-name=\"{label}\"><figcaption><b>{label}</b>{meaning}</figcaption>{stage}</figure>",
            n = i + 1,
            label = esc(&example.label),
        ));
    }
    out.push_str("</div>");
    out
}

/// The styles of the masters that follow the window, again for the places where examples stand:
/// against a window of a fixed size. The page's frame in the Studio is as tall as the page, so
/// `100vh` would be thousands of pixels there.
pub(super) fn window_styles<'a>(masters: impl Iterator<Item = &'a ComponentDef>) -> String {
    let css: Vec<&str> = masters
        .map(|d| d.styles.as_str())
        .filter(|css| uses_window(css))
        .collect();
    if css.is_empty() {
        return String::new();
    }
    let rules = |both| -> String {
        let rules: Vec<String> = css
            .iter()
            .map(|css| fixed_window_rules(css, both))
            .collect();
        rules.join("\n")
    };
    format!(
        "<style>\n@scope (.ds-live) {{\n{}\n}}\n@scope (.ds-screen__inner) {{\n{}\n}}\n</style>\n",
        rules(false),
        rules(true)
    )
}
