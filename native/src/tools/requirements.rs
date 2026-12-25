//! The document of requirements a project started from (`dfw init --from`). dfw knows where it
//! is and whether it is there. What it says is for the agent to read, so nothing of it is copied,
//! printed or changed.

use std::path::Path;

use serde_json::Value;

use crate::core::config::{config_file_for, key, Scope};
use crate::core::error::DfwError;
use crate::core::paths::{canonicalize, inside, same_place, Place, Places};
use crate::core::util::read_json;
use crate::design::tokens::relative_path;
use crate::tools::tracking::plain;

/// Where the name of the document goes in the two templates.
const PLACE: &str = "{{REQUIREMENTS}}";
/// Why a path is refused that starts at the root of a disk or a network.
const UNREACHABLE: &str = "no path from the project leads to it";
/// The section of the design notes the inputs go before.
const DIRECTION: &str = "## Direction\n";

/// The document as the project's config names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    /// Relative to the project, with `/`.
    pub file: String,
    pub found: bool,
    /// It lies outside the project, in the repository beside it for example, or a link leads
    /// there.
    pub outside: bool,
}

impl Document {
    fn at(root: &Path, file: &str) -> Document {
        let path = root.join(file);
        Document {
            file: file.to_string(),
            found: path.is_file(),
            outside: !matches!(inside(root, &path), Place::Inside { .. }),
        }
    }
}

/// How the document at `path` is written into the config of the project at `root`. Refused when
/// it is no file with something in it, or when no relative path leads there.
pub fn recorded(root: &Path, path: &Path) -> Result<String, DfwError> {
    let shown = path.display();
    let Ok(meta) = std::fs::metadata(path) else {
        return Err(DfwError::new(format!(
            "No file {shown}. Give --from the document with the requirements."
        )));
    };
    if !meta.is_file() {
        return Err(DfwError::new(format!(
            "{shown} is not a file. Give --from one document; it can link to the others."
        )));
    }
    if meta.len() == 0 {
        return Err(DfwError::new(format!(
            "{shown} is empty. Give --from the document with the requirements."
        )));
    }
    let full = std::env::current_dir()?.join(path);
    from_project(root, &full).ok_or_else(|| {
        let why = why_not(&relative_path(root, path)).unwrap_or(UNREACHABLE);
        DfwError::new(format!(
            "{shown} cannot be recorded for everybody who works on the project: {why}."
        ))
    })
}

/// The path from the project: as written when it leads to the file, else worked out on the real
/// folders. The two differ when the path goes up after a link, which the system follows first.
fn from_project(root: &Path, path: &Path) -> Option<String> {
    let leads = |file: &String| why_not(file).is_none() && same_place(&root.join(file), path);
    let written = relative_path(root, path);
    if leads(&written) && !written.starts_with("..") {
        return Some(written);
    }
    let real = || {
        let (root, folder) = (canonicalize(root).ok()?, canonicalize(path.parent()?).ok()?);
        Some(relative_path(&root, &folder.join(path.file_name()?)))
    };
    real().filter(leads)
}

/// Why `file` is no path of a document that is the same on every machine; `None` when it is one.
fn why_not(file: &str) -> Option<&'static str> {
    let drive = file.as_bytes().get(1) == Some(&b':');
    if file.trim().is_empty() {
        Some("it names no file")
    } else if file.starts_with('/') || file.starts_with("\\\\") || drive {
        Some(UNREACHABLE)
    } else if file.contains('\\') {
        Some("its path has a \"\\\"; write \"/\" between the folders")
    } else if !plain(file) || file.contains(char::REPLACEMENT_CHARACTER) {
        Some("its name has a character that is not shown")
    } else {
        None
    }
}

