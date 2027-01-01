//! dfw's own design-workspace lint: manifest integrity, stable element ids, token usage and a few
//! accessibility basics. Fast and dependency-free so it can run inside the PostToolUse hook.
//!
//! Most rules are regular expressions over the raw text, in JavaScript's syntax (`jsre` translates
//! them to the `regex` crate). They are kept as written, because the same bytes must give the
//! findings they always gave, hostile input included (a tag inside a comment is still reported).
//! `design::html` is used where it reads the same thing: line numbers, and the extent of an
//! instance whose master accepts raw elements. What a screen composes comes from `design::compose`.
//!
//! Split by job: `jsre` (JavaScript regular expressions), `slop` (generic-AI tells and CSS
//! guideline rules), `tokens` (the token tree), `manifest` (design.json), this file (HTML,
//! screens, masters, CSS and the walk over the workspace).

mod flow;
mod manifest;
mod media;
mod slop;
#[cfg(test)]
mod tests;
mod tokens;

use serde_json::{json, Value};

pub use self::manifest::lint_manifest;
use self::slop::{slop_css, slop_html};
pub use self::tokens::lint_tokens;
use super::compose::{
    attrs_of, compose_html, design_base_for, load_components, unknown_component_message, use_name,
    ComposeOptions, Library, COMPONENT_UNKNOWN, USE_TAG,
};
use super::html::{element_at, line_of, Token, Tokenizer};
use super::tokens::relative_path;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::{blank_css_comments, js_re, js_regex};
use crate::core::level::{finding, Level};
use crate::core::paths::{self, in_design, project_paths, resolve, to_posix, Places, Project};
use crate::core::util::{design_files, list_files, read_json};
use crate::design::compose::key;
use crate::design::manifest::{key as manifest_key, Manifest};
use crate::design::window_size::{fullscreen_tag, is_screen, window_sizes, FULLSCREEN};

/// The rule ids of the findings a test names, as the lint reports them.
pub(crate) mod rule {
    /// A page that links neither `tokens.css` nor `<dfw-head>`.
    pub(crate) const TOKENS_LINK: &str = "tokens-link";
    /// An `<img>` without `alt`.
    pub(crate) const IMG_ALT: &str = "img-alt";
    /// Structural or interactive elements without `data-dfw-id`.
    pub(crate) const DFW_ID_MISSING: &str = "dfw-id-missing";
    /// A colour written out instead of a token.
    pub(crate) const HARDCODED_COLOR: &str = "hardcoded-color";
    /// Colour, type, border or shadow set in a screen.
    pub(crate) const VISUAL_STYLE: &str = "screen-visual-style";
    /// A screen that uses no component.
    pub(crate) const NO_COMPONENTS: &str = "no-components";
    /// A screen not framed by the shared app-shell.
    pub(crate) const APP_SHELL: &str = "app-shell";
    /// An interactive master without its state styles.
    pub(crate) const COMPONENT_STATES: &str = "component-states";
    /// A size or margin taken from the browser window in a component that is no whole screen.
    pub(crate) const COMPONENT_WINDOW_SIZE: &str = "component-window-size";
    /// An outline removed without a `:focus-visible` replacement.
    pub(crate) const FOCUS_REMOVED: &str = "focus-removed";
    /// Lorem ipsum and other filler copy.
    pub(crate) const FILLER_COPY: &str = "filler-copy";
    /// Marketing filler that reads as machine-written.
    pub(crate) const COPY_TELL: &str = "copy-tell";
    /// An error message that says nothing.
    pub(crate) const VAGUE_ERROR: &str = "vague-error";
    /// Three dots instead of the ellipsis character.
    pub(crate) const ELLIPSIS_CHAR: &str = "ellipsis-char";
    /// Link text that does not say where it goes.
    pub(crate) const LINK_TEXT: &str = "link-text";
    /// An external placeholder image host.
    pub(crate) const PLACEHOLDER_IMAGE_HOST: &str = "placeholder-image-host";
    /// A picture, sound or film that is not there.
    pub(crate) const FILE_MISSING: &str = "file-missing";
    /// A sound, film or moving picture above the size a page should load.
    pub(crate) const MEDIA_SIZE: &str = "media-size";
    /// A film not every browser plays.
    pub(crate) const MEDIA_FORMAT: &str = "media-format";
    /// Sound that starts by itself.
    pub(crate) const AUTOPLAY_SOUND: &str = "autoplay-sound";
    /// A film without a picture to show before it plays.
    pub(crate) const FILM_POSTER: &str = "film-poster";
    /// A tokens file without tokens.
    pub(crate) const TOKEN_EMPTY: &str = "token-empty";
    /// No readable design.json.
    pub(crate) const MANIFEST_MISSING: &str = "manifest-missing";
    /// A design.json without a list of screens.
    pub(crate) const MANIFEST_SCREENS: &str = "manifest-screens";
    /// A public screen on none of the declared pages.
    pub(crate) const MANIFEST_UNPAGED_SCREEN: &str = "manifest-unpaged-screen";
    /// A link between screens that names no screen.
    pub(crate) const LINK_UNKNOWN_SCREEN: &str = "link-unknown-screen";
    /// A screen no other screen links to, and no entry.
    pub(crate) const SCREEN_UNREACHABLE: &str = "screen-unreachable";
}

