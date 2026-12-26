//! Text dfw prints that it did not write: of a file, a host or an argument.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::js::regex::fixed_regex;

static USER: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"(://)([^/\s?#]*)@"));
/// `user:password@host:path`, the short form of ssh.
static SHORT: LazyLock<Regex> =
    LazyLock::new(|| fixed_regex(r#"(^|[\s"'])[^\s:/@"']+:[^\s/]+@([^\s:/@]+:)"#));
static QUERY: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r#"(://[^\s?#]*\?)[^\s#]*[^\s#"']"#));

/// What stands for a secret of an address.
pub const HIDDEN: &str = "***";

/// A control character, a line break of Unicode, or one that turns the order of the text round or is
/// not seen. The joiners U+200C and U+200D belong to words and emoji. The tag characters
/// (U+E0000 to U+E007F) can carry a sentence only an agent reads, so all of them count, also those
/// in the flag of a region (England, Scotland, Wales).
pub fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

/// `text` with what a terminal would act on or not show replaced, and without the secrets of the
/// addresses in it.
pub fn shown(text: &str) -> String {
    without_secrets(&text.replace(is_unseen, "\u{fffd}"))
}

/// `text` with [`HIDDEN`] for the user, password and query of every address in it. A user alone can be
/// a token too; only `git`, the user of every repository over ssh, is none. Not found: a password
/// with white space or an unescaped `/`, `?` or `#`, and a user alone in the short form of ssh.
pub fn without_secrets(text: &str) -> String {
    let text = USER.replace_all(text, |found: &Captures| {
        let name = if &found[2] == "git" { "git" } else { HIDDEN };
        format!("{}{name}@", &found[1])
    });
    let text = SHORT.replace_all(&text, "${1}***@${2}");
    QUERY.replace_all(&text, "${1}***").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_shown_without_its_secrets() {
        for (text, want) in [
            (
                "https://u:SECRET@host/a.git#v1",
                "https://***@host/a.git#v1",
            ),
            ("https://SECRET@host/b", "https://***@host/b"),
            ("https://u:SEC@RET@host/a", "https://***@host/a"),
            ("https://host/a?token=SECRET#v1", "https://host/a?***#v1"),
            ("https://u:SEC'RET@host/c", "https://***@host/c"),
            ("'https://host/a?t=SEC'RET' no", "'https://host/a?***' no"),
            ("from u:SEC'RET@host:a/b.git#v1", "from ***@host:a/b.git#v1"),
            ("git:SECRET@host:a/b.git", "***@host:a/b.git"),
            (
                "add 'https://u:SECRET@host/a' failed: https://SECRET@b/",
                "add 'https://***@host/a' failed: https://***@b/",
            ),
        ] {
            assert_eq!(shown(text), want);
        }
        for same in [
            "ssh://git@host/a.git#v1",
            "git@host:a/b.git",
            "owner/repo@v1",
            "dfw@dfw-marketplace: no",
            "https://host/@scope/a@1",
            "See https://host/a?",
        ] {
            assert_eq!(shown(same), same);
        }
        assert_eq!(shown("a\u{1b}[31m\u{202e}b"), "a\u{fffd}[31m\u{fffd}b");
    }
}
