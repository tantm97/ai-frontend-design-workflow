//! The shape of `design/design.json`, in one place: the name of every key, and borrowed views
//! (`Manifest`, `Screen`, `Variant`) whose accessors read it. Readers use
//! these instead of `value.get("screens")`, so a key is spelled once.
//!
//! Two ways to read a value of the wrong type (the golden suite `checks` holds them):
//! - [`Manifest::shape_checked`] and the `…_checked` accessors report it (`dfw lint`, so
//!   `dfw check` and the gates): a value the gates read that has the wrong type, `null` included,
//!   is a [`DfwError`] that names `design/design.json` and the path (`screens.0.id`);
//! - the plain accessors skip it (the Studio, Penpot, caches): a half-written file never breaks
//!   a canvas.

use std::path::PathBuf;

use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, Places};

/// An object with a truthy `length` counts as a filled list where only the length is asked for.
const JS_LENGTH: &str = "length";

/// `design/design.json` keys.
pub mod key {
    /// The product name.
    pub const PRODUCT: &str = "product";
    pub const BREAKPOINTS: &str = "breakpoints";
    pub const STATES: &str = "states";
    pub const PAGES: &str = "pages";
    pub const FLOWS: &str = "flows";
    pub const SCREENS: &str = "screens";
    pub const VARIANTS: &str = "variants";
    pub const SECTIONS: &str = "sections";
    pub const NOTES: &str = "notes";
    pub const ID: &str = "id";
    /// The title of a page.
    pub const TITLE: &str = "title";
    pub const DESCRIPTION: &str = "description";
    /// The label of a variant.
    pub const LABEL: &str = "label";
    pub const FILE: &str = "file";
    pub const BLUEPRINT: &str = "blueprint";
    /// What the product is: `product` (app screens, the default) or `marketing`.
    pub const SURFACE: &str = "surface";
    /// The token themes the Studio offers (`dark`, the option themes `opt-<name>`).
    pub const THEMES: &str = "themes";
    /// A screen left out of the canvas.
    pub const ARCHIVED: &str = "archived";
    /// The canvas page a screen names for itself.
    pub const PAGE: &str = "page";
    /// The app of the product a page belongs to: a free text, for `--app`.
    pub const APP: &str = "app";
    /// `true` on a screen the user reaches from outside the design (a deep link, a
    /// notification): no other screen has to link to it.
    pub const ENTRY: &str = "entry";
    /// The language of the screens' content (BCP 47).
    pub const LANG: &str = "lang";
    /// The screen a flow (or a link between screens) starts from.
    pub const FROM: &str = "from";
    /// The screen a flow (or a link between screens) goes to.
    pub const TO: &str = "to";
    /// The id of the variant a screen's approval chose.
    pub const APPROVED_VARIANT: &str = "approvedVariant";
    /// A variant the agent recommends.
    pub const RECOMMENDED: &str = "recommended";
    /// What makes a variant an idea: one answer to "how does this screen work?" ([`super::idea`]).
    pub const IDEA: &str = "idea";
    /// The app route a screen becomes.
    pub const ROUTE: &str = "route";
    /// Added by the Studio's manifest API: the states a variant designs.
    pub const DESIGNED_STATES: &str = "designedStates";
    /// Added by the Studio's manifest API: the canvas pages.
    pub const STUDIO_PAGES: &str = "studioPages";
    /// Only in what the Studio serves: the design folder, when it is not `design`.
    pub const DESIGN_FOLDER: &str = "designFolder";
    /// Added by the Studio's manifest API: `true` when there is no `design.json` and the
    /// screens were read from `design/screens/**`.
    pub const INFERRED: &str = "inferred";
    /// The width of a breakpoint, in CSS pixels.
    pub const WIDTH: &str = "width";
    /// The height of a breakpoint, in CSS pixels.
    pub const HEIGHT: &str = "height";
}

