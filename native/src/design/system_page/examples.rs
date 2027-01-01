//! The live examples of a component: each one in a frame of its own with the name of what it shows
//! (variant, size, state) on it. Whole screens are drawn as scaled screens.

use std::collections::HashSet;

use super::describe::{auto_examples, root_rule, Inline, Parts};
use crate::core::js;
use crate::design::compose::{attrs_of, use_name, Attrs, ComponentDef, USE_TAG};
use crate::design::html::{escape_html as esc, nodes, Node, Token, Tokenizer};
use crate::design::window_size::{
    fixed_window_keyframes, fixed_window_rules, is_screen_variant, uses_window,
};

/// The attribute that names an example, on its outermost element.
const LABEL: &str = "data-dfw-example";
/// The longest comment before an example that is taken as its name.
const MAX_LABEL: usize = 60;
/// The most instances in one example that its name lists.
const MAX_NAMED: usize = 5;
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
    /// The variants of the component in it, and the sizes: an example may hold several of it.
    pub(super) variants: Vec<String>,
    pub(super) sizes: Vec<String>,
    /// The label was written by hand.
    named: bool,
    /// The props of the instance, to tell two examples with one label apart.
    props: Vec<(String, String)>,
}

/// The instances of `name` in `html`, in order, and the name of the first instance of anything.
/// `outer`: the outermost element is one of `name`, and what it holds is its content.
struct Instances {
    own: Vec<Attrs>,
    other: Option<String>,
    outer: bool,
}

fn instances(html: &str, name: &str) -> Instances {
    let mut found = Instances {
        own: Vec::new(),
        other: None,
        outer: false,
    };
    let mut first = true;
    for token in Tokenizer::new(html) {
        let Token::Open(tag) = token else { continue };
        let outermost = std::mem::take(&mut first);
        if !tag.is(html, USE_TAG) {
            continue;
        }
        let attrs = attrs_of(html, &tag.attrs);
        if use_name(&attrs) == Some(name) {
            found.outer |= outermost;
            found.own.push(attrs);
        } else if found.other.is_none() {
            found.other = Some(use_name(&attrs).unwrap_or_default().to_string());
        }
    }
    found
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
    let found = instances(html, def.display_name());
    let Some(attrs) = found.own.first() else {
        if !example.named {
            example.label = match found.other {
                Some(name) => format!("With {name}"),
                None => "Example".into(),
            };
        }
        return example;
    };
    let mut labels: Vec<String> = Vec::new();
    for attrs in &found.own {
        let or = |name: &str, default: &str| attrs.nonempty(name).unwrap_or(default).to_string();
        let variant = or("variant", &def.default_variant);
        let size = or("size", &def.default_size);
        let mut words = Vec::new();
        if !variant.is_empty() {
            words.push(variant.clone());
        }
        if attrs.nonempty("size").is_some() && def.sizes.len() > 1 {
            words.push(size.clone());
        }
        for (name, state) in STATES {
            let on = attrs.get(name).is_some_and(|v| v != "false");
            if on && !words.iter().any(|w| w == state) {
                words.push(state.to_string());
            }
        }
        let label = match words.is_empty() {
            true => "default".to_string(),
            false => words.join(", "),
        };
        for (list, word) in [
            (&mut example.variants, variant),
            (&mut example.sizes, size),
            (&mut labels, label),
        ] {
            if !word.is_empty() && !list.contains(&word) {
                list.push(word);
            }
        }
    }
    if !example.named {
        let shown = if found.outer { 1 } else { MAX_NAMED };
        let more = if !found.outer && labels.len() > MAX_NAMED {
            " …"
        } else {
            ""
        };
        labels.truncate(shown);
        example.label = labels.join(" · ") + more;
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
        .filter(|v| {
            !examples
                .iter()
                .any(|e| e.variants.iter().any(|shown| shown == v))
        })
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
        let screen = match example.variants.as_slice() {
            [] => is_screen_variant(def, ""),
            shown => shown.iter().any(|v| is_screen_variant(def, v)),
        };
        // What a variant or a size is for, at the first example that shows it.
        let names = example.variants.iter().chain(&example.sizes);
        // With several in one example each meaning says which it is of.
        let several = example.variants.len() > 1 || example.sizes.len() > 1;
        let meanings: Vec<String> = names
            .filter(|n| explained.insert(n.as_str()))
            .filter_map(|n| {
                let meaning = parts.meaning_of(n)?;
                Some(match several {
                    true => format!("{n}: {meaning}"),
                    false => meaning.to_string(),
                })
            })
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
            "<figure class=\"ds-ex{class}\" data-dfw-own=\"style\" data-dfw-id=\"system.example.{name}.{n}\" data-ds-name=\"{label}\"><figcaption><b>{label}</b>{meaning}</figcaption>{stage}</figure>",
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
    let frames: String = css
        .iter()
        .map(|css| fixed_window_keyframes(css))
        .filter(|frames| !frames.is_empty())
        .map(|frames| frames + "\n")
        .collect();
    format!(
        "<style>\n{frames}@scope (.ds-live) {{\n{}\n}}\n@scope (.ds-screen__inner) {{\n{}\n}}\n</style>\n",
        rules(false),
        rules(true)
    )
}
