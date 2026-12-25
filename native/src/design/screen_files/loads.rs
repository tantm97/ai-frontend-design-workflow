//! The names of the files a page, a stylesheet or a script may load, as they are written there.
//! What is not sure to be a name is given too: a text no file of the design answers to is dropped
//! by the caller, and a mark that is stale too often is better than one that is wrongly good.

use std::collections::BTreeSet;

use crate::core::paths::{file, rel};
use crate::design::compose::attr;
use crate::design::html::{attr_value, Tag, Token, Tokenizer};

use super::FROM_TOP;

/// Attributes that lead to another page, like `href` on [`LINKS`]: nothing is loaded.
const GOES: [&str; 3] = [attr::GOTO, "action", "formaction"];
/// The elements whose `href` leads to another page.
const LINKS: [&str; 2] = ["a", "area"];
/// The elements that show another page inside this one, with the attribute that names it.
const FRAMES: [(&str, &str); 4] = [
    ("iframe", SRC),
    ("frame", SRC),
    ("embed", SRC),
    ("object", "data"),
];
const SRC: &str = "src";
/// The page an `<iframe>` shows, written in the attribute itself.
const SRCDOC: &str = "srcdoc";
/// `srcset`, `imagesrcset`: names with a size after each.
const SRCSET: &str = "srcset";
const STYLE_TAG: &str = "style";
const SCRIPT_TAG: &str = "script";
/// The element whose `href` moves every name of the page.
const BASE_TAG: &str = "base";
/// The name of the icon an `<svg>` of a composed page was made from.
const ICON: &str = "data-dfw-icon";
const URL: &str = "url(";
/// The longest piece of a text that is tried as a name; an embedded picture is longer.
const MAX_NAME: usize = 4096;
/// How many pages inside a page (`srcdoc`) are read.
const MAX_DEPTH: usize = 8;

/// What a file may load.
#[derive(Debug, Default)]
pub struct Loads {
    /// Each with whether it is shown as a page of its own (a frame).
    pub names: Vec<(String, bool)>,
    /// The folders (`<base href>`) the names can start from, beside the file's own.
    pub bases: Vec<String>,
}

impl Loads {
    fn extend(&mut self, names: Vec<String>) {
        self.names.extend(names.into_iter().map(|n| (n, false)));
    }

    /// Of a stylesheet, a script or a JSON file.
    pub fn of_text(text: &str) -> Loads {
        let mut loads = Loads::default();
        loads.text(text);
        loads
    }

    /// Each quoted text, what `url()` holds, and every other piece of the text that can be a name.
    fn text(&mut self, text: &str) {
        self.extend(quoted_names(text));
        self.extend(pieces(text));
    }

    /// Of a page (a composed one, or an SVG file).
    pub fn of_page(html: &str) -> Loads {
        let mut loads = Loads::default();
        loads.page(html, false, 0);
        loads
    }

    /// Of the scripts of a master: the composed page does not have them.
    pub fn of_scripts(html: &str) -> Loads {
        let mut loads = Loads::default();
        loads.page(html, true, 0);
        loads
    }

    fn page(&mut self, html: &str, scripts_only: bool, depth: usize) {
        let mut in_code = false;
        for token in Tokenizer::new(html) {
            match token {
                Token::Open(tag) => {
                    let is_script = tag.is(html, SCRIPT_TAG);
                    in_code = is_script || (tag.is(html, STYLE_TAG) && !scripts_only);
                    if is_script || !scripts_only {
                        self.tag(html, &tag, depth);
                    }
                }
                Token::RawText(text) if in_code => self.text(&html[text]),
                _ => {}
            }
        }
    }

