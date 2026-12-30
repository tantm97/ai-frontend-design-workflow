//! Curated style guides (list, search, show, apply, match).
//!
//! A guide (`kits/styles/*.json`) is applied as DTCG tokens on top of a kit preset: a named
//! palette with usage rules, semantic roles as aliases, fonts, display scale, shape, tinted
//! elevation, density and signature motifs. Guides are read as JSON values so a project's own
//! guide file may carry less than the kit's.
// Over 800 lines with its tests: one style guide from its answers to tokens and page, whose parts
// share the tables above.

use std::fs;
use std::path::Path;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::assets::{self, Folder};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{doc, in_design, project_paths, resolve, Project};
use crate::core::state::refuse_locked_design;
use crate::core::util::{write_atomic_inside, write_json_inside};
use crate::design::color::{hex_to_oklch, is_hex6, visually_same};
use crate::design::tokens::{extension, key as dtcg_key, option};
use crate::design::written::Written;

/// `STYLES_DIR`: the guides shipped with dfw, a folder of the embedded kits.
const STYLES_DIR: &str = "styles";

/// The keys of a style guide (`kits/styles/*.json`, a project's own guide file), of its
/// records and of a search hit.
pub mod key {
    pub const ID: &str = "id";
    pub const NAME: &str = "name";
    /// One sentence on the idea of the style.
    pub const CONCEPT: &str = "concept";
    pub const TAGS: &str = "tags";
    /// The kinds of product the style fits.
    pub const FITS: &str = "fits";
    /// The status colours (`ok`, `warn`, ...), by name.
    pub const STATUS: &str = "status";
    /// The text colour on status fills.
    pub const ON_FILL: &str = "onFill";
    /// The font set (`display`, `body`, `mono`, `note`, `displayWeights`), Vietnamese-capable.
    pub const FONTS: &str = "fonts";
    /// The English-only font set, when the guide has one.
    pub const FONTS_LATIN: &str = "fontsLatin";
    /// The named colours, each `{ hex, usage }`.
    pub const PALETTE: &str = "palette";
    /// The semantic colour roles: a palette name or a hex colour.
    pub const ROLES: &str = "roles";
    /// The display face (in a font set) or the display sizes (in [`TYPE`]).
    pub const DISPLAY: &str = "display";
    /// The weights of the display face that are loaded, `500;600`.
    pub const DISPLAY_WEIGHTS: &str = "displayWeights";
    /// The body face of a font set.
    pub const BODY: &str = "body";
    /// A remark on the font set.
    pub const NOTE: &str = "note";
    /// `compact`, `large` or the default control heights.
    pub const DENSITY: &str = "density";
    /// The kit preset the guide is based on.
    pub const BASE: &str = "base";
    /// The colour of a palette entry.
    pub const HEX: &str = "hex";
    /// What a palette entry is for.
    pub const USAGE: &str = "usage";
    /// The type scale: `base`, `ratio`, `displayRatio`, `ui`, `display`, `eyebrow`.
    pub const TYPE: &str = "type";
    /// The eyebrow labels, inside [`TYPE`].
    pub const EYEBROW: &str = "eyebrow";
    /// The corner radii, by name.
    pub const RADIUS: &str = "radius";
    /// The colour the shadows are tinted with.
    pub const SHADOW_TINT: &str = "shadowTint";
    /// The style has a hard offset shadow.
    pub const HARD_SHADOW: &str = "hardShadow";
    /// The signature motifs, each `{ name, use, css }`.
    pub const MOTIFS: &str = "motifs";
    /// What a motif is for.
    pub const USE: &str = "use";
    /// The palette seeds.
    pub const SEEDS: &str = "seeds";
    /// The contrast pairs the guide was checked with.
    pub const CONTRASTS: &str = "contrasts";
    /// The reasons for the style's choices, one line each.
    pub const RATIONALE: &str = "rationale";
    /// The personality of the style, 1 to 5 per axis of [`AXES`](super::AXES).
    pub const AXES: &str = "axes";
    /// The style is dark first.
    pub const DARK: &str = "dark";
    /// The layout and grid note.
    pub const LAYOUT: &str = "layout";
    /// How well a search hit matches the query.
    pub const SCORE: &str = "score";
    /// How well a match hit fits the brief, 0 to 100.
    pub const FIT: &str = "fit";
    /// The brief's keywords among the guide's tags (a match hit).
    pub const MATCHES: &str = "matches";
    /// The axes far from the brief (a match hit).
    pub const MISMATCHES: &str = "mismatches";
    /// The constraints the guide misses (a match hit).
    pub const NOTES: &str = "notes";
}

/// The keys of a brief that [`match_styles`] ranks the guides against.
pub mod brief {
    /// The wanted personality, 1 to 5 per axis of [`AXES`](super::AXES).
    pub const PERSONALITY: &str = "personality";
    /// The weight of each axis (1 when missing).
    pub const WEIGHTS: &str = "weights";
    /// `{ dark }`: what the product must have.
    pub const CONSTRAINTS: &str = "constraints";
    /// Inside [`CONSTRAINTS`]: the product must be dark (or light) first.
    pub const DARK: &str = "dark";
    /// Words matched against the guides' tags.
    pub const KEYWORDS: &str = "keywords";
}

/// The token groups and token names a guide writes into the token tree.
pub mod group {
    pub const COLOR: &str = "color";
    /// The named colours, under [`COLOR`].
    pub const PALETTE: &str = "palette";
    /// The status colours, under [`COLOR`].
    pub const STATUS: &str = "status";
    /// Text on status fills, under [`COLOR`].
    pub const ON_FILL: &str = "on-fill";
    /// Text on the warn fill, under [`COLOR`].
    pub const ON_WARN: &str = "on-warn";
    /// The font group: stacks, sizes, weights.
    pub const FONT: &str = "font";
    /// The font stacks, under [`FONT`].
    pub const FAMILY: &str = "family";
    /// The eyebrow label tokens, under `font`.
    pub const EYEBROW: &str = "eyebrow";
    pub const RADIUS: &str = "radius";
    /// The spacing scale.
    pub const SPACE: &str = "space";
    /// The fully rounded radius.
    pub const PILL: &str = "pill";
    pub const SHADOW: &str = "shadow";
    pub const SM: &str = "sm";
    pub const MD: &str = "md";
    pub const LG: &str = "lg";
    /// The display face or the display step of a font group.
    pub const DISPLAY: &str = "display";
    pub const BODY: &str = "body";
    pub const MONO: &str = "mono";
    pub const SIZE: &str = "size";
    pub const WEIGHT: &str = "weight";
    pub const TRACKING: &str = "tracking";
    /// The text-transform of eyebrows.
    pub const CASE: &str = "case";
}

/// The motif master a guide brings, in `design/system/components/`.
pub const MOTIF_FILE: &str = "motif.html";

/// The messages of style guides, named once (as `studio::http::message`).
pub mod message {
    /// A guide file given by path does not exist.
    pub fn guide_file_not_found(id: &str) -> String {
        format!("Style guide file not found: {id}")
    }

