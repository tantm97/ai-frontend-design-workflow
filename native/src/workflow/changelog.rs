//! `design/CHANGELOG.md`: one entry per approval and per reopening of the design, written by dfw and
//! only ever added to. What is there stays, whoever wrote it: a merge may have put the entries of
//! two branches one after the other, or left its markers.

use std::fs;

use serde_json::Value;

use super::lock::{field, own_lock, short_hash, Lock};
use super::state::{approved_versions, field as state_key};
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, project_paths, Project};
use crate::core::state::screen_names;
pub use crate::core::state::{REOPEN_EVENT, WIDEN_EVENT};
use crate::core::util::write_atomic_inside;

/// The line that says dfw started the file.
const HEADER: &str =
    "<!-- Written by dfw: one entry per approval and per reopening, added at the end. -->";
const TITLE: &str = "# Design change log";

/// The word in the heading of an approval (`## v3 approved, <time>`).
const APPROVED: &str = "approved";

/// The log as it is; `None` when there is none.
fn read(root: &Project) -> Result<Option<String>, DfwError> {
    let file = root.join(root.design(in_design::CHANGELOG));
    if !file.exists() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&fs::read(file)?).into_owned()))
}

fn is_ours(text: &str) -> bool {
    text.lines().any(|line| line.trim_end() == HEADER)
}

/// Refuse a file of that name dfw did not start.
pub fn refuse_foreign(root: &Project) -> Result<(), DfwError> {
    match read(root)? {
        Some(text) if !is_ours(&text) => Err(DfwError::new(format!(
            "{0} is not the change log dfw writes. Rename your file and run the command again: dfw writes its own {0}.",
            root.design(in_design::CHANGELOG)
        ))),
        _ => Ok(()),
    }
}

fn heading(version: &str, word: &str, at: &str) -> String {
    format!("## {version} {word}, {at}")
}

/// The versions the log has an approval of.
pub fn approved_in(root: &Project) -> Result<Vec<String>, DfwError> {
    let text = read(root)?.filter(|text| is_ours(text)).unwrap_or_default();
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut words = line.strip_prefix("## ")?.split(' ');
            let version = words.next()?;
            let word = words.next()?.strip_suffix(',')?;
            (word == APPROVED).then(|| version.to_string())
        })
        .collect())
}

/// The user's words, each line quoted, so none of them is a heading.
fn quoted(words: Option<&Value>) -> Vec<String> {
    let Some(words) = js::truthy_value(words) else {
        return Vec::new();
    };
    let words = js::to_string(Some(words)).replace("\r\n", "\n");
    let lines = words.split(['\n', '\r']).map(|line| format!("> {line}"));
    lines.chain([String::new()]).collect()
}

/// The texts of the list `list`.
fn texts(list: Option<&Value>) -> Option<Vec<String>> {
    let list = list?.as_array()?.iter();
    Some(
        list.filter_map(|f| f.as_str().map(str::to_string))
            .collect(),
    )
}

/// What an entry and `dfw approve G2` say when screens followed the app; `None` when none did.
pub fn caught_up(screens: &[String]) -> Option<String> {
    let names = screen_names(screens);
    (!screens.is_empty()).then(|| format!("Caught up with the implementation: {names}."))
}

/// The screens the lock says followed the app.
pub fn caught_up_in(lock: &Lock) -> Vec<String> {
    let changes = lock.changes.as_ref();
    texts(changes.and_then(|c| c.get(field::CAUGHT_UP))).unwrap_or_default()
}

/// The entry of the approval that made `lock`.
fn approval_entry(lock: &Lock) -> (String, Vec<String>) {
    let at = lock.approved_at.as_deref().unwrap_or_default();
    let mut lines = quoted(lock.note.as_ref());
    let hash = short_hash(&lock.hash);
    let count = lock.files.len();
    let changes = lock.changes.as_ref();
    let since = changes.and_then(|c| c.get(field::SINCE)?.as_str());
    let files = |key: &str| texts(changes?.get(key));
    if let Some(line) = caught_up(&caught_up_in(lock)) {
        lines.extend([line, String::new()]);
    }
    let pruned = files(field::PRUNED).unwrap_or_default();
    let kinds = [field::ADDED, field::CHANGED, field::REMOVED];
    let lists: Option<Vec<Vec<String>>> = kinds.iter().map(|key| files(key)).collect();
    match (since, lists) {
        (None, _) => lines.push(format!("sha256 `{hash}`, the first approval, {count} files.")),
        (Some(since), None) => lines.push(format!(
            "sha256 `{hash}`, {count} files. What changed is not known: the lock of {since} could not be read."
        )),
        (Some(since), Some(lists)) if lists.iter().all(Vec::is_empty) => {
            lines.push(format!("sha256 `{hash}`, no file changed since {since}."));
        }
        (Some(since), Some(lists)) => {
            lines.push(format!("sha256 `{hash}`, changed since {since}:"));
            lines.push(String::new());
            for (kind, files) in kinds.iter().zip(lists) {
                let files = files.iter().filter(|f| !pruned.contains(f));
                lines.extend(files.map(|f| format!("- {kind}: `{f}`")));
            }
        }
    }
    if !pruned.is_empty() {
        lines.extend(["", "Deleted, because they were not chosen:", ""].map(String::from));
        lines.extend(pruned.iter().map(|f| format!("- `{f}`")));
    }
    (heading(&lock.version, APPROVED, at), lines)
}