/// The document the committed config of the project names. In another layer the key does not
/// count, since everybody works from one document. A value that names none counts as not set;
/// `warn` gets the reason, and no command stops over it.
pub fn document(root: &Path, warn: &mut dyn FnMut(String)) -> Option<Document> {
    for scope in [Scope::Global, Scope::Local] {
        let file = config_file_for(scope, root);
        if value_in(&file).is_some() {
            warn(format!(
                "dfw: ignored {} in {} (only the committed config of the project sets it)",
                key::REQUIREMENTS_FILE,
                file.display()
            ));
        }
    }
    let config = config_file_for(Scope::Project, root);
    let value = value_in(&config)?;
    let why = match value.as_str() {
        None => "it is no text",
        Some(file) => match why_not(file) {
            Some(why) => why,
            None => return Some(Document::at(root, file)),
        },
    };
    warn(format!(
        "dfw: ignored {} in {}: {why}. It is the path of the document from the project, such as docs/prd.md.",
        key::REQUIREMENTS_FILE,
        config.display()
    ));
    None
}

/// Refuse what `dfw config set` would write under the key and dfw would then ignore. `null` takes
/// the document away again, in every layer.
pub fn check_setting(scope: Scope, value: &Value) -> Result<(), DfwError> {
    if value.is_null() {
        return Ok(());
    }
    if scope != Scope::Project {
        return Err(DfwError::new(format!(
            "{} is a setting of the project, the same for everybody: leave out --global and --local.",
            key::REQUIREMENTS_FILE
        )));
    }
    let why = match value.as_str() {
        None => Some("it is no text"),
        Some(file) => why_not(file),
    };
    why.map_or(Ok(()), |why| {
        Err(DfwError::new(format!(
            "{}: {why}. Give the path of the document from the project, such as docs/prd.md.",
            key::REQUIREMENTS_FILE
        )))
    })
}

/// The key in one config file. A file that cannot be read has none: the commands that need the
/// config name what is broken in it.
fn value_in(config: &Path) -> Option<Value> {
    if !config.is_file() {
        return None;
    }
    let config = read_json(config, None).ok()?;
    config
        .get(key::REQUIREMENTS)?
        .get(key::FILE)
        .filter(|value| !value.is_null())
        .cloned()
}

/// `PRODUCT.md` of a project that starts from the document `file`.
pub fn product_page(places: &Places, file: &str) -> Result<String, DfwError> {
    Ok(crate::assets::template_text(places, "PRODUCT.from.md")?.replace(PLACE, file))
}