    /// No guide of the library has this id.
    pub fn unknown_guide(id: &str) -> String {
        format!("Unknown style guide \"{id}\". List them: dfw style list")
    }

    /// A guide file whose own id and file name are both unfit for a theme name.
    pub fn guide_id_not_plain(file: &str) -> String {
        format!(
            "Give the guide in {file} an \"id\" of lower-case letters, digits and dashes (e.g. \"my-brand\")."
        )
    }

    /// A kit preset lacks a token group the guide writes into (a bug of the kit).
    pub fn no_group(path: &str) -> String {
        format!("The preset tokens have no \"{path}\" group.")
    }

    /// The `base` a guide names is not a kit preset.
    pub fn unknown_base_preset(base: &str) -> String {
        format!(
            "The style guide's base preset \"{base}\" does not exist. Presets: dfw system presets"
        )
    }
}

fn text(v: Option<&Value>) -> String {
    js::to_string(v)
}

fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn strings(v: Option<&Value>) -> Vec<String> {
    list(v).iter().map(|x| text(Some(x))).collect()
}

fn entries(v: Option<&Value>) -> Vec<(&String, &Value)> {
    v.and_then(Value::as_object)
        .map(js::entries)
        .unwrap_or_default()
}

/// Every guide of the library, in file-name order.
pub fn list_styles() -> Result<Vec<Value>, DfwError> {
    let mut guides = Vec::new();
    for f in assets::file_names(Folder::Kits, STYLES_DIR)
        .iter()
        .filter(|f| f.ends_with(".json"))
    {
        guides.extend(assets::json(Folder::Kits, &format!("{STYLES_DIR}/{f}"))?);
    }
    Ok(guides)
}

/// A guide by id, or a project's own guide by the path of its `.json` file.
pub fn get_style(id: &str) -> Result<Value, DfwError> {
    if id.ends_with(".json") {
        let own = js::read_json(&resolve(id), Some(Value::Null))?;
        if !js::truthy(Some(&own)) {
            return Err(DfwError::new(message::guide_file_not_found(id)));
        }
        let mut guide = Map::new();
        guide.insert(
            key::STATUS.into(),
            get_style("swiss-grid")?
                .get(key::STATUS)
                .cloned()
                .unwrap_or(Value::Null),
        );
        guide.insert(key::ON_FILL.into(), json!("#ffffff"));
        for key in [
            "motifs",
            "contrasts",
            "fits",
            "tags",
            "do",
            "dont",
            "components",
        ] {
            guide.insert(key.into(), json!([]));
        }
        for (k, v) in entries(Some(&own)) {
            guide.insert(k.clone(), v.clone());
        }
        return Ok(js::key_order(Value::Object(guide)));
    }
    assets::json(Folder::Kits, &format!("{STYLES_DIR}/{id}.json"))?
        .ok_or_else(|| DfwError::new(message::unknown_guide(id)))
}

/// The name a guide goes by in option themes (`opt-<name>`) and `dfw system choose`: a library id
/// as given; for a guide file, its own `id` when that is a plain name, else the file name without
/// `.json`. A path never becomes part of a theme name.
pub fn style_name(id: &str) -> Result<String, DfwError> {
    if !id.ends_with(".json") {
        return Ok(id.to_string());
    }
    let plain = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    if let Some(own) = get_style(id)?
        .get(key::ID)
        .and_then(Value::as_str)
        .filter(|s| plain(s))
    {
        return Ok(own.to_string());
    }
    let stem = Path::new(id)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if plain(&stem) {
        Ok(stem)
    } else {
        Err(DfwError::new(message::guide_id_not_plain(id)))
    }
}

/// The name of a guide file, or the id of a guide of the library.
pub fn is_style(id: &str) -> bool {
    id.ends_with(".json") || assets::exists(Folder::Kits, &format!("{STYLES_DIR}/{id}.json"))
}

/// Guides ranked by tag and concept match, as `{ id, name, score, tags, concept }`.
pub fn search_styles(query: &str) -> Result<Vec<Value>, DfwError> {
    let words = js::words(&query.to_lowercase());
    let mut hits: Vec<(f64, String, Value)> = Vec::new();
    for g in list_styles()? {
        let tags = strings(g.get(key::TAGS));
        let hay = format!(
            "{} {} {}",
            text(g.get(key::NAME)),
            text(g.get(key::CONCEPT)),
            strings(g.get(key::FITS)).join(" ")
        )
        .to_lowercase();
        let mut score = 0.0;
        for w in &words {
            if tags.contains(w) {
                score += 5.0;
            } else if tags.iter().any(|t| t.contains(w.as_str())) {
                score += 2.0;
            }
            if hay.contains(w.as_str()) {
                score += 1.0;
            }
        }
        if score > 0.0 || words.is_empty() {
            let mut hit = Map::new();
            for (name, value) in [(key::ID, g.get(key::ID)), (key::NAME, g.get(key::NAME))] {
                if let Some(value) = value {
                    hit.insert(name.into(), value.clone());
                }
            }
            hit.insert(key::SCORE.into(), json!(score));
            for (name, value) in [
                (key::TAGS, g.get(key::TAGS)),
                (key::CONCEPT, g.get(key::CONCEPT)),
            ] {
                if let Some(value) = value {
                    hit.insert(name.into(), value.clone());
                }
            }
            hits.push((score, text(g.get(key::ID)), Value::Object(hit)));
        }
    }
    // `a.id.localeCompare(b.id)`: ids are lower-case ASCII words joined by "-", which collate as
    // their bytes do.
    hits.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok(hits.into_iter().map(|h| h.2).collect())
}

/// The channels of `#rrggbb` from 0 to 1, rounded to four decimals.
fn hex_comp(hex: &str) -> Value {
    let chars: Vec<char> = hex.chars().collect();
    let channel = |i: usize| {
        let pair: String = chars.iter().skip(i).take(2).collect();
        let n = u8::from_str_radix(&pair, 16)
            .ok()
            .filter(|_| pair.len() == 2 && !pair.starts_with(['+', '-']));
        n.map_or(Value::Null, |n| {
            js::num(js::round((f64::from(n) / 255.0) * 10000.0) / 10000.0)
        })
    };
    json!([channel(1), channel(3), channel(5)])
}

/// A colour token; `description` is left out when empty.
fn col(hex: &str, description: Option<&str>) -> Value {
    let mut token = Map::new();
    token.insert(
        dtcg_key::VALUE.into(),
        json!({ (dtcg_key::COLOR_SPACE): "srgb", (dtcg_key::COMPONENTS): hex_comp(hex), (dtcg_key::HEX): hex.to_lowercase() }),
    );
    if let Some(d) = description.filter(|d| !d.is_empty()) {
        token.insert(dtcg_key::DESCRIPTION.into(), json!(d));
    }
    Value::Object(token)
}