/// The keys of a screen's [`key::BLUEPRINT`]: the plan of the screen before it is drawn.
pub mod blueprint {
    /// The layout pattern.
    pub const LAYOUT: &str = "layout";
    /// What the user comes to the screen to do.
    pub const GOAL: &str = "goal";
    pub const PRIMARY_ACTION: &str = "primaryAction";
    /// What must show without scrolling.
    pub const ABOVE_FOLD: &str = "aboveFold";
    /// The regions of the screen: `{ priority, name, content }`.
    pub const REGIONS: &str = "regions";
    pub const PRIORITY: &str = "priority";
    pub const NAME: &str = "name";
    pub const CONTENT: &str = "content";
    /// The shapes of [`REGIONS`] and [`ABOVE_FOLD`], as `dfw lint` shows them.
    pub const REGIONS_EXAMPLE: &str =
        r#"[{"name": "results", "content": "matching items, 24 per page", "priority": 1}]"#;
    pub const ABOVE_FOLD_EXAMPLE: &str = r#"["search box", "first row of results"]"#;
    /// How the screen looks with no, typical and the most data: `{ empty, typical, max }`.
    pub const DATA: &str = "data";
    /// How the screen answers the user's actions.
    pub const FEEDBACK: &str = "feedback";
}

/// The keys and values of a variant's [`key::IDEA`]; its name is the variant's label.
pub mod idea {
    /// How far it goes from what people know: one of [`KINDS`].
    pub const KIND: &str = "kind";
    /// The idea in one sentence.
    pub const SENTENCE: &str = "sentence";
    /// What makes it unlike the other ideas and other products.
    pub const SPECIAL: &str = "special";
    /// What it asks for: effort to build, learning, screen size.
    pub const COST: &str = "cost";
    /// The people and uses it suits.
    pub const FITS: &str = "fits";
    /// The texts every idea has.
    pub const TEXTS: [&str; 4] = [SENTENCE, SPECIAL, COST, FITS];
    /// Close to what people know, another way to the same goal, or bold.
    pub const KINDS: [&str; 3] = ["familiar", "different", "bold"];
    /// Missing while nothing is decided, else one of [`STATUSES`].
    pub const STATUS: &str = "status";
    /// The user chose it.
    pub const CHOSEN: &str = "chosen";
    /// The user did not choose it: it stays to be seen, and no check and no approval counts it.
    pub const SET_ASIDE: &str = "set-aside";
    pub const STATUSES: [&str; 2] = [CHOSEN, SET_ASIDE];
}

/// A `design.json` value of the wrong type, as `dfw lint` reports it.
pub fn malformed(places: &Places, what: &str) -> DfwError {
    super::malformed(&places.design(in_design::MANIFEST), what)
}

/// `value || []` before an array method, the skipping way: the items of a list, nothing for
/// anything else.
pub fn items(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Array(items)) => items,
        _ => &[],
    }
}

/// A list, the reporting way: nothing for a missing or falsy value, and an error for any other
/// value.
pub fn items_checked<'a>(
    places: &Places,
    value: Option<&'a Value>,
    what: &str,
) -> Result<&'a [Value], DfwError> {
    match value {
        Some(Value::Array(items)) => Ok(items),
        Some(other) if js::truthy(Some(other)) => {
            Err(malformed(places, &format!("{what} must be a list")))
        }
        _ => Ok(&[]),
    }
}

/// An item that must have properties: `null` is an error.
pub fn not_null<'a>(places: &Places, value: &'a Value, what: &str) -> Result<&'a Value, DfwError> {
    if value.is_null() {
        return Err(malformed(places, &format!("{what} must not be null")));
    }
    Ok(value)
}

/// The JSON type a value of the manifest must have.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    List,
    Object,
    Text,
    Number,
}

impl Kind {
    fn holds(self, value: &Value) -> bool {
        match self {
            Kind::List => value.is_array(),
            Kind::Object => value.is_object(),
            Kind::Text => value.is_string(),
            Kind::Number => value.is_number(),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::List => "a list",
            Kind::Object => "an object",
            Kind::Text => "text",
            Kind::Number => "a number",
        }
    }
}

/// `at` joined with a key or an index: the dotted path a message names (`screens.0.id`).
fn path_of(at: &str, key: &str) -> String {
    if at.is_empty() {
        key.to_string()
    } else {
        format!("{at}.{key}")
    }
}

/// `value` is of `kind`, or a text naming `path`.
fn expect(value: &Value, kind: Kind, path: &str) -> Result<(), String> {
    if kind.holds(value) {
        return Ok(());
    }
    Err(format!("\"{path}\" must be {}", kind.name()))
}

/// The value of `key` in `object` is of `kind` when it is there (`null` is a value of the wrong
/// type, not a missing one).
fn field<'v>(
    object: &'v Value,
    key: &str,
    kind: Kind,
    at: &str,
) -> Result<Option<&'v Value>, String> {
    match object.get(key) {
        None => Ok(None),
        Some(value) => {
            expect(value, kind, &path_of(at, key))?;
            Ok(Some(value))
        }
    }
}

