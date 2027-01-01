//! Tests of the lint: whole projects as a user has them, and the rules one by one.
// Over 800 lines: every rule has its inputs and the expected findings written out.

use crate::core::fixture::rel;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use super::tokens::COLOR_TYPE;
use super::*;
use crate::core::fixture::{
    screen_page, BRAND_TOKENS, BUTTON_MASTER, CHIP_MASTER, COMPOSED_PAGE, COMPOSED_PAGE_B,
    COMPOSED_PAGE_C, CSS_FILE, DARK_THEME, DESIGN_PAGE_B, DIVIDER_MASTER, HTML_FILE, HTML_FILE_B,
    INDEX_PAGE, MISSING_HTML_FILE, OTHER_CSS_FILE, OTHER_HTML_FILE, SCREEN_PAGE,
};
use crate::core::paths::file;
use crate::core::paths::{Places, Project};
use crate::core::util::test_dir;
use crate::design::compose::build_system;
use crate::design::icons::add_icons;
use crate::design::inventory::kit_components;
use crate::design::system::{system_init, InitOptions};

/// The name a token tree linted on its own is reported under.
const TOKEN_FILE: &str = "t.json";

/// A screen named like a folder that is no content is linted; that folder is not.
#[test]
fn a_screen_called_approved_is_linted() {
    let root = test_dir("lint-approved-screen");
    let page = rel::join(file::APPROVED, HTML_FILE);
    let screen = rel::screen(&page);
    let handoff = rel::join(rel::HANDOFF, HTML_FILE);
    for rel in [&screen, &handoff, &rel::design(&page)] {
        write(&root, rel, "<img src=x>");
    }
    let found = lint_design(&root, None).unwrap();
    let about = |rel: &str| {
        let is = |f: &Value| f.to_string().contains(&format!("\"{rel}\""));
        found.iter().any(is)
    };
    assert!(about(&screen), "{found:?}");
    assert!(!about(&handoff) && !about(&rel::design(&page)), "{found:?}");
}

fn write(root: &Path, rel: &str, text: &str) {
    let file = root.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn rules(findings: &[Value]) -> Vec<String> {
    findings
        .iter()
        .map(|f| f["rule"].as_str().unwrap().to_string())
        .collect()
}

fn leveled(findings: &[Value]) -> Vec<String> {
    findings
        .iter()
        .map(|f| {
            format!(
                "{}:{}",
                f["level"].as_str().unwrap(),
                f["rule"].as_str().unwrap()
            )
        })
        .collect()
}

fn messages(findings: &[Value]) -> Vec<&str> {
    findings
        .iter()
        .map(|f| f["message"].as_str().unwrap())
        .collect()
}

fn has(findings: &[Value], rule: &str) -> bool {
    findings.iter().any(|f| f["rule"] == rule)
}

fn lines_of(findings: &[Value], rule: &str) -> Vec<u64> {
    findings
        .iter()
        .filter(|f| f["rule"] == rule)
        .map(|f| f["line"].as_u64().unwrap())
        .collect()
}

/// A project with an empty manifest and no tokens yet.
fn project() -> crate::core::test_dir::TestDir {
    let root = test_dir("lint");
    write(&root, rel::STATE, "{}");
    fs::create_dir_all(root.join(rel::TOKENS)).unwrap();
    write(
        &root,
        rel::MANIFEST,
        r#"{"schema":1,"product":"T","screens":[]}"#,
    );
    root
}

/// Put starter-kit masters into a project (the CLI never copies them).
fn use_kit(root: &Project, names: Option<&[&str]>) {
    let dir = root.join(rel::COMPONENTS);
    fs::create_dir_all(&dir).unwrap();
    let kit = kit_components().unwrap();
    for entry in fs::read_dir(&kit).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".html") else {
            continue;
        };
        if names.is_none_or(|n| n.contains(&stem)) {
            fs::copy(kit.join(&name), dir.join(&name)).unwrap();
        }
    }
    let icons = [
        "chevron-down",
        "triangle-alert",
        "search",
        "x",
        "check",
        "package",
        "house",
        "file-clock",
        "settings",
        "layout-dashboard",
        "circle-check",
        "circle-x",
        "circle-alert",
        "octagon-alert",
        "package-open",
        "ellipsis",
        "wrench",
        "log-in",
        "log-out",
        "plus",
    ]
    .map(String::from);
    add_icons(root, &icons).unwrap();
    build_system(root).unwrap();
}

/// Every constant expression translates and compiles (the `js_re!` statics rely on it).
#[test]
fn patterns_compile() {
    let all = patterns();
    assert!(all.len() > 55);
    for re in all {
        assert!(!re.as_str().is_empty());
    }
}

/// Lint: ids, alt, colors, focus
#[test]
fn ids_alt_colors_focus() {
    let html = r##"<html><head><link href="../../tokens/tokens.css"></head><body><button data-dfw-id="a.b">x</button><button data-dfw-id="a.b">y</button><img src="x.png"><a href="#">z</a></body></html>"##;
    let found = rules(&lint_html(&Places::default(), "x.html", html));
    for rule in [
        "dfw-id-duplicate",
        rule::IMG_ALT,
        rule::DFW_ID_MISSING,
        "html-lang",
    ] {
        assert!(found.iter().any(|r| r == rule), "{rule} in {found:?}");
    }
    let mut css = rules(&lint_css(
        &rel::join(rel::STYLES, OTHER_CSS_FILE),
        ":root{--x:#fff}\n.a{color:#123456}\n.b:focus{outline:none}",
    ));
    css.sort();
    assert_eq!(css, [rule::FOCUS_REMOVED, rule::HARDCODED_COLOR]);
}

