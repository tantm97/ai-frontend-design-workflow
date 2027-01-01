//! What the page reads out of a master before it is drawn: the parts of its description, its root
//! rule, the examples it has without written ones; and the marks inside a text (bold, code).

use regex::Regex;

use super::text::sentences;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::{js_re, with_js_classes};
use crate::design::compose::ComponentDef;
use crate::design::html::escape_html as esc;

js_re!(CLASS, r#"class="([\w-]+)"#);

/// Every constant expression of this file, for the test that compiles them.
#[cfg(test)]
pub(super) fn patterns() -> Vec<&'static Regex> {
    vec![&CLASS]
}

/// What [`describe_parts`] makes of a master's description.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    /// The first sentence.
    pub summary: String,
    /// The other sentences.
    pub notes: Vec<String>,
    /// The meaning of a variant, size or prop (`primary = the main action`), in the order found.
    pub meaning: Vec<(String, String)>,
}

impl Parts {
    pub(super) fn meaning_of(&self, name: &str) -> Option<&str> {
        self.meaning
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A master's description is one paragraph ("Text button. primary = the main action; ghost = low
/// emphasis. Never two primaries."). Split it into a summary, one meaning per variant, size or
/// prop, and notes. Nothing is dropped: every clause ends up in exactly one of the three.
pub fn describe_parts(def: &ComponentDef) -> Result<Parts, DfwError> {
    let names: Vec<&str> = def
        .variants
        .iter()
        .chain(&def.sizes)
        .chain(&def.props)
        .map(String::as_str)
        .collect();
    describe_text(&def.description, &names)
}

/// True when `name=` (no space around `=`) at `at` follows a word in the middle of a sentence:
/// "Screens pass current=shop|about|cart." shows how a screen writes the prop, it does not say
/// what the prop means. "current = the active item", "Sizes: sm = compact" and a sentence that
/// starts with "body=flush puts ..." still give a meaning.
fn is_usage(text: &str, at: usize, name_eq: &str) -> bool {
    let follows_word = text[at..].starts_with(js::is_space)
        && text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
    follows_word && !name_eq.contains(js::is_space)
}

/// The first match of `([\s;.(])<name>\s*=\s*((?:\([^)]*\)|[^;.()]|\.(?=\S))+)[;.]?` in
/// `text` (`head` is the part up to the value): the whole match, the leading character and the
/// value. A dot inside a value (`1.5rem`) does not end it. The value is scanned by hand because
/// the regex crate has no look-ahead; the loop is greedy and nothing after it can make it give
/// characters back (`[;.]?` is optional), so this is what the JavaScript expression matches.
fn find_meaning(
    head: &regex::Regex,
    text: &str,
) -> Option<(std::ops::Range<usize>, String, std::ops::Range<usize>)> {
    let mut from = 0;
    while let Some(m) = head.captures_at(text, from) {
        let (whole, lead) = (m.get(0)?, m.get(1)?);
        if is_usage(text, whole.start(), &text[lead.end()..whole.end()]) {
            from = lead.end();
            continue;
        }
        let start = whole.end();
        let mut at = start;
        loop {
            let rest = &text[at..];
            let Some(c) = rest.chars().next() else { break };
            if c == '(' {
                match rest.find(')') {
                    Some(close) => at += close + 1,
                    None => break,
                }
            } else if !matches!(c, ';' | '.' | '(' | ')') {
                at += c.len_utf8();
            } else if c == '.' && rest[1..].chars().next().is_some_and(|n| !js::is_space(n)) {
                at += 1;
            } else {
                break;
            }
        }
        if at > start {
            let end = if text[at..].starts_with([';', '.']) {
                at + 1
            } else {
                at
            };
            return Some((whole.start()..end, lead.as_str().to_string(), start..at));
        }
        // The value is empty here: the expression is tried again one character further.
        from = whole.start() + text[whole.start()..].chars().next()?.len_utf8();
    }
    None
}

/// [`describe_parts`] on the description and the names (variants, then sizes, then props).
pub fn describe_text(description: &str, names: &[&str]) -> Result<Parts, DfwError> {
    let words: Vec<&str> = description
        .split(js::is_space)
        .filter(|w| !w.is_empty())
        .collect();
    let mut text = format!(" {}", words.join(" "));
    let mut parts = Parts::default();
    let mut names = names.to_vec();
    names.sort_by_key(|n| std::cmp::Reverse(js::len16(n)));
    for name in names {
        // Most names have no meaning in the text: look before an expression is made for one.
        if !text.contains(name) {
            continue;
        }
        let word = "(?:(?:variant|size|state|prop)\\s+)?";
        let head = format!(r"([\s;.(]){word}{}\s*=\s*", regex::escape(name));
        let head = with_js_classes(&head)?;
        let Some((all, lead, value)) = find_meaning(&head, &text) else {
            continue;
        };
        if parts.meaning_of(name).is_some() {
            continue;
        }
        parts
            .meaning
            .push((name.to_string(), js::trim(&text[value]).to_string()));
        text = format!("{}{lead}{}", &text[..all.start], &text[all.end..]);
    }
    let mut found = sentences(&text).into_iter().filter_map(|s| {
        let s = js::trim(s);
        let s = match s.strip_prefix([';', ',']) {
            Some(rest) => rest.trim_start_matches(js::is_space),
            None => s,
        };
        let weight: String = s
            .chars()
            .filter(|c| !js::is_space(*c) && !matches!(c, ';' | '.' | ','))
            .collect();
        (js::len16(&weight) > 1).then(|| s.to_string())
    });
    parts.summary = found.next().unwrap_or_default();
    parts.notes = found.collect();
    Ok(parts)
}

/// The declarations of a component's root class, in the first rule that is for it alone or last.
pub(super) fn root_rule(def: &ComponentDef) -> Option<&str> {
    let name = &CLASS.captures(&def.template)?[1];
    let css = def.styles.as_str();
    let class = format!(".{name}");
    css.match_indices(&class).find_map(|(at, _)| {
        let before = css[..at].chars().next_back();
        if before.is_some_and(|c| !matches!(c, '}' | ',') && !js::is_space(c)) {
            return None;
        }
        let rest = css[at + class.len()..].trim_start_matches(js::is_space);
        let body = rest.strip_prefix('{')?;
        body.split_once('}').map(|(body, _)| body)
    })
}

pub(super) fn auto_examples(def: &ComponentDef) -> String {
    let name = def.display_name();
    let one = [String::new()];
    let vs = if def.variants.is_empty() {
        &one[..]
    } else {
        &def.variants[..]
    };
    let ss = if def.sizes.is_empty() {
        &one[..]
    } else {
        &def.sizes[..]
    };
    let label = esc(&name.replace(['-', '_'], " "));
    let attr = |key: &str, v: &str| {
        if v.is_empty() {
            String::new()
        } else {
            format!(" {key}=\"{v}\"")
        }
    };
    let mut out = Vec::new();
    for v in vs {
        for s in ss {
            out.push(format!(
                "<dfw-use c=\"{name}\"{}{}>{label}</dfw-use>",
                attr("variant", v),
                attr("size", s)
            ));
        }
    }
    out.join("\n")
}

/// `/^([^:.;]{2,40}):\s+(.+)$/s`: a label of 2 to 40 UTF-16 units before the first colon, and
/// what follows the white space after it. Written out because the regex crate counts
/// characters where JavaScript counts UTF-16 units.
fn split_lead(t: &str) -> Option<(&str, &str)> {
    let colon = t
        .find([':', '.', ';'])
        .filter(|i| t[*i..].starts_with(':'))?;
    let label = &t[..colon];
    if !(2..=40).contains(&js::len16(label)) {
        return None;
    }
    let after = &t[colon + 1..];
    let rest = after.trim_start_matches(js::is_space);
    if rest.len() == after.len() {
        return None;
    }
    if !rest.is_empty() {
        return Some((label, rest));
    }
    // Only white space follows: the expression gives its last character to the text.
    let last = after.char_indices().next_back().map(|(i, _)| i)?;
    (last > 0).then(|| (label, &after[last..]))
}

/// The inline Markdown the page understands, and the "Label: explanation" lead.
pub(super) struct Inline {
    bold: Regex,
    code: Regex,
    because: Regex,
}

impl Inline {
    pub(super) fn new() -> Result<Inline, DfwError> {
        Ok(Inline {
            bold: with_js_classes(r"\*\*([^*]+)\*\*")?,
            code: with_js_classes(r"`([^`]+)`")?,
            because: with_js_classes(r"(?s)^(.*?)\s+(?:[-–—]\s+)?(?i-u:because)\s+(.*)$")?,
        })
    }

    /// `**bold**` and `` `code` `` of an escaped text.
    pub(super) fn md(&self, t: &str) -> String {
        let t = esc(t);
        let t = self.bold.replace_all(&t, "<b>${1}</b>");
        self.code.replace_all(&t, "<code>${1}</code>").into_owned()
    }

    /// "Label: explanation" reads faster with the label in bold (a short lead before the
    /// first colon).
    pub(super) fn lead(&self, t: &str) -> String {
        match split_lead(t) {
            Some((label, rest)) => format!("<b>{}:</b> {}", esc(label), esc(rest)),
            None => self.md(t),
        }
    }

    /// True when a decision gives its reason after "because".
    pub(super) fn has_reason(&self, x: &str) -> bool {
        self.because.is_match(x)
    }

    /// A row of the "Why" table: "decision because reason" in two cells.
    pub(super) fn why(&self, x: &str) -> String {
        match self.because.captures(x) {
            Some(m) => format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                self.md(&m[1]),
                self.md(&m[2])
            ),
            None => format!("<tr><td colspan=\"2\">{}</td></tr>", self.md(x)),
        }
    }
}
