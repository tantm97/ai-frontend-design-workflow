//! Findings an approval already answered. An external skill's taste rule does not override an
//! approved token (`policies/precedence.md` rule 4): Impeccable's "cream palette" on a page
//! whose background is the canvas colour of the direction the user approved at G1 is kept as
//! a note that names the decision, not a SHOULD to fix again on every screen.

use std::path::Path;

use serde_json::{json, Value};

use crate::core::error::DfwError;
use crate::core::level::{finding, result as field, Level};
use crate::core::paths::project_paths;
use crate::core::state::gate_approved;
use crate::core::util::read_json;
use crate::design::color::rgb_to_hex;
use crate::design::dsaudit::token_hex;
use crate::workflow::state::{gate, load_state};

/// Impeccable's rule of a warm cream or beige page background.
pub(super) const CREAM_RULE: &str = "impeccable-cream-palette";

/// The token of the page background.
const CANVAS_TOKEN: &str = "color.canvas";

/// The colour a finding's text names as `rgb(r, g, b)`, as `#rrggbb`.
fn rgb_in(text: &str) -> Option<String> {
    let start = text.find("rgb(")? + "rgb(".len();
    let inner = &text[start..start + text[start..].find(')')?];
    let parts: Vec<f64> = inner
        .split(',')
        .map(|p| {
            p.trim()
                .parse::<f64>()
                .ok()
                .filter(|n| (0.0..=255.0).contains(n))
        })
        .collect::<Option<_>>()?;
    let [r, g, b] = parts.as_slice() else {
        return None;
    };
    Some(rgb_to_hex([r / 255.0, g / 255.0, b / 255.0]))
}

/// The approved canvas colour: `color.canvas` of `design/tokens/tokens.json` once G1 is
/// approved; `None` before, or when the token holds no colour.
fn approved_canvas(root: &Path) -> Result<Option<String>, DfwError> {
    let approved = load_state(root)?.is_some_and(|s| gate_approved(&s, gate::G1));
    if !approved {
        return Ok(None);
    }
    let tokens = read_json(&project_paths(root).tokens_json, Some(Value::Null))?;
    Ok(token_hex(&tokens, CANVAS_TOKEN).map(|h| h.to_ascii_lowercase()))
}

/// Turn each cream-palette finding on the approved canvas colour into a note that says so.
pub(super) fn honour_approved_canvas(root: &Path, mut res: Value) -> Result<Value, DfwError> {
    let Some(canvas) = approved_canvas(root)? else {
        return Ok(res);
    };
    let list = res.get_mut(field::FINDINGS).and_then(Value::as_array_mut);
    for f in list.into_iter().flatten() {
        let Value::Object(map) = f else { continue };
        let message = map.get(finding::MESSAGE).and_then(Value::as_str);
        let on_canvas = map.get(finding::RULE).and_then(Value::as_str) == Some(CREAM_RULE)
            && message.and_then(rgb_in).as_deref() == Some(canvas.as_str());
        if !on_canvas {
            continue;
        }
        let text = format!("{} Kept: {canvas} is {CANVAS_TOKEN} of the direction approved at G1, a recorded decision (policies/precedence.md rule 4); reopen G1 to change it.", message.unwrap_or_default());
        map.insert(finding::LEVEL.into(), json!(Level::Info.as_str()));
        map.insert(finding::MESSAGE.into(), json!(text));
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::rel;
    use crate::core::util::test_dir;
    use std::fs;

    #[test]
    fn the_colour_of_a_finding_is_read_from_its_rgb() {
        assert_eq!(
            rgb_in("x [background rgb(241, 239, 232)]").as_deref(),
            Some("#f1efe8")
        );
        assert_eq!(rgb_in("rgb(1, 2)"), None);
        assert_eq!(rgb_in("rgb(1, 2, 300)"), None);
        assert_eq!(rgb_in("no colour"), None);
    }

    /// Only the approved canvas colour is honoured, only once G1 is approved, and only for the
    /// cream-palette rule.
    #[test]
    fn cream_on_the_approved_canvas_is_a_note_that_names_the_decision() {
        /// The approved canvas colour, as Impeccable writes it.
        const CANVAS_RGB: &str = "rgb(241, 239, 232)";
        let root = test_dir("check-decided");
        let write = |rel: &str, text: &str| {
            let file = root.join(rel);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        write(
            rel::TOKENS_JSON,
            r##"{"color":{"$type":"color","palette":{"oat":{"$value":"#f1efe8"}},"canvas":{"$value":"{color.palette.oat}"}}}"##,
        );
        let cream = |rgb: &str| json!({ (finding::LEVEL): Level::Warn.as_str(), (finding::RULE): CREAM_RULE, (finding::MESSAGE): format!("Cream [page background {rgb}]") });
        let other = json!({ (finding::LEVEL): Level::Warn.as_str(), (finding::RULE): "impeccable-flat", (finding::MESSAGE): CANVAS_RGB });
        let res = || json!({ (field::FINDINGS): [cream(CANVAS_RGB), cream("rgb(240, 238, 230)"), other.clone()] });
        let levels = |res: &Value| -> Vec<String> {
            res[field::FINDINGS]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f[finding::LEVEL].as_str().unwrap().to_string())
                .collect()
        };
        let warn = Level::Warn.as_str();
        // G1 open: nothing is honoured.
        write(rel::STATE, r#"{"gates":{"G1":null}}"#);
        assert_eq!(
            levels(&honour_approved_canvas(&root, res()).unwrap()),
            [warn, warn, warn]
        );
        // `{}` is no approval.
        write(rel::STATE, r#"{"gates":{"G1":{}}}"#);
        assert_eq!(
            levels(&honour_approved_canvas(&root, res()).unwrap()),
            [warn, warn, warn]
        );
        write(
            rel::STATE,
            r#"{"gates":{"G1":{"approvedAt":"2026-11-28T17:24:43.424Z"}}}"#,
        );
        let done = honour_approved_canvas(&root, res()).unwrap();
        assert_eq!(levels(&done), [Level::Info.as_str(), warn, warn]);
        assert!(done[field::FINDINGS][0][finding::MESSAGE].as_str().unwrap().ends_with("Kept: #f1efe8 is color.canvas of the direction approved at G1, a recorded decision (policies/precedence.md rule 4); reopen G1 to change it."));
    }
}