/// Lint: generic-AI tells (default colours, emoji icons, filler, metrics, placeholder hosts,
/// gradient, left-border card)
#[test]
fn generic_ai_tells() {
    let html = r##"<!doctype html><html lang="en"><head><link rel="stylesheet" href="tokens.css"><style>
  .hero{background:linear-gradient(135deg,#7c3aed,#2563eb)} .tile{border-radius:12px;border-left:4px solid var(--color-accent)}
  </style></head><body><h2 data-dfw-id="a">🚀 Fast</h2><button data-dfw-id="b">Go</button><p>Lorem ipsum dolor</p>
  <p>Teams ship 10x faster</p><img data-dfw-id="c" alt="" src="https://images.unsplash.com/x.jpg"><span style="color:#6366f1">x</span></body></html>"##;
    let found = leveled(&lint_html(
        &Places::default(),
        &rel::screen(HTML_FILE),
        html,
    ));
    for rule in [
        "error:emoji-icon",
        "error:filler-copy",
        "warn:invented-metric",
        "warn:placeholder-image-host",
        "warn:ai-gradient",
        "warn:left-border-card",
        "warn:ai-default-color",
    ] {
        assert!(found.iter().any(|r| r == rule), "{rule} in {found:?}");
    }
    // Clean markup raises none of them.
    let clean = lint_html(
        &Places::default(),
        &rel::screen(HTML_FILE_B),
        r#"<html lang="en"><body><h2 data-dfw-id="a">Assets due for audit</h2><p>12 of 340 assets are overdue.</p></body></html>"#,
    );
    let tells = [
        "ai-",
        "emoji",
        "filler",
        "metric",
        "placeholder-image",
        "left-border",
    ];
    assert!(!rules(&clean)
        .iter()
        .any(|r| tells.iter().any(|t| r.contains(t))));
    assert!(has(
        &lint_css(
            &rel::design(OTHER_CSS_FILE),
            ".card{border-radius:8px;border-left:3px solid red}"
        ),
        "left-border-card"
    ));
    let tokens = json!({ "color": { "$type": COLOR_TYPE, "accent": { "$value": "#4F46E5" } } });
    assert!(has(
        &lint_tokens(TOKEN_FILE, &tokens, None),
        "ai-default-color"
    ));
}

/// Lint: state coverage for data surfaces and forms
#[test]
fn state_coverage_for_data_surfaces_and_forms() {
    /// The screen whose states the manifest declares.
    const LIST_SCREEN: &str = "list";
    let root = test_dir("lint-states");
    let manifest = |states: Value| {
        let text = json!({ "states": states, "screens": [{ "id": LIST_SCREEN, "variants": [{ "id": "a", "file": "screens/list/a.html" }] }] });
        write(&root, rel::MANIFEST, &text.to_string());
    };
    manifest(json!([]));
    let rel = &rel::screen(&screen_page(LIST_SCREEN));
    let found = state_coverage(&root, rel, "<body><table></table><form></form></body>").unwrap();
    assert_eq!(found.len(), 1);
    assert!(messages(&found)[0].contains("no loading/empty/error state"));
    manifest(json!([state::LOADING, state::EMPTY, state::ERROR]));
    let designed = r#"<body><table class="unless-empty"></table><p class="when-loading">Loading</p><p class="when-empty">No orders</p><p class="when-error">Could not load</p></body>"#;
    assert!(state_coverage(&root, rel, designed).unwrap().is_empty());
    assert!(state_coverage(
        &root,
        rel,
        r#"<body><p class="when-empty">x</p><p class="when-loading">x</p><p class="when-error">x</p></body>"#
    )
    .unwrap()
    .is_empty());
}

/// lint: a declared state that nothing in the screen (or its masters) changes is reported, and
/// the Studio is told which states a screen designs (its frames would repeat the default).
#[test]
fn declared_but_undesigned_states() {
    let root = test_dir("lint-states-undesigned");
    let text = json!({ "states": [state::LOADING, state::EMPTY, state::ERROR], "screens": [{ "id": "home", "variants": [{ "id": "a", "file": "screens/home/a.html" }] }] });
    write(&root, rel::MANIFEST, &text.to_string());
    let rel = &rel::screen(SCREEN_PAGE);
    // Inherited from the top of design.json and designed nowhere: one finding naming all three.
    let found = state_coverage(&root, rel, "<body><h1>Home</h1></body>").unwrap();
    assert_eq!(rules(&found), ["state-undesigned"]);
    let message = messages(&found)[0];
    assert!(message.contains("loading/empty/error"), "{message}");
    // A screen block, a data-state rule and a master the screen uses each count as designed.
    write(
        &root,
        &rel::master("order-list"),
        r#"<dfw-component name="order-list"><style>html[data-state="loading"] .ol { opacity: .5 }</style><template><ul class="ol"></ul></template></dfw-component>"#,
    );
    let html = r#"<body><p class="when-empty">No orders yet</p><style>[data-state='error'] main{display:none}</style><dfw-use c="order-list"></dfw-use></body>"#;
    let names: Vec<String> = [state::LOADING, state::EMPTY, state::ERROR]
        .map(String::from)
        .to_vec();
    assert_eq!(designed_states(&root, html, &names).unwrap(), names);
    assert!(state_coverage(&root, rel, html).unwrap().is_empty());
    // Only one of them: the other two are reported.
    let one = state_coverage(
        &root,
        rel,
        r#"<body><p class="when-empty-hint">x</p><p class="when-error">x</p></body>"#,
    )
    .unwrap();
    assert!(messages(&one)[0].contains("loading/empty"), "{one:?}");
}

/// Lint: interface-guideline and copy rules, near-duplicate colours, component state matrix
#[test]
fn guideline_and_copy_rules_near_duplicates_component_states() {
    let html = r##"<html lang="en"><head><style>input{font-size:13px} .menu{z-index:999}</style></head><body>
  <p data-dfw-id="a">Seamlessly manage everything.</p><p data-dfw-id="b">Oops! Something went wrong.</p><p data-dfw-id="c">Loading...</p>
  <a data-dfw-id="d" href="#x">click here</a></body></html>"##;
    let found = rules(&lint_html(
        &Places::default(),
        &rel::screen(OTHER_HTML_FILE),
        html,
    ));
    for rule in [
        rule::COPY_TELL,
        rule::VAGUE_ERROR,
        rule::ELLIPSIS_CHAR,
        rule::LINK_TEXT,
        "input-font-size",
        "z-index-raw",
    ] {
        assert!(found.iter().any(|r| r == rule), "{rule} in {found:?}");
    }
    let clean = lint_html(
        &Places::default(),
        &rel::screen(HTML_FILE_B),
        r##"<html lang="en"><head><style>input{font-size:16px} .menu{z-index:var(--z-menu)}</style></head><body><p data-dfw-id="a">Loading…</p><a data-dfw-id="d" href="#x">View invoice 1042</a></body></html>"##,
    );
    let guideline = [
        rule::COPY_TELL,
        rule::VAGUE_ERROR,
        "ellipsis",
        rule::LINK_TEXT,
        "input-font",
        "z-index",
    ];
    assert!(!rules(&clean)
        .iter()
        .any(|r| guideline.iter().any(|g| r.contains(g))));
    let tokens = json!({ "color": { "$type": COLOR_TYPE, "a": { "$value": "#f4f4f5" }, "b": { "$value": "#f4f4f6" }, "c": { "$value": "#2453c7" } } });
    let near = lint_tokens(TOKEN_FILE, &tokens, None);
    assert_eq!(lines_of(&near, "near-duplicate-color").len(), 1);
    let button = |css: &str| {
        lint_component_file(
            &Places::default(),
            &rel::component(HTML_FILE_B),
            &format!(
                r#"<dfw-component name="b"><style>{css}</style><template><button class="b">x</button></template></dfw-component>"#
            ),
        )
    };
    assert!(has(&button(".b{color:var(--c)}"), rule::COMPONENT_STATES));
    assert!(!has(
        &button(".b:hover{} .b:disabled{}"),
        rule::COMPONENT_STATES
    ));
    // A card that merely contains a link is not a control.
    let card = lint_component_file(
        &Places::default(),
        "c.html",
        r##"<dfw-component name="c"><style>.c{}</style><template><div class="c"><a href="#">x</a></div></template></dfw-component>"##,
    );
    assert!(!has(&card, rule::COMPONENT_STATES));
}

/// Kit: every reference master composes its examples without issues and lints clean
#[test]
fn kit_masters_lint_clean() {
    let root = project();
    system_init(&root, &InitOptions::default()).unwrap();
    use_kit(&root, None);
    let errors: Vec<Value> = lint_design(&root, None)
        .unwrap()
        .into_iter()
        .filter(|f| rel::under(rel::SYSTEM, f["file"].as_str().unwrap()) && f["level"] == "error")
        .collect();
    assert_eq!(errors, Vec::<Value>::new());
}

/// Lint: screens must compose the design system and keep visual styling out
#[test]
fn screens_compose_the_design_system_and_keep_visual_styling_out() {
    let root = project();
    system_init(&root, &InitOptions::default()).unwrap();
    use_kit(&root, Some(&["button"]));
    let lib = load_components(&root).unwrap();
    let bad = r##"<!doctype html><html lang="en"><head><dfw-head></dfw-head><style>.x { display: grid; color: red; gap: 8px } .y{font-size:14px}</style></head>
<body><main data-dfw-id="m"><button data-dfw-id="b">Raw</button><span style="background: #fff">x</span></main></body></html>"##;
    let found = rules(&lint_screen(&root, &rel::screen(COMPOSED_PAGE), bad, &lib).unwrap());
    assert_eq!(
        found.iter().filter(|r| *r == "screen-visual-style").count(),
        3
    );
    assert!(found.iter().any(|r| r == "use-component"));
    assert!(found.iter().any(|r| r == rule::NO_COMPONENTS));
    let good = r#"<!doctype html><html lang="en"><head><dfw-head></dfw-head><style>.x { display: grid; gap: var(--space-2) }</style></head><body><main data-dfw-id="m"><dfw-use c="button" id="m.ok">OK</dfw-use></main></body></html>"#;
    assert_eq!(
        lint_screen(&root, &rel::screen(COMPOSED_PAGE_B), good, &lib).unwrap(),
        Vec::<Value>::new()
    );
}

/// 1: an unclosed <dfw-use> is reported and does not swallow the page; comments are not expanded
#[test]
fn an_unclosed_instance_is_a_lint_finding() {
    let root = test_dir("lint-unclosed");
    write(
        &root,
        &rel::component(DIVIDER_MASTER),
        "<dfw-component name=\"divider\">\n<template>\n<hr class=\"divider\">\n</template>\n</dfw-component>\n",
    );
    let lib = load_components(&root).unwrap();
    let unclosed = "<body>\n<dfw-use c=\"divider\">\n<main data-dfw-id=\"main\"><h1>Title</h1></main>\n</body>";
    let found = lint_screen(&root, &rel::screen(INDEX_PAGE), unclosed, &lib).unwrap();
    assert_eq!(lines_of(&found, "component-unclosed"), [2]);
}

/// 6: a theme may alias tokens of the base file; unknown aliases are still errors
#[test]
fn a_theme_may_alias_tokens_of_the_base_file() {
    let root = test_dir("lint-theme");
    write(&root, rel::MANIFEST, r#"{"screens":[]}"#);
    let tokens = json!({ "color": { "$type": COLOR_TYPE, "palette": { "n900": { "$value": "#111111" }, "n50": { "$value": "#fafafa" } }, "ink": { "$value": "{color.palette.n900}" } } });
    write(&root, rel::TOKENS_JSON, &tokens.to_string());
    let theme = |alias: &str| {
        let text = json!({ "color": { "$type": COLOR_TYPE, "ink": { "$value": alias } } });
        write(
            &root,
            &rel::join(rel::THEMES, DARK_THEME),
            &text.to_string(),
        );
    };
    let alias_errors = || -> Vec<String> {
        lint_design(&root, None)
            .unwrap()
            .iter()
            .filter(|f| f["rule"] == "token-alias")
            .map(|f| f["file"].as_str().unwrap().to_string())
            .collect()
    };
    theme("{color.palette.n50}");
    assert_eq!(alias_errors(), Vec::<String>::new());
    theme("{color.palette.nope}");
    assert_eq!(alias_errors(), [rel::join(rel::THEMES, DARK_THEME)]);
}

/// Lint: a malformed design.json is a finding, not a crash
#[test]
fn a_malformed_manifest_is_a_finding() {
    let root = test_dir("lint-manifest-json");
    write(&root, rel::MANIFEST, "{\"screens\": [");
    write(
        &root,
        rel::TOKENS_JSON,
        r##"{"color":{"$type":"color","ink":{"$value":"#111111"}}}"##,
    );
    write(
        &root,
        &rel::screen(INDEX_PAGE),
        r#"<html lang="en"><head><dfw-head></dfw-head></head><body><main data-dfw-id="m">x</main></body></html>"#,
    );
    let found = lint_design(&root, None).unwrap();
    let broken: Vec<&Value> = found
        .iter()
        .filter(|f| f["rule"] == "manifest-json")
        .collect();
    assert_eq!(broken.len(), 1);
    assert!(broken[0]["message"]
        .as_str()
        .unwrap()
        .starts_with("Invalid JSON in "));
}

#[test]
fn findings_have_the_keys_of_the_node_objects_in_order() {
    /// The page of the manifest below, straight in `design/`.
    const FLAT_PAGE: &str = "s.html";
    let found = lint_html(&Places::default(), HTML_FILE, "<html><body></body></html>");
    assert_eq!(
        found[0].to_string(),
        r#"{"level":"warn","rule":"html-lang","file":"a.html","line":1,"message":"<html> has no lang attribute.","source":"dfw"}"#
    );
    let root = test_dir("lint-keys");
    write(
        &root,
        rel::MANIFEST,
        r#"{"screens":[{"id":"s","variants":[{"id":"a","file":"s.html"}]}]}"#,
    );
    let coverage = state_coverage(&root, &rel::design(FLAT_PAGE), "<form>").unwrap();
    let keys: Vec<&String> = coverage[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["level", "rule", "file", "line", "source", "message"]);
    assert!(messages(&coverage)[0].starts_with("Screen \"s\" has a form but no error state."));
}

#[test]
fn html_ids_lines_and_structure() {
    let html = "<html lang=\"en\">\n<head><dfw-head></dfw-head>\n<nav>before body is not counted</nav></head>\n<body>\n<p data-dfw-id=\"\">a</p>\n<p data-dfw-id=\"Bad Id\">b</p>\n<p data-dfw-id=\"ok.one\">c</p>\n<p data-dfw-id = \"ok.one\">d</p>\n<IMG src=x>\n<button style=\"x\" data-dfw-id=\"b\">e</button>\n<aside>f</aside>\n<!-- <img src=y> -->\n</body></html>";
    let found = lint_html(&Places::default(), HTML_FILE, html);
    assert_eq!(lines_of(&found, "dfw-id-empty"), [5]);
    assert_eq!(lines_of(&found, "dfw-id-format"), [6]);
    assert_eq!(lines_of(&found, "dfw-id-duplicate"), [8]);
    assert!(messages(&found).contains(&"Duplicate data-dfw-id \"ok.one\" (first on line 7)."));
    // A tag inside a comment is still a tag for these expressions.
    assert_eq!(lines_of(&found, rule::IMG_ALT), [9, 12]);
    assert_eq!(lines_of(&found, "inline-style"), [10]);
    assert_eq!(lines_of(&found, rule::DFW_ID_MISSING), [9]);
    assert!(messages(&found)
        .iter()
        .any(|m| m.starts_with("3 structural/interactive element(s)")));
    assert!(!has(&found, "html-lang"));
    assert!(!has(&found, rule::TOKENS_LINK));
    // Without <body> nothing is "before the body".
    let no_body = lint_html(&Places::default(), HTML_FILE, "<nav></nav>");
    assert_eq!(lines_of(&no_body, rule::DFW_ID_MISSING), [1]);
    assert!(has(&no_body, rule::TOKENS_LINK));
}

#[test]
fn style_colors_and_the_eighty_character_window() {
    let html = "<style>\n:root{--a:#fff; --b: rgb(0 0 0)}\n.x{color:#abc;\n background:oklch(50% 0 0)}\n.y{--local:1px solid #123456}\n</style>";
    let found = lint_html(&Places::default(), HTML_FILE, html);
    // "#abc" is excused: the definition before it ("--b: ...}") has no semicolon in between, so the
    // expression takes the colour for part of it (a known gap, kept: the findings are recorded).
    assert_eq!(lines_of(&found, rule::HARDCODED_COLOR), [4]);
    assert!(messages(&found)
        .contains(&"Hard-coded color \"oklch(\" in <style>; use a token (var(--...))."));
    // The definition is more than 80 UTF-16 units back: the colour is no longer excused.
    // A custom property defined `gap` before the colour, with a space on each side, or none.
    let spaced = |gap: String| format!("<style>.x{{--v: {gap} #fff}}</style>");
    let tight = |gap: String| format!("<style>.x{{--v:{gap}#fff}}</style>");
    let far = spaced("a".repeat(80));
    assert_eq!(
        lines_of(
            &lint_html(&Places::default(), HTML_FILE, &far),
            rule::HARDCODED_COLOR
        ),
        [1]
    );
    let near = spaced("a".repeat(70));
    assert!(!has(
        &lint_html(&Places::default(), HTML_FILE, &near),
        rule::HARDCODED_COLOR
    ));
    // 40 emoji are 80 units: the window starts after "--v:".
    let emoji = tight("🚀".repeat(40));
    assert_eq!(
        lines_of(
            &lint_html(&Places::default(), HTML_FILE, &emoji),
            rule::HARDCODED_COLOR
        ),
        [1]
    );
    let fewer = tight("🚀".repeat(38));
    assert!(!has(
        &lint_html(&Places::default(), HTML_FILE, &fewer),
        rule::HARDCODED_COLOR
    ));
}

#[test]
fn slop_rules_one_by_one() {
    let found = |html: &str| lint_html(&Places::default(), HTML_FILE, html);
    // Emoji: text blocks close on their own name, any case; an unclosed one is skipped.
    let html = "<body>\n<h1>Plain</h1>\n<LI>🚀 x</li>\n<button>never closed 🚀\n<label><b>🎉</b></label>\n<span class=\"x icon\">\n ⭐</span>\n<i class=\"icon\">ab</i></body>";
    let f = found(html);
    assert_eq!(lines_of(&f, "emoji-icon"), [3, 5, 6]);
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("Emoji in <LI> used")));
    // Filler, copy tells, vague errors, ellipses, link text, metrics, placeholder hosts.
    let f = found("<body><p>Lorem IPSUM</p><p title=\"seamless\">Unlock the power</p><p>Oops</p><p>a... b.... c…</p><a href=x> Read More </a><p>3.5× faster, 99.99% uptime</p><img alt src=//PLACEHOLD.co/1></body>");
    for (rule, count) in [
        (rule::FILLER_COPY, 1),
        (rule::COPY_TELL, 1),
        (rule::VAGUE_ERROR, 1),
        (rule::ELLIPSIS_CHAR, 1),
        (rule::LINK_TEXT, 1),
        ("invented-metric", 2),
        (rule::PLACEHOLDER_IMAGE_HOST, 1),
    ] {
        assert_eq!(lines_of(&f, rule).len(), count, "{rule}: {:?}", rules(&f));
    }
    // Text inside <style> and <script> is not copy; an attribute is not text.
    let f = found("<body><style>.a::after{content:'lorem ipsum'}</style><script>var s = 'click here... seamless';</script><p title=\"oops\">fine</p></body>");
    for rule in [
        rule::FILLER_COPY,
        rule::COPY_TELL,
        rule::VAGUE_ERROR,
        rule::ELLIPSIS_CHAR,
    ] {
        assert!(!has(&f, rule), "{rule}");
    }
    // Before <body> (or <template>) nothing is copy, but colours and hosts count everywhere.
    let f = found("<title>Lorem ipsum #6366F1 picsum.photos</title><body></body>");
    assert!(!has(&f, rule::FILLER_COPY));
    assert!(has(&f, rule::PLACEHOLDER_IMAGE_HOST));
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("#6366F1 is Tailwind indigo,")));
    // ASCII-only case folding: U+017F is not "s".
    assert!(!has(&found("<body>\u{17f}eamless</body>"), rule::COPY_TELL));
}

