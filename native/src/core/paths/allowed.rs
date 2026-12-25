//! Which folders `paths.design` and `paths.docs` may name. The rules are the same on every
//! system, because the config is committed, and they hold for the places an approval records too:
//! people merge that file as well.

use super::layout::{doc, rel};

/// The folder of the documents that is the project itself.
pub const ROOT: &str = ".";
/// Where Impeccable finds `PRODUCT.md` and `DESIGN.md`. It takes one folder for both, and reads no
/// other: `dfw check` would lose its rules about the design system without a word.
pub const DOCS: [&str; 3] = [ROOT, "docs", ".agents/context"];

/// Claude Code's folder in a project.
const CLAUDE: &str = ".claude";

const LONGEST: usize = 200;
/// The names of Windows that are devices in every folder, also with an extension.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
/// The devices that have a number after the name.
const PORTS: [&str; 2] = ["com", "lpt"];

/// Which of the two values cannot be used, and why.
pub fn check(design: &str, docs: &str) -> Result<(), (Key, String)> {
    if let Some(why) = refused_folder(design) {
        return Err((Key::Design, why));
    }
    if !DOCS.contains(&docs) {
        let why = format!(
            "must be one of {}: the design checks read {} and {} in no other folder",
            DOCS.map(|folder| format!("\"{folder}\"")).join(", "),
            doc::PRODUCT,
            doc::DESIGN,
        );
        return Err((Key::Docs, why));
    }
    let (lower, held) = (design.to_lowercase(), docs.to_lowercase());
    if lower == held || rel::under(&lower, &held) {
        let why = format!("holds the folder of the documents, \"{docs}\"");
        return Err((Key::Design, why));
    }
    Ok(())
}

/// The key a refusal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Design,
    Docs,
}

/// A mark that is written after its letter and stands on it: an accent as a character of its own.
pub fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

/// The parts of a Korean syllable after its first, and the signs that are a letter too (ohm,
/// kelvin, angstrom).
fn is_part_or_sign(c: char) -> bool {
    matches!(c, '\u{1161}'..='\u{1175}' | '\u{11a8}'..='\u{11c2}' | '\u{2126}' | '\u{212a}' | '\u{212b}')
}

/// Why the design cannot be in `folder`.
fn refused_folder(folder: &str) -> Option<String> {
    if folder.is_empty() {
        return Some("must name a folder".into());
    }
    if folder.chars().count() > LONGEST {
        return Some(format!("is longer than {LONGEST} characters"));
    }
    // The value becomes a glob of the gate, and a path on every system.
    let bad = |c: char| c.is_control() || "\\:*?[]{}\"<>|".contains(c);
    if let Some(c) = folder.chars().find(|c| bad(*c)) {
        return Some(format!(
            "cannot have {c:?}; it is a path below the project, with \"/\" between its folders"
        ));
    }
    // git on macOS writes such a name composed, so its commits and the config would name two
    // folders. The forms this does not know are refused at the approval, by git's own name.
    if folder.chars().any(|c| is_mark(c) || is_part_or_sign(c)) {
        return Some(
            "has a letter in parts or as a sign, which git can store as another name. Write each letter with its accent as one character, or use a name without accents"
                .into(),
        );
    }
    folder.split('/').find_map(refused_name)
}

/// Why a folder of the path cannot have this name.
fn refused_name(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let stem = lower.split('.').next().unwrap_or_default().trim_end();
    let port = PORTS.iter().find_map(|port| stem.strip_prefix(port));
    let numbered = port.is_some_and(|rest| {
        let mut rest = rest.chars();
        let number = rest.next();
        number.is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c)) && rest.next().is_none()
    });
    if name.is_empty() || name == "." || name == ".." {
        Some("must be a path below the project, without \".\", \"..\" or an empty name".into())
    } else if name.ends_with(['.', ' ']) {
        Some(format!(
            "has a name that ends in a dot or a space ({name:?})"
        ))
    } else if DEVICES.contains(&stem) || numbered {
        Some(format!("has a name that is a device on Windows ({name:?})"))
    } else if [rel::DFW, rel::GIT, CLAUDE].contains(&lower.as_str()) {
        Some(format!("cannot be in {name}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::file;

    const HERE: &str = "ui/design";

    fn why(design: &str, docs: &str) -> Option<(Key, String)> {
        check(design, docs).err()
    }

    #[test]
    fn a_folder_below_the_project_can_hold_the_design() {
        for design in [
            file::DESIGN,
            HERE,
            "docs/design",
            "Thiết kế/ui",
            "a b",
            "console",
            "com10",
            "com",
            ".design",
            "ui/.github",
        ] {
            assert_eq!(why(design, DOCS[1]), None, "{design}");
        }
    }

    /// Each value is refused on every system, whatever it would mean on this one.
    #[test]
    fn a_value_that_leads_elsewhere_is_refused() {
        let long = "x".repeat(LONGEST + 1);
        for design in [
            "",
            ".",
            "..",
            "/",
            "/srv/x",
            "//host/share",
            r"\\host\share",
            r"ui\design",
            "C:/x",
            "c:x",
            "ui:stream",
            "ui/../..",
            "ui/./x",
            "ui//x",
            "ui/",
            "ui/design/",
            "a\nb",
            "a\u{0}b",
            "ui/*",
            "ui?",
            "[a]",
            "{a,b}",
            "a|b",
            "ui.",
            "ui./x",
            "ui /x",
            " ",
            "con",
            "ui/NUL",
            "aux.txt",
            "Com1",
            "lpt9.md",
            "com¹",
            "nul .txt",
            "CONIN$",
            "thie\u{302}\u{301}t/ui",
            "\u{212a}it",
            "\u{1112}\u{1161}\u{11ab}",
            "\u{30ab}\u{3099}",
            ".dfw",
            ".DFW/x",
            ".git",
            "ui/.Git/x",
            ".claude/design",
            &long,
        ] {
            let (key, _) = why(design, ROOT).unwrap_or_else(|| panic!("taken: {design:?}"));
            assert_eq!(key, Key::Design, "{design:?}");
        }
    }

    #[test]
    fn the_documents_are_where_the_checks_read_them() {
        for docs in DOCS {
            assert_eq!(why(HERE, docs), None, "{docs}");
        }
        for docs in ["", "product", "docs/", "Docs", "./docs", "../docs", "ui"] {
            let (key, text) = why(HERE, docs).unwrap();
            assert_eq!(key, Key::Docs);
            assert!(DOCS.iter().all(|folder| text.contains(folder)), "{text}");
        }
    }

    /// Else an approval would hold the documents twice.
    #[test]
    fn the_design_folder_does_not_hold_the_documents() {
        for (design, docs) in [(DOCS[1], DOCS[1]), ("Docs", DOCS[1]), (".agents", DOCS[2])] {
            assert_eq!(why(design, docs).unwrap().0, Key::Design, "{design}");
        }
        assert_eq!(why(DOCS[1], ROOT), None);
    }
}