/// `{ $value: { value, unit: "px" } }`; a missing value leaves only the unit.
fn px(value: Option<&Value>) -> Value {
    let mut dimension = Map::new();
    if let Some(v) = value {
        dimension.insert(dtcg_key::AMOUNT.into(), v.clone());
    }
    dimension.insert(dtcg_key::UNIT.into(), json!("px"));
    json!({ (dtcg_key::VALUE): dimension })
}

fn role_description(role: &str) -> &'static str {
    match role {
        "canvas" => "App/page background.",
        "surface" => "Cards, tables, inputs.",
        "surface-sunken" => "Table headers, wells, quiet panels.",
        "surface-hover" => "Hover background.",
        "ink" => "Primary text.",
        "muted" => "Secondary text.",
        "subtle" => "Placeholders, disabled text.",
        "border" => "Control boundaries (3:1).",
        "border-strong" => "Hovered/emphasised boundaries.",
        "rule" => "Dividers only, never the sole boundary of a control.",
        "accent" => "Primary action, current item, links.",
        "accent-hover" => "Hover/pressed accent.",
        "accent-soft" => "Selected rows, active nav background.",
        "accent-text" => "Accent-coloured text on light backgrounds.",
        "on-accent" => "Text on accent fills.",
        "focus" => "Focus ring.",
        "focus-ring" => "Soft focus halo.",
        "brand" => "Large brand surfaces (headers, hero bands, sidebars).",
        "on-brand" => "Text on brand surfaces.",
        "signature" => "Signature motif colour (ornament, tape, rules) — not for body text.",
        _ => "",
    }
}

/// Control heights by density: `control`, `control-sm`, `control-lg`.
fn density(name: Option<&str>) -> [(&'static str, u32); 3] {
    let [control, sm, lg] = match name {
        Some("compact") => [32, 28, 40],
        Some("large") => [44, 36, 56],
        _ => [40, 34, 48],
    };
    [("control", control), ("control-sm", sm), ("control-lg", lg)]
}

fn shadows(tint: &str, hard: bool) -> Value {
    let c = hex_comp(tint);
    let layer = |x: i32, y: i32, b: i32, s: i32, a: f64| {
        json!({
            (dtcg_key::COLOR): { (dtcg_key::COLOR_SPACE): "srgb", (dtcg_key::COMPONENTS): c, (dtcg_key::ALPHA): a },
            (dtcg_key::OFFSET_X): { (dtcg_key::AMOUNT): x, (dtcg_key::UNIT): "px" },
            (dtcg_key::OFFSET_Y): { (dtcg_key::AMOUNT): y, (dtcg_key::UNIT): "px" },
            (dtcg_key::BLUR): { (dtcg_key::AMOUNT): b, (dtcg_key::UNIT): "px" },
            (dtcg_key::SPREAD): { (dtcg_key::AMOUNT): s, (dtcg_key::UNIT): "px" },
        })
    };
    let mut out = json!({
        (dtcg_key::TYPE): "shadow",
        (group::SM): { (dtcg_key::VALUE): [layer(0, 1, 2, 0, 0.08)], (dtcg_key::DESCRIPTION): format!("Tinted with {tint}, not black.") },
        (group::MD): { (dtcg_key::VALUE): [layer(0, 2, 6, -1, 0.08), layer(0, 12, 28, -8, 0.16)] },
        (group::LG): { (dtcg_key::VALUE): [layer(0, 4, 10, -2, 0.1), layer(0, 24, 56, -12, 0.24)] },
    });
    if hard {
        out["hard"] = json!({ (dtcg_key::VALUE): [layer(4, 4, 0, 0, 1.0)], (dtcg_key::DESCRIPTION): "Hard offset shadow (signature of this style)." });
    }
    out
}

/// The font set of a guide: the English-only one when asked for and present.
fn fonts_for<'a>(g: &'a Value, which: &str) -> Option<&'a Value> {
    match g
        .get(key::FONTS_LATIN)
        .filter(|f| which == "latin" && js::truthy(Some(f)))
    {
        Some(latin) => Some(latin),
        None => g.get(key::FONTS),
    }
}

/// The font set `tokens` were written with ([`style_tokens`]), or `asked` when they do not say it.
pub fn fonts_of(tokens: &Value, asked: &str) -> String {
    let own = [dtcg_key::EXTENSIONS, dtcg_key::DFW, extension::FONTS]
        .into_iter()
        .try_fold(tokens, |at, key| at.get(key));
    let own = own.and_then(Value::as_str);
    own.filter(|own| ["vi", "latin"].contains(own))
        .unwrap_or(asked)
        .to_string()
}

/// The weights of the display font that are loaded with the font set `which`.
fn display_weights(g: &Value, which: &str) -> String {
    let own = fonts_for(g, which).and_then(|fonts| fonts.get(key::DISPLAY_WEIGHTS));
    own.filter(|own| js::truthy(Some(own)))
        .map_or("400;600".to_string(), |own| text(Some(own)))
}

/// The font links of a guide (`which` is `vi` or `latin`).
pub fn head_for(g: &Value, which: &str) -> String {
    let f = fonts_for(g, which);
    let font = |key: &str| f.and_then(|f| f.get(key));
    let mut families: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |name: Option<&Value>, weights: &str| {
        let name = text(name);
        let index = match families.iter().position(|(n, _)| *n == name) {
            Some(i) => i,
            None => {
                families.push((name, Vec::new()));
                families.len() - 1
            }
        };
        for w in weights.split(';') {
            if !families[index].1.iter().any(|x| x == w) {
                families[index].1.push(w.to_string());
            }
        }
    };
    add(font("body"), "400;500;600;700");
    add(font("display"), &display_weights(g, which));
    add(font("mono"), "400;500");
    let query: Vec<String> = families
        .iter()
        .map(|(name, weights)| {
            let mut numbers: Vec<f64> = weights.iter().map(|w| js::str_to_number(w)).collect();
            numbers.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let weights: Vec<String> = numbers.into_iter().map(js::number).collect();
            format!(
                "family={}:wght@{}",
                name.replace(' ', "+"),
                weights.join(";")
            )
        })
        .collect();
    let kind = if which == "latin" {
        "English-only"
    } else {
        "Vietnamese-capable"
    };
    format!(
        "<!-- Fonts for style \"{}\" ({kind}; SIL OFL). Self-host for production. -->\n<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">\n<link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\n<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?{}&display=swap\">\n",
        text(g.get(key::ID)),
        query.join("&")
    )
}

const SERIF_DISPLAY: [&str; 6] = [
    "Serif",
    "Garamond",
    "Playfair",
    "Bodoni",
    "Fraunces",
    "Newsreader",
];

/// The token group at `path` of a token tree (`["font", "size"]`).
fn group<'a>(tree: &'a mut Value, path: &[&str]) -> Result<&'a mut Map<String, Value>, DfwError> {
    let missing = || DfwError::internal(message::no_group(&path.join(".")));
    let mut node = tree;
    for key in path {
        node = node.get_mut(key).ok_or_else(missing)?;
    }
    node.as_object_mut().ok_or_else(missing)
}