#[test]
fn css_rules_one_by_one() {
    let css = "/* #fff in a comment\n */\n.a{color:#fff;transition : all .2s}\n.b{--c:#000;border-left:2px solid var(--c);border-radius:4px}\nselect.x,\n.y{font-size:15.5px;z-index:-2}\n.z{z-index:1;font-size:12px}\n.g{background:LINEAR-GRADIENT(#3b82f6,#8b5cf6)}\n.h{background:linear-gradient(#ff0000,#00ff00)}\n.o{outline:0}";
    let f = lint_css(&rel::design(CSS_FILE), css);
    assert_eq!(lines_of(&f, rule::HARDCODED_COLOR), [3, 8, 8, 9, 9]);
    assert_eq!(lines_of(&f, "transition-all"), [3]);
    assert_eq!(lines_of(&f, "left-border-card"), [4]);
    // A rule is reported on the line its selector text starts (the end of the rule before it).
    assert_eq!(lines_of(&f, "input-font-size"), [4]);
    assert_eq!(lines_of(&f, "z-index-raw"), [4]);
    assert_eq!(lines_of(&f, "ai-gradient"), [8]);
    assert_eq!(lines_of(&f, rule::FOCUS_REMOVED), [10]);
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("Form field text is 15.5px")));
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("Raw z-index -2:")));
    assert_eq!(rules(&f).last().unwrap(), rule::FOCUS_REMOVED);
    assert!(lint_css(&rel::join(rel::TOKENS, file::TOKENS_CSS), ".a{color:#fff}").is_empty());
    let replaced = lint_css(
        "a.css",
        ".o{outline:none}.o:focus-visible{outline:1px solid}",
    );
    assert!(!has(&replaced, rule::FOCUS_REMOVED));
}

