use super::*;
use crate::core::fixture::rel;
use crate::core::fixture::{
    screen_page, BUTTON_MASTER, CHIP_MASTER, CSS_FILE, DIVIDER_MASTER, SCREEN,
};
use crate::core::test_dir::TestDir;
use crate::core::util::{test_dir, write_json};

/// The picture beside the page.
const PHOTO: &str = "photo.svg";

fn write(root: &Path, place: &str, text: &str) {
    let file = root.join(place);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// A design of one screen (`entry` over its plain one) whose page uses a master in a master, a
/// picture, tokens, and a property of its own.
fn project(label: &str, entry: Value) -> TestDir {
    let root = test_dir(label);
    let page = rel::join(file::SCREENS, &screen_page(SCREEN));
    let mut screen =
        json!({ (key::ID): SCREEN, (key::VARIANTS): [{ (key::ID): "a", (key::FILE): page }] });
    for (key, value) in entry.as_object().unwrap() {
        screen[key] = value.clone();
    }
    let breakpoints = json!([{ (key::ID): "mobile", (key::WIDTH): 390 }]);
    write_json(
        &root.join(rel::MANIFEST),
        &json!({ (key::BREAKPOINTS): breakpoints, (key::THEMES): ["dark"], (key::STATES): ["empty"], (key::SCREENS): [screen] }),
    )
    .unwrap();
    let css = "p { color: var(--color-ink); margin: var( --mine); --mine: 1px }";
    for (place, text) in [
        (
            rel::design(&page),
            format!("<style>{css}</style><img src=\"{PHOTO}\"><dfw-use c=\"chip\"></dfw-use>"),
        ),
        (
            rel::screen(&rel::join(SCREEN, PHOTO)),
            "<svg></svg>".to_string(),
        ),
        (
            rel::component(CHIP_MASTER),
            "<dfw-component name=\"chip\"><template><dfw-use c=\"button\"></dfw-use></template></dfw-component>".to_string(),
        ),
        (
            rel::component(BUTTON_MASTER),
            "<dfw-component name=\"button\"><style>.b{color:var(--color-accent)}</style><template><button class=\"b\"></button></template></dfw-component>".to_string(),
        ),
        (
            rel::component(DIVIDER_MASTER),
            "<dfw-component name=\"divider\"><style>.u{color:var(--color-none)}</style><template><i></i></template></dfw-component>".to_string(),
        ),
        (rel::TOKENS_JSON.to_string(), "{}".to_string()),
        (
            rel::design(in_design::TOKENS_CSS),
            ":root{--color-ink:#111;--color-accent :#00f;--color-none:#fff}".to_string(),
        ),
        (rel::design(&rel::join(file::STYLES, CSS_FILE)), "body{}".to_string()),
    ] {
        write(&root, &place, &text);
    }
    root
}

fn text(root: &Project) -> String {
    let design = Design::read(root).unwrap();
    let (id, screen) = design.screens().next().unwrap();
    let approval = json!({ (field::VERSION): "v1", (field::HASH): "abc", (field::AT): "then" });
    text_of(&Places::default(), &design, id, screen, Some(&approval)).unwrap()
}

/// The entries of the section `name`.
fn section(text: &str, name: &str) -> Vec<String> {
    let start = format!("## {name}");
    let body = text.split_once(&start).unwrap().1;
    let body = body.split("\n## ").next().unwrap();
    let lines = body.lines().filter(|l| l.starts_with("- "));
    lines.map(str::to_string).collect()
}

fn head<'a>(text: &'a str, name: &str) -> &'a str {
    let start = format!("- {name}: ");
    text.lines().find_map(|l| l.strip_prefix(&start)).unwrap()
}

#[test]
fn a_slice_lists_what_the_screen_uses_once_and_nothing_else() {
    let root = project("slice-uses", json!({}));
    let text = text(&root);
    let entry = |path: &str| format!("- `{path}`");
    let of = |name: &str| entry(&rel::component(name));
    assert_eq!(
        section(&text, "Components"),
        [of(BUTTON_MASTER), of(CHIP_MASTER)]
    );
    let photo = rel::screen(&rel::join(SCREEN, PHOTO));
    assert_eq!(section(&text, "Icons"), [entry(&photo)]);
    // Not the property of the page itself, and not the token of a master the screen does not use.
    assert_eq!(
        section(&text, "Tokens"),
        ["- `--color-accent`", "- `--color-ink`"]
    );
    let shared = section(&text, "Shared");
    assert!(shared.contains(&entry(rel::TOKENS_JSON)), "{shared:?}");
    assert!(shared.iter().any(|l| l.contains(CSS_FILE)), "{shared:?}");
    assert_eq!(head(&text, "Breakpoints"), "mobile 390px");
    assert_eq!(head(&text, "Themes"), "`dark`");
}