/// The DTCG token tree of a guide (the kit preset it is based on, with the guide's colour, type,
/// shape and elevation on top). The groups are written in the key order of the tokens.json users
/// diff.
pub fn style_tokens(g: &Value, fonts: &str) -> Result<Value, DfwError> {
    let mut t = base_preset(g)?;
    group(&mut t, &[])?.insert(group::COLOR.into(), color_tokens(g));
    let display = text(fonts_for(g, fonts).and_then(|f| f.get(key::DISPLAY)));
    group(&mut t, &[group::FONT])?.insert(group::FAMILY.into(), font_families(g, fonts, &display));
    write_font_sizes(&mut t, g)?;
    write_display_font(&mut t, &display, &display_weights(g, fonts))?;
    group(&mut t, &[group::FONT])?.insert(group::EYEBROW.into(), eyebrow_tokens(g));
    group(&mut t, &[])?.insert(group::RADIUS.into(), radius_tokens(g));
    let sizes = group(&mut t, &["size"])?;
    for (k, v) in density(g.get(key::DENSITY).and_then(Value::as_str)) {
        sizes.insert(k.into(), px(Some(&json!(v))));
    }
    write_guide_meta(&mut t, g, fonts)?;
    Ok(js::key_order(t))
}

/// The kit preset a guide is based on (`base`), as a token tree.
fn base_preset(g: &Value) -> Result<Value, DfwError> {
    let base = text(g.get(key::BASE));
    assets::json(Folder::Kits, &format!("base/presets/{base}.tokens.json"))?
        .ok_or_else(|| DfwError::new(message::unknown_base_preset(&base)))
}

/// The `color` group: the named palette, the roles (aliases or hex), the text colours on
/// fills and the status colours.
fn color_tokens(g: &Value) -> Value {
    let hex_of = |v: &Value| text(Some(v));
    // A colour that looks the same as a palette entry written before it is that entry: an
    // alias, so the tokens hold one decision once (`near-duplicate-color`).
    let mut written: Vec<(String, String)> = Vec::new();
    let same_as = |written: &[(String, String)], hex: &str| {
        let alias = |(name, seen): &(String, String)| {
            let differ = !seen.eq_ignore_ascii_case(hex);
            (differ && is_hex6(hex) && is_hex6(seen))
                .then(|| visually_same(hex_to_oklch(seen), hex_to_oklch(hex)))
                .filter(|same| *same)
                .map(|_| format!("{{{}.{}.{name}}}", group::COLOR, group::PALETTE))
        };
        written.iter().find_map(alias)
    };
    let mut palette = Map::new();
    for (k, v) in entries(g.get(key::PALETTE)) {
        let hex = text(v.get(key::HEX));
        let mut token = col(&hex, v.get(key::USAGE).and_then(Value::as_str));
        if let (Some(alias), Value::Object(t)) = (same_as(&written, &hex), &mut token) {
            t.insert(dtcg_key::VALUE.into(), json!(alias));
        } else {
            written.push((k.clone(), hex));
        }
        palette.insert(k.clone(), token);
    }
    let mut status = Map::new();
    for (k, v) in entries(g.get(key::STATUS)) {
        let hex = hex_of(v);
        let mut token = col(&hex, None);
        if let (Some(alias), Value::Object(t)) = (same_as(&written, &hex), &mut token) {
            t.insert(dtcg_key::VALUE.into(), json!(alias));
        }
        status.insert(k.clone(), token);
    }
    let mut color = Map::new();
    color.insert(dtcg_key::TYPE.into(), json!("color"));
    color.insert(group::PALETTE.into(), Value::Object(palette));
    for (k, v) in entries(g.get(key::ROLES)) {
        let v = hex_of(v);
        let value = if v.starts_with('#') {
            col(&v, None)["$value"].clone()
        } else {
            json!(format!("{{color.palette.{v}}}"))
        };
        color.insert(
            k.clone(),
            json!({ (dtcg_key::VALUE): value, (dtcg_key::DESCRIPTION): role_description(k) }),
        );
    }
    let on_fill = g
        .get(key::ON_FILL)
        .filter(|f| js::truthy(Some(f)))
        .map_or("#ffffff".to_string(), hex_of);
    color.insert(
        group::ON_FILL.into(),
        col(&on_fill, Some("Text on ok/err/info fills.")),
    );
    color.insert(
        group::ON_WARN.into(),
        col("#111518", Some("Text on the warn fill.")),
    );
    color.insert(group::STATUS.into(), Value::Object(status));
    Value::Object(color)
}

/// The `font.family` group: body, display and mono stacks with their fallbacks.
fn font_families(g: &Value, fonts: &str, display: &str) -> Value {
    let f = fonts_for(g, fonts);
    let font_name = |key: &str| f.and_then(|f| f.get(key)).cloned().unwrap_or(Value::Null);
    let stack = |name: Value, fallback: &[&str]| {
        let mut families = vec![name];
        families.extend(fallback.iter().map(|x| json!(x)));
        Value::Array(families)
    };
    let sans = ["Segoe UI", "system-ui", "sans-serif"];
    let serif_stack = SERIF_DISPLAY
        .iter()
        .chain(&["Lora", "Merriweather"])
        .any(|s| display.contains(s));
    let note = g
        .get(key::FONTS)
        .and_then(|f| f.get(key::NOTE))
        .filter(|n| js::truthy(Some(n)))
        .cloned()
        .unwrap_or(json!(""));
    json!({
        (dtcg_key::TYPE): "fontFamily",
        (group::BODY): { (dtcg_key::VALUE): stack(font_name("body"), &sans) },
        (group::DISPLAY): { (dtcg_key::VALUE): stack(font_name("display"), if serif_stack { &["Georgia", "serif"] } else { &sans }), (dtcg_key::DESCRIPTION): note },
        (group::MONO): { (dtcg_key::VALUE): stack(font_name("mono"), &["Consolas", "monospace"]) },
    })
}

/// The `font.size` group: the guide's UI sizes (when it has them), then the display sizes.
fn write_font_sizes(t: &mut Value, g: &Value) -> Result<(), DfwError> {
    let ty = g.get(key::TYPE);
    let type_of = |key: &str| ty.and_then(|t| t.get(key));
    let size = group(t, &[group::FONT, group::SIZE])?;
    if js::truthy(type_of("ui")) {
        for (k, v) in entries(type_of("ui")) {
            let mut token = px(Some(v));
            if k == "md" {
                token["$description"] = json!(format!(
                    "Body. Scale: base {}, UI ratio {}, display ratio {}.",
                    text(type_of("base")),
                    text(type_of("ratio")),
                    text(type_of("displayRatio"))
                ));
            }
            size.insert(k.clone(), token);
        }
    }
    let steps = list(type_of("display"));
    for (i, key) in ["display-xl", "display-lg", "display-md", "display-sm"]
        .iter()
        .enumerate()
    {
        size.insert((*key).into(), px(steps.get(i)));
    }
    Ok(())
}

