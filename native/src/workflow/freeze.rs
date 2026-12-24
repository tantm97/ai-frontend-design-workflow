//! Ports `core/lib/freeze.mjs`: design freeze (G2), snapshot verification and re-open for a new version.

use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::git::Git;
use crate::core::js;
use crate::core::paths::{file, project_paths, rel, resolve};
use crate::core::util::{
    copy_files, design_files, ensure_inside, now_iso, sha256, write_json_inside,
};

use super::committed::{listed, standing, Loss, Standing};
use super::decisions::{
    field as decision, record_change, record_override, topic, Accepted, Change, Override, Place,
    MAX_FINDINGS,
};
use super::gates::relative;
use super::lock::{field, snapshot_dir, ROOT_DOCS};
use super::state::field as state_key;
use super::state::phase::{CONCEPTS, DONE, VERIFY};
use super::state::{
    approve_gate, current_approval, gate, push_history, save_state, state_field_error,
};

/// One file of a design hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedFile {
    pub path: String,
    pub sha256: String,
}

/// Result of [`hash_design`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignHash {
    pub files: Vec<HashedFile>,
    pub hash: String,
}

/// `hashDesign(root)`: a hash per file of `design/` (without snapshots and handoff) and of the
/// root documents, and one hash over all of them.
pub fn hash_design(root: &Path) -> Result<DesignHash, DfwError> {
    let design_dir = project_paths(root).design;
    let mut files = Vec::new();
    for rel in design_files(&design_dir)? {
        let sha256 = sha256(fs::read(design_dir.join(&rel))?);
        files.push(HashedFile { path: rel, sha256 });
    }
    for doc in ROOT_DOCS {
        let abs = root.join(doc);
        if abs.exists() {
            files.push(HashedFile {
                path: format!("docs/{doc}"),
                sha256: sha256(fs::read(abs)?),
            });
        }
    }
    let lines: Vec<String> = files
        .iter()
        .map(|f| format!("{}  {}", f.sha256, f.path))
        .collect();
    Ok(DesignHash {
        hash: sha256(lines.join("\n")),
        files,
    })
}

/// Refuse to approve a design that no commit could hold, before anything is checked or written:
/// without git or a repository, with a file git does not take, with a name its line-based input
/// cannot carry, or with two files for one place in the lock.
pub fn require_git_takes_design(root: &Path) -> Result<(), DfwError> {
    let git = Git::open(root)?;
    let p = project_paths(root);
    let mut files: Vec<String> = design_files(&p.design)?
        .iter()
        .map(|f| rel::design(f))
        .collect();
    for doc in ROOT_DOCS.into_iter().filter(|doc| root.join(doc).exists()) {
        let twin = rel::design(&format!("docs/{doc}"));
        if files.contains(&twin) {
            return Err(DfwError::new(format!(
                "{doc} and {twin} would have the same place in the approved version. Rename {twin} and run the command again."
            )));
        }
        files.push(doc.to_string());
    }
    if let Some(odd) = files.iter().find(|f| f.contains(char::is_control)) {
        return Err(DfwError::new(format!(
            "The name of {odd:?} holds a control character. Rename the file and run the command again."
        )));
    }
    let names = git.names(&files)?;
    let mut left_out: Vec<String> = files
        .into_iter()
        .zip(names)
        .filter_map(|(file, name)| name.is_none().then_some(file))
        .collect();
    // They need not exist yet, and they are no design content.
    left_out.extend(git.ignored(&rel::DESIGN_RECORDS)?);
    if left_out.is_empty() {
        return Ok(());
    }
    Err(DfwError::new(format!(
        "git does not take these files, so no commit could hold the approved version:\n{}\n\"git check-ignore -v <file>\" prints the rule that ignores a file: change it, or move the file out of {}/. A file it says nothing about is in another repository or behind a link: put the file itself there.",
        listed(&left_out),
        rel::DESIGN
    )))
}

fn design_of(state: &mut Value) -> Result<&mut Map<String, Value>, DfwError> {
    match state.get_mut(state_key::DESIGN) {
        Some(Value::Object(design)) => Ok(design),
        _ => Err(state_field_error(state_key::DESIGN, "an object")),
    }
}