/// The non-happy states a data surface or a form must design.
pub(crate) mod state {
    /// Data on its way.
    pub(crate) const LOADING: &str = "loading";
    /// No data.
    pub(crate) const EMPTY: &str = "empty";
    /// The data could not be loaded or the form not sent.
    pub(crate) const ERROR: &str = "error";
}

/// Reports a finding: level, rule, byte offset in the linted text (`None` is line 1), message.
type Add<'a> = dyn FnMut(&'static str, &'static str, Option<usize>, String) + 'a;

/// A finding of dfw's own lint, with the keys in a fixed order.
pub fn finding(level: &str, rule: &str, file: &str, line: usize, message: String) -> Value {
    json!({ (finding::LEVEL): level, (finding::RULE): rule, (finding::FILE): file, (finding::LINE): line, (finding::MESSAGE): message, (finding::SOURCE): "dfw" })
}

js_re!(STYLE_BLOCK, r"<style[^>]*>([\s\S]*?)<\/style>", "i");
js_re!(
    COLOR,
    r"#(?:[0-9a-fA-F]{3,4}){1,2}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|color)\("
);
js_re!(CUSTOM_PROPERTY_BEFORE, r"--[\w-]+\s*:\s*[^;]*$");
js_re!(HTML_OPEN, "<html", "i");
js_re!(HTML_LANG, r"<html[^>]*\blang=", "i");
js_re!(TOKENS_LINK, r"tokens\.css|<dfw-head\b");
js_re!(DFW_ID, r#"data-dfw-id\s*=\s*"([^"]*)""#);
js_re!(DFW_ID_FORMAT, "^[a-z0-9][a-z0-9._-]*$");
js_re!(BODY, "<body", "i");
js_re!(
    STRUCTURAL,
    r"<(button|a|input|select|textarea|nav|header|main|footer|section|form|table|dialog|aside|img|h1|h2|h3|ul|ol|label)\b([^>]*)>",
    "i"
);
js_re!(HAS_DFW_ID, r"data-dfw-id\s*=");
js_re!(HAS_ALT, r"\balt\s*=");
js_re!(HAS_STYLE, r"\bstyle\s*=");

// Visual properties belong to the design system (tokens + component masters); screens may
// only arrange components (layout).
js_re!(
    VISUAL_PROPS,
    r"^(color|background(-color|-image)?|border(-(top|right|bottom|left))?(-color)?|outline-color|font(-family|-size|-weight|-style)?|line-height|letter-spacing|text-transform|box-shadow|border-radius|text-decoration(-color)?|fill|stroke)$"
);
js_re!(DECLARATION, r"(^|[;{\s])([a-z-]+)\s*:\s*([^;{}]+)");
js_re!(INLINE_STYLE, r#"\sstyle\s*=\s*"([^"]*)""#);
js_re!(USE_WITH_C, r#"<dfw-use\b[^>]*\bc="([\w-]+)""#);

// Data surfaces and forms must design their non-happy states (the most common silent gap in
// AI-built UI).
js_re!(
    DATA_SURFACE,
    r#"<table\b|<dfw-use\b[^>]*\bc="[\w-]*(?:table|list|grid|feed)[\w-]*""#,
    "i"
);
js_re!(
    FORM,
    r#"<form\b|<dfw-use\b[^>]*\bc="[\w-]*form[\w-]*""#,
    "i"
);

js_re!(COMPONENT_TAG, r"<dfw-component\b");
js_re!(COMPONENT_OPEN, r"<dfw-component\b([^>]*)>");
js_re!(COMPONENT_NAME, r#"\bname\s*=\s*"[a-z][a-z0-9-]*""#);
js_re!(TEMPLATE_TAG, r"<template\b");
js_re!(TEMPLATE, r"<template\b[^>]*>([\s\S]*?)<\/template>");
js_re!(TEMPLATE_ROOT, r"^\s*<([a-z][\w-]*)\b([^>]*)>", "i");
js_re!(
    TEMPLATE_ROLE,
    r#"^\s*<[^>]*role="(?:button|tab|switch|menuitem)""#
);
js_re!(
    DIMENSION,
    r"(?:padding|margin|gap|font-size|border-radius)[\w-]*\s*:\s*([^;}]*)"
);
js_re!(VAR_CALL, r"var\([^)]*\)");
js_re!(PX, r"\b(\d+(?:\.\d+)?)px\b");
js_re!(FIELD_ROOT, "^(input|select|textarea)$");
js_re!(APPEARANCE_NONE, r"appearance\s*:\s*none");
js_re!(OUTLINE_NONE, r"outline\s*:\s*(none|0)\b");
js_re!(HOVER, ":hover");
js_re!(DISABLED, r":disabled|\[disabled\]|\[aria-disabled");
js_re!(FOCUS_VISIBLE_OR_WITHIN, ":focus-visible|:focus-within");

js_re!(TOKENS_CSS_FILE, r"tokens\/tokens\.css$");
js_re!(CUSTOM_PROPERTY_START, r"^\s*--[\w-]+\s*:");
js_re!(TRANSITION_ALL, r"transition\s*:\s*all\b");

/// The content of one `<style>` element.
struct StyleBlock<'a> {
    css: &'a str,
    /// Where `css` is taken to start: the first place its text occurs in the whole element, which
    /// for an empty or repeated text is not always after the opening tag. Only line numbers depend
    /// on it.
    offset: usize,
}

fn style_blocks(text: &str) -> Vec<StyleBlock<'_>> {
    STYLE_BLOCK
        .captures_iter(text)
        .filter_map(|c| {
            let (whole, css) = (c.get(0)?, c.get(1)?.as_str());
            Some(StyleBlock {
                css,
                offset: whole.start() + whole.as_str().find(css).unwrap_or(0),
            })
        })
        .collect()
}

/// Colours written in a `<style>` block outside a custom property definition.
fn hardcoded_colors<'a>(block: &StyleBlock<'a>) -> Vec<(usize, &'a str)> {
    COLOR
        .find_iter(block.css)
        // The 80 characters before the colour decide: `--name: ... <colour>` defines a token.
        .filter(|m| !CUSTOM_PROPERTY_BEFORE.is_match(js::suffix16(&block.css[..m.start()], 80)))
        .map(|m| (block.offset + m.start(), m.as_str()))
        .collect()
}

/// Lint one HTML screen file.
pub fn lint_html(places: &Places, rel: &str, text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut add =
        |level: &'static str, rule: &'static str, index: Option<usize>, message: String| {
            let line = index.map_or(1, |i| line_of(text, i));
            out.push(finding(level, rule, rel, line, message));
        };

    if let Some(html) = HTML_OPEN.find(text).filter(|_| !HTML_LANG.is_match(text)) {
        add(
            Level::Warn.as_str(),
            "html-lang",
            Some(html.start()),
            "<html> has no lang attribute.".into(),
        );
    }
    if !TOKENS_LINK.is_match(text) {
        add(
            Level::Warn.as_str(),
            rule::TOKENS_LINK,
            None,
            format!(
                "Screen does not load {}/{}; values may not come from tokens.",
                paths::file::DESIGN,
                paths::in_design::TOKENS_CSS
            ),
        );
    }

    // Stable ids.
    let mut ids: Vec<(&str, usize)> = Vec::new();
    for c in DFW_ID.captures_iter(text) {
        let (Some(whole), Some(id)) = (c.get(0), c.get(1)) else {
            continue;
        };
        let (at, id) = (whole.start(), id.as_str());
        if js::trim(id).is_empty() {
            add(
                Level::Error.as_str(),
                "dfw-id-empty",
                Some(at),
                "Empty data-dfw-id.".into(),
            );
        } else if !DFW_ID_FORMAT.is_match(id) {
            add(Level::Warn.as_str(), "dfw-id-format", Some(at), format!("data-dfw-id \"{id}\" should be lowercase dot.separated (e.g. \"filter-bar.search\")."));
        }
        match ids.iter().find(|(seen, _)| *seen == id) {
            Some((_, first)) => add(
                Level::Error.as_str(),
                "dfw-id-duplicate",
                Some(at),
                format!(
                    "Duplicate data-dfw-id \"{id}\" (first on line {}).",
                    line_of(text, *first)
                ),
            ),
            None => ids.push((id, at)),
        }
    }
    let body = BODY.find(text).map(|m| m.start());
    let mut missing = 0;
    let mut first_missing = None;
    for c in STRUCTURAL.captures_iter(text) {
        let (Some(whole), Some(name), Some(attrs)) = (c.get(0), c.get(1), c.get(2)) else {
            continue;
        };
        if body.is_some_and(|b| whole.start() < b) {
            continue;
        }
        let (name, attrs) = (name.as_str(), attrs.as_str());
        if !HAS_DFW_ID.is_match(attrs) {
            missing += 1;
            first_missing.get_or_insert(whole.start());
        }
        if name.eq_ignore_ascii_case("img") && !HAS_ALT.is_match(attrs) {
            add(
                Level::Error.as_str(),
                rule::IMG_ALT,
                Some(whole.start()),
                "<img> without alt (WCAG 1.1.1). Use alt=\"\" for decorative images.".into(),
            );
        }
        if name.eq_ignore_ascii_case("button") && HAS_STYLE.is_match(attrs) {
            add(
                Level::Warn.as_str(),
                "inline-style",
                Some(whole.start()),
                "Inline style on a button; use classes and tokens.".into(),
            );
        }
    }
    if missing > 0 {
        add(Level::Warn.as_str(), rule::DFW_ID_MISSING, first_missing, format!("{missing} structural/interactive element(s) have no data-dfw-id; click-to-comment cannot target them reliably."));
    }

    // Inline <style> colors outside tokens.
    for block in style_blocks(text) {
        for (at, color) in hardcoded_colors(&block) {
            add(
                Level::Warn.as_str(),
                rule::HARDCODED_COLOR,
                Some(at),
                format!("Hard-coded color \"{color}\" in <style>; use a token (var(--...))."),
            );
        }
    }
    slop_html(places, text, &mut add);
    out
}

/// Every `<dfw-use>` of a master file that names no master: each screen that uses the master
/// shows an empty box there. A name with a `{{prop}}` is filled per instance and checked on the
/// screens (`lint_screen`, through compose).
fn unknown_masters(places: &Places, rel: &str, text: &str, lib: &Library) -> Vec<Value> {
    let mut out = Vec::new();
    for token in Tokenizer::new(text) {
        let Token::Open(tag) = token else { continue };
        if !tag.is(text, USE_TAG) {
            continue;
        }
        let attrs = attrs_of(text, &tag.attrs);
        let name = use_name(&attrs);
        if name.is_some_and(|n| n.contains("{{")) || lib.get(name).is_some() {
            continue;
        }
        out.push(finding(
            Level::Error.as_str(),
            COMPONENT_UNKNOWN,
            rel,
            line_of(text, tag.range.start),
            unknown_component_message(places, name),
        ));
    }
    out
}

/// The message of `no-components`.
fn no_components(places: &Places) -> String {
    format!(
        "Screen uses no design-system components; build screens from {}.",
        places.design(in_design::COMPONENTS)
    )
}

/// Screen-only rules: compose issues, visual styling outside the design system, raw elements that
/// have a component, state coverage.
// Over 120 lines, one function: the rules run in the order their findings are printed and share the
// composed result.
pub fn lint_screen(
    root: &Project,
    rel: &str,
    text: &str,
    lib: &Library,
) -> Result<Vec<Value>, DfwError> {
    let mut out = Vec::new();
    let (warn, error) = (Level::Warn.as_str(), Level::Error.as_str());
    let mut add = |level: &'static str, rule: &'static str, line: usize, message: String| {
        out.push(finding(level, rule, rel, line.max(1), message));
    };
    let composed = compose_html(
        root,
        text,
        ComposeOptions {
            lib: Some(lib),
            design_base: Some(&design_base_for(&root.places, rel)),
            prop_values: false,
        },
    )?;
    for issue in &composed.issues {
        let line = usize::try_from(issue.line).unwrap_or(0);
        add(issue.level, issue.rule, line, issue.message.clone());
    }
    if !lib.is_empty() {
        for block in style_blocks(text) {
            let css = blank_css_comments(block.css);
            for c in DECLARATION.captures_iter(&css) {
                let (Some(whole), Some(prop)) = (c.get(0), c.get(2)) else {
                    continue;
                };
                let prop = prop.as_str();
                if prop.starts_with("--") || !VISUAL_PROPS.is_match(prop) {
                    continue;
                }
                add(error, rule::VISUAL_STYLE, line_of(text, block.offset + whole.start()), format!("\"{prop}\" set in a screen. Visual styling lives in the design system: use or extend a component variant ({}/) or a token; screens only handle layout.", root.design(in_design::COMPONENTS)));
            }
        }
        for c in INLINE_STYLE.captures_iter(text) {
            let (Some(whole), Some(style)) = (c.get(0), c.get(1)) else {
                continue;
            };
            for declaration in style.as_str().split(';') {
                let name = declaration.split(':').next().unwrap_or_default();
                let prop = js::trim(name).to_lowercase();
                if !prop.is_empty() && !prop.starts_with("--") && VISUAL_PROPS.is_match(&prop) {
                    add(error, rule::VISUAL_STYLE, line_of(text, whole.start()), format!("Inline \"{prop}\" in a screen; visual styling belongs to the design system."));
                }
            }
        }
        // Raw tag -> the component that replaces it. A Map: a tag named again keeps its place.
        let mut replaced: Vec<(&str, &str)> = Vec::new();
        for def in lib.iter() {
            for tag in &def.replaces {
                match replaced.iter_mut().find(|(t, _)| *t == tag.as_str()) {
                    Some(slot) => slot.1 = def.display_name(),
                    None => replaced.push((tag, def.display_name())),
                }
            }
        }
        let body = BODY.find(text).map_or(0, |m| m.start());
        // Raw elements inside instances whose master accepts them (segmented buttons, tabs) are fine.
        let mut allowed = Vec::new();
        for c in USE_WITH_C.captures_iter(text) {
            let (Some(whole), Some(name)) = (c.get(0), c.get(1)) else {
                continue;
            };
            let Some(def) = lib
                .get(Some(name.as_str()))
                .filter(|d| !d.accepts.is_empty())
            else {
                continue;
            };
            if let Some(el) = element_at(text, whole.start()) {
                allowed.push((el.inner, &def.accepts));
            }
        }
        for (tag, component) in replaced {
            let re = js_regex(&format!("<{tag}\\b"), "i")?;
            let mut count = 0;
            let mut first = 0;
            for m in re.find_iter(text) {
                let at = m.start();
                let accepted = allowed.iter().any(|(inner, tags)| {
                    at > inner.start && at < inner.end && tags.iter().any(|t| t == tag)
                });
                if at < body || accepted {
                    continue;
                }
                if count == 0 {
                    first = line_of(text, at);
                }
                count += 1;
            }
            if count > 0 {
                add(warn, "use-component", first, format!("{count} raw <{tag}> element(s); the design system has component \"{component}\" for this. Use <dfw-use c=\"{component}\">."));
            }
        }
        let primaries = text.matches("variant=\"primary\"").count();
        if primaries > 2 {
            add(warn, "primary-overuse", 1, format!("{primaries} primary-variant instances on one screen: the accent loses its meaning. Keep one primary action per area (two at most per screen)."));
        }
        let instances = &composed.instances;
        if instances.is_empty() && BODY.is_match(text) {
            let at = line_of(text, body);
            add(warn, rule::NO_COMPONENTS, at, no_components(&root.places));
        }
        let shared = |name: &str| {
            lib.get(Some(name)).is_some()
                && !instances.is_empty()
                && !instances
                    .iter()
                    .any(|i| i.component.as_deref() == Some(name))
                && !rel.contains("/_")
        };
        if shared("page") {
            add(warn, "page-layout", 1, "Screen does not use the page layout master (<dfw-use c=\"page\" variant=\"task|flow|split\">): paddings, widths and overflow behaviour will drift from other screens.".into());
        }
        if shared("app-shell") {
            add(warn, rule::APP_SHELL, 1, "Screen does not use the shared app-shell: every screen should be framed by the same navigation and layout (<dfw-use c=\"app-shell\" current=\"...\">).".into());
        }
    }
    out.extend(state_coverage(root, rel, text)?);
    out.extend(media::lint_media(root, rel, text, &composed.html));
    Ok(out)
}

/// A design.json value of the wrong type: the lint stops (a manifest of the wrong shape never
/// passes a gate).
fn malformed(places: &Places, what: &str) -> DfwError {
    super::malformed(&places.design(in_design::MANIFEST), what)
}

js_re!(STATE_NAME, r"^[a-z][a-z0-9-]*$");

/// The states, out of `states`, that this screen actually designs: a `.when-<state>` or
/// `.unless-<state>` class, or a `data-state` rule naming it, in the screen's source or in a
/// master it uses. A declared state without any is the default screen again (same frame).
pub fn designed_states(
    root: &Project,
    text: &str,
    states: &[String],
) -> Result<Vec<String>, DfwError> {
    let mut sources: Vec<String> = vec![text.to_string()];
    let components = project_paths(root).components;
    let mut seen: Vec<String> = Vec::new();
    for cap in USE_WITH_C.captures_iter(text) {
        let name = cap[1].to_string();
        if seen.contains(&name) {
            continue;
        }
        // A master is read only inside the project (rule 5); a missing one is the compose check's job.
        if let Ok(file) =
            crate::core::paths::resolve_inside(&components, &paths::file::master(&name))
        {
            if file.is_file() {
                sources.push(js::read_text(&file)?);
            }
        }
        seen.push(name);
    }
    let mut out = Vec::new();
    for state in states {
        let s = state.to_lowercase();
        if !STATE_NAME.is_match(&s) {
            continue;
        }
        let re = js_regex(
            &format!(
                r#"\b(?:when|unless)-{s}(?:$|[^\w-])|data-state\s*[~|^$*]?=\s*["']?{s}(?:$|[^\w-])"#
            ),
            "i",
        )?;
        if sources.iter().any(|t| re.is_match(t)) {
            out.push(state.clone());
        }
    }
    Ok(out)
}

/// Warn when a screen with a table/list or a form declares no loading/empty/error states
/// (design.json states), and when a declared state is not designed (its frame would be the default
/// screen again).
pub fn state_coverage(root: &Project, rel: &str, text: &str) -> Result<Vec<Value>, DfwError> {
    // A design.json that is not JSON is reported by lint_manifest (manifest-json).
    let Ok(manifest) = read_json(&project_paths(root).manifest, Some(Value::Null)) else {
        return Ok(Vec::new());
    };
    let file = root.places.below(rel).unwrap_or(rel);
    let m = Manifest(&manifest);
    let Some(screen) = m
        .screen_of_file_checked(&root.places, file)?
        .filter(|s| !s.is_private())
    else {
        return Ok(Vec::new());
    };
    let declared = screen.declared_states_checked(&root.places, m)?;
    let screen = screen.value();
    let states: Vec<String> = declared
        .iter()
        .map(|s| js::to_string(Some(s)).to_lowercase())
        .collect();
    let undesigned_finding = {
        // Only state names that can be designed (`.when-<name>`): other values are the manifest
        // check's business.
        let names: Vec<String> = declared
            .iter()
            .filter_map(Value::as_str)
            .filter(|s| STATE_NAME.is_match(&s.to_lowercase()))
            .map(str::to_string)
            .collect();
        let designed = designed_states(root, text, &names)?;
        let undesigned: Vec<&String> = names.iter().filter(|s| !designed.contains(s)).collect();
        (!undesigned.is_empty()).then(|| {
            let list: Vec<&str> = undesigned.iter().map(|s| s.as_str()).collect();
            let message = format!("Screen \"{}\" shows state {} but nothing in it changes for {}: the Studio does not draw those frames (they would repeat the default screen). Design each one (a .when-<state> block, e.g. a skeleton for loading, a message with an action for empty, what went wrong and how to recover for error), or remove it from the screen's \"states\" (a screen without its own \"states\" inherits the ones at the top of design.json).", js::to_string(screen.get(manifest_key::ID)), list.join("/"), if list.len() > 1 { "them" } else { "it" });
            json!({ (finding::LEVEL): Level::Warn.as_str(), (finding::RULE): "state-undesigned", (finding::FILE): rel, (finding::LINE): 1, (finding::SOURCE): "dfw", (finding::MESSAGE): message })
        })
    };
    let (data, form) = (DATA_SURFACE.is_match(text), FORM.is_match(text));
    let mut need: Vec<&str> = Vec::new();
    if data {
        need.extend([state::LOADING, state::EMPTY, state::ERROR]);
    } else if form {
        need.push(state::ERROR);
    }
    let missing: Vec<&str> = need
        .into_iter()
        .filter(|s| !states.iter().any(|have| have == s))
        .collect();
    if missing.is_empty() {
        return Ok(undesigned_finding.into_iter().collect());
    }
    let what = if data { "a data surface" } else { "a form" };
    let message = format!("Screen \"{}\" has {what} but no {} state. Add them to its \"states\" in design.json and design each (.when-<state> blocks): empty needs a headline, explanation and primary action; error says what happened and how to recover, keeping user input. Also check edge content (very long text, missing optional fields, large counts).", js::to_string(screen.get(manifest_key::ID)), missing.join("/"));
    let mut out = vec![
        json!({ (finding::LEVEL): Level::Warn.as_str(), (finding::RULE): "state-coverage", (finding::FILE): rel, (finding::LINE): 1, (finding::SOURCE): "dfw", (finding::MESSAGE): message }),
    ];
    out.extend(undesigned_finding);
    Ok(out)
}

/// The rules of each master in a file that size it by the browser window, unless the master or the
/// variant is a whole screen. A SHOULD: designs made before the rule have such sizes, and a MUST
/// would stop their next approval for a master nobody touched.
fn window_size_rules(text: &str, add: &mut Add) {
    for token in Tokenizer::new(text) {
        let Token::Open(tag) = token else { continue };
        if !tag.is(text, "dfw-component") {
            continue;
        }
        let Some(el) = element_at(text, tag.range.start) else {
            continue;
        };
        let attrs = attrs_of(text, &tag.attrs);
        let fullscreen = attrs.get(FULLSCREEN);
        let preview = attrs.get(key::PREVIEW).unwrap_or_default();
        if is_screen(attrs.get(key::NAME), preview, fullscreen) {
            continue;
        }
        let screens = js::words(fullscreen.unwrap_or_default());
        let variants = attrs.get(key::VARIANTS).unwrap_or_default();
        let way = fullscreen_tag(!js::words(variants).is_empty());
        let inner = &text[el.inner.clone()];
        for block in style_blocks(inner) {
            for size in window_sizes(block.css, &screens) {
                add(
                    Level::Warn.as_str(),
                    rule::COMPONENT_WINDOW_SIZE,
                    Some(el.inner.start + block.offset + size.at),
                    format!("\"{}\" in {} sizes a component by the browser window: it is too large wherever it stands in less, a column, a dialog or its example on the Design System page. Use 100% of what holds it, a size token or container units (cqw, cqh). Is it a whole screen? Say so on the master: {way}.", size.declarations.join("; "), size.selector),
                );
            }
        }
    }
}

/// Lint a component master file.
pub fn lint_component_file(places: &Places, rel: &str, text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut add =
        |level: &'static str, rule: &'static str, index: Option<usize>, message: String| {
            let line = index.map_or(1, |i| line_of(text, i));
            out.push(finding(level, rule, rel, line, message));
        };
    if !COMPONENT_TAG.is_match(text) {
        add(
            Level::Error.as_str(),
            "component-missing",
            None,
            "Component file has no <dfw-component name=\"...\"> element.".into(),
        );
    }
    for c in COMPONENT_OPEN.captures_iter(text) {
        if !COMPONENT_NAME.is_match(&c[1]) {
            add(
                Level::Error.as_str(),
                "component-name",
                c.get(0).map(|m| m.start()),
                "Component needs name=\"kebab-case\".".into(),
            );
        }
    }
    if !TEMPLATE_TAG.is_match(text) {
        add(
            Level::Error.as_str(),
            "component-template",
            None,
            "Component has no <template>.".into(),
        );
    }
    let blocks = style_blocks(text);
    for block in &blocks {
        for (at, color) in hardcoded_colors(block) {
            add(
                Level::Error.as_str(),
                rule::HARDCODED_COLOR,
                Some(at),
                format!("Hard-coded color \"{color}\" in a component; use a color token."),
            );
        }
        for c in DIMENSION.captures_iter(block.css) {
            let (Some(whole), Some(value)) = (c.get(0), c.get(1)) else {
                continue;
            };
            let without_vars = VAR_CALL.replace_all(value.as_str(), "");
            let raw = PX
                .captures_iter(&without_vars)
                .any(|px| px[1].parse::<f64>().is_ok_and(|n| n > 2.0));
            if raw {
                add(
                    Level::Warn.as_str(),
                    "raw-dimension",
                    Some(block.offset + whole.start()),
                    format!(
                        "Raw length \"{}\" in a component; use space/font/radius tokens.",
                        js::trim(whole.as_str())
                    ),
                );
            }
        }
    }
    window_size_rules(text, &mut add);
    slop_html(places, text, &mut add);
    // Interactive masters design their state matrix: hover, keyboard focus, disabled.
    let template = TEMPLATE
        .captures(text)
        .and_then(|c| c.get(1))
        .map_or("", |m| m.as_str());
    // Only the root element counts (a card containing a link is not a control); native controls
    // keep their own states unless restyled.
    let root = TEMPLATE_ROOT
        .captures(template)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_lowercase())
        .unwrap_or_default();
    let css = blocks.iter().map(|b| b.css).collect::<Vec<_>>().join("\n");
    let mut need: Vec<(&str, &regex::Regex)> = Vec::new();
    if root == "button" || root == "a" || TEMPLATE_ROLE.is_match(template) {
        need.push((":hover", &HOVER));
    }
    if root == "button" || (FIELD_ROOT.is_match(&root) && APPEARANCE_NONE.is_match(&css)) {
        need.push(("disabled", &DISABLED));
    }
    if OUTLINE_NONE.is_match(&css) {
        need.push((":focus-visible", &FOCUS_VISIBLE_OR_WITHIN));
    }
    let missing: Vec<&str> = need
        .into_iter()
        .filter(|(_, re)| !re.is_match(&css))
        .map(|(name, _)| name)
        .collect();
    if !missing.is_empty() {
        add(Level::Warn.as_str(), rule::COMPONENT_STATES, None, format!("Interactive component has no {} style. Design its state matrix (default, hover, focus-visible, active, disabled, plus loading/selected where they apply).", missing.join(" / ")));
    }
    out
}