/// The display weight, leading and tracking: lighter and looser for a serif display face. The weight
/// is one of `loaded` (`400;600`), the nearest: a browser draws another one with a face it has.
fn write_display_font(t: &mut Value, display: &str, loaded: &str) -> Result<(), DfwError> {
    let serif = SERIF_DISPLAY.iter().any(|s| display.contains(s));
    let wanted: u32 = if serif { 400 } else { 600 };
    let loaded = loaded.split(';').filter_map(|one| one.parse::<u32>().ok());
    let weight = loaded.min_by_key(|one| one.abs_diff(wanted));
    for (name, value) in [
        ("weight", json!(weight.unwrap_or(wanted))),
        ("leading", json!(if serif { 1.05 } else { 1.02 })),
        (
            "tracking",
            json!({ (dtcg_key::AMOUNT): if serif { -0.01 } else { -0.025 }, (dtcg_key::UNIT): "em" }),
        ),
    ] {
        group(t, &[group::FONT, name])?
            .insert(group::DISPLAY.into(), json!({ (dtcg_key::VALUE): value }));
    }
    Ok(())
}

/// The `font.eyebrow` group: size, weight, tracking and case of eyebrow labels.
fn eyebrow_tokens(g: &Value) -> Value {
    let eyebrow = g.get(key::TYPE).and_then(|t| t.get(key::EYEBROW));
    let eye = |key: &str| eyebrow.and_then(|e| e.get(key));
    let dimension = |value: Option<Value>, unit: &str| {
        let mut d = Map::new();
        if let Some(v) = value {
            d.insert(dtcg_key::AMOUNT.into(), v);
        }
        d.insert(dtcg_key::UNIT.into(), json!(unit));
        Value::Object(d)
    };
    let mut weight = Map::new();
    weight.insert(dtcg_key::TYPE.into(), json!("fontWeight"));
    if let Some(w) = eye("weight") {
        weight.insert(dtcg_key::VALUE.into(), w.clone());
    }
    json!({
        (group::SIZE): { (dtcg_key::TYPE): "dimension", (dtcg_key::VALUE): dimension(eye("size").cloned(), "px") },
        (group::WEIGHT): weight,
        (group::TRACKING): { (dtcg_key::TYPE): "dimension", (dtcg_key::VALUE): dimension(Some(js::num(js::parse_float(&text(eye("tracking"))))), "em") },
        (group::CASE): { (dtcg_key::TYPE): "string", (dtcg_key::VALUE): if js::truthy(eye("upper")) { "uppercase" } else { "none" }, (dtcg_key::DESCRIPTION): "text-transform for eyebrows (dfw string token)" },
    })
}

/// The `radius` group: the guide's radii and the pill.
fn radius_tokens(g: &Value) -> Value {
    let mut radius = Map::new();
    radius.insert(dtcg_key::TYPE.into(), json!("dimension"));
    for (k, v) in entries(g.get(key::RADIUS)) {
        radius.insert(k.clone(), px(Some(v)));
    }
    radius.insert(group::PILL.into(), px(Some(&json!(999))));
    Value::Object(radius)
}

/// The tinted shadows, the tree's description and the `dfw` extension naming the guide.
fn write_guide_meta(t: &mut Value, g: &Value, fonts: &str) -> Result<(), DfwError> {
    let root = group(t, &[])?;
    root.insert(
        group::SHADOW.into(),
        shadows(
            &text(g.get(key::SHADOW_TINT)),
            js::truthy(g.get(key::HARD_SHADOW)),
        ),
    );
    root.insert(
        dtcg_key::DESCRIPTION.into(),
        json!(format!(
            "Style guide \"{}\" ({}): {}",
            text(g.get(key::NAME)),
            text(g.get(key::ID)),
            text(g.get(key::CONCEPT))
        )),
    );
    let mut dfw = Map::new();
    if let Some(id) = g.get(key::ID) {
        dfw.insert(extension::STYLE.into(), id.clone());
    }
    dfw.insert(extension::FONTS.into(), json!(fonts));
    root.insert(dtcg_key::EXTENSIONS.into(), json!({ (dtcg_key::DFW): dfw }));
    Ok(())
}

