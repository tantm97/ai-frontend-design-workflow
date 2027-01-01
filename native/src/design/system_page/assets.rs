//! The assets and the icons of the page: small pictures with their names, by folder.

use std::path::Path;

use super::text::encode_uri;
use crate::core::error::DfwError;
use crate::core::js;
use crate::core::paths::{in_design, Places};
use crate::core::util::list_files;
use crate::design::html::escape_html as esc;

/// The files shown as pictures.
const PICTURES: [&str; 7] = [".png", ".jpg", ".jpeg", ".svg", ".webp", ".gif", ".avif"];
/// The pictures of one folder that are shown at once; the others are folded.
const SHOWN: usize = 24;

/// The files of `design/assets/`, sorted, without the hidden ones.
pub(super) fn assets(dir: &Path) -> Result<Vec<String>, DfwError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let hidden = |f: &String| f.split('/').any(|part| part.starts_with('.'));
    let mut files = list_files(dir, &[])?;
    files.retain(|f| !hidden(f));
    files.sort_by(|a, b| js::cmp_utf16(a, b));
    Ok(files)
}

/// The assets by folder, the pictures as pictures, or what belongs in `design/assets/`.
pub(super) fn assets_html(places: &Places, files: &[String], design_base: &str) -> String {
    if files.is_empty() {
        return format!("<p class=\"ds-empty\">No assets in {}/ yet (logos, ornaments, photography). Placeholders must be labelled as placeholders.</p>", places.design(in_design::ASSETS));
    }
    let mut folders: Vec<(&str, Vec<&str>)> = Vec::new();
    for f in files {
        let (folder, name) = f.rsplit_once('/').unwrap_or(("", f));
        match folders.iter_mut().find(|(at, _)| *at == folder) {
            Some((_, list)) => list.push(name),
            None => folders.push((folder, vec![name])),
        }
    }
    let mut out = String::from("<p class=\"ds-note\">Brand assets are used as supplied: never redrawn, recoloured or cropped into new marks.</p>");
    for (folder, files) in &folders {
        let (names, others): (Vec<&str>, Vec<&str>) = files.iter().partition(|f| is_picture(f));
        if !folder.is_empty() {
            out.push_str(&format!("<h3>{}</h3>", esc(folder)));
        }
        // The ones in the folded part load when it opens; the others are there for a screenshot.
        let figure = |name: &&str| figure(design_base, folder, name, "");
        let (first, rest) = names.split_at(names.len().min(SHOWN));
        let shown: String = first.iter().map(figure).collect();
        if !shown.is_empty() {
            out.push_str(&format!("<div class=\"ds-assets\">{shown}</div>"));
        }
        if !rest.is_empty() {
            let rest_html: String = rest
                .iter()
                .map(|name| self::figure(design_base, folder, name, " loading=\"lazy\""))
                .collect();
            out.push_str(&format!("<details class=\"ds-dev\" data-dfw-own=\"open\"><summary><b>{} more</b></summary><div class=\"ds-assets\">{rest_html}</div></details>", rest.len()));
        }
        // A program, a font or a film is no picture: only its name.
        if !others.is_empty() {
            let list: Vec<String> = others
                .iter()
                .map(|name| format!("<code>{}</code>", esc(name)))
                .collect();
            out.push_str(&format!(
                "<p class=\"ds-note\">Other files: {}</p>",
                list.join(", ")
            ));
        }
    }
    out
}

fn is_picture(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    PICTURES.iter().any(|ext| lower.ends_with(ext))
}

/// One picture with its name.
fn figure(design_base: &str, folder: &str, name: &str, load: &str) -> String {
    let path = if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    };
    format!(
        "<figure><img src=\"{design_base}{}/{}\" alt=\"\"{load}><figcaption>{}</figcaption></figure>",
        in_design::ASSETS,
        encode_uri(&path),
        esc(name)
    )
}

/// The icon grid, or how to add the first icon.
pub(super) fn icons_html(icons: &[String]) -> String {
    if icons.is_empty() {
        return "<p class=\"ds-empty\">No icons yet. Add them with: dfw icons add &lt;name&gt; …</p>"
            .to_string();
    }
    let cells: String = icons
        .iter()
        .map(|n| {
            format!(
                "<div><dfw-icon name=\"{n}\"></dfw-icon>{n}</div>",
                n = esc(n)
            )
        })
        .collect();
    format!("<div class=\"ds-icons\">{cells}</div>")
}