/// Lint a CSS file that is not the generated tokens file.
pub fn lint_css(rel: &str, text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if TOKENS_CSS_FILE.is_match(rel) {
        return out;
    }
    let clean = blank_css_comments(text);
    let mut add =
        |level: &'static str, rule: &'static str, index: Option<usize>, message: String| {
            let line = index.map_or(1, |i| line_of(&clean, i));
            out.push(finding(level, rule, rel, line, message));
        };
    for m in COLOR.find_iter(&clean) {
        let before = &clean[..m.start()];
        let declaration = before.rfind(['{', ';']).map_or(0, |i| i + 1);
        // Defining a custom property is fine.
        if CUSTOM_PROPERTY_START.is_match(&before[declaration..]) {
            continue;
        }
        add(
            Level::Warn.as_str(),
            rule::HARDCODED_COLOR,
            Some(m.start()),
            format!(
                "Hard-coded color \"{}\"; use a token (var(--...)).",
                m.as_str()
            ),
        );
    }
    if let Some(m) = TRANSITION_ALL.find(&clean) {
        add(
            Level::Warn.as_str(),
            "transition-all",
            Some(m.start()),
            "\"transition: all\" animates unintended properties; list the properties.".into(),
        );
    }
    slop_css(&clean, 0, &mut add);
    if let Some(m) = OUTLINE_NONE
        .find(&clean)
        .filter(|_| !clean.contains(":focus-visible"))
    {
        add(
            Level::Error.as_str(),
            rule::FOCUS_REMOVED,
            Some(m.start()),
            "Focus outline removed without a :focus-visible replacement (WCAG 2.4.7).".into(),
        );
    }
    out
}