/// `freezeDesign(root, state, { note })`: copy the design to `design/approved/v<n>/`, write its
/// lock file, lock the design and record G2.
pub fn freeze_design(root: &Path, state: &mut Value, note: Option<Value>) -> Result<(), DfwError> {
    let p = project_paths(root);
    let note = note.filter(|v| js::truthy(v));
    if !p.manifest.exists() {
        return Err(DfwError::new(format!(
            "Cannot freeze: {} does not exist.",
            rel::MANIFEST
        )));
    }
    let design = design_of(state)?;
    let version = format!("v{}", js::to_string(design.get(state_key::VERSION)));
    // The state is the user's file: its version names a folder only in the form freeze writes.
    let dest = snapshot_dir(&p, &version).map_err(|_| {
        DfwError::new(format!(
            "Cannot freeze: design.version in {} is {}, not a whole number. Set it to the number of this design version (1, 2, ...) and run the command again.",
            rel::STATE,
            js::to_string(design.get(state_key::VERSION))
        ))
    })?;
    if design.get(state_key::STATUS).and_then(Value::as_str) == Some("approved") {
        return Err(DfwError::new(format!(
            "Version {version} is already approved. Use \"dfw reopen\" to start a new version."
        )));
    }
    if dest.exists() {
        return Err(DfwError::new(format!(
            "Snapshot {} already exists; refusing to overwrite.",
            relative(&resolve(root), &resolve(&dest))
        )));
    }
    let DesignHash { files, hash } = hash_design(root)?;
    // The snapshot is new: `design/approved` linked out of the project must not receive it.
    ensure_inside(root, &dest)?;
    copy_files(&p.design, &dest, &design_files(&p.design)?)?;
    for doc in ROOT_DOCS {
        let abs = root.join(doc);
        if abs.exists() {
            fs::create_dir_all(dest.join("docs"))?;
            fs::copy(abs, dest.join("docs").join(doc))?;
        }
    }
    let at = now_iso();
    let files: Vec<Value> = files
        .iter()
        .map(|f| json!({ (field::PATH): f.path, (field::SHA256): f.sha256 }))
        .collect();
    let lock = js::object(vec![
        (field::VERSION, Some(version.clone().into())),
        (field::APPROVED_AT, Some(at.clone().into())),
        (field::HASH, Some(hash.clone().into())),
        (field::NOTE, note.clone()),
        (field::FILES, Some(Value::Array(files))),
    ]);
    write_json_inside(root, &dest.join(file::APPROVAL_LOCK), &lock)?;
    design.insert(state_key::STATUS.into(), "approved".into());
    design.insert(state_key::LOCKED.into(), true.into());
    let entry = js::object(vec![
        (state_key::VERSION, Some(version.clone().into())),
        (state_key::HASH, Some(hash.clone().into())),
        (state_key::AT, Some(at.into())),
        (state_key::NOTE, note.clone()),
    ]);
    match design.get_mut(state_key::APPROVED) {
        Some(Value::Array(approved)) => approved.push(entry),
        _ => return Err(state_field_error("design.approved", "a list")),
    }
    let mut extra = Map::new();
    extra.insert(state_key::VERSION.into(), version.into());
    extra.insert(state_key::HASH.into(), hash.into());
    approve_gate(root, state, gate::G2, note, extra)
}

/// The reason of a reopen, when the current version is approved and one is given.
fn reopen_reason(state: &mut Value, reason: Option<Value>) -> Result<Value, DfwError> {
    let Some(reason) = reason.filter(|v| js::truthy(v)) else {
        return Err(DfwError::new(
            "Re-opening an approved design needs --reason (it is recorded as a change proposal).",
        ));
    };
    let design = design_of(state)?;
    if design.get(state_key::STATUS).and_then(Value::as_str) != Some("approved") {
        return Err(DfwError::new(
            "The current design version is not approved; nothing to re-open.",
        ));
    }
    Ok(reason)
}

