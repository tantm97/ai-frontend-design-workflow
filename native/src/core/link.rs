//! `.dfw/link.json` in a code repository names the project its design is in, for the commands
//! that only read a design: `{ "schema": 1, "design": "../shop-design" }`. A person or a tool
//! writes it; dfw does not. It opens nothing, so no gate reads it.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::error::DfwError;
use super::paths::{rel, resolve};
use super::util::read_json;

/// The newest form this dfw reads.
const SCHEMA: u64 = 1;

mod key {
    pub const SCHEMA: &str = "schema";
    pub const DESIGN: &str = "design";
}

/// Where a search from a folder upward ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nearest {
    /// A project with a state of its own. It wins over a link in the same folder.
    State(PathBuf),
    /// A folder whose `.dfw/` has a link and no state.
    Link(PathBuf),
    None,
}

/// The nearest folder from `start` upward with a state or a link.
pub fn nearest(start: &Path) -> Nearest {
    for dir in resolve(start).ancestors() {
        if dir.join(rel::STATE).exists() {
            return Nearest::State(dir.to_path_buf());
        }
        if dir.join(rel::LINK).exists() {
            return Nearest::Link(dir.to_path_buf());
        }
    }
    Nearest::None
}

/// The design project the link in `folder` leads to.
pub fn target(folder: &Path) -> Result<PathBuf, DfwError> {
    let refused = |why: &str| {
        DfwError::new(format!(
            "{} {why}. It holds {{ \"schema\": 1, \"design\": \"<path to the design project>\" }}, with the path relative to {}. Mend the file, or name the project with --root.",
            folder.join(rel::LINK).display(),
            folder.display()
        ))
    };
    let doc = read_json(&folder.join(rel::LINK), None)
        .map_err(|err| refused(&format!("cannot be read ({})", err.message())))?;
    match doc.get(key::SCHEMA).and_then(Value::as_u64) {
        Some(SCHEMA) => {}
        Some(later) if later > SCHEMA => {
            return Err(refused(&format!(
                "was written for a later dfw (schema {later}; this dfw reads {SCHEMA}). Update the dfw plugin"
            )))
        }
        _ => return Err(refused(&format!("needs \"{}\": {SCHEMA}", key::SCHEMA))),
    }
    let path = doc.get(key::DESIGN).and_then(Value::as_str);
    let path = path.ok_or_else(|| refused(&format!("has no text in \"{}\"", key::DESIGN)))?;
    if let Some(why) = unusable(path) {
        return Err(refused(&format!("names {path:?}, which {why}")));
    }
    let project = resolve(folder.join(path));
    if !project.join(rel::STATE).is_file() {
        return Err(refused(&format!(
            "leads to {}, which has no {}",
            project.display(),
            rel::STATE
        )));
    }
    Ok(project)
}

/// Why a path in a committed file is not followed, on every system alike: `\\host\share` is a
/// folder name on one and a login at a foreign host on another.
fn unusable(path: &str) -> Option<&'static str> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.is_empty() {
        Some("is empty")
    } else if path.starts_with('/') {
        Some("is not relative")
    } else if drive {
        Some("has a drive")
    } else if path.contains('\\') {
        Some("has a \"\\\"; write \"/\"")
    } else if path.contains(char::is_control) {
        Some("has a control character")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;
    use serde_json::json;
    use std::fs;

    const CODE: &str = "shop-web";
    const DESIGN: &str = "shop-design";
    const TO_DESIGN: &str = "../shop-design";

    fn put(root: &Path, name: &str, text: &str) {
        let to = root.join(name);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, text).unwrap();
    }

    fn link(root: &Path, to: &str) {
        put(
            root,
            rel::LINK,
            &json!({ "schema": 1, "design": to }).to_string(),
        );
    }

    #[test]
    fn the_nearest_state_or_link_decides_and_a_state_wins() {
        let dir = test_dir("link-nearest");
        let web = dir.join(CODE);
        put(&dir, rel::STATE, "{}");
        link(&web, TO_DESIGN);
        let src = web.join("src");
        fs::create_dir_all(&src).unwrap();
        assert_eq!(nearest(&src), Nearest::Link(resolve(&web)));
        assert_eq!(nearest(&dir), Nearest::State(resolve(&dir)));
        put(&web, rel::STATE, "{}");
        assert_eq!(nearest(&src), Nearest::State(resolve(&web)));
    }

    #[test]
    fn a_link_leads_to_a_project_and_no_further() {
        let dir = test_dir("link-target");
        let (web, design) = (dir.join(CODE), dir.join(DESIGN));
        link(&web, TO_DESIGN);
        let missing = target(&web).unwrap_err().to_string();
        assert!(missing.contains(rel::STATE), "{missing}");
        // A link in the target is not followed: it still needs a state of its own.
        link(&design, "../elsewhere");
        assert!(target(&web).is_err());
        put(&design, rel::STATE, "{}");
        assert_eq!(target(&web).unwrap(), resolve(&design));
    }

    #[test]
    fn a_path_that_means_something_else_on_another_system_is_refused_on_all() {
        let dir = test_dir("link-refused");
        put(&dir.join(DESIGN), rel::STATE, "{}");
        let web = dir.join(CODE);
        for bad in [
            "",
            "/etc",
            "C:/x",
            "c:x",
            r"\\host\share",
            r"..\shop-design",
            "../shop\ndesign",
        ] {
            link(&web, bad);
            assert!(target(&web).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_file_of_another_shape_is_refused() {
        let dir = test_dir("link-shape");
        put(&dir.join(DESIGN), rel::STATE, "{}");
        let web = dir.join(CODE);
        for bad in [
            "{",
            "\u{feff}{}",
            "[]",
            "{}",
            r#"{"design":"../shop-design"}"#,
            r#"{"schema":1}"#,
            r#"{"schema":1,"design":5}"#,
            r#"{"schema":2,"design":"../shop-design"}"#,
        ] {
            put(&web, rel::LINK, bad);
            let refusal = target(&web).unwrap_err().to_string();
            for part in [rel::LINK, "--root"] {
                assert!(refusal.contains(part), "{bad}: {refusal}");
            }
        }
    }
}
