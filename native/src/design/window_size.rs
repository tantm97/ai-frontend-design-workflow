//! Sizes a component takes from the browser window (`100vw`, `calc(100dvh - 64px)`). They are right
//! for a whole screen and wrong for everything else: in a column, a dialog or its example on the
//! Design System page the component is as large as the window, not as what holds it.
//!
//! The lint names them ([`window_sizes`]); the Design System page draws them against a window of a
//! fixed size ([`fixed_window_rules`]), because its own frame in the Studio is as tall as the page.

use regex::Captures;

use super::compose::ComponentDef;
use crate::core::js;
use crate::core::js::regex::{blank_css_comments, js_re};

/// The attribute of `<dfw-component>` that names the variants which are a whole screen; without a
/// value the whole component is one.
pub const FULLSCREEN: &str = "fullscreen";
/// How a master says that it is a whole screen: all of it, or with `variants` one of them.
pub fn fullscreen_tag(variants: bool) -> String {
    let named = if variants { "=\"<variant>\"" } else { "" };
    format!("<dfw-component {FULLSCREEN}{named}>")
}

/// The value of `preview` that draws the examples as screens.
pub const PREVIEW_FRAME: &str = "frame";
/// The masters that are page shells whatever they declare, as in the layout check.
const SHELLS: [&str; 2] = ["app-shell", "page"];

/// The window a whole screen is drawn in on the Design System page, in CSS pixels.
pub const WINDOW: (f64, f64) = (1366.0, 768.0);

js_re!(RULE, r"([^{}]*)\{([^{}]*)\}");
js_re!(
    SIZE_PROPERTY,
    r"^(?:(?:min-)?(?:width|height|inline-size|block-size)|flex-basis|margin(?:-[a-z-]+)?)$"
);
js_re!(
    WINDOW_UNIT,
    r"(^|[^\w.#-])(\d*\.?\d+)([sld]?v(?:w|h|i|b|min|max))\b",
    "i"
);
js_re!(KEYFRAMES, r"@(?:-webkit-)?keyframes\b[^{};]*\{", "i");
js_re!(FIXED, r"(?:^|;)\s*position\s*:\s*fixed\b", "i");

/// One rule of a master that takes a size or a margin from the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSize {
    /// Where the rule starts in the css.
    pub at: usize,
    /// Its selector.
    pub selector: String,
    /// Its declarations that do so, as written.
    pub declarations: Vec<String>,
}

/// True when the whole master stands for a screen: a page shell, one shown in frames, or one that
/// says so for all its variants.
pub fn is_screen(name: Option<&str>, preview: &str, fullscreen: Option<&str>) -> bool {
    preview == PREVIEW_FRAME
        || name.is_some_and(|n| SHELLS.contains(&n))
        || fullscreen.is_some_and(|v| js::trim(v).is_empty())
}

/// True when a use of `def` in this variant is a whole screen.
pub fn is_screen_variant(def: &ComponentDef, variant: &str) -> bool {
    let all = def.fullscreen.as_deref();
    is_screen(def.name.as_deref(), &def.preview, all)
        || all.is_some_and(|v| js::words(v).iter().any(|w| w == variant))
}