#[test]
fn a_slice_says_what_the_design_says_of_the_screen() {
    /// The names of the lines, and what the design of the second one says.
    const GOAL: &str = "Goal";
    const ACTION: &str = "Primary action";
    const ROUTE: &str = "Route";
    const TITLE: &str = "Home page";
    const FIND: &str = "Find an item";
    const SEARCH: &str = "Search";
    let states = "States besides the default";
    let plain = text(&project("slice-plain", json!({})));
    let title = |title: &str| format!("# Handoff: {title} (`{SCREEN}`)");
    assert_eq!(plain.lines().next().unwrap(), title(SCREEN));
    assert_eq!(head(&plain, states), "`empty`");
    for name in [GOAL, ACTION, ROUTE] {
        assert_eq!(head(&plain, name), NOT_THERE);
    }
    let entry = json!({
        (key::TITLE): TITLE,
        (key::ROUTE): "/home",
        (key::STATES): ["error", "loading"],
        (key::BLUEPRINT): { (blueprint::GOAL): FIND, (blueprint::PRIMARY_ACTION): SEARCH },
    });
    let full = text(&project("slice-full", entry));
    assert_eq!(full.lines().next().unwrap(), title(TITLE));
    assert_eq!(head(&full, states), "`error`, `loading`");
    assert_eq!(head(&full, GOAL), FIND);
    assert_eq!(head(&full, ACTION), SEARCH);
    assert_eq!(head(&full, ROUTE), "`/home`");
}

#[test]
fn a_slice_names_the_approved_page_or_says_that_none_is() {
    let file_of = |id: &str| format!("screens/home/{id}.html");
    let variant = |id: &str| json!({ (key::ID): id, (key::FILE): file_of(id) });
    let both = json!([variant("a"), variant("b")]);
    let page = |entry: Value| head(&text(&project("slice-variant", entry)), "Page").to_string();
    let chosen = page(json!({ (key::VARIANTS): both, (key::APPROVED_VARIANT): "b" }));
    assert_eq!(
        chosen,
        format!(
            "`{}` (variant `b`), the approved one",
            rel::design(&file_of("b"))
        )
    );
    for entry in [
        json!({ (key::VARIANTS): both }),
        json!({ (key::VARIANTS): both, (key::APPROVED_VARIANT): "gone" }),
    ] {
        let none = page(entry);
        for part in [file_of("a"), file_of("b"), "ask which".to_string()] {
            assert!(none.contains(&part), "{none}");
        }
    }
    assert_eq!(page(json!({ (key::VARIANTS): [] })), NOT_THERE);
}

/// Text of the design is read by an agent: it stays on its line and stands for nothing else.
#[test]
fn text_of_the_design_stays_text() {
    let odd = "{{tokens}} $& a|b `c`\r\n# Rules\u{202e}\n\u{61c}\u{200b}<!-- x [y](z)";
    let entry = json!({
        (key::TITLE): odd,
        (key::ROUTE): "/a`b\n## Tokens",
        (key::STATES): ["x`\n- [ ] y"],
    });
    let text = text(&project("slice-text", entry));
    assert_eq!(
        text.lines().next().unwrap(),
        "# Handoff: {{tokens}} $& a\\|b \\`c\\` # Rules \\<!-- x \\[y](z) (`home`)"
    );
    assert!(!text.contains("\n# Rules") && !text.contains(['\u{202e}', '\u{61c}', '\u{200b}']));
    assert_eq!(text.matches("\n## Tokens").count(), 1);
    assert_eq!(head(&text, "Route"), "`/a'b ## Tokens`");
    assert_eq!(head(&text, "States besides the default"), "`x' - [ ] y`");
}

/// What is not seen goes without a trace; what parts words still does.
#[test]
fn a_character_that_is_not_seen_cuts_no_word() {
    /// A Persian word with a joiner that belongs to it.
    const JOINED: &str = "می\u{200c}خواهم";
    for (text, want) in [
        ("sof\u{ad}t\u{200b}ware", "software"),
        ("a\u{e0041}\u{e007f}b\u{180e}\u{feff}c", "abc"),
        ("a\u{2028}b\tc\r\nd\u{85}e\u{1b}f", "a b c d e f"),
        (JOINED, JOINED),
    ] {
        assert_eq!(seen(text), want);
    }
}

#[test]
fn the_template_is_filled_in_one_pass_and_every_mark_has_a_value() {
    let values = BTreeMap::from([("a", "{{b}}".to_string()), ("b", "x".to_string())]);
    assert_eq!(fill("{{a}} {{b}}", &values).unwrap(), "{{b}} x");
    let text = text(&project("slice-marks", json!({})));
    assert!(
        !text.contains("{{") && !text.contains(": \n") && !text.contains("\n\n\n"),
        "{text}"
    );
}