/// The motif master of a guide (one component with a variant per motif), or `None` when the guide
/// has no motif.
pub fn motif_component(g: &Value) -> Option<String> {
    let motifs = list(g.get(key::MOTIFS));
    if motifs.is_empty() {
        return None;
    }
    let field = |m: &Value, key: &str| text(m.get(key));
    let names: Vec<String> = motifs.iter().map(|m| field(m, "name")).collect();
    let desc: Vec<String> = motifs
        .iter()
        .map(|m| format!("{}: {}", field(m, "name"), field(m, "use")))
        .collect();
    let css: Vec<String> = motifs.iter().map(|m| field(m, "css")).collect();
    let examples: Vec<String> = names.iter().map(|n| format!("<div style=\"min-width:240px\"><dfw-use c=\"motif\" variant=\"{n}\">{n}</dfw-use></div>")).collect();
    let (id, name) = (text(g.get(key::ID)), text(g.get(key::NAME)));
    Some(format!(
        "<dfw-component name=\"motif\" group=\"Signature\" variants=\"{variants}\" props=\"as=div\"
  description=\"Signature motifs of the {name} style. {desc}\">
<style>
/* Motifs belong to the \"{id}\" style. While comparing other option themes, decorative motifs
   are hidden and motifs with content fall back to plain text (content never disappears). */
[data-theme^=\"{prefix}\"]:not([data-theme=\"{theme}\"]) .motif:empty {{ display: none; }}
[data-theme^=\"{prefix}\"]:not([data-theme=\"{theme}\"]) .motif:not(:empty) {{ all: unset; font-family: var(--font-family-mono); font-size: var(--font-size-sm); color: var(--color-muted); }}
{css}
</style>
<template>
<{{{{as}}}} class=\"motif motif--{{{{variant}}}}\"><dfw-slot></dfw-slot></{{{{as}}}}>
</template>
<dfw-examples>
{examples}
</dfw-examples>
</dfw-component>
",
        prefix = option::PREFIX,
        theme = option::theme(&id),
        variants = names.join(" "),
        desc = desc.join(" | ").replace('"', "'"),
        css = css.join("\n"),
        examples = examples.join("\n"),
    ))
}

/// White space and "any character" as JavaScript regular expressions define them.
const WS: &str = crate::core::js::SPACE_CLASS;
const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

fn pattern(source: &str) -> Result<Regex, DfwError> {
    Regex::new(source).map_err(|err| DfwError::internal(err.to_string()))
}

/// The `## Rationale` section seeded from guide `id`: one line per reason.
fn rationale_block(id: &str, rationale: &[String]) -> String {
    let lines: Vec<String> = rationale.iter().map(|r| format!("- {r}")).collect();
    format!("## Rationale\n<!-- Seeded from style guide \"{id}\". Rewrite each line for THIS product: decision - because <context fact or principle>. -->\n{}\n", lines.join("\n"))
}

/// Seed DESIGN.md with the guide's reasoning so the DS gate starts from reasons, not from a
/// blank page. A rationale the user has written is never replaced.
fn seed_rationale(
    root: &Project,
    design_md: &Path,
    id: &str,
    rationale: &[String],
) -> Result<(), DfwError> {
    let text = js::read_text(design_md)?;
    let block = rationale_block(id, rationale);
    let seeded = pattern(&format!(
        r#"(?m)^## Rationale{WS}*\n<!-- Seeded from style guide "[^"]*"[\s\S]*?-->\n(?:- {DOT}*\n?)*"#
    ))?;
    let heading = pattern(&format!(r"(?m)^## Rationale{WS}*$"))?;
    let written = pattern(&format!(
        r"(?m)^## Rationale{WS}*$\n(?:<!--[\s\S]*?-->\n)?- "
    ))?;
    let empty = pattern(&format!(r"(?m)^## Rationale{WS}*$\n(?:<!--[\s\S]*?-->\n)?"))?;
    let out = if let Some(m) = seeded.find(&text) {
        // Still the untouched seed of another guide: replace it.
        js::replace_range(&text, m.range(), &block)
    } else if heading.is_match(&text) {
        match empty.find(&text) {
            Some(m) if !written.is_match(&text) => js::replace_range(&text, m.range(), &block),
            _ => return Ok(()),
        }
    } else {
        format!("{}\n\n{block}", js::trim_end(&text))
    };
    write_atomic_inside(root, design_md, out)?;
    Ok(())
}

/// What [`apply_style`] applied.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedStyle {
    /// The guide's id (`undefined` when its file has none).
    pub id: String,
    /// The font set written: `{ display, body, mono, ... }`.
    pub fonts: Value,
}

/// The files a preset or a guide replaces whole, recorded in `.dfw/written.json`; named below
/// the design folder.
pub const REPLACED: [&str; 2] = [in_design::TOKENS_JSON, in_design::HEAD];

/// The files a guide replaces whole: [`REPLACED`], its motif master and `style.json`.
pub fn guide_files() -> Vec<String> {
    let mut files = REPLACED.map(String::from).to_vec();
    files.push(in_design::component(MOTIF_FILE));
    files.push(in_design::STYLE.to_string());
    files
}

/// Write a guide to the project: `tokens.json`, `head.html`, the motif master and
/// `design/system/style.json`. A token file or head edited since dfw wrote it is refused unless
/// `force` (`design-files.md` D7).
pub fn apply_style(
    root: &Project,
    id: &str,
    fonts: &str,
    force: bool,
) -> Result<AppliedStyle, DfwError> {
    refuse_locked_design(root)?;
    get_style(id)?;
    let mut written = Written::open(root)?;
    for file in guide_files() {
        written.check(&file, force)?;
    }
    let applied = write_style(root, id, fonts, &mut written)?;
    written.save()?;
    Ok(applied)
}

/// [`apply_style`] without the check: the caller has checked under `written` and saves it.
pub(crate) fn write_style(
    root: &Project,
    id: &str,
    fonts: &str,
    written: &mut Written,
) -> Result<AppliedStyle, DfwError> {
    let g = get_style(id)?;
    let p = project_paths(root);
    fs::create_dir_all(&p.tokens)?;
    write_json_inside(root, &p.tokens_json, &style_tokens(&g, fonts)?)?;
    written.record(in_design::TOKENS_JSON)?;
    fs::create_dir_all(&p.components)?;
    write_atomic_inside(root, &p.head, head_for(&g, fonts))?;
    written.record(in_design::HEAD)?;
    if let Some(motif) = motif_component(&g) {
        write_atomic_inside(root, &p.components.join(MOTIF_FILE), motif)?;
        written.record(&in_design::component(MOTIF_FILE))?;
    }
    let font_set = fonts_for(&g, fonts).cloned();
    let mut style = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            style.insert(key.to_string(), value);
        }
    };
    let or_empty = |key: &str| Some(g.get(key).cloned().unwrap_or(json!([])));
    let ty = g.get(key::TYPE);
    let mut type_summary = Map::new();
    for key in ["base", "ratio", "displayRatio"] {
        if let Some(v) = ty.and_then(|t| t.get(key)) {
            type_summary.insert(key.into(), v.clone());
        }
    }
    let motifs: Vec<Value> = list(g.get(key::MOTIFS))
        .iter()
        .map(|m| {
            let mut motif = Map::new();
            for key in ["name", "use"] {
                if let Some(v) = m.get(key) {
                    motif.insert(key.into(), v.clone());
                }
            }
            Value::Object(motif)
        })
        .collect();
    for key in ["id", "name", "tags", "axes", "concept"] {
        put(key, g.get(key).cloned());
    }
    put("rationale", or_empty("rationale"));
    put("seeds", g.get(key::SEEDS).cloned());
    put("type", Some(Value::Object(type_summary)));
    for key in ["fits", "avoid", "layout", "components", "do", "dont"] {
        put(key, g.get(key).cloned());
    }
    put("motifs", Some(Value::Array(motifs)));
    put("roles", g.get(key::ROLES).cloned());
    put("contrasts", g.get(key::CONTRASTS).cloned());
    put("audit", or_empty("audit"));
    put("paletteNotes", or_empty("paletteNotes"));
    put("fonts", font_set.clone());
    put("fontsVariant", Some(json!(fonts)));
    write_json_inside(root, &p.style, &js::key_order(Value::Object(style)))?;
    written.record(in_design::STYLE)?;
    let id = text(g.get(key::ID));
    let design_md = root.doc_path(doc::DESIGN);
    let rationale = strings(g.get(key::RATIONALE));
    if design_md.exists() && !rationale.is_empty() {
        seed_rationale(root, &design_md, &id, &rationale)?;
    }
    Ok(AppliedStyle {
        id,
        fonts: font_set.unwrap_or(Value::Null),
    })
}

/// The personality axes of a guide and a brief, each from 1 (first word) to 5 (second word).
pub const AXES: [(&str, [&str; 2]); 7] = [
    ("formality", ["casual", "formal"]),
    ("energy", ["calm", "energetic"]),
    ("era", ["traditional", "modern"]),
    ("warmth", ["cool", "warm"]),
    ("density", ["airy", "dense"]),
    ("richness", ["minimal", "ornamented"]),
    ("seriousness", ["playful", "serious"]),
];