#[test]
fn component_rules_one_by_one() {
    let lint = |text: &str| {
        lint_component_file(&Places::default(), &rel::component(OTHER_HTML_FILE), text)
    };
    assert_eq!(
        rules(&lint("<p>nothing</p>")),
        ["component-missing", "component-template"]
    );
    let f = lint("<dfw-component name=\"Bad\">\n<style>\n.x{color:red;padding:var(--space-2) 12px;margin:2px;gap:1.5px;\n font-size:14px;border-radius:calc(4px + 1px)}\n.y{color:#fff;outline:none}\n</style>\n<template>\n <input class=\"x\">\n</template></dfw-component>");
    assert_eq!(lines_of(&f, "component-name"), [1]);
    assert_eq!(lines_of(&f, rule::HARDCODED_COLOR), [5]);
    assert_eq!(lines_of(&f, "raw-dimension"), [3, 4, 4]);
    assert!(messages(&f).contains(
        &"Raw length \"padding:var(--space-2) 12px\" in a component; use space/font/radius tokens."
    ));
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("Interactive component has no :focus-visible style.")));
    let states = |text: &str| {
        lint(text)
            .iter()
            .find(|x| x["rule"] == rule::COMPONENT_STATES)
            .map(|x| {
                let message = x["message"].as_str().unwrap();
                message.split(" style.").next().unwrap().to_string()
            })
    };
    let master = |css: &str, tpl: &str| {
        format!("<dfw-component name=\"x\"><style>{css}</style><template>{tpl}</template></dfw-component>")
    };
    let missing = |css: &str, tpl: &str| states(&master(css, tpl));
    let no = |what: &str| Some(format!("Interactive component has no {what}"));
    /// A hover state, the first a link or a role-button misses.
    const HOVER: &str = ":hover";
    /// A native select: the browser gives it its states.
    const SELECT: &str = "<select></select>";
    /// A button with no state styles of its own.
    const BUTTON: &str = "<button>y</button>";
    assert_eq!(missing("", "<A href=x>y</A>"), no(HOVER));
    assert_eq!(missing("", "<div role=\"tab\">y</div>"), no(HOVER));
    assert_eq!(missing("select{appearance: none}", SELECT), no("disabled"));
    assert_eq!(missing("", SELECT), None);
    assert_eq!(
        missing(".b{outline:0}", BUTTON),
        no(":hover / disabled / :focus-visible")
    );
    assert_eq!(
        missing(
            ".b:hover{}[aria-disabled]{} .b:focus-within{outline:0}",
            BUTTON
        ),
        None
    );
}