/// `dfw reopen`: open the approved version again when git (or a copy of 0.6) holds it, or when the
/// user gives it up (`accept_lost`), which is recorded.
pub fn reopen_approved(
    root: &Path,
    state: &mut Value,
    reason: Option<Value>,
    accept_lost: bool,
) -> Result<(), DfwError> {
    let reason = reopen_reason(state, reason)?;
    let loss = match current_approval(state)? {
        None => None,
        Some(approval) => match standing(root, state, &approval)? {
            Standing::Held => None,
            Standing::Lost(loss) if accept_lost => Some(loss),
            Standing::Unfinished(message) | Standing::Lost(Loss { message, .. }) => {
                return Err(DfwError::new(message))
            }
        },
    };
    reopen_design(root, state, Some(reason.clone()), loss.as_ref())?;
    let Some(loss) = loss else {
        return Ok(());
    };
    let files = loss.files.iter().take(MAX_FINDINGS);
    record_override(
        root,
        &Accepted {
            kind: Override::Lost,
            place: Place::Reopen(&loss.version),
            count: loss.files.len(),
            items: files.map(|f| f.as_str().into()).collect(),
            note: Some(&reason),
            details: vec![
                (decision::VERSION, loss.version.as_str().into()),
                (decision::HASH, loss.hash.as_str().into()),
                (decision::WHY, loss.why.as_str().into()),
            ],
        },
    )
}

