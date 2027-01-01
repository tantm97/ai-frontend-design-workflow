//! Pictures, sound and film of a screen: a file that is not there, one that is very large, and a
//! film or sound that would surprise the person. Hints only.

use serde_json::Value;

use super::{finding, line_of, rule};
use crate::core::js::regex::js_re;
use crate::core::level::Level;
use crate::core::paths::{project_paths, resolve_inside, Project};
use crate::design::html::{attr_value, Tag, Token, Tokenizer};
use crate::design::media::{media, plays, size, Kind};
use crate::design::screen_files::{folder_of, place};

/// The elements that load a file by `src`.
const LOADS: [&str; 5] = ["img", "audio", "video", "source", "track"];
const MB: u64 = 1_000_000;

js_re!(QUOTED, r#"(new\s+Audio\s*\(\s*)?(["'`])([^"'`\n]+)"#);

/// The size above which a file of this kind is named, and what to do about it.
fn limit(kind: Kind) -> Option<(u64, &'static str)> {
    match kind {
        Kind::Film => Some((10 * MB, "Cut it, or encode it smaller (720p, H.264 or VP9)")),
        Kind::Sound => Some((
            5 * MB,
            "Cut it, or encode it as MP3, AAC or Opus at 64-128 kbit/s",
        )),
        Kind::MovingPicture => Some((MB, "A short muted film shows the same in a tenth of it")),
        Kind::Captions => None,
    }
}

/// The findings of one screen.
struct Found<'a> {
    root: &'a Project,
    /// The screen's file, and its text as it is written.
    rel: &'a str,
    text: &'a str,
    /// The folder relative names start from: that of the page, or the one `<base>` names.
    from: String,
    out: Vec<Value>,
    seen: Vec<String>,
}

impl Found<'_> {
    /// A hint at the first place of `near` in the file; what a master brought along has none.
    fn add(&mut self, rule: &str, near: &str, message: String) {
        let line = self.text.find(near).map_or(1, |at| line_of(self.text, at));
        let hint = finding(Level::Warn.as_str(), rule, self.rel, line, message);
        self.out.push(hint);
    }

    /// The file `written` in the page; `sure`: it is the address of a file, and no piece of one.
    fn file(&mut self, written: &str, sure: bool) {
        let first = written.split(['/', '?', '#']).next().unwrap_or_default();
        let elsewhere = first.contains(':') || written.starts_with("//");
        if elsewhere || written.contains("{{") || written.contains("${") {
            return;
        }
        let Some(file) = place(&self.from, written) else {
            return;
        };
        if self.seen.contains(&file) {
            return;
        }
        let design = project_paths(self.root).design;
        let found = resolve_inside(&design, &file).ok().filter(|p| p.is_file());
        let shown = self.root.design(&file);
        let Some(path) = found else {
            if sure {
                self.seen.push(file);
                self.add(rule::FILE_MISSING, written, format!("\"{written}\" names {shown}, which is not there: the page shows a gap. Put the file there, or correct the name."));
            }
            return;
        };
        self.seen.push(file);
        if written.to_ascii_lowercase().ends_with(".mov") {
            self.add(rule::MEDIA_FORMAT, written, format!("{shown} is a .mov, which the Studio does not serve and not every browser plays. Save it as MP4 (H.264 and AAC)."));
        }
        let Some(media) = media(&path) else {
            return;
        };
        let Some((most, way)) = limit(media.kind).filter(|(most, _)| media.bytes > *most) else {
            return;
        };
        let (kind, is, at_most) = (media.kind.name(), size(media.bytes), size(most));
        self.add(rule::MEDIA_SIZE, written, format!("{shown} is a {kind} of {is}, above {at_most}: git keeps every version of it for good, and everybody who opens the screen loads it. {way}."));
    }

    /// Names after `<base href>` start from its folder; one on another server is none of ours.
    fn base(&mut self, href: &str) {
        let folder = href.rfind('/').map_or("", |end| &href[..=end]);
        if let Some(from) = place(&self.from, &format!("{folder}.")) {
            self.from = from;
        }
    }

    fn tag(&mut self, html: &str, tag: &Tag) {
        let value = |name: &str| tag.attr(html, name).map(|a| attr_value(html, a));
        let is = |name: &str| tag.is(html, name);
        if is("base") {
            self.base(&value("href").unwrap_or_default());
        }
        let (film, sound) = (is("video"), is("audio"));
        if LOADS.iter().any(|name| is(name)) {
            for name in ["src", "poster"] {
                if let Some(written) = value(name).filter(|v| !v.trim().is_empty()) {
                    self.file(&written, true);
                }
            }
        }
        for a in &tag.attrs {
            let name = &html[a.name.clone()];
            let written = attr_value(html, a);
            // Without a folder it can as well be the name of a file, for a person to read.
            let is_address = name.starts_with("data-") && written.contains('/');
            if is_address && plays(&written).is_some() {
                self.file(&written, true);
            }
        }
        let near = value("src").unwrap_or(format!("<{}", tag.name(html)));
        if (film || sound) && value("autoplay").is_some() && value("muted").is_none() {
            self.add(rule::AUTOPLAY_SOUND, &near, format!("<{}> starts by itself with its sound: browsers refuse that, and nobody asked for it. Let the person start it, or write muted.", tag.name(html)));
        }
        if film && value("poster").is_none() {
            self.add(rule::FILM_POSTER, &near, "<video> has no poster: before it plays, and in every picture dfw takes, it shows its first frame, which is often empty. Name a still picture in poster.".into());
        }
    }
}

/// What to say about the media of the screen `rel`; `composed` is its page with every component.
pub(super) fn lint_media(root: &Project, rel: &str, text: &str, composed: &str) -> Vec<Value> {
    let mut found = Found {
        root,
        rel,
        text,
        from: folder_of(root.places.below(rel).unwrap_or_default()).to_string(),
        out: Vec::new(),
        seen: Vec::new(),
    };
    // What a `<template>` holds is none of the page yet: a script can still change every name in it.
    let mut held = 0_usize;
    for token in Tokenizer::new(composed) {
        match token {
            Token::Open(tag) if tag.is(composed, "template") => held += 1,
            Token::Close(tag) if tag.is(composed, "template") => held = held.saturating_sub(1),
            _ if held > 0 => {}
            Token::Open(tag) => found.tag(composed, &tag),
            Token::RawText(code) => {
                for c in QUOTED.captures_iter(&composed[code]) {
                    let name = c.get(3).map_or("", |m| m.as_str());
                    if plays(name).is_some() {
                        found.file(name, c.get(1).is_some());
                    }
                }
            }
            _ => {}
        }
    }
    found.out
}

/// Every constant expression of this file, for the test that compiles them.
#[cfg(test)]
pub(super) fn patterns() -> Vec<&'static regex::Regex> {
    vec![&QUOTED]
}