/// The entry of a reopening, from its event in the state's history.
fn reopening_entry(event: &Value) -> (String, Vec<String>) {
    let text = |key: &str| event.get(key).and_then(Value::as_str).unwrap_or_default();
    let mut lines = quoted(event.get(state_key::REASON));
    lines.push(match event.get(state_key::LOST).and_then(Value::as_str) {
        Some(why) => format!(
            "The approved version was given up: git did not hold it ({why}, sha256 `{}`).",
            text(state_key::HASH)
        ),
        None => format!("The design is a draft of {}.", text(state_key::TO)),
    });
    let follow = texts(event.get(state_key::CATCH_UP)).unwrap_or_default();
    if let Some(line) = lines.last_mut().filter(|_| !follow.is_empty()) {
        let names = screen_names(&follow);
        line.push_str(&format!(
            " The app was changed first; the design is to follow it for: {names}."
        ));
    }
    (
        heading(
            text(state_key::FROM),
            &format!("{REOPEN_EVENT}ed"),
            text(state_key::AT),
        ),
        lines,
    )
}

/// Add an entry at the end, unless the log has its heading.
fn add(root: &Project, (heading, lines): (String, Vec<String>)) -> Result<(), DfwError> {
    refuse_foreign(root)?;
    let mut text = match read(root)? {
        // The bytes that are there stay: they are read again, not taken from the text.
        Some(text) if text.lines().any(|line| line.trim_end() == heading) => return Ok(()),
        Some(_) => fs::read(root.join(root.design(in_design::CHANGELOG)))?,
        None => format!("{HEADER}\n{TITLE}\n").into_bytes(),
    };
    if !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    let entry = format!("\n{heading}\n\n{}\n", lines.join("\n"));
    text.extend(entry.into_bytes());
    write_atomic_inside(root, &root.join(root.design(in_design::CHANGELOG)), text)
}

/// Add the entry of the approval whose lock is beside the design.
pub fn add_approval(root: &Project) -> Result<(), DfwError> {
    match own_lock(&project_paths(root))? {
        Some(lock) => add(root, approval_entry(&lock)),
        None => Ok(()),
    }
}

/// Add the entry of the last reopening in the state's history.
pub fn add_reopening(root: &Project, state: &Value) -> Result<(), DfwError> {
    match last_reopening(state) {
        Some(event) => add(root, reopening_entry(event)),
        None => Ok(()),
    }
}

fn last_reopening(state: &Value) -> Option<&Value> {
    let history = state.get(state_key::HISTORY)?.as_array()?;
    let is =
        |event: &&Value| event.get(state_key::EVENT).and_then(Value::as_str) == Some(REOPEN_EVENT);
    history.iter().rev().find(is)
}