/// `value` without its `min()`, `max()` and `clamp()` calls that hold a limit besides the window:
/// `min(560px, 92vw)` and `clamp(1rem, 4vw, 3rem)` keep to the component's own size.
fn without_limits(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while at < value.len() {
        let rest = &lower[at..];
        let call = ["min(", "clamp("].iter().find(|f| rest.starts_with(**f));
        let inside_word = value[..at].ends_with(|c: char| c.is_alphanumeric() || c == '-');
        if let Some(call) = call.filter(|_| !inside_word) {
            let mut depth = 0;
            let end = rest
                .char_indices()
                .find(|(_, c)| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    *c == ')' && depth == 0
                })
                .map_or(value.len(), |(i, _)| at + i + 1);
            let arguments = &value[at + call.len()..end];
            // Only window units and zeros inside: no limit of its own.
            let own = WINDOW_UNIT.replace_all(arguments, "${1}");
            if own.contains(|c: char| c.is_ascii_digit() && c != '0') || own.contains("var(") {
                at = end;
                continue;
            }
        }
        let c = value[at..].chars().next().unwrap_or(' ');
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// True when a selector is about one of these variants: `.room--page .room__view` is about `page`.
fn names_variant(selector: &str, variants: &[String]) -> bool {
    variants.iter().any(|v| {
        selector.match_indices(v.as_str()).any(|(i, _)| {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            let before = selector[..i].chars().next_back();
            let after = selector[i + v.len()..].chars().next();
            !before.is_some_and(word) && !after.is_some_and(|c| word(c) || c == '-')
        })
    })
}

/// The `@keyframes` of `css`, and `css` with them blanked (every place in it stays). Their steps are
/// no rules of their own, and a second `@keyframes` of one name replaces the first on the whole page.
fn without_keyframes(css: &str) -> (String, Vec<String>) {
    let mut rest = css.to_string();
    let mut found = Vec::new();
    for head in KEYFRAMES.find_iter(css) {
        let mut depth = 1;
        let after = css[head.end()..].char_indices();
        let end = after
            .skip_while(|(_, c)| {
                depth += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                depth > 0
            })
            .map(|(i, _)| head.end() + i + 1)
            .next()
            .unwrap_or(css.len());
        let block = &css[head.start()..end];
        let blank: String = block
            .chars()
            .flat_map(|c| std::iter::repeat_n(if c == '\n' { '\n' } else { ' ' }, c.len_utf8()))
            .collect();
        rest.replace_range(head.start()..end, &blank);
        found.push(block.to_string());
    }
    (rest, found)
}

/// The `@keyframes` of `css` that follow the window, whole, with the heights of a fixed window.
pub fn fixed_window_keyframes(css: &str) -> String {
    let (_, frames) = without_keyframes(&blank_css_comments(css));
    let frames: Vec<String> = frames
        .iter()
        .filter(|frames| WINDOW_UNIT.is_match(frames))
        .map(|frames| with_fixed_window(frames, false))
        .collect();
    frames.join("\n")
}

/// The rules of `css` that take a size or a margin from the window, but those of the variants
/// `screens` and of a layer fixed to the window (`position: fixed`).
pub fn window_sizes(css: &str, screens: &[String]) -> Vec<WindowSize> {
    let (css, _) = without_keyframes(&blank_css_comments(css));
    let mut out = Vec::new();
    for rule in RULE.captures_iter(&css) {
        let (Some(head), Some(body)) = (rule.get(1), rule.get(2)) else {
            continue;
        };
        let selector = js::trim(head.as_str().rsplit(';').next().unwrap_or_default());
        if FIXED.is_match(body.as_str()) || names_variant(selector, screens) {
            continue;
        }
        let declarations: Vec<String> = body
            .as_str()
            .split(';')
            .filter_map(|d| d.split_once(':').map(|(p, v)| (js::trim(p), js::trim(v))))
            .filter(|(property, value)| {
                SIZE_PROPERTY.is_match(&property.to_ascii_lowercase())
                    && WINDOW_UNIT.is_match(&without_limits(value))
            })
            .map(|(property, value)| format!("{property}: {value}"))
            .collect();
        if !declarations.is_empty() {
            let space = head.as_str().len() - head.as_str().trim_start().len();
            out.push(WindowSize {
                at: head.start() + space,
                selector: selector.to_string(),
                declarations,
            });
        }
    }
    out
}

/// True when `css` uses a window unit anywhere.
pub fn uses_window(css: &str) -> bool {
    WINDOW_UNIT.is_match(&blank_css_comments(css))
}

/// `css` with its window units as pixels of [`WINDOW`]; only the heights unless `both`.
fn with_fixed_window(css: &str, both: bool) -> String {
    let (w, h) = WINDOW;
    WINDOW_UNIT
        .replace_all(css, |m: &Captures| {
            let unit = m[3].to_ascii_lowercase();
            let side = match unit.trim_start_matches(['s', 'l', 'd']) {
                "vh" | "vb" => h,
                "vmin" if both => w.min(h),
                "vmax" if both => w.max(h),
                _ if both => w,
                _ => return m[0].to_string(),
            };
            let n: f64 = m[2].parse().unwrap_or_default();
            format!("{}{}px", &m[1], js::number(js::round(n * side) / 100.0))
        })
        .into_owned()
}

/// The properties that override each other: `margin` and `margin-inline` are one family.
fn family(property: &str) -> &str {
    let first = property.split('-').next().unwrap_or(property);
    if matches!(first, "margin" | "padding" | "inset" | "font" | "flex") {
        first
    } else {
        property
    }
}

/// The rules of `css` that follow the window, with a window of a fixed size. Every rule for the
/// same properties comes with them, so that they win over each other as before; the rest stays out.
pub fn fixed_window_rules(css: &str, both: bool) -> String {
    let (css, _) = without_keyframes(&blank_css_comments(css));
    let declarations = |body: &str| -> Vec<(String, String)> {
        body.split(';')
            .filter_map(|d| d.split_once(':'))
            .map(|(p, v)| (js::trim(p).to_lowercase(), js::trim(v).to_string()))
            .collect()
    };
    let wanted: Vec<String> = RULE
        .captures_iter(&css)
        .flat_map(|rule| declarations(&rule[2]))
        .filter(|(_, value)| WINDOW_UNIT.is_match(value))
        .map(|(property, _)| family(&property).to_string())
        .collect();
    let rules = RULE.replace_all(&css, |rule: &Captures| {
        let kept: Vec<String> = declarations(&rule[2])
            .into_iter()
            .filter(|(property, _)| wanted.iter().any(|w| w == family(property)))
            .map(|(property, value)| format!("{property}: {value}"))
            .collect();
        if kept.is_empty() {
            String::new()
        } else {
            format!("{}{{ {} }}", &rule[1], kept.join("; "))
        }
    });
    let lines = rules.lines().map(js::trim).filter(|line| !line.is_empty());
    with_fixed_window(&lines.collect::<Vec<_>>().join("\n"), both)
}

/// Every constant expression of this file, for the test that compiles them.
#[cfg(test)]
pub(super) fn patterns() -> Vec<&'static regex::Regex> {
    vec![&RULE, &SIZE_PROPERTY, &WINDOW_UNIT, &KEYFRAMES, &FIXED]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The declarations found in `css`, the variants `screens` being whole screens.
    fn found(css: &str, screens: &[&str]) -> Vec<String> {
        let screens: Vec<String> = screens.iter().map(|s| s.to_string()).collect();
        let sizes = window_sizes(css, &screens);
        sizes.into_iter().flat_map(|s| s.declarations).collect()
    }

    #[test]
    fn patterns_compile() {
        assert_eq!(patterns().len(), 5);
    }

    #[test]
    fn sizes_and_margins_by_the_window_are_found() {
        let css = ".room { width: 100vw; height: calc(100dvh - 64px); min-height: 560px; margin-inline: calc(50% - 50vw); }\n@media (max-width: 700px) { .room { min-height: 80svh; } }";
        let sizes = window_sizes(css, &[]);
        assert_eq!(sizes.len(), 2);
        assert_eq!(
            sizes[0].declarations,
            [
                "width: 100vw",
                "height: calc(100dvh - 64px)",
                "margin-inline: calc(50% - 50vw)"
            ]
        );
        assert!(css[sizes[1].at..].starts_with(".room { min-height"));
        for unit in ["lvh", "vi", "vb", "vmin", "VW", "dvw"] {
            assert_eq!(found(&format!(".a{{width:50{unit}}}"), &[]).len(), 1);
        }
        assert_eq!(found(".a{height:min(100vh, 100dvh)}", &[]).len(), 1);
    }

    #[test]
    fn limits_type_layers_and_other_words_are_left_alone() {
        for css in [
            ".a { max-height: 90vh; max-width: 100vw }",
            ".a { width: min(560px, 92vw); height: clamp(200px, 40vh, 480px) }",
            ".a { width: min(var(--size-dialog), calc(100vw - 32px)) }",
            ".a { font-size: clamp(2rem, 5vw, 4rem); font: 700 4vw serif }",
            ".a { position: fixed; height: 100dvh }",
            ".a { width: 100%; height: 40cqh } /* .b { width: 100vw } */",
            ".a { transform: translate(-9vw, 38vh) }",
            ".a { width: var(--w-100vw) }",
        ] {
            assert!(found(css, &[]).is_empty(), "{css}");
        }
    }

    #[test]
    fn a_variant_declared_as_a_screen_may_follow_the_window() {
        const PAGE: &str = "page";
        let css = ".room--page { height: 100vh } .room--page .room__view { width: 100vw } .room--page-wide { width: 100vw } .room { height: 90vh }";
        assert_eq!(found(css, &[PAGE]), ["width: 100vw", "height: 90vh"]);
        assert!(found("[data-dfw-variant=\"page\"]{height:100vh}", &[PAGE]).is_empty());
    }

    #[test]
    fn an_animation_is_left_out_or_whole() {
        let css = ".a{height:100vh;animation:in 1s both}\n@keyframes in{from{opacity:0}to{opacity:1}}\n@keyframes é{from{height:10vh;opacity:0}to{opacity:1}}\n.b{height:50vh}";
        assert_eq!(
            fixed_window_rules(css, false),
            ".a{ height: 768px }\n.b{ height: 384px }"
        );
        assert_eq!(
            fixed_window_keyframes(css),
            "@keyframes é{from{height:76.8px;opacity:0}to{opacity:1}}"
        );
        let sizes = window_sizes(css, &[]);
        assert_eq!(sizes.len(), 2);
        assert!(css[sizes[1].at..].starts_with(".b{"));
    }

    #[test]
    fn a_fixed_window_keeps_everything_else() {
        let css = ".a{width:100vw;height:calc(100dvh - 64px);margin:0 50%}";
        assert_eq!(
            with_fixed_window(css, true),
            ".a{width:1366px;height:calc(768px - 64px);margin:0 50%}"
        );
        assert_eq!(
            with_fixed_window(css, false),
            ".a{width:100vw;height:calc(768px - 64px);margin:0 50%}"
        );
        let css = ".a{color:red;height:100vh}\n/* x */.a--s{height:20px;color:blue}\n.b{color:red}\n@media (max-width:9px){.a{height:50vh}}";
        assert_eq!(
            fixed_window_rules(css, false),
            ".a{ height: 768px }\n.a--s{ height: 20px }\n@media (max-width:9px){.a{ height: 384px }}"
        );
        assert!(uses_window(css) && !uses_window(".view100vw{} /* 100vh */"));
    }
}