/// The list at `key` of `object` when it is there, each item of `item` kind.
fn list_of<'v>(object: &'v Value, key: &str, item: Kind, at: &str) -> Result<&'v [Value], String> {
    let Some(list) = field(object, key, Kind::List, at)?.and_then(Value::as_array) else {
        return Ok(&[]);
    };
    let at = path_of(at, key);
    for (i, value) in list.iter().enumerate() {
        expect(value, item, &path_of(&at, &i.to_string()))?;
    }
    Ok(list)
}

/// The whole file.
#[derive(Debug, Clone, Copy)]
pub struct Manifest<'a>(pub &'a Value);

impl<'a> Manifest<'a> {
    /// The values the lint and the gate checks read have their type: the screens, their ids,
    /// states and variants (with their ids and files), the states and the breakpoints (with
    /// their ids and sizes). A missing value is left to the lint's findings; a value of the
    /// wrong type (`null` included) is an error that names its path (`errors.md` E7).
    pub fn shape_checked(self, places: &Places) -> Result<(), DfwError> {
        self.shape().map_err(|what| malformed(places, &what))
    }

    /// What [`Self::shape_checked`] finds.
    fn shape(self) -> Result<(), String> {
        let m = self.0;
        list_of(m, key::STATES, Kind::Text, "")?;
        for (i, bp) in list_of(m, key::BREAKPOINTS, Kind::Object, "")?
            .iter()
            .enumerate()
        {
            let at = path_of(key::BREAKPOINTS, &i.to_string());
            field(bp, key::ID, Kind::Text, &at)?;
            field(bp, key::WIDTH, Kind::Number, &at)?;
            field(bp, key::HEIGHT, Kind::Number, &at)?;
        }
        for (i, screen) in list_of(m, key::SCREENS, Kind::Object, "")?
            .iter()
            .enumerate()
        {
            let at = path_of(key::SCREENS, &i.to_string());
            field(screen, key::ID, Kind::Text, &at)?;
            list_of(screen, key::STATES, Kind::Text, &at)?;
            for (j, variant) in list_of(screen, key::VARIANTS, Kind::Object, &at)?
                .iter()
                .enumerate()
            {
                let at = path_of(&path_of(&at, key::VARIANTS), &j.to_string());
                field(variant, key::ID, Kind::Text, &at)?;
                field(variant, key::FILE, Kind::Text, &at)?;
                if let Some(idea) = field(variant, key::IDEA, Kind::Object, &at)? {
                    let at = path_of(&at, key::IDEA);
                    for text in idea::TEXTS.iter().chain([&idea::KIND, &idea::STATUS]) {
                        field(idea, text, Kind::Text, &at)?;
                    }
                }
            }
        }
        Ok(())
    }
    /// The screens (skipping a value of the wrong type).
    pub fn screens(self) -> impl Iterator<Item = Screen<'a>> {
        items(self.0.get(key::SCREENS)).iter().map(Screen)
    }
    /// The files, relative to `design/`, that only ideas set aside use: a check of the whole design
    /// leaves them out.
    pub fn set_aside_files(self) -> Vec<&'a str> {
        let counted: Vec<&str> = self
            .screens()
            .flat_map(Screen::counted_variants)
            .filter_map(Variant::file)
            .collect();
        self.screens()
            .flat_map(Screen::variants)
            .filter(|v| v.is_set_aside())
            .filter_map(Variant::file)
            .filter(|file| !counted.contains(file))
            .collect()
    }
    /// The files of ideas on explorations. They show how something would work before there is a
    /// design system, so they may style themselves: masters are built for the chosen idea only.
    pub fn sketch_files(self) -> Vec<&'a str> {
        self.screens()
            .filter(|s| s.is_private())
            .flat_map(Screen::variants)
            .filter(|v| v.idea().is_some())
            .filter_map(Variant::file)
            .collect()
    }
    /// `(m?.screens || []).find((s) => (s.variants || []).some((v) => v.file === file))`: the
    /// screen that owns a file. Like `find` and `some`, it stops at the first match, so only what
    /// comes before it has to be well-formed (the reporting way).
    pub fn screen_of_file_checked(
        self,
        places: &Places,
        file: &str,
    ) -> Result<Option<Screen<'a>>, DfwError> {
        for screen in items_checked(places, self.0.get(key::SCREENS), "\"screens\"")? {
            let screen = Screen(not_null(places, screen, "a screen")?);
            for variant in items_checked(
                places,
                screen.0.get(key::VARIANTS),
                "\"variants\" of a screen",
            )? {
                if not_null(places, variant, "a variant")?
                    .get(key::FILE)
                    .and_then(Value::as_str)
                    == Some(file)
                {
                    return Ok(Some(screen));
                }
            }
        }
        Ok(None)
    }
}

