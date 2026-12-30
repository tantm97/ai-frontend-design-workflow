//! `--session <file>`: the cookies and the local storage of a browser that is signed in, as
//! Playwright saves them (`storageState`), so that a page behind a sign-in can be compared.
//!
//! Whoever has the file is signed in. dfw reads it, gives it to its own browser and forgets it: no
//! message says more of the content than a line number, and nothing of it is written anywhere.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::browser::visit::{Session, Storage};
use crate::core::error::DfwError;
use crate::core::git::Git;
use crate::core::paths::{canonicalize, inside, project_paths, Place, Project};
use crate::core::util::require_regular;

/// The keys of the file.
mod field {
    pub const COOKIES: &str = "cookies";
    pub const ORIGINS: &str = "origins";
    pub const ORIGIN: &str = "origin";
    pub const LOCAL_STORAGE: &str = "localStorage";
    pub const NAME: &str = "name";
    pub const VALUE: &str = "value";
    pub const DOMAIN: &str = "domain";
    pub const PATH: &str = "path";
    pub const EXPIRES: &str = "expires";
    pub const HTTP_ONLY: &str = "httpOnly";
    pub const SECURE: &str = "secure";
    pub const SAME_SITE: &str = "sameSite";
}

const HOW: &str = "Save one from a browser that is signed in, for example with: npx playwright open --save-storage=<file> <address of the app>";

/// Read the session `file`. The text is a warning for the user, when there is one.
pub fn read(root: &Project, file: &Path) -> Result<(Session, Option<String>), DfwError> {
    let shown = file.display();
    let refuse = |why: &str| DfwError::new(format!("The session file {shown} {why}. {HOW}"));
    let real = canonicalize(file).map_err(|_| refuse("cannot be read"))?;
    require_regular(&real)?;
    let paths = project_paths(root);
    let kept = [&paths.design, &paths.dfw];
    let is_outside = |folder: &&PathBuf| matches!(inside(folder, &real), Place::Outside(_));
    if !kept.iter().all(is_outside) {
        return Err(DfwError::new(format!(
            "The session file {shown} is in a folder of the design, which is committed and handed on. Whoever has the file is signed in: keep it outside, where git ignores it."
        )));
    }
    let text = fs::read_to_string(&real).map_err(|_| refuse("cannot be read"))?;
    // The words of the parser can repeat a value.
    let all: Value = serde_json::from_str(&text)
        .map_err(|err| refuse(&format!("is no JSON (line {})", err.line())))?;
    let session = parse(&all).map_err(|at| {
        refuse(&format!("is not of the form {{\"cookies\": [...], \"origins\": [{{\"origin\", \"localStorage\"}}]}}: look at {at}"))
    })?;
    if session.cookies.is_empty() && session.storage.iter().all(|one| one.items.is_empty()) {
        return Err(refuse("has no cookie and no local storage. An app that keeps its sign-in in sessionStorage leaves nothing in such a file: sign in with its \"remember me\", when it has one"));
    }
    let warning = is_tracked(root, &real).then(|| {
        format!(
            "WARNING: git tracks the session file {shown}: whoever can read the repository is signed in with it. End that session in the app, take the file out (git rm --cached) and let git ignore it."
        )
    });
    Ok((session, warning))
}

/// Whether git has the file, in whatever repository it lies. Without git nothing is known, and
/// nothing is said.
fn is_tracked(root: &Project, file: &Path) -> bool {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return false;
    };
    let folder = Project::with(folder, root.places.clone());
    let tracked = Git::open(&folder).and_then(|git| git.tracks(&name.to_string_lossy()));
    tracked.unwrap_or(false)
}

/// The session, or the place in the file that is not as it should be.
fn parse(all: &Value) -> Result<Session, String> {
    let all = all.as_object().ok_or("the whole file")?;
    Ok(Session {
        cookies: each(all, field::COOKIES, cookie)?,
        storage: each(all, field::ORIGINS, storage)?,
    })
}

