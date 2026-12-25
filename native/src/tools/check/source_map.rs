//! Where a line of a composed copy (`.dfw/build/...`) comes from, so a tool's finding points at
//! the file and line a person edits: a line of an inlined `<style>` at the stylesheet it was
//! copied from, any other line at the line of the design file that wrote its element (an
//! instance's `<dfw-use>`, or the element with the same `data-dfw-id`).

use std::path::Path;

use crate::core::paths::{in_design, resolve, to_posix, Places};
use crate::design::compose::attr;
use crate::design::html::{attr_value, line_of, Tag, Token, Tokenizer};
use crate::design::tokens::relative_path;

/// The instance and icon elements of a design file: their `id` becomes the root's
/// `data-dfw-id` in the copy.
const INSTANCE_TAGS: [&str; 2] = ["dfw-use", "dfw-icon"];

/// Tags found once in both files that anchor the lines around them.
const PAGE_TAGS: [&str; 3] = ["head", "title", "body"];

/// A stylesheet inlined in the copy: its lines there (1-based, inclusive) and its file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Inlined {
    first: usize,
    last: usize,
    file: String,
}

/// An element found in both files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Anchor {
    copy: usize,
    source: usize,
    /// The root of an expanded instance: the lines under it come from the master, so they map
    /// to the instance's line, not to an offset from it.
    instance: bool,
}

/// The tag a design file writes where the shared `<head>` part goes.
const HEAD_TAG: &str = "dfw-head";

/// The line map of one composed copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SourceMap {
    inlined: Vec<Inlined>,
    /// The design file expands the shared head part (`design/system/head.html`).
    head: bool,
    anchors: Vec<Anchor>,
    /// Lines of the design file.
    lines: usize,
}

/// The anchor key of a tag, and whether it is an instance root.
fn key(src: &str, tag: &Tag, open: bool, styles: &mut usize) -> Option<(String, bool)> {
    let name = tag.name(src).to_ascii_lowercase();
    if !open {
        return PAGE_TAGS
            .contains(&name.as_str())
            .then(|| (format!("/{name}"), false));
    }
    let value = |attr_name: &str| tag.attr(src, attr_name).map(|a| attr_value(src, a));
    let instance = tag.attr(src, attr::DFW_COMPONENT).is_some();
    if let Some(id) = value(attr::DFW_ID).filter(|v| !v.is_empty()) {
        return Some((format!("id:{id}"), instance));
    }
    if INSTANCE_TAGS.contains(&name.as_str()) {
        return value(attr::ID)
            .filter(|v| !v.is_empty())
            .map(|id| (format!("id:{id}"), true));
    }
    if name == "style" && tag.attr(src, attr::INLINED).is_none() {
        *styles += 1;
        return Some((format!("style:{styles}"), false));
    }
    PAGE_TAGS.contains(&name.as_str()).then_some((name, false))
}

/// Every anchor of a file in order: key, line, instance root.
fn anchors_of(src: &str) -> Vec<(String, usize, bool)> {
    let mut styles = 0;
    let mut out = Vec::new();
    for token in Tokenizer::new(src) {
        let (tag, open) = match &token {
            Token::Open(tag) => (tag, true),
            Token::Close(tag) => (tag, false),
            _ => continue,
        };
        if let Some((k, instance)) = key(src, tag, open, &mut styles) {
            out.push((k, line_of(src, tag.range.start), instance));
        }
    }
    out
}

impl SourceMap {
    /// The map of `copy`, composed from `source` (the design file `source_rel`, relative to the
    /// project `root`).
    pub(super) fn new(root: &Path, source_rel: &str, copy: &str, source: &str) -> Self {
        let from_dir = root.join(source_rel);
        let from_dir = from_dir.parent().unwrap_or(root);
        let mut inlined = Vec::new();
        let mut tokens = Tokenizer::new(copy).peekable();
        while let Some(token) = tokens.next() {
            let Token::Open(tag) = token else { continue };
            let Some(href) = tag.attr(copy, attr::INLINED).map(|a| attr_value(copy, a)) else {
                continue;
            };
            let Some(Token::RawText(css)) = tokens.peek() else {
                continue;
            };
            // `<style ...>\n{css}\n</style>`: the stylesheet's first line is under the tag.
            let file = resolve(from_dir.join(href.split('?').next().unwrap_or_default()));
            inlined.push(Inlined {
                first: line_of(copy, tag.range.end) + 1,
                last: line_of(copy, css.end) - 1,
                file: to_posix(&relative_path(root, &file)),
            });
        }
        let mut in_source: Vec<(String, usize)> = Vec::new();
        for (k, line, _) in anchors_of(source) {
            if !in_source.iter().any(|(seen, _)| *seen == k) {
                in_source.push((k, line));
            }
        }
        let anchors = anchors_of(copy)
            .into_iter()
            .filter_map(|(k, line, instance)| {
                let (_, source) = in_source.iter().find(|(seen, _)| *seen == k)?;
                Some(Anchor {
                    copy: line,
                    source: *source,
                    instance,
                })
            })
            .collect();
        let head = Tokenizer::new(source)
            .any(|t| matches!(t, Token::Open(tag) if tag.is(source, HEAD_TAG)));
        SourceMap {
            inlined,
            head,
            anchors,
            lines: line_of(source, source.len()),
        }
    }

