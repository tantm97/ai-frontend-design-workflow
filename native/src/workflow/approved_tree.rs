//! The files of an approved version, in a folder laid out like a project. The current version is the
//! project itself; an older one is written to `.dfw/cache/approved/`. That folder is never
//! trusted: its files are hashed again each time it is used.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::committed::{content_of, listed, places_of, History, Source, Stored};
use super::lock::{check_snapshot_name, fits, short_hash, Lock};
use crate::core::error::DfwError;
use crate::core::paths::{file, rel, Places, Project};
use crate::core::util::{ensure_inside, list_files, unique_suffix, write_atomic_inside};

/// Everything in the folder of the cache is this machine's own.
const IGNORE_ALL: &str = "*\n";

/// The files of an approved version.
pub enum ApprovedTree {
    /// They are in this folder, as in a project.
    At(PathBuf),
    /// A commit holds the version, and only git, with a filter the user configured, can write these
    /// files: what to say.
    Filtered(String),
}

/// The folder with the files of the version `lock`, which `history` found at `source`.
pub fn approved_tree(
    root: &Project,
    history: &History,
    source: &Source,
    lock: &Lock,
) -> Result<ApprovedTree, DfwError> {
    if *source == Source::Design {
        return Ok(ApprovedTree::At(root.to_path_buf()));
    }
    check_snapshot_name(&lock.version)?;
    let name = format!("{}-{}", lock.version, short_hash(&lock.hash));
    let folder = root.join(rel::APPROVED_CACHE).join(&name);
    ensure_inside(root, &folder)?;
    if is_intact(&root.places, &folder, lock)? {
        return Ok(ApprovedTree::At(folder));
    }
    let files = history.files(source, lock)?;
    let filtered: Vec<String> = files
        .iter()
        .filter(|f| !f.approved)
        .map(|f| f.path.clone())
        .collect();
    if let (Source::Commit(at), false) = (source, filtered.is_empty()) {
        return Ok(ApprovedTree::Filtered(format!("dfw starts no filter of git, and git keeps these files of design {} through one:\n{}\nTo get them, let git write the commit into a folder of its own: git worktree add <folder> {}", lock.version, listed(&filtered), at.commit)));
    }
    ignore_cache(root)?;
    let temporary = folder.with_file_name(format!("{name}.{}.tmp", unique_suffix()));
    let written = write_all(root, &temporary, &files)
        .and_then(|()| is_intact(&root.places, &temporary, lock))
        .and_then(|intact| {
            if !intact {
                return Err(DfwError::new(format!("The files of design {} cannot be written to {} as they were approved: this disk does not keep two of their names apart.", lock.version, rel::CACHE)));
            }
            if folder.exists() {
                fs::remove_dir_all(&folder)?;
            }
            Ok(fs::rename(&temporary, &folder)?)
        });
    if let Err(err) = written {
        let _ = fs::remove_dir_all(&temporary);
        // Another dfw may have written the same version in the meantime.
        if !is_intact(&root.places, &folder, lock)? {
            return Err(err);
        }
    }
    Ok(ApprovedTree::At(folder))
}

/// Keep the folder of the cache, and a lock in it that a dfw left behind, out of git. What is there
/// already is the user's, and a link can lead to a folder that is no cache.
pub fn ignore_cache(root: &Project) -> Result<(), DfwError> {
    let cache = root.join(rel::CACHE);
    let file = cache.join(file::GITIGNORE);
    if file.symlink_metadata().is_ok()
        || [&cache, &root.join(rel::DFW)]
            .iter()
            .any(|dir| dir.is_symlink())
    {
        return Ok(());
    }
    write_atomic_inside(root, &file, IGNORE_ALL)
}

fn write_all(root: &Project, folder: &Path, files: &[Stored]) -> Result<(), DfwError> {
    files
        .iter()
        .try_for_each(|f| write_atomic_inside(root, &folder.join(&f.path), &f.bytes))
}

/// Whether `folder` has every file of the version with its content, and no other.
fn is_intact(places: &Places, folder: &Path, lock: &Lock) -> Result<bool, DfwError> {
    let there: BTreeSet<String> = list_files(folder, &[])?.into_iter().collect();
    let mut expected = 0;
    for locked in content_of(lock) {
        expected += 1;
        let path = &places_of(places, &locked.path)[0];
        if !there.contains(path)
            || !fs::read(folder.join(path)).is_ok_and(|bytes| fits(&bytes, &locked.sha256))
        {
            return Ok(false);
        }
    }
    Ok(there.len() == expected)
}