#[test]
fn token_rules_one_by_one() {
    let tree = json!({
        "$description": "skipped",
        "color": {
            "$type": COLOR_TYPE,
            "a.b": { "$value": "#111111" },
            "list": [{ "$value": "{color.nope} and {color.list.0}" }],
            "deep": { "$type": "", "x": { "$value": { "hex": "#111112", "more": ["{0}", { "y": "CONSTRUCTOR " }] } } }
        },
        "untyped": { "$value": 4 },
        "0": { "$value": "{untyped}", "$type": "number" }
    });
    let f = lint_tokens(TOKEN_FILE, &tree, None);
    assert_eq!(
        messages(&f),
        [
            "Token/group name \"a.b\" must not contain \"{\", \"}\" or \".\".",
            "Token \"untyped\" has no $type (own or inherited).",
            "Token \"color.list.0\" references unknown token \"{color.nope}\".",
            "Tokens \"color.a.b\" (#111111) and \"color.deep.x\" (#111112) are visually the same colour. Merge them or alias one to the other.",
            "Token \"color.deep.x\" is CONSTRUCTOR  (function Object() { [native code] }), a colour AI-generated UIs default to. Derive the palette from the brand (dfw palette build); keep it only if the brand requires it (dfw decide).",
        ]
    );
    assert_eq!(
        rules(&lint_tokens(TOKEN_FILE, &json!({}), None)),
        [rule::TOKEN_EMPTY]
    );
    assert_eq!(
        rules(&lint_tokens(TOKEN_FILE, &json!("text"), None)),
        [rule::TOKEN_EMPTY]
    );
    // A theme resolves aliases against its base.
    let theme = json!({ "c": { "$type": COLOR_TYPE, "$value": "{base.ink}" } });
    assert_eq!(
        rules(&lint_tokens(TOKEN_FILE, &theme, None)),
        ["token-alias"]
    );
    let base = json!({ "base": { "ink": { "$value": "#000000" } } });
    assert!(lint_tokens(TOKEN_FILE, &theme, Some(&base)).is_empty());
}

#[test]
fn manifest_rules_one_by_one() {
    /// The file a variant of the manifest below names; never written.
    const NOT_WRITTEN: &str = "none.html";
    let root = test_dir("lint-manifest");
    assert_eq!(
        rules(&lint_manifest(&root).unwrap()),
        [rule::MANIFEST_MISSING]
    );
    write(&root, rel::MANIFEST, "null");
    assert_eq!(
        rules(&lint_manifest(&root).unwrap()),
        [rule::MANIFEST_MISSING]
    );
    write(&root, rel::MANIFEST, "{}");
    assert_eq!(
        rules(&lint_manifest(&root).unwrap()),
        [rule::MANIFEST_SCREENS]
    );
    write(&root, &rel::screen(HTML_FILE), "x");
    let manifest = json!({
        "screens": [
            { "id": "a", "blueprint": { "goal": "g", "layout": "l", "aboveFold": [], "data": "d" }, "variants": [{ "id": "v", "file": "screens/a.html" }, { "id": "w" }, { "id": "x", "file": "screens/none.html" }] },
            { "id": "a", "variants": [] },
            { "id": "_draft" },
            { "blueprint": "text", "variants": [{ "id": "v", "file": "/screens/a.html" }] }
        ],
        "pages": [{ "id": "p", "screens": ["a", "ghost", 7] }]
    });
    write(&root, rel::MANIFEST, &manifest.to_string());
    let f = lint_manifest(&root).unwrap();
    assert_eq!(
        messages(&f),
        [
            "Screen \"a\" blueprint is missing \"aboveFold\".",
            "Screen \"a\" blueprint is missing \"feedback\".",
            "Screen \"a\" has no blueprint (goal, layout, aboveFold, data, feedback). Agree it with the user before building: it is cheaper to fix a blueprint than a screen.",
            "Screen \"undefined\" blueprint is missing \"goal\".",
            "Screen \"undefined\" blueprint is missing \"layout\".",
            "Screen \"undefined\" blueprint is missing \"aboveFold\".",
            "Screen \"undefined\" blueprint is missing \"data\".",
            "Screen \"undefined\" blueprint is missing \"feedback\".",
            "Page \"p\" lists unknown screen \"ghost\".",
            "Page \"p\" lists unknown screen \"7\".",
            "Variant \"a/w\" has no file.",
            &format!(
                "Variant \"a/x\" points to missing file {}.",
                rel::screen(NOT_WRITTEN)
            ),
            "Duplicate screen id \"a\".",
            "Screen \"a\" has no variants.",
            "Screen \"_draft\" has no variants.",
            "A screen has no id.",
        ]
    );
    assert!(f
        .iter()
        .all(|x| x["file"] == rel::MANIFEST && x["line"] == 1));
}