/// Guides ranked against a brief's personality (1-5 per axis) and constraints, as `{ id, name, fit,
/// matches, mismatches, notes, concept }`, best fit first.
pub fn match_styles(brief: &Value) -> Result<Vec<Value>, DfwError> {
    let want = brief.get(brief::PERSONALITY);
    let weights = brief.get(brief::WEIGHTS);
    let mut ranked: Vec<(f64, Value)> = Vec::new();
    for g in list_styles()? {
        let axes = g.get(key::AXES);
        let tags = strings(g.get(key::TAGS));
        let mut dist = 0.0;
        let mut total = 0.0;
        let mut diffs = Vec::new();
        for (axis, words) in AXES {
            let (Some(wanted), Some(has)) = (
                js::present(want.and_then(|w| w.get(axis))),
                js::present(axes.and_then(|a| a.get(axis))),
            ) else {
                continue;
            };
            let weight = js::present(weights.and_then(|w| w.get(axis)))
                .map_or(1.0, |w| js::to_number(Some(w)));
            let (w, h) = (js::to_number(Some(wanted)), js::to_number(Some(has)));
            let d = (w - h).abs();
            dist += d * d * weight;
            total += 16.0 * weight;
            if d >= 2.0 {
                diffs.push(json!(format!(
                    "{axis} {} vs wanted {} (more {})",
                    text(Some(has)),
                    text(Some(wanted)),
                    words[usize::from(h > w)]
                )));
            }
        }
        let mut fit = if total != 0.0 && !total.is_nan() {
            js::round(100.0 * (1.0 - (dist / total).sqrt()))
        } else {
            0.0
        };
        let mut notes = Vec::new();
        let dark = js::present(
            brief
                .get(brief::CONSTRAINTS)
                .and_then(|c| c.get(brief::DARK)),
        );
        if let Some(dark) = dark {
            if js::truthy(g.get(key::DARK)) != js::truthy(Some(dark)) {
                fit -= 25.0;
                notes.push(json!(if js::truthy(g.get(key::DARK)) {
                    "dark-first style"
                } else {
                    "light-first style"
                }));
            }
        }
        let keywords: Vec<Value> = list(brief.get(brief::KEYWORDS))
            .iter()
            .filter(|k| tags.contains(&text(Some(k)).to_lowercase()))
            .cloned()
            .collect();
        fit = js::min(100.0, fit + keywords.len() as f64 * 3.0);
        let mut hit = Map::new();
        for (name, value) in [
            (key::ID, g.get(key::ID).cloned()),
            (key::NAME, g.get(key::NAME).cloned()),
            (key::FIT, Some(js::num(fit))),
            (key::MATCHES, Some(Value::Array(keywords))),
            (key::MISMATCHES, Some(Value::Array(diffs))),
            (key::NOTES, Some(Value::Array(notes))),
            (key::CONCEPT, g.get(key::CONCEPT).cloned()),
        ] {
            if let Some(value) = value {
                hit.insert(name.into(), value);
            }
        }
        ranked.push((fit, Value::Object(hit)));
    }
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(ranked.into_iter().map(|r| r.1).collect())
}