/// One screen.
#[derive(Debug, Clone, Copy)]
pub struct Screen<'a>(pub &'a Value);

impl<'a> Screen<'a> {
    pub fn value(self) -> &'a Value {
        self.0
    }
    /// `String(s.id)`, for messages and the private check.
    pub fn id_text(self) -> String {
        js::to_string(self.0.get(key::ID))
    }
    /// Screens the workflow keeps out of the checks (direction explorations).
    pub fn is_private(self) -> bool {
        self.id_text().starts_with('_')
    }
    /// An exploration or an archived screen: nobody builds it, so it has no status and no handoff.
    pub fn is_left_out(self) -> bool {
        self.is_private() || js::truthy(self.0.get(key::ARCHIVED))
    }
    pub fn variants(self) -> impl Iterator<Item = Variant<'a>> {
        items(self.0.get(key::VARIANTS)).iter().map(Variant)
    }
    /// The variants that count in the checks and the approval: all but the ideas that were set
    /// aside.
    pub fn counted_variants(self) -> impl Iterator<Item = Variant<'a>> {
        self.variants().filter(|v| !v.is_set_aside())
    }
    /// `sc.states?.length ? sc.states : m.states || []` (the reporting way): its own non-empty
    /// list, else the manifest's.
    pub fn declared_states_checked(
        self,
        places: &Places,
        m: Manifest<'a>,
    ) -> Result<&'a [Value], DfwError> {
        match self.0.get(key::STATES) {
            Some(Value::Array(own)) if !own.is_empty() => return Ok(own),
            Some(Value::String(text)) if !text.is_empty() => {
                return Err(malformed(places, "\"states\" of a screen must be a list"));
            }
            Some(Value::Object(map)) if js::truthy(map.get(JS_LENGTH)) => {
                return Err(malformed(places, "\"states\" of a screen must be a list"));
            }
            _ => {}
        }
        items_checked(places, m.0.get(key::STATES), "\"states\"")
    }
}

/// One variant of a screen.
#[derive(Debug, Clone, Copy)]
pub struct Variant<'a>(pub &'a Value);

impl<'a> Variant<'a> {
    pub fn value(self) -> &'a Value {
        self.0
    }
    /// The design file, relative to `design/` (user input: resolve it inside before reading). An
    /// empty name is returned as is.
    pub fn file(self) -> Option<&'a str> {
        self.0.get(key::FILE).and_then(Value::as_str)
    }
    /// What makes it an idea, when it is one.
    pub fn idea(self) -> Option<&'a Value> {
        self.0.get(key::IDEA).filter(|idea| idea.is_object())
    }
    /// Whether it is an idea with this status.
    pub fn has_status(self, status: &str) -> bool {
        self.idea()
            .and_then(|idea| idea.get(idea::STATUS))
            .and_then(Value::as_str)
            == Some(status)
    }
    /// An idea the user did not choose.
    pub fn is_set_aside(self) -> bool {
        self.has_status(idea::SET_ASIDE)
    }
}

/// The longest id that becomes a file name.
const MAX_FILE_NAME: usize = 100;

/// The path a screen's own file has below a folder of dfw, without an extension: `orders/list` for
/// the screen `orders/list`. An id is free text, so it is a path only when each part between `/` is
/// a plain name on every system: letters and digits of ASCII, `-`, `_` and `.`, no `.` at either
/// end, and no device of Windows. Ids that differ only in letter case still share one file on macOS
/// and Windows: a caller with several ids looks for that.
pub fn file_name_of(places: &Places, id: &str) -> Result<PathBuf, DfwError> {
    let good = id.len() <= MAX_FILE_NAME && id.split('/').all(is_plain_name);
    if good {
        return Ok(id.split('/').collect());
    }
    Err(DfwError::new(format!(
        "The id {:?} cannot be the name of a file. Give it a plain one in {} (letters, digits, \"-\", \"_\", \".\"; at most {MAX_FILE_NAME} characters).",
        id.chars().take(MAX_FILE_NAME).collect::<String>(),
        places.design(in_design::MANIFEST)
    )))
}

