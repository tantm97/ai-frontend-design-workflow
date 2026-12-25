//! A settings file of a host. The user and the host write it, dfw only reads it, and it must never
//! be read as saying nothing when it could not be read: what a host has turned off would then look
//! turned on.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The JSON a host accepts in its settings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Claude Code.
    Json,
    /// Copilot: also comments and a comma after the last entry.
    Relaxed,
}

/// A settings file that is there.
#[derive(Debug, Clone)]
pub struct Settings {
    pub file: PathBuf,
    /// An object; an empty one when the file could not be read.
    pub value: Value,
    /// Why it could not be read.
    pub broken: Option<String>,
}

impl Settings {
    /// The file, or `None` when it is not there.
    pub fn read(file: &Path, dialect: Dialect) -> Option<Settings> {
        let parsed = match fs::read(file) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return None;
            }
            Err(e) => Err(e.to_string()),
            Ok(bytes) => parse(&bytes, dialect),
        };
        let (value, broken) = match parsed {
            Ok(map) => (map, None),
            Err(why) => (Map::new(), Some(why)),
        };
        Some(Settings {
            file: file.to_path_buf(),
            value: Value::Object(value),
            broken,
        })
    }

    /// `<file> cannot be read (<why>)`, when that is so.
    pub fn unreadable(&self) -> Option<String> {
        let why = self.broken.as_ref()?;
        Some(format!("{} cannot be read ({why})", self.file.display()))
    }
}

/// The object in the text of a settings file; a file without any text is an empty one.
fn parse(bytes: &[u8], dialect: Dialect) -> Result<Map<String, Value>, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = match dialect {
        Dialect::Json => text.to_string(),
        Dialect::Relaxed => plain_json(text),
    };
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&text).map_err(|e| e.to_string())? {
        Value::Object(map) => Ok(map),
        _ => Err("not an object".to_string()),
    }
}

/// `text` without its comments and without the commas before a closing bracket. Lines stay where
/// they are, so an error names the right one.
fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // The comma that is dropped when a closing bracket comes next.
    let mut comma: Option<usize> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|c| *c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                out.push(' ');
                let mut star = false;
                for c in chars.by_ref() {
                    if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                    if c == '\n' {
                        out.push(c);
                    }
                }
            }
            _ => {
                if matches!(c, '}' | ']') {
                    if let Some(at) = comma {
                        out.replace_range(at..=at, " ");
                    }
                }
                if c == ',' {
                    comma = Some(out.len());
                } else if !c.is_whitespace() {
                    comma = None;
                }
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::test_dir;
    use serde_json::json;

    #[test]
    fn a_settings_file_is_read_as_its_host_reads_it() {
        let read = |text: &str, dialect| parse(text.as_bytes(), dialect).map(Value::Object);
        let both = |text: &str| (read(text, Dialect::Json), read(text, Dialect::Relaxed));
        let good = Ok(json!({ "a": [1], "b": "x" }));
        let bom = "\u{feff}{\"a\":[1],\"b\":\"x\"}";
        assert_eq!(both(bom), (good.clone(), good.clone()));
        let relaxed = "// one\n{ \"a\": [1, /* , } */ ], // two\n \"b\": \"x\", }";
        let (json, copilot) = both(relaxed);
        assert!(json.is_err());
        assert_eq!(copilot, good);
        // What looks like a comment or a last comma in a text is text.
        let text = r#"{"a":"http://x/*,]*/","b":"\"//,}"}"#;
        let same = Ok(json!({ "a": "http://x/*,]*/", "b": "\"//,}" }));
        assert_eq!(both(text), (same.clone(), same));
        assert_eq!(both(" \n"), (Ok(json!({})), Ok(json!({}))));
        for bad in ["{ broken", "[]", "{,}x", "{\"a\":1,,}", "{} /"] {
            assert!(read(bad, Dialect::Relaxed).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_an_empty_one() {
        let dir = test_dir("host-settings");
        let file = dir.join("settings.json");
        assert!(Settings::read(&file, Dialect::Json).is_none());
        fs::write(&file, "{ broken").unwrap();
        let broken = Settings::read(&file, Dialect::Json).unwrap();
        assert!(broken.unreadable().unwrap().contains("cannot be read"));
        // A folder in its place.
        assert!(Settings::read(&dir, Dialect::Json)
            .unwrap()
            .broken
            .is_some());
        fs::write(&file, "{}").unwrap();
        let empty = Settings::read(&file, Dialect::Json).unwrap();
        assert_eq!(empty.unreadable(), None);
    }
}