/// Add the entry an interruption left out: of the last approval, and of the reopening after it. A
/// project of 0.6 has no lock beside its design and gets no entries for what it did before.
pub fn catch_up(root: &Project, state: &Value) -> Result<(), DfwError> {
    let Some(lock) = own_lock(&project_paths(root))? else {
        return Ok(());
    };
    let same =
        |a: &Value, key: &str, value: &str| a.get(key).and_then(Value::as_str) == Some(value);
    let approved = approved_versions(state).and_then(Value::as_array);
    // A lock the state does not know is an approval that was not recorded yet.
    let recorded = approved.into_iter().flatten().any(|a| {
        same(a, state_key::VERSION, &lock.version) && same(a, state_key::HASH, &lock.hash)
    });
    if !recorded {
        return Ok(());
    }
    add(root, approval_entry(&lock))?;
    match last_reopening(state).filter(|event| same(event, state_key::FROM, &lock.version)) {
        Some(event) => add(root, reopening_entry(event)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::util::test_dir;
    use serde_json::json;
    use std::path::Path;

    fn log(root: &Path) -> String {
        fs::read_to_string(root.join(rel::CHANGELOG)).unwrap()
    }

    fn reopened(from: &str, reason: &str) -> Value {
        json!({ (state_key::AT): "t", (state_key::EVENT): REOPEN_EVENT, (state_key::FROM): from, (state_key::TO): "v9", (state_key::REASON): reason })
    }

    fn lock(version: &str, changes: Value) -> Lock {
        let doc = json!({ (field::VERSION): version, (field::HASH): "0123456789abcdef", (field::APPROVED_AT): "t", (field::FILES): [], (field::CHANGES): changes });
        Lock::parse(doc.to_string().as_bytes()).unwrap()
    }

    #[test]
    fn a_note_cannot_look_like_an_entry() {
        let root = test_dir("log-note");
        fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        let mut one = lock("v1", json!({ (field::SINCE): null }));
        one.note = Some("ok\r\n## v9 approved, t\r## v8 approved, t\n\nend".into());
        add(&root, approval_entry(&one)).unwrap();
        add(&root, approval_entry(&one)).unwrap();
        assert_eq!(approved_in(&root).unwrap(), ["v1"]);
        assert!(
            log(&root).contains("\n> ok\n> ## v9 approved, t\n> ## v8 approved, t\n> \n> end\n")
        );
    }

    #[test]
    fn an_entry_says_what_the_lock_knows() {
        let said = |changes: Value| approval_entry(&lock("v3", changes)).1.join("\n");
        let since = |added: Value| json!({ (field::SINCE): "v2", (field::ADDED): added, (field::CHANGED): [], (field::REMOVED): [] });
        assert!(said(json!({ (field::SINCE): null })).contains("the first approval"));
        assert!(said(json!({ (field::SINCE): "v2" })).contains("the lock of v2 could not be read"));
        assert!(said(since(json!([]))).ends_with("no file changed since v2."));
        assert!(said(since(json!(["a.css"]))).ends_with("changed since v2:\n\n- added: `a.css`"));
    }

    #[test]
    fn an_entry_says_that_the_design_followed_the_app() {
        const CART: &str = "cart";
        let since = |screens: Value| json!({ (field::SINCE): "v1", (field::ADDED): [], (field::CHANGED): ["a.html"], (field::REMOVED): [], (field::CAUGHT_UP): screens });
        let mut one = lock("v2", since(json!([CART])));
        one.note = Some("larger".into());
        let said = |lock: &Lock| approval_entry(lock).1.join("\n");
        let start = "> larger\n\nCaught up with the implementation: cart.\n\nsha256 ";
        assert!(said(&one).starts_with(start), "{}", said(&one));
        assert!(!said(&lock("v2", since(json!([])))).contains("Caught up"));
        let again = |event: Value| reopening_entry(&event).1.pop().unwrap();
        let mut event = reopened("v1", "x");
        assert_eq!(again(event.clone()), "The design is a draft of v9.");
        event[state_key::CATCH_UP] = json!([CART]);
        const FOLLOWS: &str = " The app was changed first; the design is to follow it for: cart.";
        assert_eq!(
            again(event.clone()),
            format!("The design is a draft of v9.{FOLLOWS}")
        );
        event[state_key::LOST] = "no commit".into();
        let given_up = again(event.clone());
        assert!(given_up.contains("was given up") && given_up.ends_with(FOLLOWS));
        // A name from another project's files is no entry of the log.
        let odd = json!(["x\n\n## v9 approved, now"]);
        event[state_key::CATCH_UP] = odd.clone();
        assert!(again(event).ends_with("follow it for: some screens."));
        let odd = said(&lock("v2", since(odd)));
        assert!(odd.contains("implementation: some screens.") && !odd.contains("v9"));
    }

    /// Conflict markers, a last line without its end, bytes that are no text: all of it stays.
    #[test]
    fn what_is_there_stays_and_the_entry_comes_last() {
        let root = test_dir("log-merged");
        fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        let mut before = format!("<<<<<<< HEAD\r\n{HEADER}\r\n## v3 approved, a\r\n=======\n## v4 approved, b\n>>>>>>> x").into_bytes();
        before.push(0xff);
        fs::write(root.join(rel::CHANGELOG), &before).unwrap();
        assert_eq!(approved_in(&root).unwrap(), ["v3", "v4"]);
        add(&root, reopening_entry(&reopened("v4", "x"))).unwrap();
        let after = fs::read(root.join(rel::CHANGELOG)).unwrap();
        assert!(after.starts_with(&before));
        assert_eq!(
            String::from_utf8_lossy(&after[before.len()..]),
            "\n\n## v4 reopened, t\n\n> x\n\nThe design is a draft of v9.\n"
        );
    }

    #[test]
    fn a_file_dfw_did_not_start_is_not_touched() {
        let root = test_dir("log-foreign");
        fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        const MINE: &str = "# Mine\n## v7 approved, t\n";
        fs::write(root.join(rel::CHANGELOG), MINE).unwrap();
        assert!(approved_in(&root).unwrap().is_empty());
        let err = add(&root, reopening_entry(&reopened("v1", "x"))).unwrap_err();
        assert!(err.message().contains("Rename your file"));
        assert_eq!(log(&root), MINE);
    }
}