/// `reopenDesign(root, state, { reason })`: start the next design version as a draft. G2 and G4
/// are cleared; a phase after the design goes back to `concepts`. `loss`: git does not hold the
/// version, and the user gave it up.
fn reopen_design(
    root: &Path,
    state: &mut Value,
    reason: Option<Value>,
    loss: Option<&Loss>,
) -> Result<(), DfwError> {
    let reason = reopen_reason(state, reason)?;
    let design = design_of(state)?;
    let from = design.get(state_key::VERSION).cloned();
    // `from + 1` of JavaScript: a number is added to, text is appended to.
    let next = match &from {
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => Value::from(i + 1),
            None => Value::from(n.as_f64().unwrap_or(f64::NAN) + 1.0),
        },
        other => Value::String(format!("{}1", js::to_string(other.as_ref()))),
    };
    design.insert(state_key::VERSION.into(), next.clone());
    design.insert(state_key::STATUS.into(), "draft".into());
    design.insert(state_key::LOCKED.into(), false.into());
    match state.get_mut(state_key::GATES) {
        Some(Value::Object(gates)) => {
            gates.insert(gate::G2.into(), Value::Null);
            gates.insert(gate::G4.into(), Value::Null);
        }
        _ => return Err(state_field_error(state_key::GATES, "an object")),
    }
    let late = matches!(
        state.get(state_key::PHASE).and_then(Value::as_str),
        Some(VERIFY | DONE)
    );
    if late {
        state[state_key::PHASE] = CONCEPTS.into();
    }
    push_history(
        state,
        js::object(vec![
            (state_key::AT, Some(now_iso().into())),
            (state_key::EVENT, Some("reopen".into())),
            (
                state_key::FROM,
                Some(format!("v{}", js::to_string(from.as_ref())).into()),
            ),
            (
                state_key::TO,
                Some(format!("v{}", js::to_string(Some(&next))).into()),
            ),
            (state_key::REASON, Some(reason.clone())),
            (state_key::LOST, loss.map(|loss| loss.why.as_str().into())),
            (state_key::HASH, loss.map(|loss| loss.hash.as_str().into())),
        ]),
    )?;
    save_state(root, state)?;
    let version = format!("v{}", js::to_string(from.as_ref()));
    record_change(
        root,
        Change {
            topic: topic::REOPEN,
            text: format!("Design {version} re-opened"),
            reason: Some(&reason),
            details: vec![(decision::VERSION, Some(version.into()))],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::{SCREEN, SCREEN_PAGE};
    use crate::core::util::{test_dir, write_json};
    use crate::workflow::lock::verify_snapshot;
    use crate::workflow::state::mode_name::DESIGN;
    use crate::workflow::state::{load_state, new_state};

    /// e: a comment file or snapshot version from input never leaves design/
    /// (tests/unit/node-stable.test.mjs; the snapshot part)
    #[test]
    fn a_snapshot_version_from_input_never_leaves_design() {
        let root = test_dir("freeze-name");
        std::fs::create_dir_all(root.join("snap")).unwrap();
        std::fs::write(root.join("snap/approval.lock.json"), r#"{"files":[]}"#).unwrap();
        for bad in ["../../snap", "v", "v1/../../x", "1", "V1", "v1\n", ""] {
            let err = verify_snapshot(&root, bad).unwrap_err();
            assert_eq!(
                err.report(),
                format!(
                    "Unknown snapshot \"{bad}\". A snapshot is named v<number>, for example v1."
                )
            );
        }
        assert!(verify_snapshot(&root, "v12")
            .unwrap_err()
            .message()
            .starts_with("No approval.lock.json in "));
    }

    /// RV-1: a version in the state that is not a number never names the snapshot folder.
    #[test]
    fn a_version_from_the_state_never_leaves_design_approved() {
        let root = test_dir("freeze-escape");
        fs::create_dir_all(root.join(rel::DESIGN)).unwrap();
        fs::write(root.join(rel::MANIFEST), "{}").unwrap();
        for bad in [
            json!(format!("1/../../../../{ESCAPED}")),
            json!("../x"),
            json!(1.5),
            json!(null),
            json!(""),
        ] {
            let mut s = new_state(DESIGN, "".into()).unwrap();
            s[state_key::DESIGN][state_key::VERSION] = bad.clone();
            let err = freeze_design(&root, &mut s, None).unwrap_err();
            assert!(
                err.message().starts_with(&format!(
                    "Cannot freeze: design.version in {} is ",
                    rel::STATE
                )),
                "{bad}"
            );
            assert_eq!(s[state_key::DESIGN]["status"], "draft", "{bad}");
        }
        /// The folder a version with `..` would name.
        const ESCAPED: &str = "escaped";
        assert!(!root.join(ESCAPED).exists() && !root.parent().unwrap().join(ESCAPED).exists());
        assert!(!root.join(rel::APPROVED).exists());
    }

    /// freeze: snapshot, lock, tamper detection, reopen (tests/unit/dfw.test.mjs)
    #[test]
    fn freeze_snapshot_lock_tamper_detection_reopen() {
        let root = test_dir("freeze");
        let mut s = new_state(DESIGN, "".into()).unwrap();
        s[state_key::GATES]["G1"] = json!({ "approvedAt": "x" });
        s[state_key::PHASE] = CONCEPTS.into();
        save_state(&root, &mut s).unwrap();
        fs::create_dir_all(root.join(rel::screen(SCREEN))).unwrap();
        fs::write(root.join(rel::MANIFEST), r#"{"schema":1,"screens":[]}"#).unwrap();
        fs::write(root.join(rel::screen(SCREEN_PAGE)), "<html></html>").unwrap();
        fs::write(root.join(rel::DESIGN_DOC), "# Design").unwrap();
        let mut s = load_state(&root).unwrap().unwrap();
        freeze_design(&root, &mut s, Some("ok".into())).unwrap();
        let design = &s[state_key::DESIGN];
        assert_eq!(design["status"], "approved");
        assert!(root.join(rel::approved("v1/docs/DESIGN.md")).exists());
        assert!(verify_snapshot(&root, "v1").unwrap().is_empty());
        fs::write(
            root.join(rel::approved("v1/screens/home/a.html")),
            "<html>x</html>",
        )
        .unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap(),
            ["modified: screens/home/a.html"]
        );
        let mut again = load_state(&root).unwrap().unwrap();
        assert!(freeze_design(&root, &mut again, None)
            .unwrap_err()
            .message()
            .contains("already approved"));
        let mut s = load_state(&root).unwrap().unwrap();
        reopen_design(&root, &mut s, Some("client feedback".into()), None).unwrap();
        let design = &s[state_key::DESIGN];
        assert_eq!(design[state_key::VERSION], 2);
        assert_eq!(design["locked"], false);
        assert_eq!(s[state_key::GATES]["G2"], Value::Null);
    }

    #[test]
    fn the_lock_file_and_the_records_have_the_node_shape() {
        let root = test_dir("freeze-shape");
        fs::create_dir_all(root.join(rel::approved("old"))).unwrap();
        fs::create_dir_all(root.join(rel::HANDOFF)).unwrap();
        fs::write(root.join(rel::MANIFEST), "{}").unwrap();
        /// A stylesheet at the top of `design/`.
        const CSS: &str = "b.css";
        /// A handoff file of an earlier version.
        const OLD_HANDOFF: &str = "v0.md";
        fs::write(root.join(rel::design(CSS)), "b").unwrap();
        fs::write(
            root.join(rel::join(rel::HANDOFF, OLD_HANDOFF)),
            "not frozen",
        )
        .unwrap();
        fs::write(root.join(rel::PRODUCT_DOC), "# Product").unwrap();
        let h = hash_design(&root).unwrap();
        let paths: Vec<&str> = h.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, [CSS, file::MANIFEST, "docs/PRODUCT.md"]);
        let lines: Vec<String> = h
            .files
            .iter()
            .map(|f| format!("{}  {}", f.sha256, f.path))
            .collect();
        assert_eq!(h.hash, sha256(lines.join("\n")));

        let mut s = new_state(DESIGN, "".into()).unwrap();
        freeze_design(&root, &mut s, None).unwrap();
        let lock = fs::read_to_string(root.join(rel::approved("v1/approval.lock.json"))).unwrap();
        assert!(lock.starts_with("{\n  \"version\": \"v1\",\n  \"approvedAt\": \""));
        assert!(!lock.contains("\"note\""), "no note, no field");
        assert!(!root.join(rel::approved("v1/handoff")).exists());
        assert_eq!(s[state_key::GATES]["G2"]["hash"], h.hash.as_str());
        /// The field of an approval record and of a history entry that names the version.
        const VERSION: &str = "version";
        assert_eq!(s[state_key::DESIGN][state_key::APPROVED][0][VERSION], "v1");
        let last = s[state_key::HISTORY].as_array().unwrap().last().unwrap();
        assert_eq!(last["gate"], "G2");
        assert_eq!(last[VERSION], "v1");

        fs::write(root.join(rel::approved("v1/extra.txt")), "x").unwrap();
        fs::remove_file(root.join(rel::approved("v1/b.css"))).unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap(),
            ["missing: b.css", "added: extra.txt"]
        );
        assert!(verify_snapshot(&root, "v9")
            .unwrap_err()
            .message()
            .starts_with("No approval.lock.json in "));
        let mut draft = new_state(DESIGN, "".into()).unwrap();
        assert!(reopen_design(&root, &mut draft, None, None)
            .unwrap_err()
            .message()
            .contains("needs --reason"));
        const REASON: &str = "why";
        assert!(reopen_design(&root, &mut draft, Some(REASON.into()), None)
            .unwrap_err()
            .message()
            .contains("nothing to re-open"));
        s[state_key::PHASE] = VERIFY.into();
        let log = || crate::workflow::decisions::read_decisions(&root).unwrap();
        let before = log().len();
        assert!(reopen_design(&root, &mut s, None, None).is_err());
        assert_eq!(log().len(), before, "a refused reopen records nothing");
        reopen_design(&root, &mut s, Some(REASON.into()), None).unwrap();
        let last = log().pop().unwrap();
        assert_eq!(last[decision::TOPIC], topic::REOPEN);
        assert_eq!(
            last[decision::DECISION],
            format!("Design v1 re-opened - {REASON}")
        );
        assert_eq!(last[decision::VERSION], "v1");
        assert_eq!(s[state_key::PHASE], CONCEPTS);
        let last = s[state_key::HISTORY].as_array().unwrap().last().unwrap();
        assert_eq!(
            (last["from"].as_str(), last["to"].as_str()),
            (Some("v1"), Some("v2"))
        );
    }

    /// Moved from cli/tools (doctor's copy of verifySnapshot).
    #[test]
    fn snapshot_problems_are_missing_modified_and_added() {
        let root = test_dir("doctor-snapshot");
        let dir = project_paths(&root).approved.join("v1");
        fs::create_dir_all(dir.join(file::SCREENS)).unwrap();
        /// A file whose content is what the lock says.
        const KEPT: &str = "kept.html";
        const KEPT_TEXT: &str = "kept";
        /// A file whose content changed since the lock.
        const CHANGED: &str = "screens/changed.html";
        fs::write(dir.join(KEPT), KEPT_TEXT).unwrap();
        fs::write(dir.join(CHANGED), "now").unwrap();
        fs::write(dir.join("extra.css"), "x").unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap_err().message(),
            format!("No approval.lock.json in {}", dir.display())
        );
        write_json(
            &dir.join("approval.lock.json"),
            &json!({ "files": [
                { "path": KEPT, "sha256": sha256(KEPT_TEXT) },
                { "path": CHANGED, "sha256": sha256("before") },
                { "path": "gone.html", "sha256": sha256("gone") },
            ] }),
        )
        .unwrap();
        assert_eq!(
            verify_snapshot(&root, "v1").unwrap(),
            [
                format!("modified: {CHANGED}").as_str(),
                "missing: gone.html",
                "added: extra.css"
            ]
        );
    }
}