fn is_plain_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    // Windows takes `con.png` for the device, too.
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let numbered = |device: &str| {
        let number = stem.strip_prefix(device).unwrap_or_default();
        matches!(number.as_bytes(), [b'0'..=b'9'])
    };
    let device =
        ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || numbered("com") || numbered("lpt");
    !name.is_empty()
        && name.chars().all(plain)
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !device
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::{screen_page, HTML_FILE, HTML_FILE_B, SCREEN};
    use crate::core::paths::file;
    use serde_json::json;

    /// A state the manifest declares for every screen, and the cart's only one.
    const EMPTY: &str = "empty";
    /// A second state of every screen.
    const ERROR: &str = "error";
    /// A screen with its own states.
    const CART: &str = "cart";
    /// A screen kept out of the checks: a direction exploration.
    const EXPLORATION: &str = "_dir";

    /// The first page of the screen `id`, as the manifest names it (relative to `design/`).
    fn page_file(id: &str) -> String {
        rel::join(file::SCREENS, &screen_page(id))
    }

    #[test]
    fn views_read_a_typical_manifest() {
        let (home_file, cart_file) = (page_file(SCREEN), page_file(CART));
        let v = json!({
            "states": [EMPTY, ERROR],
            "screens": [
                { "id": SCREEN, "variants": [{ "file": home_file }, { "file": "" }] },
                { "id": CART, "states": [EMPTY], "variants": [{ "file": cart_file }] },
                { "id": EXPLORATION, "variants": [] }
            ]
        });
        let m = Manifest(&v);
        let ids: Vec<_> = m.screens().map(Screen::id_text).collect();
        assert_eq!(ids, [SCREEN, CART, EXPLORATION]);
        let home = m.screens().next().unwrap();
        let files: Vec<_> = home.variants().filter_map(Variant::file).collect();
        assert_eq!(files, [home_file.as_str(), ""]);
        assert_eq!(
            home.declared_states_checked(&Places::default(), m).unwrap(),
            &[json!(EMPTY), json!(ERROR)],
            "inherited"
        );
        let cart = m
            .screen_of_file_checked(&Places::default(), &cart_file)
            .unwrap()
            .unwrap();
        assert_eq!(
            cart.declared_states_checked(&Places::default(), m).unwrap(),
            &[json!(EMPTY)],
            "its own"
        );
        assert!(m
            .screen_of_file_checked(&Places::default(), "nope.html")
            .unwrap()
            .is_none());
        assert!(m.screens().nth(2).unwrap().is_private());
    }

    #[test]
    fn the_two_ways_to_read_a_wrong_shape() {
        let v = json!({ "screens": "home" });
        let m = Manifest(&v);
        assert_eq!(m.screens().count(), 0, "skipped");
        let err = m
            .screen_of_file_checked(&Places::default(), HTML_FILE)
            .unwrap_err();
        assert!(err.message().contains("\"screens\" must be a list"));
        let v = json!({ "screens": [null] });
        let err = Manifest(&v)
            .screen_of_file_checked(&Places::default(), HTML_FILE)
            .unwrap_err();
        assert!(err.message().contains("a screen must not be null"));
        let v = json!({ "screens": [{ "id": "x", "states": "empty", "variants": [null] }] });
        let m = Manifest(&v);
        let s = m.screens().next().unwrap();
        assert!(s.declared_states_checked(&Places::default(), m).is_err());
        assert!(m
            .screen_of_file_checked(&Places::default(), HTML_FILE)
            .is_err());
        // A falsy value is an empty list both ways.
        let v = json!({ "screens": false });
        assert!(Manifest(&v)
            .screen_of_file_checked(&Places::default(), HTML_FILE)
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_wrong_type_on_a_path_the_gates_read_is_an_error_naming_it() {
        let good = json!({
            "states": [EMPTY],
            "breakpoints": [{ "id": "desktop", "width": 1440, "height": 900 }],
            "screens": [{ "id": SCREEN, "states": [ERROR],
                "variants": [{ "id": "a", "file": page_file(SCREEN) }] }]
        });
        Manifest(&good).shape_checked(&Places::default()).unwrap();
        // Missing values are the lint's findings, not a shape error.
        Manifest(&json!({}))
            .shape_checked(&Places::default())
            .unwrap();
        Manifest(&json!({ "screens": [{ "variants": [{}] }], "breakpoints": [{}] }))
            .shape_checked(&Places::default())
            .unwrap();
        let paths = [
            "screens",
            "screens.0",
            "screens.0.id",
            "screens.0.states",
            "screens.0.states.0",
            "screens.0.variants",
            "screens.0.variants.0",
            "screens.0.variants.0.id",
            "screens.0.variants.0.file",
            "states",
            "states.0",
            "breakpoints",
            "breakpoints.0",
            "breakpoints.0.id",
            "breakpoints.0.width",
            "breakpoints.0.height",
        ];
        let all = [
            Value::Null,
            json!(false),
            json!(7),
            json!("x"),
            json!([]),
            json!({}),
        ];
        for path in paths {
            let pointer = format!("/{}", path.replace('.', "/"));
            let kind = std::mem::discriminant(good.pointer(&pointer).unwrap());
            for wrong in all.iter().filter(|w| std::mem::discriminant(*w) != kind) {
                let mut v = good.clone();
                *v.pointer_mut(&pointer).unwrap() = wrong.clone();
                let err = Manifest(&v).shape_checked(&Places::default()).unwrap_err();
                let message = err.message();
                assert!(
                    message.contains(&format!("\"{path}\" must be ")),
                    "{path} = {wrong}: {message}"
                );
                assert!(message.contains(rel::MANIFEST), "{message}");
            }
        }
        // A later item is named by its index.
        let v = json!({ "screens": [{ "id": SCREEN }, { "id": 2 }] });
        let err = Manifest(&v).shape_checked(&Places::default()).unwrap_err();
        assert!(err.message().contains("\"screens.1.id\" must be text"));
    }

    #[test]
    fn an_idea_set_aside_stays_in_the_list_and_does_not_count() {
        const SHARED: &str = "shared.html";
        const OPEN: &str = "open.html";
        let of = |id: &str, file: &str, status: Option<&str>| {
            let mut idea = json!({ "sentence": "s" });
            if let Some(status) = status {
                idea[idea::STATUS] = status.into();
            }
            json!({ "id": id, "file": file, "idea": idea })
        };
        let v = json!({ "screens": [{ "id": EXPLORATION, "variants": [
            of("a", HTML_FILE, Some(idea::CHOSEN)),
            of("b", HTML_FILE_B, Some(idea::SET_ASIDE)),
            of("c", SHARED, Some(idea::SET_ASIDE)),
            { "id": "old", "file": SHARED },
            of("d", OPEN, None),
        ] }] });
        let m = Manifest(&v);
        m.shape_checked(&Places::default()).unwrap();
        let screen = m.screens().next().unwrap();
        assert_eq!(screen.variants().count(), 5);
        let counted: Vec<_> = screen
            .counted_variants()
            .filter_map(Variant::file)
            .collect();
        assert_eq!(counted, [HTML_FILE, SHARED, OPEN]);
        assert_eq!(
            m.set_aside_files(),
            [HTML_FILE_B],
            "a file another variant uses counts"
        );
        for (value, path) in [
            (json!("x"), "screens.0.variants.0.idea"),
            (json!({ "status": 1 }), "screens.0.variants.0.idea.status"),
            (json!({ "cost": null }), "screens.0.variants.0.idea.cost"),
        ] {
            let wrong = json!({ "screens": [{ "variants": [{ "idea": value }] }] });
            let err = Manifest(&wrong)
                .shape_checked(&Places::default())
                .unwrap_err();
            assert!(err.message().contains(&format!("\"{path}\" must be ")));
        }
    }

    #[test]
    fn an_id_is_a_file_name_only_when_every_system_takes_it() {
        for id in [
            CART,
            "orders/list",
            "a.b_c-1",
            "_dir",
            "company",
            "com",
            "com10",
            "v3",
        ] {
            let file = file_name_of(&Places::default(), id).unwrap();
            assert_eq!(file, id.split('/').collect::<PathBuf>(), "{id}");
        }
        let long = "a".repeat(MAX_FILE_NAME);
        assert!(file_name_of(&Places::default(), &long).is_ok());
        let longer = format!("{long}a");
        for id in [
            "", "/", "/a", "a/", "a//b", "..", "../x", "a/../b", ".x", "x.", "a b", "a\\b", "c:x",
            "é", "a\nb", "con", "CON", "nul.png", "a/aux", "Com1", "lpt9.x", &longer,
        ] {
            let err = file_name_of(&Places::default(), id).unwrap_err();
            assert!(err.message().contains(rel::MANIFEST), "{id}");
        }
    }
}
