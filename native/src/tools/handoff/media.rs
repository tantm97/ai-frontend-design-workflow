//! What plays or moves in the approved design, for whoever builds it: each file with its size, its
//! length when that can be read, and the screens that show it.

use std::collections::BTreeMap;
use std::path::Path;

use crate::core::error::DfwError;
use crate::core::paths::Project;
use crate::design::media::{length, media, size, Media};
use crate::design::screen_files::Design;

/// `film, 1.4 MB, 0:06`; `None` for a file that does not play.
pub(super) fn facts(path: &Path) -> Option<String> {
    let Media {
        kind,
        bytes,
        seconds,
    } = media(path)?;
    let parts = [Some(kind.name().to_string()), Some(size(bytes))];
    let parts = parts.into_iter().chain([seconds.map(length)]).flatten();
    Some(parts.collect::<Vec<_>>().join(", "))
}

/// The table under the assets of the handoff of `project`, with the empty line before it; nothing
/// for a design that is still and silent.
pub(super) fn media_table(project: &Project) -> Result<String, DfwError> {
    // A version an earlier dfw approved can have a manifest this cannot read: the handoff was
    // written without this list before, and still is.
    let Ok(design) = Design::read(project) else {
        return Ok(String::new());
    };
    let mut rows: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for (id, screen) in design.screens().filter(|(_, s)| !s.is_left_out()) {
        for file in design.files_of(screen)?.files {
            let Some(facts) = facts(&design.folder().join(&file)) else {
                continue;
            };
            let (_, screens) = rows.entry(file).or_insert((facts, Vec::new()));
            screens.push(format!("`{id}`"));
        }
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let rows = rows.iter().map(|(file, (facts, screens))| {
        let (file, screens) = (project.design(file), screens.join(", "));
        format!("| `{file}` | {facts} | {screens} |\n")
    });
    let rows: String = rows.collect();
    Ok(format!("\n\nWhat plays or moves. The app needs the files too, with the poster, the captions and the still version the page names.\n\n| File | What it is | Screens |\n|---|---|---|\n{}", rows.trim_end()))
}