/// Every entry of the list `name`, which may be missing.
fn each<T>(
    all: &Map<String, Value>,
    name: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, String> {
    let list = match all.get(name) {
        None => &[][..],
        Some(list) => list.as_array().ok_or(name)?.as_slice(),
    };
    let one = |(at, own)| read(own).ok_or_else(|| format!("{name}[{at}]"));
    list.iter().enumerate().map(one).collect()
}

/// A cookie as the browser takes it: only the keys both know.
fn cookie(own: &Value) -> Option<Value> {
    let mut cookie = Map::new();
    for name in [field::NAME, field::VALUE, field::DOMAIN] {
        cookie.insert(name.into(), json!(own.get(name)?.as_str()?));
    }
    let path = own.get(field::PATH).and_then(Value::as_str).unwrap_or("/");
    cookie.insert(field::PATH.into(), json!(path));
    for name in [field::HTTP_ONLY, field::SECURE] {
        if let Some(on) = own.get(name).and_then(Value::as_bool) {
            cookie.insert(name.into(), json!(on));
        }
    }
    // Below zero: it ends with the browser, which is what a cookie without the key does.
    let expires = own.get(field::EXPIRES).and_then(Value::as_f64);
    if let Some(expires) = expires.filter(|expires| *expires >= 0.0) {
        cookie.insert(field::EXPIRES.into(), json!(expires));
    }
    let same_site = own.get(field::SAME_SITE).and_then(Value::as_str);
    if let Some(same_site) = same_site.filter(|own| ["Strict", "Lax", "None"].contains(own)) {
        cookie.insert(field::SAME_SITE.into(), json!(same_site));
    }
    Some(Value::Object(cookie))
}

fn storage(own: &Value) -> Option<Storage> {
    let items = match own.get(field::LOCAL_STORAGE) {
        None => &[][..],
        Some(items) => items.as_array()?.as_slice(),
    };
    let item = |item: &Value| {
        let text = |name: &str| Some(item.get(name)?.as_str()?.to_string());
        Some((text(field::NAME)?, text(field::VALUE)?))
    };
    Some(Storage {
        origin: own.get(field::ORIGIN)?.as_str()?.to_string(),
        items: items.iter().map(item).collect::<Option<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::git::tests as git;
    use crate::core::test_dir::TestDir;
    use crate::core::util::{test_dir, write_atomic};

    const SECRET: &str = "s3cret";
    const FILE: &str = "signed-in.json";

    fn write(root: &TestDir, file: &str, text: &str) -> std::path::PathBuf {
        let file = root.join(file);
        write_atomic(&file, text).unwrap();
        file
    }

    fn saved() -> String {
        json!({
            "cookies": [{ "name": "sid", "value": SECRET, "domain": "localhost", "path": "/", "expires": -1, "httpOnly": true, "secure": false, "sameSite": "Lax", "partitionKey": "x" }],
            "origins": [{ "origin": "http://localhost:3000", "localStorage": [{ "name": "token", "value": SECRET }] }],
        })
        .to_string()
    }

    #[test]
    fn a_saved_session_is_read_with_the_keys_the_browser_knows() {
        let root = test_dir("session-read");
        let (session, warning) = read(&root, &write(&root, FILE, &saved())).unwrap();
        assert_eq!(warning, None);
        let want = json!({ "name": "sid", "value": SECRET, "domain": "localhost", "path": "/", "httpOnly": true, "secure": false, "sameSite": "Lax" });
        assert_eq!(session.cookies, [want]);
        let own = &session.storage[0];
        assert_eq!(own.origin, "http://localhost:3000");
        assert_eq!(own.items, [("token".to_string(), SECRET.to_string())]);
    }

    #[test]
    fn a_file_that_is_no_session_is_refused_without_its_content() {
        let root = test_dir("session-wrong");
        for (text, place) in [
            ("s3cret", "line 1"),
            (r#"{"cookies": "s3cret"}"#, "look at cookies"),
            (
                r#"{"cookies": [{"name": "sid", "value": "s3cret"}]}"#,
                "look at cookies[0]",
            ),
            (
                r#"{"origins": [{"origin": "x"}, {"origin": "x", "localStorage": [{"name": "s3cret"}]}]}"#,
                "look at origins[1]",
            ),
            (r#"["s3cret"]"#, "the whole file"),
            (
                r#"{"cookies": [], "origins": [], "x": "s3cret"}"#,
                "sessionStorage",
            ),
        ] {
            let why = read(&root, &write(&root, FILE, text)).unwrap_err();
            let why = why.message();
            assert!(why.contains(FILE) && !why.contains(SECRET), "{why}");
            assert!(why.contains(place), "{place}: {why}");
        }
        assert!(read(&root, &root.join("gone.json")).is_err());
    }

    #[test]
    fn a_session_among_the_files_of_the_design_is_refused() {
        let root = test_dir("session-place");
        for folder in [rel::DESIGN, rel::DFW] {
            let file = write(&root, &rel::join(folder, FILE), &saved());
            let why = read(&root, &file).unwrap_err();
            assert!(why.message().contains("folder of the design"));
        }
    }

    #[test]
    fn a_session_that_git_tracks_gets_a_warning() {
        let root = git::repository("session-git");
        let file = write(&root, FILE, &saved());
        assert_eq!(read(&root, &file).unwrap().1, None);
        git::user(&root, &["add", FILE]);
        let warning = read(&root, &file).unwrap().1.unwrap();
        assert!(warning.contains(FILE) && !warning.contains(SECRET));
    }
}