    /// The value of every attribute that does not lead elsewhere. An icon is part of the page
    /// itself, under its name.
    fn tag(&mut self, html: &str, tag: &Tag, depth: usize) {
        let is_any = |names: &[&str]| names.iter().any(|name| tag.is(html, name));
        for a in &tag.attrs {
            let name = html[a.name.clone()].to_ascii_lowercase();
            let value = attr_value(html, a);
            let is_href = name == attr::HREF || name.ends_with(":href");
            match name.as_str() {
                name if GOES.contains(&name) || (is_href && is_any(&LINKS)) => {}
                _ if is_href && is_any(&[BASE_TAG]) => self.bases.push(value),
                SRCDOC if depth < MAX_DEPTH => self.page(&value, false, depth + 1),
                ICON | attr::MISSING_ICON => {
                    let icon = file::icon(&value);
                    let icon = format!("{FROM_TOP}{}/{}/{icon}", file::SYSTEM, file::ICONS);
                    self.names.push((icon, false));
                }
                // A master that is gone: its file has its name, as `dfw build` expects it.
                attr::MISSING_COMPONENT => {
                    let master = rel::master(&value);
                    let master = rel::inside(rel::DESIGN, &master).unwrap_or_default();
                    self.names.push((format!("{FROM_TOP}{master}"), false));
                }
                name if name.ends_with(SRCSET) => {
                    let parts = value.split([',', ' ', '\n', '\t']);
                    self.extend(parts.map(str::to_string).collect());
                }
                name => {
                    self.text(&value);
                    let frames = FRAMES.iter();
                    let is_frame = |(on, with): &(&str, &str)| *with == name && tag.is(html, on);
                    self.names.push((value, frames.clone().any(is_frame)));
                }
            }
        }
    }
}

/// The quoted texts of a stylesheet or a script, and what stands in `url()` without quotes.
/// Comments are left out: an apostrophe in one would pair with the next quote. A quote that is
/// not closed ends with its line.
fn quoted_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let is_url = rest
            .get(..URL.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(URL));
        if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.split_once("*/").map_or("", |(_, after)| after);
        } else if matches!(c, '"' | '\'' | '`') {
            let (name, after) = until(&rest[1..], &[c, '\n']);
            names.push(name);
            rest = after;
        } else if is_url {
            let inside = rest[URL.len()..].trim_start();
            if inside.starts_with(['"', '\'']) {
                rest = inside;
            } else {
                let (name, after) = until(inside, &[')']);
                names.push(name.trim_end().to_string());
                rest = after;
            }
        } else {
            rest = &rest[c.len_utf8()..];
        }
    }
    names
}

/// The text cut at every quote, and cut at whatever else can stand around a name: [`quoted_names`]
/// pairs quotes, and one in a regular expression or a comment shifts all that follow; HTML and
/// JSON in a string have quotes of their own.
fn pieces(text: &str) -> Vec<String> {
    let is_quote = |c: char| matches!(c, '"' | '\'' | '`' | '\n');
    let is_end = |c: char| is_quote(c) || c.is_whitespace() || "()<>[]{}=,;:&|".contains(c);
    let all = text.split(is_quote).chain(text.split(is_end));
    let all = all.map(|piece| piece.trim_matches(|c: char| c == '\\' || c.is_whitespace()));
    let all: BTreeSet<&str> = all
        .filter(|piece| !piece.is_empty() && piece.len() <= MAX_NAME)
        .collect();
    // JSON and scripts may write a slash as `\/`.
    all.into_iter()
        .map(|piece| piece.replace("\\/", "/"))
        .collect()
}

/// The text up to one of `ends`, its escapes read as CSS reads them, and what follows.
fn until<'t>(text: &'t str, ends: &[char]) -> (String, &'t str) {
    let mut name = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if ends.contains(&c) {
            break;
        }
        if c != '\\' {
            name.push(c);
            continue;
        }
        let rest = chars.as_str();
        let digits = rest.chars().take(6).take_while(char::is_ascii_hexdigit);
        let digits = digits.count();
        if digits == 0 {
            name.extend(chars.next().filter(|next| *next != '\n'));
            continue;
        }
        let code = u32::from_str_radix(&rest[..digits], 16).ok();
        name.extend(code.and_then(char::from_u32));
        let after = &rest[digits..];
        chars = after
            .strip_prefix([' ', '\n', '\t'])
            .unwrap_or(after)
            .chars();
    }
    (name, chars.as_str())
}