/// `/tokens\/.*\.json$/.test(rel) || rel.endsWith('.tokens.json')`.
fn is_token_file(rel: &str) -> bool {
    let in_tokens = rel.strip_suffix(".json").is_some_and(|stem| {
        stem.rfind("tokens/")
            .is_some_and(|i| !stem[i..].contains(['\n', '\r', '\u{2028}', '\u{2029}']))
    });
    in_tokens || rel.ends_with(".tokens.json")
}

/// The project-relative targets of [`lint_design`]: every file under a directory target, the
/// path itself otherwise.
fn lint_targets(root: &Project, files: Option<&[String]>) -> Result<Vec<String>, DfwError> {
    let Some(files) = files else {
        let p = project_paths(root);
        let all = design_files(&p.design)?;
        // A design.json that is not JSON is reported by lint_manifest (manifest-json).
        let manifest = read_json(&p.manifest, Some(Value::Null)).unwrap_or_default();
        let aside = Manifest(&manifest).set_aside_files();
        return Ok(all
            .into_iter()
            .filter(|r| !aside.contains(&r.as_str()))
            .map(|r| root.design(&r))
            .collect());
    };
    let mut targets = Vec::new();
    for f in files {
        let abs = resolve(root.join(f));
        if abs.is_dir() {
            // A directory target lints every file under it.
            for r in list_files(&abs, &[])? {
                targets.push(to_posix(&relative_path(root, &abs.join(r))));
            }
        } else {
            targets.push(to_posix(&relative_path(root, &abs)));
        }
    }
    Ok(targets)
}