    /// The parts the copy holds that are not pages of their own, project-relative: the
    /// stylesheets it inlines and the shared head part it expands.
    pub(super) fn inlined_files(&self, places: &Places) -> impl Iterator<Item = String> + '_ {
        let head = self.head.then(|| places.design(in_design::HEAD));
        self.inlined.iter().map(|i| i.file.clone()).chain(head)
    }

    /// Where line `line` of the copy comes from: a stylesheet and its line, or (`None`) a line
    /// of the design file.
    pub(super) fn locate(&self, line: usize) -> (Option<&str>, usize) {
        if let Some(css) = self
            .inlined
            .iter()
            .find(|i| line >= i.first && line <= i.last)
        {
            return (Some(&css.file), line - css.first + 1);
        }
        let near = self.anchors.iter().rev().find(|a| a.copy <= line);
        let mapped = match near {
            Some(a) if a.instance => a.source,
            Some(a) => a.source + (line - a.copy),
            None => line,
        };
        (None, mapped.clamp(1, self.lines.max(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::SCREEN_PAGE;
    use crate::core::paths::in_design;
    use crate::core::util::test_dir;

    /// A screen, its composed copy with two inlined stylesheets and an expanded instance, and
    /// the line each copy line maps to.
    #[test]
    fn lines_map_to_the_stylesheet_or_the_line_that_wrote_the_element() {
        /// The end of each `<style>` of the copy.
        const STYLE_END: &str = "</style>";
        let root = test_dir("check-source-map");
        let source = "<!doctype html>\n<html>\n<head>\n<dfw-head></dfw-head>\n<style>\n.own { gap: 1px; }\n</style>\n</head>\n<body>\n<main data-dfw-id=\"m\">\n<p>plain</p>\n<dfw-use c=\"card\" id=\"m.card\">Hi</dfw-use>\n</main>\n</body>\n</html>\n";
        let copy = [
            "<!doctype html>",
            "<html>",
            "<head>",
            "<base href=\"../../../../design/screens/home/\">",
            "<style data-dfw-inlined=\"../../tokens/tokens.css\">",
            ":root { --a: 1px; }",
            STYLE_END,
            "<style data-dfw-inlined=\"../../system/components.css\">",
            "/* header */",
            ".card { color: red; }",
            STYLE_END,
            "<style>",
            ".own { gap: 1px; }",
            STYLE_END,
            "</head>",
            "<body>",
            "<main data-dfw-id=\"m\">",
            "<p>plain</p>",
            "<div class=\"card\" data-dfw-id=\"m.card\" data-dfw-component=\"card\">",
            "<span>Hi</span>",
            "</div>",
            "</main>",
            "</body>",
            "</html>",
        ]
        .join("\n");
        let map = SourceMap::new(&root, &rel::screen(SCREEN_PAGE), &copy, source);
        assert_eq!(
            map.inlined_files(&Places::default()).collect::<Vec<_>>(),
            [
                &rel::design(in_design::TOKENS_CSS),
                rel::COMPONENTS_CSS,
                rel::HEAD
            ]
        );
        let at = |line| {
            let (file, line) = map.locate(line);
            (file.map(str::to_string), line)
        };
        let css = |file: &str, line| (Some(file.to_string()), line);
        assert_eq!(at(6), css(&rel::design(in_design::TOKENS_CSS), 1));
        assert_eq!(at(10), css(rel::COMPONENTS_CSS, 2));
        // The page's own style, the plain element, the instance and what its master wrote.
        assert_eq!(at(13), (None, 6));
        assert_eq!(at(18), (None, 11));
        assert_eq!(at(19), (None, 12));
        assert_eq!(at(20), (None, 12));
        // Before any anchor the lines are the same; past the end of the source, its last line.
        assert_eq!(at(1), (None, 1));
        assert_eq!(at(24), (None, 15));
    }
}