#[test]
fn screen_rules_one_by_one() {
    let root = test_dir("lint-screen");
    let master = |name: &str, attrs: &str, tpl: &str| {
        write(
            &root,
            &rel::master(name),
            &format!("<dfw-component name=\"{name}\"{attrs}>\n<template>\n{tpl}\n</template>\n</dfw-component>\n"),
        );
    };
    master(
        "button",
        " variants=\"primary ghost\" replaces=\"button\"",
        "<button class=\"b\"><dfw-slot></dfw-slot></button>",
    );
    master(
        "tabs",
        " accepts=\"button\"",
        "<div class=\"tabs\"><dfw-slot></dfw-slot></div>",
    );
    master(
        "page",
        "",
        "<div class=\"page\"><dfw-slot></dfw-slot></div>",
    );
    master(
        "app-shell",
        "",
        "<div class=\"shell\"><dfw-slot></dfw-slot></div>",
    );
    let lib = load_components(&root).unwrap();
    let lint = |rel: &str, text: &str| lint_screen(&root, rel, text, &lib).unwrap();
    let text = "<html><head><button>in head</button><style>\n/* color: red */\n.x{display:grid;\n  BORDER-color: red; border-top-color:red}\n</style></head>\n<body>\n<button>raw</button>\n<dfw-use c=\"tabs\"> <button>accepted</button></dfw-use><dfw-use c=\"tabs\"><button>first child</button></dfw-use>\n<BUTTON>raw too</BUTTON>\n<p STYLE=\"color:red\" style=\"Color: red; --color: x; margin:0;FILL:x\">x</p>\n<dfw-use c=\"button\" variant=\"primary\">1</dfw-use><dfw-use c=\"button\" variant=\"primary\">2</dfw-use><dfw-use c=\"button\" variant=\"primary\">3</dfw-use>\n</body></html>";
    let f = lint(&rel::screen(COMPOSED_PAGE), text);
    // "BORDER-color" is not a property name for the expression; the next one is reported from the
    // white space before it.
    assert_eq!(lines_of(&f, "screen-visual-style"), [4, 10, 10]);
    assert!(messages(&f)
        .contains(&"Inline \"fill\" in a screen; visual styling belongs to the design system."));
    assert_eq!(lines_of(&f, "use-component"), [7]);
    // Two raw buttons, and the one that directly follows the opening tag of an instance that
    // accepts buttons: "inside" is compared strictly (a known gap, kept: the findings are
    // recorded).
    assert!(messages(&f)
        .iter()
        .any(|m| m
            .starts_with("3 raw <button> element(s); the design system has component \"button\"")));
    assert!(messages(&f)
        .iter()
        .any(|m| m.starts_with("3 primary-variant instances")));
    assert!(has(&f, "page-layout"));
    assert!(has(&f, rule::APP_SHELL));
    assert!(!has(&f, rule::NO_COMPONENTS));
    // Shared screens (a path segment that starts with "_") need no page or shell.
    let shared = lint(
        &rel::screen(&screen_page("_shared")),
        "<body><dfw-use c=\"button\">x</dfw-use></body>",
    );
    assert_eq!(rules(&shared), Vec::<String>::new());
    let empty = lint(
        &rel::screen(COMPOSED_PAGE_B),
        "<html>\n<body></body></html>",
    );
    assert_eq!(lines_of(&empty, rule::NO_COMPONENTS), [2]);
    // Compose issues come first, with their line.
    let unknown = lint(
        &rel::screen(COMPOSED_PAGE_C),
        "<body>\n<dfw-use c=\"nope\">x</dfw-use></body>",
    );
    assert_eq!(unknown[0]["line"], 2);
    assert_eq!(unknown[0]["level"], "error");
    // Without masters only the compose issues and the state coverage remain.
    let bare = test_dir("lint-screen-bare");
    let none = load_components(&bare).unwrap();
    let found = lint_screen(&bare, &rel::screen(COMPOSED_PAGE), text, &none).unwrap();
    assert_eq!(rules(&found), ["component-unknown"; 5]);
}