/// A guide as the text `dfw style show` prints.
pub fn format_style(g: &Value) -> String {
    let get = |path: &[&str]| {
        let mut v = Some(g);
        for key in path {
            v = v.and_then(|v| v.get(key));
        }
        v
    };
    let t = |path: &[&str]| text(get(path));
    let joined = |path: &[&str], sep: &str| js::join(list(get(path)), sep);
    let avoid = list(get(&["avoid"]));
    let latin = get(&["fontsLatin"]).filter(|f| js::truthy(Some(f)));
    let radius: Vec<String> = entries(get(&["radius"]))
        .iter()
        .map(|(_, v)| text(Some(v)))
        .collect();
    let axes: Vec<String> = entries(get(&["axes"]))
        .iter()
        .map(|(k, v)| format!("{k} {}/5", text(Some(v))))
        .collect();
    let mut lines = vec![
        format!("{} ({})", t(&["name"]), t(&["id"])),
        format!("Concept: {}", t(&["concept"])),
        format!("Fits: {}{}", joined(&["fits"], "; "), if avoid.is_empty() { String::new() } else { format!(" · Avoid: {}", js::join(avoid, "; ")) }),
        format!("Tags: {}", joined(&["tags"], ", ")),
        format!(
            "Fonts (VI): display {}, body {}, mono {}{}",
            t(&["fonts", "display"]),
            t(&["fonts", "body"]),
            t(&["fonts", "mono"]),
            latin.map_or(String::new(), |l| format!(" · English-only alt: {} / {}", text(l.get(key::DISPLAY)), text(l.get(key::BODY))))
        ),
        format!(
            "Type: base {}, UI ratio {}, display ratio {} -> display {} px · radius {} · density {}{}",
            t(&["type", "base"]),
            t(&["type", "ratio"]),
            t(&["type", "displayRatio"]),
            joined(&["type", "display"], " / "),
            radius.join("/"),
            t(&["density"]),
            if js::truthy(get(&["dark"])) { " · dark" } else { "" }
        ),
        format!("Personality: {}", axes.join(", ")),
        "Why (senior rationale):".to_string(),
    ];
    lines.extend(
        list(get(&["rationale"]))
            .iter()
            .map(|r| format!("  - {}", text(Some(r)))),
    );
    lines.push("Palette (OKLCH ramps; role steps):".to_string());
    for (k, v) in entries(get(&["roles"])) {
        let v = text(Some(v));
        let shown = if v.starts_with('#') {
            v
        } else {
            let hex = get(&["palette", &v, "hex"])
                .filter(|h| js::truthy(Some(h)))
                .map_or(String::new(), |h| text(Some(h)));
            format!("{v} {hex}")
        };
        lines.push(format!("  {} {shown}", js::pad_end(k, 14)));
    }
    lines.push(format!(
        "Roles: accent={}, ink={}, canvas={}, brand={}, signature={}",
        t(&["roles", "accent"]),
        t(&["roles", "ink"]),
        t(&["roles", "canvas"]),
        t(&["roles", "brand"]),
        t(&["roles", "signature"])
    ));
    lines.push("Motifs:".to_string());
    lines.extend(
        list(get(&["motifs"]))
            .iter()
            .map(|m| format!("  {}: {}", text(m.get(key::NAME)), text(m.get(key::USE)))),
    );
    lines.push(format!("Layout: {}", t(&["layout"])));
    lines.push("Components:".to_string());
    lines.extend(
        list(get(&["components"]))
            .iter()
            .map(|c| format!("  - {}", text(Some(c)))),
    );
    lines.push(format!("Do: {}", joined(&["do"], " · ")));
    lines.push(format!("Don't: {}", joined(&["dont"], " · ")));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::fixture::SWISS_GRID_STYLE;
    use crate::core::util::test_dir;
    use crate::design::color::{hex_to_oklch, hue_distance};
    use crate::design::system::DEFAULT_PRESET;

    /// Style library: every guide has rationale, axes, a generated palette and no MUST audit
    #[test]
    fn every_guide_uses_a_display_weight_that_its_fonts_load() {
        for g in list_styles().unwrap() {
            for fonts in ["vi", "latin"] {
                let id = &g["id"];
                let tokens = style_tokens(&g, fonts).unwrap();
                let weight = tokens["font"]["weight"]["display"]["$value"].to_string();
                let set = fonts_for(&g, fonts).unwrap();
                let name = text(set.get(key::DISPLAY)).replace(' ', "+");
                let links = head_for(&g, fonts);
                let loaded = links.split(&format!("family={name}:wght@")).nth(1).unwrap();
                let loaded = loaded.split('&').next().unwrap();
                assert!(
                    loaded.split(';').any(|one| one == weight),
                    "{id} {fonts}: {weight} of {loaded}"
                );
            }
        }
    }

    #[test]
    fn every_guide_has_rationale_axes_palette_and_no_must_audit() {
        let guides = list_styles().unwrap();
        assert_eq!(guides.len(), 12);
        /// A guide's generated palette.
        const PALETTE: &str = "palette";
        for g in guides {
            let id = g["id"].as_str().unwrap();
            assert!(g["rationale"].as_array().unwrap().len() >= 3, "{id}");
            assert_eq!(g["axes"].as_object().unwrap().len(), 7, "{id}");
            assert!(g[PALETTE].as_object().unwrap().len() >= 22, "{id}");
            assert!(
                !g["audit"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a["level"] == "error"),
                "{id}"
            );
            let accent = g["roles"]["accent"].as_str().unwrap();
            let acc = if accent.starts_with('#') {
                accent
            } else {
                g[PALETTE][accent]["hex"].as_str().unwrap()
            };
            let oc = hex_to_oklch(acc);
            if oc.c > 0.05 {
                for s in ["err", "ok"] {
                    assert!(
                        hue_distance(oc.h, hex_to_oklch(g["status"][s].as_str().unwrap()).h)
                            >= 25.0,
                        "{id} accent vs {s}"
                    );
                }
            }
        }
    }

    /// What dfw writes passes dfw's own checks: no style guide and no preset gives two tokens
    /// that look the same (`near-duplicate-color`), and the shipped `base.css` hard-codes no
    /// colour (`hardcoded-color`).
    #[test]
    fn every_guide_preset_and_the_base_stylesheet_pass_the_colour_rules() {
        use crate::assets::{json as asset_json, text as asset_text};
        use crate::core::paths::in_design;
        use crate::design::lint::{lint_css, lint_tokens};
        use crate::design::system::list_presets;
        let rules = |findings: Vec<Value>| -> Vec<String> {
            findings
                .iter()
                .filter(|f| {
                    ["near-duplicate-color", "hardcoded-color"]
                        .contains(&f["rule"].as_str().unwrap())
                })
                .map(|f| f["message"].as_str().unwrap().to_string())
                .collect()
        };
        let mut found = Vec::new();
        for g in list_styles().unwrap() {
            let id = g["id"].as_str().unwrap();
            for fonts in ["", "latin"] {
                let tokens = style_tokens(&get_style(id).unwrap(), fonts).unwrap();
                found.extend(
                    rules(lint_tokens(rel::TOKENS_JSON, &tokens, None))
                        .into_iter()
                        .map(|m| format!("{id}: {m}")),
                );
            }
        }
        for (name, _) in list_presets().unwrap() {
            let tokens = asset_json(Folder::Kits, &format!("base/presets/{name}.tokens.json"))
                .unwrap()
                .unwrap();
            found.extend(
                rules(lint_tokens(rel::TOKENS_JSON, &tokens, None))
                    .into_iter()
                    .map(|m| format!("{name}: {m}")),
            );
        }
        let base = asset_text(
            Folder::Templates,
            &format!("{}/{}", rel::DESIGN, in_design::BASE_CSS),
        )
        .unwrap();
        found.extend(rules(lint_css(rel::BASE_CSS, &base)));
        found.dedup();
        assert_eq!(found, Vec::<String>::new());
    }

    /// Style match ranks by personality with explanations
    #[test]
    fn match_ranks_by_personality_with_explanations() {
        let r = match_styles(&json!({ "personality": { "formality": 1, "energy": 5, "era": 5, "warmth": 4, "density": 2, "richness": 4, "seriousness": 1 } })).unwrap();
        assert_eq!(r[0]["id"], "playful-bold");
        let ops = match_styles(&json!({ "personality": { "formality": 3, "energy": 2, "era": 4, "warmth": 2, "density": 5, "richness": 1, "seriousness": 4 }, "constraints": { "dark": false } })).unwrap();
        assert!(["ops-dense", "swiss-grid", "industrial-utility"]
            .contains(&ops[0]["id"].as_str().unwrap()));
        assert!(!ops.last().unwrap()["mismatches"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn search_show_and_latin_fonts() {
        assert_eq!(
            search_styles("factory counter internal").unwrap()[0]["id"],
            "industrial-utility"
        );
        let latin = style_tokens(&get_style("editorial-luxe").unwrap(), "latin").unwrap();
        assert_eq!(
            latin["font"]["family"]["display"]["$value"][0],
            "Bodoni Moda"
        );
        /// A guide id the library does not have.
        const UNKNOWN: &str = "nope";
        let shown = format_style(&get_style(SWISS_GRID_STYLE).unwrap());
        assert!(
            shown.starts_with("Swiss grid (swiss-grid)\nConcept: International typographic style"),
            "{shown}"
        );
        assert_eq!(
            get_style(UNKNOWN).unwrap_err().message(),
            message::unknown_guide(UNKNOWN)
        );
        assert!(is_style(SWISS_GRID_STYLE) && is_style("x.json") && !is_style(DEFAULT_PRESET));
    }

    #[test]
    fn rationale_is_seeded_once_and_never_over_the_users_text() {
        let dir = test_dir("style-md");
        let md = dir.join("DESIGN.md");
        let reasons = ["one".to_string(), "two".to_string()];
        let seed = |text: &str, id: &str| {
            fs::write(&md, text).unwrap();
            seed_rationale(&dir, &md, id, &reasons).unwrap();
            fs::read_to_string(&md).unwrap()
        };
        let block = |id: &str| rationale_block(id, &reasons);
        // The document of the filled and the replaced case, with the block of `id` seeded.
        let seeded = |id: &str| format!("# D\n{}\n## Next\n", block(id));
        assert!(
            block("a").ends_with("-->\n- one\n- two\n"),
            "{}",
            block("a")
        );
        // No heading: appended.
        assert_eq!(
            seed("# Design\n\ntext\n\n", "a"),
            format!("# Design\n\ntext\n\n{}", block("a"))
        );
        // An empty heading (with the template's comment): filled.
        assert_eq!(
            seed("# D\n## Rationale\n<!-- why -->\n\n## Next\n", "a"),
            seeded("a")
        );
        // The untouched seed of another guide: replaced.
        let other = "# D\n## Rationale\n<!-- Seeded from style guide \"b\". Rewrite -->\n- old\n- older\n\n## Next\n";
        assert_eq!(seed(other, "a"), seeded("a"));
        // The user's own lines: kept.
        let own = "## Rationale\n- mine\n";
        assert_eq!(seed(own, "a"), own);
    }
}