/// Lint the whole design workspace, or only the given files (absolute or project-relative).
pub fn lint_design(root: &Project, files: Option<&[String]>) -> Result<Vec<Value>, DfwError> {
    let p = project_paths(root);
    let mut out = Vec::new();
    let targets = lint_targets(root, files)?;
    if files.is_none()
        || targets
            .iter()
            .any(|t| t == &root.design(in_design::MANIFEST))
    {
        out.extend(lint_manifest(root)?);
    }
    let lib = load_components(root)?;
    // A design.json that is not JSON is reported by lint_manifest (manifest-json).
    let manifest = read_json(&p.manifest, Some(Value::Null)).unwrap_or_default();
    let sketches = Manifest(&manifest).sketch_files();
    for rel in &targets {
        if !root.places.is_content_or_elsewhere(rel) {
            continue;
        }
        let abs = root.join(rel);
        if !abs.exists() {
            continue;
        }
        let text = js::read_text(&abs)?;
        // head.html is a font links snippet, not a page; components.css is generated.
        if rel == &root.design(in_design::HEAD) {
            continue;
        }
        if root.places.under(in_design::COMPONENTS, rel) && rel.ends_with(".html") {
            out.extend(lint_component_file(&root.places, rel, &text));
            out.extend(unknown_masters(&root.places, rel, &text, &lib));
        } else if rel.ends_with(".html") {
            out.extend(lint_html(&root.places, rel, &text));
            if root.places.under(in_design::SCREENS, rel) {
                let mut found = lint_screen(root, rel, &text, &lib)?;
                if sketches.iter().any(|f| &root.design(f) == rel) {
                    found.retain(|f| {
                        let id = f.get(finding::RULE).and_then(Value::as_str);
                        ![Some(rule::VISUAL_STYLE), Some(rule::NO_COMPONENTS)].contains(&id)
                    });
                }
                out.extend(found);
            }
        } else if rel == &root.design(in_design::COMPONENTS_CSS) {
            continue;
        } else if rel.ends_with(".css") {
            out.extend(lint_css(rel, &text));
        } else if is_token_file(rel) {
            match serde_json::from_str::<Value>(&text) {
                Ok(json) => {
                    // A theme overrides part of tokens.json, so its aliases may point at base
                    // tokens. A broken tokens.json gets its own token-json finding.
                    let base = if root.places.under(in_design::THEMES, rel) {
                        read_json(&p.tokens_json, Some(Value::Null)).ok()
                    } else {
                        None
                    };
                    out.extend(lint_tokens(rel, &json, base.as_ref()));
                }
                Err(err) => out.push(finding(
                    Level::Error.as_str(),
                    "token-json",
                    rel,
                    1,
                    err.to_string(),
                )),
            }
        }
    }
    Ok(out)
}