#[test]
fn design_targets_and_file_kinds() {
    /// A JSON file of `design/` that is not a tokens file.
    const NOTES_JSON: &str = "notes.json";
    /// A page body with one finding of each kind a page gets: no tokens link, no alt, no id.
    const BARE_IMG: &str = "<img>";
    /// A stylesheet with one hard-coded colour.
    const WHITE_CSS: &str = ".a{color:#fff}";
    /// A page of an approved snapshot: never linted.
    const APPROVED_PAGE: &str = "v1/a.html";
    let root = test_dir("lint-design");
    write(&root, rel::MANIFEST, r#"{"screens":[]}"#);
    write(&root, &rel::approved(APPROVED_PAGE), BARE_IMG);
    write(&root, rel::HEAD, BARE_IMG);
    write(&root, rel::COMPONENTS_CSS, WHITE_CSS);
    write(&root, &rel::join(rel::SYSTEM, file::BASE_CSS), WHITE_CSS);
    write(&root, rel::TOKENS_JSON, "{ nope");
    write(&root, &rel::join(rel::TOKENS, file::TOKENS_CSS), WHITE_CSS);
    write(&root, &rel::design(BRAND_TOKENS), "{}");
    write(&root, &rel::design(NOTES_JSON), "{ not linted");
    write(&root, &rel::screen(INDEX_PAGE), BARE_IMG);
    write(&root, &rel::design(DESIGN_PAGE_B), BARE_IMG);
    let files = |found: &[Value]| -> Vec<String> {
        found
            .iter()
            .map(|f| {
                format!(
                    "{} {}",
                    f["file"].as_str().unwrap(),
                    f["rule"].as_str().unwrap()
                )
            })
            .collect()
    };
    let at = |file: &str, rule: &str| format!("{file} {rule}");
    let screen = rel::screen(INDEX_PAGE);
    let page = rel::design(DESIGN_PAGE_B);
    let base_css = rel::join(rel::SYSTEM, file::BASE_CSS);
    let all = files(&lint_design(&root, None).unwrap());
    assert_eq!(
        all,
        [
            at(rel::MANIFEST, rule::MANIFEST_SCREENS),
            at(&rel::design(BRAND_TOKENS), rule::TOKEN_EMPTY),
            at(&page, rule::TOKENS_LINK),
            at(&page, rule::IMG_ALT),
            at(&page, rule::DFW_ID_MISSING),
            at(&screen, rule::TOKENS_LINK),
            at(&screen, rule::IMG_ALT),
            at(&screen, rule::DFW_ID_MISSING),
            at(&base_css, rule::HARDCODED_COLOR),
            at(rel::TOKENS_JSON, "token-json"),
        ]
    );
    // A directory target lints every file under it; a missing file is skipped; the manifest is
    // linted only when it is a target.
    let targets = |list: &[&str]| -> Vec<String> {
        let list: Vec<String> = list.iter().map(|s| s.to_string()).collect();
        files(&lint_design(&root, Some(&list)).unwrap())
    };
    assert_eq!(
        targets(&[rel::SCREENS, &rel::design(MISSING_HTML_FILE)]),
        [
            at(&screen, rule::TOKENS_LINK),
            at(&screen, rule::IMG_ALT),
            at(&screen, rule::DFW_ID_MISSING),
        ]
    );
    assert_eq!(
        targets(&[&rel::approved(APPROVED_PAGE)]),
        Vec::<String>::new()
    );
    assert_eq!(
        targets(&[&format!("./{}", rel::MANIFEST)]),
        [at(rel::MANIFEST, rule::MANIFEST_SCREENS)]
    );
    let abs = root.join(&base_css);
    assert_eq!(
        targets(&[abs.to_str().unwrap()]),
        [at(&base_css, rule::HARDCODED_COLOR)]
    );
    assert!(is_token_file(&rel::join(rel::THEMES, DARK_THEME)));
    assert!(is_token_file("x.tokens.json"));
    assert!(!is_token_file(&rel::design(file::TOKENS_JSON)));
    assert!(!is_token_file(&rel::join(rel::TOKENS, CSS_FILE)));
}

/// The lint ends with an error (exit code 1): a manifest of the wrong shape never passes a gate.
#[test]
fn a_manifest_of_the_wrong_shape_is_an_error_where_node_dies() {
    /// A data surface: it needs the loading, empty and error states.
    const TABLE: &str = "<table></table>";
    let root = test_dir("lint-manifest-shapes");
    write(&root, &rel::screen(HTML_FILE), TABLE);
    let variant = json!({ "id": "a", "file": "screens/a.html" });
    let check = |manifest: Value| {
        write(&root, rel::MANIFEST, &manifest.to_string());
        let coverage = state_coverage(&root, &rel::screen(HTML_FILE), TABLE);
        (lint_manifest(&root).is_ok(), coverage.is_ok())
    };
    // A manifest that is not an object: the lint stops (`errors.md` E7), so a gate never passes on
    // it.
    for not_object in [json!(5), json!("text"), json!([1])] {
        assert!(!check(not_object.clone()).0, "{not_object}");
    }
    // Wrong types that could be read past: the lint stops on a path the gates read
    // (`Manifest::shape_checked`); the state check of one screen still reads past them.
    for wrong in [
        json!({ "screens": 0, "pages": "ab", "states": 0 }),
        json!({ "screens": [5, "x", { "id": "a", "variants": 0 }] }),
        json!({ "screens": [{ "id": "a", "variants": [{ "file": "" }, { "file": 0 }] }] }),
        json!({ "screens": [{ "id": "a", "states": { "length": 0 }, "variants": [variant] }] }),
    ] {
        assert_eq!(check(wrong.clone()), (false, true), "{wrong}");
    }
    // The pages are shown, not gated: odd shapes are read as far as they go.
    let fine = json!({ "screens": [{ "id": "a" }], "pages": [{ "screens": "ab" }, "x", 5, []] });
    assert_eq!(check(fine.clone()), (true, true), "{fine}");
    // (lint_manifest, state_coverage): which of the two ends with an error.
    for (broken, ok) in [
        (json!({ "screens": {} }), (false, false)),
        (json!({ "screens": "ab" }), (false, false)),
        (json!({ "screens": [null] }), (false, false)),
        (json!({ "screens": [{ "variants": "x" }] }), (false, false)),
        (
            json!({ "screens": [{ "variants": [null] }] }),
            (false, false),
        ),
        (
            json!({ "screens": [{ "variants": [{ "file": 5 }] }] }),
            (false, true),
        ),
        // `find` and `some` stop at the first match: what follows it is not read.
        (
            json!({ "screens": [{ "id": "a", "states": [state::LOADING, state::EMPTY, state::ERROR], "variants": [variant, null] }, null] }),
            (false, true),
        ),
        (json!({ "screens": [], "pages": {} }), (false, true)),
        (json!({ "screens": [], "pages": [null] }), (false, true)),
        (
            json!({ "screens": [], "pages": [{ "screens": {} }] }),
            (false, true),
        ),
        (
            json!({ "screens": [{ "id": "a", "states": state::LOADING, "variants": [variant] }] }),
            (false, false),
        ),
        (
            json!({ "screens": [{ "id": "a", "states": { "length": 2 }, "variants": [variant] }] }),
            (false, false),
        ),
        (
            json!({ "screens": [{ "id": "a", "variants": [variant] }], "states": { "a": 1 } }),
            (false, false),
        ),
    ] {
        assert_eq!(check(broken.clone()), ok, "{broken}");
    }
    write(&root, rel::MANIFEST, r#"{"screens":[],"pages":7}"#);
    let err = lint_manifest(&root).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(
        err.message(),
        format!(
            "Malformed {0}: \"pages\" must be a list. Correct it in {0} and run the command again.",
            rel::MANIFEST
        )
    );
    // Of a text, each character is a screen id.
    write(
        &root,
        rel::MANIFEST,
        r#"{"screens":[{"id":"a","variants":[]}],"pages":[{"id":"p","screens":"ab"}]}"#,
    );
    let found = lint_manifest(&root).unwrap();
    assert!(messages(&found).contains(&"Page \"p\" lists unknown screen \"b\"."));
    assert!(!messages(&found).contains(&"Page \"p\" lists unknown screen \"a\"."));
}

/// A master that uses a master that does not exist is reported on the master's own file, with
/// what to do next; one whose name is a prop is left to the screens.
#[test]
fn a_master_that_uses_an_unknown_master_is_a_must_finding() {
    /// A master that nests one that does not exist.
    const CHIP: &str = "<dfw-component name=\"chip\" props=\"inner=badge\">\n<template><div><!-- <dfw-use c=\"old\"></dfw-use> -->\n<dfw-use c=\"badge-nope\"></dfw-use><dfw-use c=\"{{inner}}\"></dfw-use></div></template>\n</dfw-component>";
    /// The name it writes.
    const UNKNOWN: &str = "badge-nope";
    let root = test_dir("lint-unknown-master");
    let card = rel::join(rel::COMPONENTS, CHIP_MASTER);
    write(&root, &card, CHIP);
    let found: Vec<Value> = lint_design(&root, Some(std::slice::from_ref(&card)))
        .unwrap()
        .into_iter()
        .filter(|f| f["rule"] == COMPONENT_UNKNOWN)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0]["level"], Level::Error.as_str());
    assert_eq!(found[0]["file"], card.as_str());
    assert_eq!(found[0]["line"], 3);
    let message = found[0]["message"].as_str().unwrap();
    assert_eq!(
        message,
        unknown_component_message(&Places::default(), Some(UNKNOWN))
    );
    assert!(message.contains(rel::COMPONENTS) && message.contains("Fix the name"));
}