/// `DESIGN.md` of such a project: the usual one with a section for what the document leaves open.
pub fn design_page(places: &Places, usual: &str, file: &str) -> Result<String, DfwError> {
    let inputs = crate::assets::template_text(places, "DESIGN.inputs.md")?.replace(PLACE, file);
    Ok(usual.replacen(DIRECTION, &format!("{inputs}\n{DIRECTION}"), 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{test_dir, write_json};
    use serde_json::json;
    use std::fs;

    const PRD: &str = "docs/prd.md";
    const TEXT: &str = "# The shop\n";

    fn project(label: &str) -> TestDir {
        let base = test_dir(label);
        for folder in ["shop/docs", "beside"] {
            fs::create_dir_all(base.join(folder)).unwrap();
        }
        fs::write(base.join("shop").join(PRD), TEXT).unwrap();
        fs::write(base.join("beside/prd.md"), TEXT).unwrap();
        base
    }

    fn set(root: &Path, scope: Scope, file: Value) {
        let config = json!({ (key::REQUIREMENTS): { (key::FILE): file } });
        write_json(&config_file_for(scope, root), &config).unwrap();
    }

    #[test]
    fn a_document_is_recorded_from_the_project() {
        let base = project("requirements-recorded");
        let root = base.join("shop");
        let native: std::path::PathBuf = PRD.split('/').collect();
        assert_eq!(recorded(&root, &root.join(native)).unwrap(), PRD);
        let round = root.join("docs").join("..").join(PRD);
        assert_eq!(recorded(&root, &round).unwrap(), PRD);
        let outside = recorded(&root, &base.join("beside").join("prd.md")).unwrap();
        assert_eq!(outside, "../beside/prd.md");
        set(&root, Scope::Project, outside.into());
        let found = document(&root, &mut |why| panic!("{why}")).unwrap();
        assert!(found.found && found.outside, "{found:?}");
    }

    #[test]
    fn what_is_no_document_is_refused() {
        let base = project("requirements-refused");
        let root = base.join("shop");
        let empty = "empty.md";
        fs::write(root.join(empty), "").unwrap();
        for (path, why) in [
            ("none.md", "No file"),
            ("docs", "is not a file"),
            (empty, "is empty"),
        ] {
            let refused = recorded(&root, &root.join(path)).unwrap_err();
            assert!(refused.message().contains(why), "{}", refused.message());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_only_to_leave_the_project() {
        const BESIDE: &str = "beside/prd.md";
        let base = project("requirements-links");
        let (shop, linked, project_link) = ("shop", "linked/prd.md", "deep/er/project");
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(base.join(to), base.join(at));
        fs::create_dir_all(base.join("deep/er")).unwrap();
        link("beside", "shop/linked").unwrap();
        link(shop, project_link).unwrap();
        let root = base.join(project_link);
        let inside = recorded(&root, &root.join(linked)).unwrap();
        assert_eq!(inside, linked);
        assert_eq!(recorded(&root, &base.join(shop).join(PRD)).unwrap(), PRD);
        let outside = recorded(&root, &base.join(BESIDE)).unwrap();
        assert!(root.join(&outside).is_file(), "{outside}");
        // Up after a link: the system is in the folder the link leads to.
        let sub = "beside/sub";
        fs::create_dir_all(base.join(sub)).unwrap();
        link(sub, "shop/up").unwrap();
        fs::write(base.join("shop/prd.md"), TEXT).unwrap();
        let up = recorded(&root, &root.join("up/../prd.md")).unwrap();
        assert!(same_place(&root.join(&up), &base.join(BESIDE)), "{up}");
        set(&root, Scope::Project, linked.into());
        let through = document(&root, &mut |why| panic!("{why}")).unwrap();
        assert!(through.found && through.outside, "{through:?}");
    }

    #[test]
    fn a_value_that_names_no_document_counts_as_not_set() {
        let base = project("requirements-values");
        let root = base.join("shop");
        for bad in [
            json!(7),
            json!(" "),
            json!("/srv/prd.md"),
            json!("C:/prd.md"),
            json!("\\\\server\\share\\prd.md"),
            json!("docs\\prd.md"),
            json!("docs/\u{202e}prd.md"),
            json!("docs/a\nb.md"),
        ] {
            assert!(check_setting(Scope::Project, &bad).is_err(), "{bad}");
            set(&root, Scope::Project, bad.clone());
            let mut warnings = Vec::new();
            assert_eq!(
                document(&root, &mut |why| warnings.push(why)),
                None,
                "{bad}"
            );
            assert_eq!(warnings.len(), 1, "{warnings:?}");
        }
        assert!(check_setting(Scope::Project, &PRD.into()).is_ok());
        assert!(check_setting(Scope::Local, &PRD.into()).is_err());
        assert!(check_setting(Scope::Local, &Value::Null).is_ok());
        set(&root, Scope::Project, "docs/moved.md".into());
        let moved = document(&root, &mut |why| panic!("{why}")).unwrap();
        assert!(!moved.found && !moved.outside);
    }

    #[test]
    fn only_the_committed_config_names_it() {
        let base = project("requirements-layers");
        let root = base.join("shop");
        set(&root, Scope::Local, PRD.into());
        let mut warnings = Vec::new();
        assert_eq!(document(&root, &mut |why| warnings.push(why)), None);
        assert!(warnings[0].contains(key::REQUIREMENTS_FILE), "{warnings:?}");
        fs::write(config_file_for(Scope::Project, &root), "{ broken").unwrap();
        assert_eq!(document(&root, &mut |_| ()), None);
    }

    #[test]
    fn the_pages_name_the_document() {
        let places = Places::in_folder("ui/design");
        let usual = crate::assets::template_text(&places, "DESIGN.md").unwrap();
        let design = design_page(&places, &usual, PRD).unwrap();
        assert!(design.contains("under ui/design/assets/"), "{design}");
        let at = |part: &str| design.find(part).unwrap();
        assert!(at("## Inputs the requirements do not give") < at(DIRECTION));
        for page in [product_page(&places, PRD).unwrap(), design] {
            assert!(page.contains(PRD) && !page.contains(PLACE), "{page}");
        }
    }
}