/// Every constant expression of the lint, for the test that compiles them.
#[cfg(test)]
fn patterns() -> Vec<&'static regex::Regex> {
    let mut all: Vec<&'static regex::Regex> = vec![
        &STYLE_BLOCK,
        &COLOR,
        &CUSTOM_PROPERTY_BEFORE,
        &HTML_OPEN,
        &HTML_LANG,
        &TOKENS_LINK,
        &DFW_ID,
        &DFW_ID_FORMAT,
        &BODY,
        &STRUCTURAL,
        &HAS_DFW_ID,
        &HAS_ALT,
        &HAS_STYLE,
        &VISUAL_PROPS,
        &DECLARATION,
        &INLINE_STYLE,
        &USE_WITH_C,
        &DATA_SURFACE,
        &FORM,
        &COMPONENT_TAG,
        &COMPONENT_OPEN,
        &COMPONENT_NAME,
        &TEMPLATE_TAG,
        &TEMPLATE,
        &TEMPLATE_ROOT,
        &TEMPLATE_ROLE,
        &DIMENSION,
        &VAR_CALL,
        &PX,
        &FIELD_ROOT,
        &APPEARANCE_NONE,
        &OUTLINE_NONE,
        &HOVER,
        &DISABLED,
        &FOCUS_VISIBLE_OR_WITHIN,
        &TOKENS_CSS_FILE,
        &CUSTOM_PROPERTY_START,
        &TRANSITION_ALL,
    ];
    all.extend(media::patterns());
    all.extend(slop::patterns());
    all.extend(tokens::patterns());
    all
}