/// Ideas of the direction phase style themselves; one that was set aside is not linted, unless it
/// is named.
#[test]
fn ideas_of_the_direction_phase_may_style_themselves() {
    const IDEA: &str = "sketch";
    const ASIDE: &str = "dropped";
    const OLD: &str = "older";
    let root = test_dir("lint-idea-files");
    let write = |rel: &str, text: &str| write(&root, rel, text);
    write(
        &rel::component(BUTTON_MASTER),
        "<dfw-component name=\"button\"><template><button><slot></slot></button></template></dfw-component>",
    );
    let file = |id: &str| format!("screens/_directions/{id}.html");
    let html = "<html lang=\"en\"><head><style>.x{ color: #ff00aa }</style></head><body><p>x</p></body></html>";
    let ids = [IDEA, ASIDE, OLD];
    for id in ids {
        write(&rel::design(&file(id)), html);
    }
    write(
        rel::MANIFEST,
        &json!({ "schema": 1, "screens": [{ "id": "_directions", "variants": [
            { "id": IDEA, "file": file(IDEA), "idea": {} },
            { "id": ASIDE, "file": file(ASIDE), "idea": { "status": "set-aside" } },
            { "id": OLD, "file": file(OLD) }] }] })
        .to_string(),
    );
    let found = lint_design(&root, None).unwrap();
    let rules = |id: &str| -> Vec<&str> {
        let of = rel::design(&file(id));
        let here = found.iter().filter(|f| f["file"] == of.as_str());
        here.filter_map(|f| f["rule"].as_str()).collect()
    };
    assert!(rules(IDEA).contains(&rule::HARDCODED_COLOR));
    assert!(!rules(IDEA).contains(&rule::VISUAL_STYLE));
    assert!(!rules(IDEA).contains(&rule::NO_COMPONENTS));
    assert!(rules(OLD).contains(&rule::VISUAL_STYLE));
    assert!(rules(ASIDE).is_empty());
    let named = [rel::design(&file(ASIDE))];
    assert!(!lint_design(&root, Some(&named)).unwrap().is_empty());
}

/// A size by the browser window in a component is a SHOULD with its line and the way out; a page
/// shell, a master shown in frames and a variant declared as a whole screen may have one.
#[test]
fn a_component_sized_by_the_window_is_named() {
    let found = |attrs: &str| {
        let master = format!("<dfw-component name=\"room\" {attrs}>\n<style>\n.room {{ width: 100%; }}\n.room--page {{ width: 100vw; margin-inline: calc(50% - 50vw); }}\n.room h1 {{ font-size: clamp(2rem, 5vw, 4rem); }}\n</style>\n<template><div class=\"room\"></div></template></dfw-component>");
        let all = lint_component_file(
            &Places::default(),
            &rel::component(OTHER_HTML_FILE),
            &master,
        );
        let ours = all
            .into_iter()
            .filter(|f| f["rule"] == rule::COMPONENT_WINDOW_SIZE);
        ours.collect::<Vec<_>>()
    };
    let one = found("");
    assert_eq!(lines_of(&one, rule::COMPONENT_WINDOW_SIZE), [4]);
    assert_eq!(one[0]["level"], Level::Warn.as_str());
    let message = one[0]["message"].as_str().unwrap();
    assert!(
        message.starts_with("\"width: 100vw; margin-inline: calc(50% - 50vw)\" in .room--page ")
    );
    assert!(
        message.contains("<dfw-component fullscreen>"),
        "no variants to name"
    );
    for screen in ["fullscreen=\"page\"", "fullscreen", "preview=\"frame\""] {
        assert!(found(screen).is_empty(), "{screen}");
    }
    assert_eq!(found("fullscreen=\"other\"").len(), 1);
    let some = found("variants=\"card page\"")[0].to_string();
    assert!(some.contains("fullscreen=\\\"<variant>\\\""), "{some}");
}

/// What plays on a screen gets hints, never a MUST.
#[test]
fn a_screen_that_plays_gets_hints() {
    let root = project();
    let lib = load_components(&root).unwrap();
    let media = root.join(rel::DESIGN).join(file::ASSETS).join("media");
    fs::create_dir_all(&media).unwrap();
    fs::write(media.join("old.mov"), "x").unwrap();
    fs::write(media.join("poster.png"), "x").unwrap();
    for (name, len) in [
        ("big.mp4", 10_000_001),
        ("full.mp4", 10_000_000),
        ("long.mp3", 5_000_001),
    ] {
        let file = fs::File::create(media.join(name)).unwrap();
        file.set_len(len).unwrap();
    }
    let mut gif = b"GIF89a NETSCAPE2.0".to_vec();
    gif.resize(1_000_001, 0);
    fs::write(media.join("wave.gif"), &gif).unwrap();
    let named = [
        rule::FILE_MISSING,
        rule::MEDIA_SIZE,
        rule::MEDIA_FORMAT,
        rule::AUTOPLAY_SOUND,
        rule::FILM_POSTER,
    ];
    let lint = |body: &str| {
        let body = body.replace("@", "../../assets/media/");
        let text = format!("<body>\n{body}</body>");
        let mut found = lint_screen(&root, &rel::screen(COMPOSED_PAGE), &text, &lib).unwrap();
        found.retain(|f| named.contains(&f["rule"].as_str().unwrap()));
        assert!(
            found.iter().all(|f| f["level"] == "warn" && f["line"] == 2),
            "{found:?}"
        );
        rules(&found)
    };
    let film = |more: &str| format!("<video poster=\"@poster.png\" {more}></video>");
    for (body, want) in [
        (film("src=\"@full.mp4\""), vec![]),
        (film("src=\"@big.mp4\""), vec![rule::MEDIA_SIZE]),
        (film("src=\"@old.mov\""), vec![rule::MEDIA_FORMAT]),
        (film("src=\"@gone.mp4\""), vec![rule::FILE_MISSING]),
        (film("autoplay"), vec![rule::AUTOPLAY_SOUND]),
        (film("autoplay muted"), vec![]),
        ("<video muted></video>".into(), vec![rule::FILM_POSTER]),
        (
            "<audio controls src=\"@long.mp3\"></audio>".into(),
            vec![rule::MEDIA_SIZE],
        ),
        (
            "<img alt=\"\" src=\"@wave.gif\">".into(),
            vec![rule::MEDIA_SIZE],
        ),
        (
            "<img alt=\"\" src=\"@gone.png\">".into(),
            vec![rule::FILE_MISSING],
        ),
        (
            "<b data-sound=\"@gone.mp3\">x</b>".into(),
            vec![rule::FILE_MISSING],
        ),
        (
            "<script>new Audio('@gone.mp3')</script>".into(),
            vec![rule::FILE_MISSING],
        ),
        ("<script>load(base + 'gone.mp3')</script>".into(), vec![]),
        ("<i data-file=\"meeting.mp4\">x</i>".into(), vec![]),
        (
            "<template><video src=\"{{url}}@gone.mp4\"></video><img alt=\"\" src=\"@gone.png\"><template></template><script>new Audio('@gone.mp3')</script></template>".into(),
            vec![],
        ),
        (
            "<base href=\"@\"><img alt=\"\" src=\"poster.png\"><img alt=\"\" src=\"gone.png\">".into(),
            vec![rule::FILE_MISSING],
        ),
        (
            "<audio src=\"https://example.com/a.mp3\"></audio>".into(),
            vec![],
        ),
        (
            "<img alt=\"\" src=\"data:image/gif;base64,R0\">".into(),
            vec![],
        ),
    ] {
        assert_eq!(lint(&body), want, "{body}");
    }
}
