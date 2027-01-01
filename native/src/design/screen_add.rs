//! `dfw screen add`: one more screen in an existing design, placed next to its siblings.
//!
//! The screen gets an entry in `design/design.json` (after `--after` in its page and in the
//! screen list, else at the end of the page) and a skeleton file made from the screen template,
//! framed like its nearest sibling on the page (the instances that hold the sibling's `page`
//! layout, or its `app-shell`, with every prop, as far as this project has their masters) and
//! with the nearest blueprint layout pattern. The
//! screens that lead to it are only named: where a link goes is a design decision, so their files
//! are left as they are.
//!
//! Read, checks and both writes run under the project's edit lock (`design-files.md` D12); the
//! skeleton is made only under a free name (never replaces a file) and before the manifest, so a
//! failed manifest write never leaves an entry without its file. Refused while the design is
//! approved and locked (G2).

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::js::regex::fixed_regex;
use crate::core::paths::{
    file, in_design, project_paths, resolve_inside, Places, Project, ProjectPaths, SafeName,
};
use crate::core::state::{locked_for_command, open_part, OpenPart};
use crate::core::util::{create_first_free, read_json, write_json_inside};
use crate::design::compose::{attr, load_components, Library};
use crate::design::edit::edit_lock;
use crate::design::html::{
    attr_value, element_at, escape_attr, escape_text, set_attr, Splice, Tag, Token, Tokenizer,
};
use crate::design::manifest::{self, blueprint, key, malformed, Manifest};

/// The id of a screen this command adds: it names a folder of `design/screens/`
/// (`security-privacy.md` S3). No `_` first (a direction exploration has no page) and no `/`.
static SCREEN_ID: LazyLock<Regex> = LazyLock::new(|| fixed_regex(r"^[a-z0-9][a-z0-9-]*$"));

/// The variant the new screen starts with, and its file name.
const FIRST_VARIANT: &str = "a";
/// The label of [`FIRST_VARIANT`].
const FIRST_LABEL: &str = "A";
/// The screen template, in the templates folder.
const TEMPLATE: &str = "screen.html";

/// The parts of the template and of a screen the skeleton reads or sets.
mod part {
    /// A component instance.
    pub const USE: &str = "dfw-use";
    /// The master of an instance (the short form of `component`).
    pub const C: &str = "c";
    /// The master that frames every screen.
    pub const SHELL: &str = "app-shell";
    /// The id every screen gives its shell instance.
    pub const SHELL_ID: &str = "shell";
    /// The page layout master, inside the shell.
    pub const PAGE: &str = "page";
    pub const VARIANT: &str = "variant";
    pub const TITLE: &str = "title";
    /// The prop of a shell that names the active entry of its menu.
    pub const CURRENT: &str = "current";
    pub const HTML: &str = "html";
    pub const LANG: &str = "lang";
    pub const BODY: &str = "body";
    pub const STYLE: &str = "style";
    /// The class of the body `<div>` of a project without a `page` master (the template's style
    /// lays it out).
    pub const BODY_CLASS: &str = "screen-body";
    /// The id suffix of that body (`<screen>.body`).
    pub const BODY_SUFFIX: &str = "body";
    /// One level of indentation of the frame.
    pub const INDENT: &str = "  ";
}

/// The keys of what `dfw screen add --json` prints.
pub mod out_key {
    pub const SCREEN: &str = "screen";
    pub const PAGE: &str = "page";
    /// The screen it follows on its page, or `null` at the end of the page.
    pub const AFTER: &str = "after";
    /// The skeleton file, project-relative.
    pub const FILE: &str = "file";
    /// The screen whose frame (shell and page layout) the skeleton copies, or `null`.
    pub const SHELL_FROM: &str = "shellFrom";
    /// The files that need a `data-dfw-goto` to the new screen, project-relative.
    pub const LINK_FROM: &str = "linkFrom";
}

/// What to add.
#[derive(Debug, Clone, Default)]
pub struct NewScreen {
    pub id: String,
    pub page: String,
    pub after: Option<String>,
    /// The screens that lead to it.
    pub from: Vec<String>,
    pub title: Option<String>,
    pub route: Option<String>,
}

/// What [`add_screen`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub screen: String,
    pub page: String,
    pub after: Option<String>,
    /// The skeleton, `design/screens/<id>/a.html`.
    pub file: String,
    pub shell_from: Option<String>,
    /// The files of the `from` screens, `design/...`.
    pub link_from: Vec<String>,
}

impl Added {
    pub fn to_json(&self) -> Value {
        json!({
            (out_key::SCREEN): self.screen,
            (out_key::PAGE): self.page,
            (out_key::AFTER): self.after,
            (out_key::FILE): self.file,
            (out_key::SHELL_FROM): self.shell_from,
            (out_key::LINK_FROM): self.link_from,
        })
    }
}

/// The refusal while the design is approved and locked.
fn frozen(places: &Places, version: &str, open: Option<&OpenPart>) -> DfwError {
    if let Some(open) = open {
        return DfwError::new(format!(
            "A new screen is outside the open part: {}",
            open.refusal(version, places)
        ));
    }
    DfwError::new(format!(
        "Design v{version} is approved and locked (G2); adding a screen changes the approved design. It needs the user's approval and \"dfw reopen --reason <why>\" first."
    ))
}

/// The ids of a list of screen ids (a page's `screens`), as text.
fn id_list(list: &[Value]) -> Vec<String> {
    list.iter().map(|v| js::to_string(Some(v))).collect()
}

/// Add the screen `new` to the project at `root`.
pub fn add_screen(root: &Project, new: &NewScreen) -> Result<Added, DfwError> {
    let Some(id) = SafeName::matching(&SCREEN_ID, &new.id) else {
        return Err(DfwError::new(format!(
            "Screen id \"{}\" is not valid: use lowercase letters, digits and dashes, starting with a letter or digit (for example order-review).",
            new.id
        )));
    };
    let p = project_paths(root);
    let _held = edit_lock(root)?;
    let mut m = open_manifest(&p)?;
    let known: Vec<String> = Manifest(&m).screens().map(|s| s.id_text()).collect();
    if known.iter().any(|k| k == id.as_str()) {
        return Err(DfwError::new(format!(
            "Screen \"{id}\" already exists in {}. Pick another id, or change that screen.",
            root.design(in_design::MANIFEST)
        )));
    }
    let page_index = find_page(&root.places, &m, &new.page)?;
    let on_page = id_list(manifest::items_checked(
        &root.places,
        m[key::PAGES][page_index].get(key::SCREENS),
        "\"screens\" of a page",
    )?);
    if let Some(after) = &new.after {
        if !on_page.contains(after) {
            return Err(DfwError::new(format!(
                "Screen \"{after}\" is not on page \"{}\" (its screens: {}). Give --after a screen of that page, or leave it out to add at the end.",
                new.page,
                names(&on_page)
            )));
        }
    }
    for from in &new.from {
        if !known.contains(from) {
            return Err(DfwError::new(format!(
                "--from names \"{from}\", which is no screen of {}.",
                root.design(in_design::MANIFEST)
            )));
        }
    }
    let dir = p.screens.join(id.as_str());
    let shown = root.places.screen(&[id.as_str(), &page_file()].join("/"));
    if dir.join(page_file()).exists() {
        return Err(DfwError::new(format!(
            "{shown} already exists. Pick another id, or add that file to {} by hand.",
            root.design(in_design::MANIFEST)
        )));
    }
    let (sibling, layout) =
        sibling_frame(&p.design, &m, &neighbours(&on_page, new.after.as_deref()))?;
    let title = new.title.as_deref().unwrap_or(id.as_str());
    let frame = new_frame(
        sibling.as_ref().map(|(_, frame)| frame),
        &load_components(root)?,
        layout.as_ref().and_then(Value::as_str),
    );
    let frame = own_words(frame, title);
    let link_from = link_files(&root.places, &m, &new.from);
    let skeleton = skeleton(
        &crate::assets::template_text(&root.places, TEMPLATE)?,
        id.as_str(),
        &Skeleton {
            title,
            product: m.get(key::PRODUCT).and_then(Value::as_str),
            lang: m.get(key::LANG).and_then(Value::as_str),
            frame: &frame,
        },
    );
    let entry = entry(id.as_str(), new, layout);
    insert_screen(
        &mut m,
        page_index,
        id.as_str(),
        new.after.as_deref(),
        &on_page,
        entry,
    );
    let name = SafeName::matching(&SCREEN_ID, FIRST_VARIANT);
    create_first_free(
        root,
        &dir,
        HTML_EXT,
        |n| if n == 0 { name.clone() } else { None },
        |_| skeleton.clone().into_bytes(),
    )?;
    write_json_inside(root, &p.manifest, &m)?;
    Ok(Added {
        screen: id.to_string(),
        page: new.page.clone(),
        after: new.after.clone(),
        file: shown,
        shell_from: sibling.map(|(from, _)| from),
        link_from,
    })
}

/// The manifest, read under the edit lock: refused while the design is approved and locked
/// (a paused workflow does not lock), missing, or of the wrong shape.
fn open_manifest(p: &ProjectPaths) -> Result<Value, DfwError> {
    if let Some(version) = locked_for_command(&p.root)? {
        return Err(frozen(&p.places, &version, open_part(&p.root)?.as_ref()));
    }
    if !p.manifest.is_file() {
        return Err(DfwError::new(format!(
            "{} is missing. Run \"dfw init\" first, then add the screen.",
            p.places.design(in_design::MANIFEST)
        )));
    }
    let m = read_json(&p.manifest, None)?;
    if !m.is_object() {
        return Err(malformed(&p.places, "the file must hold a JSON object"));
    }
    Manifest(&m).shape_checked(&p.places)?;
    Ok(m)
}

/// The screens of the page nearest to the new one first: the screen it follows (`after`, else
/// the page's last), then the ones before it, then the ones after it.
fn neighbours(on_page: &[String], after: Option<&str>) -> Vec<String> {
    let at = after
        .and_then(|a| on_page.iter().position(|s| s == a))
        .unwrap_or(on_page.len().saturating_sub(1));
    let before = on_page.iter().take(at + 1).rev();
    before.chain(on_page.iter().skip(at + 1)).cloned().collect()
}

/// A frame and the id of the screen it was read from.
type Framed = (String, Frame);

/// What the new screen takes from its nearest neighbours: the frame of the first one whose first
/// variant file (read only inside `design/`) has an `app-shell` or a `page` instance, with that
/// screen's id, and the first blueprint layout pattern.
fn sibling_frame(
    design: &Path,
    m: &Value,
    neighbours: &[String],
) -> Result<(Option<Framed>, Option<Value>), DfwError> {
    let mut shell = None;
    let mut layout = None;
    for id in neighbours {
        let Some(entry) = Manifest(m).screens().find(|x| &x.id_text() == id) else {
            continue;
        };
        if shell.is_none() {
            shell = entry
                .variants()
                .filter_map(|v| v.file())
                .find(|f| !f.is_empty())
                .and_then(|f| resolve_inside(design, f).ok())
                .filter(|abs| abs.is_file())
                .map(|abs| js::read_text(&abs))
                .transpose()?
                .and_then(|html| frame_of(&html))
                .map(|found| (id.clone(), found));
        }
        if layout.is_none() {
            layout = entry
                .value()
                .get(key::BLUEPRINT)
                .and_then(|b| b.get(blueprint::LAYOUT))
                .filter(|l| l.is_string())
                .cloned();
        }
    }
    Ok((shell, layout))
}

/// The extension of a screen file, without its dot.
const HTML_EXT: &str = "html";

/// The file name of the first variant (`a.html`).
fn page_file() -> String {
    [FIRST_VARIANT, HTML_EXT].join(".")
}

/// The ids as a message lists them.
fn names(ids: &[String]) -> String {
    if ids.is_empty() {
        "none".into()
    } else {
        ids.join(", ")
    }
}

/// The index of the page `page` in `pages`, or an error that lists the pages.
fn find_page(places: &Places, m: &Value, page: &str) -> Result<usize, DfwError> {
    let pages = manifest::items_checked(places, m.get(key::PAGES), "\"pages\"")?;
    if let Some(i) = pages
        .iter()
        .position(|p| p.get(key::ID).and_then(Value::as_str) == Some(page))
    {
        if !pages[i].is_object() {
            return Err(malformed(places, "a page must be an object"));
        }
        return Ok(i);
    }
    let ids: Vec<String> = pages
        .iter()
        .filter_map(|p| p.get(key::ID).and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    Err(DfwError::new(format!(
        "Page \"{page}\" is not in \"pages\" of {} (pages: {}). Use one of them, or add the page (id, title, description) to {} first, after the user agreed to it.",
        places.design(in_design::MANIFEST),
        names(&ids),
        places.design(in_design::MANIFEST)
    )))
}

/// The design files of the screens `from`, project-relative.
fn link_files(places: &Places, m: &Value, from: &[String]) -> Vec<String> {
    let mut files = Vec::new();
    for s in Manifest(m)
        .screens()
        .filter(|s| from.contains(&s.id_text()))
    {
        for f in s
            .variants()
            .filter_map(|v| v.file())
            .filter(|f| !f.is_empty())
        {
            files.push(places.design(f));
        }
    }
    files
}

/// The manifest entry of the new screen.
fn entry(id: &str, new: &NewScreen, layout: Option<Value>) -> Value {
    let mut e = Map::new();
    e.insert(key::ID.into(), json!(id));
    if let Some(title) = &new.title {
        e.insert(key::TITLE.into(), json!(title));
    }
    if let Some(route) = &new.route {
        e.insert(key::ROUTE.into(), json!(route));
    }
    let variant_file = [file::SCREENS, id, &page_file()].join("/");
    e.insert(
        key::VARIANTS.into(),
        json!([{ (key::ID): FIRST_VARIANT, (key::LABEL): FIRST_LABEL, (key::FILE): variant_file }]),
    );
    if let Some(layout) = layout {
        e.insert(
            key::BLUEPRINT.into(),
            json!({ (blueprint::LAYOUT): layout }),
        );
    }
    Value::Object(e)
}

/// Put `entry` in the screen list and `id` in the page: after `after`, else at the end of the
/// page. In the screen list it follows `after`, else the page's last screen, else it goes last.
fn insert_screen(
    m: &mut Value,
    page_index: usize,
    id: &str,
    after: Option<&str>,
    on_page: &[String],
    entry: Value,
) {
    let anchor = after.or_else(|| on_page.last().map(String::as_str));
    if let Some(Value::Object(page)) = m.get_mut(key::PAGES).and_then(|p| p.get_mut(page_index)) {
        let mut list: Vec<Value> = on_page.iter().map(|s| json!(s)).collect();
        let at = after
            .and_then(|a| on_page.iter().position(|s| s == a))
            .map_or(list.len(), |i| i + 1);
        list.insert(at, json!(id));
        page.insert(key::SCREENS.into(), Value::Array(list));
    }
    if !m.get(key::SCREENS).is_some_and(Value::is_array) {
        m[key::SCREENS] = json!([]);
    }
    let Some(Value::Array(screens)) = m.get_mut(key::SCREENS) else {
        return;
    };
    let at = anchor
        .and_then(|a| {
            screens
                .iter()
                .position(|s| s.get(key::ID).and_then(Value::as_str) == Some(a))
        })
        .map_or(screens.len(), |i| i + 1);
    screens.insert(at, entry);
}

/// One instance of the frame a screen sits in (the shell, the page layout): its master and the
/// attributes it is written with, each as its source text (`cart="2"`), without its id.
#[derive(Debug, Clone, PartialEq)]
struct Link {
    master: String,
    attrs: Vec<String>,
}

impl Link {
    /// An instance of `master` with nothing but `c="<master>"` (and `variant` when given).
    fn bare(master: &str, variant: Option<&str>) -> Link {
        let mut attrs = vec![format!("{}=\"{}\"", part::C, escape_attr(master))];
        if let Some(v) = variant {
            attrs.push(format!("{}=\"{}\"", part::VARIANT, escape_attr(v)));
        }
        Link {
            master: master.to_string(),
            attrs,
        }
    }
}

/// The frame of a screen: its instances from the outside in.
type Frame = Vec<Link>;

/// The master of an instance tag (`c`, else `component`); `None` for any other tag.
fn master_of(html: &str, tag: &Tag) -> Option<String> {
    if !tag.is(html, part::USE) {
        return None;
    }
    let value = |name: &str| tag.attr(html, name).map(|a| attr_value(html, a));
    value(part::C).or_else(|| value(attr::COMPONENT))
}

/// The frame of a screen file, read with the tokenizer: the `<dfw-use>` instances that hold its
/// first `page` instance, and that instance (else the ones that hold its first `app-shell`, and
/// the shell), each with every attribute but its id. `None` when the file has neither.
fn frame_of(html: &str) -> Option<Frame> {
    let mut open: Vec<Link> = Vec::new();
    let mut shell: Option<Frame> = None;
    for token in Tokenizer::new(html) {
        match token {
            Token::Open(tag) => {
                let Some(master) = master_of(html, &tag) else {
                    continue;
                };
                let attrs = tag
                    .attrs
                    .iter()
                    .filter(|a| {
                        let name = &html[a.name.clone()];
                        !name.eq_ignore_ascii_case(attr::ID)
                            && !name.eq_ignore_ascii_case(attr::DFW_ID)
                    })
                    .map(|a| html[a.span.clone()].to_string())
                    .collect();
                let link = Link { master, attrs };
                if link.master == part::PAGE {
                    open.push(link);
                    return Some(open);
                }
                if link.master == part::SHELL && shell.is_none() {
                    let mut chain = open.clone();
                    chain.push(link.clone());
                    shell = Some(chain);
                }
                if !tag.self_closing {
                    open.push(link);
                }
            }
            Token::Close(tag) if tag.is(html, part::USE) => {
                open.pop();
            }
            _ => {}
        }
    }
    shell
}

/// The frame of the new screen: the sibling's, without the instances of masters this project
/// does not have; then the `app-shell` and the `page` layout when the project has those masters
/// and the frame lacks them (the page in the blueprint `layout` when that is one of its variants).
fn new_frame(sibling: Option<&Frame>, lib: &Library, layout: Option<&str>) -> Frame {
    let mut frame: Frame = sibling
        .into_iter()
        .flatten()
        .filter(|l| lib.get(Some(&l.master)).is_some())
        .cloned()
        .collect();
    let has = |frame: &Frame, m: &str| frame.iter().any(|l| l.master == m);
    if lib.get(Some(part::SHELL)).is_some() && !has(&frame, part::SHELL) {
        frame.insert(0, Link::bare(part::SHELL, None));
    }
    if let Some(page) = lib.get(Some(part::PAGE)) {
        if !has(&frame, part::PAGE) {
            let variant = layout.filter(|l| page.variants.iter().any(|v| v == l));
            frame.push(Link::bare(part::PAGE, variant));
        }
    }
    frame
}

/// The frame without what the sibling says of itself: a `title` becomes the one of the new screen,
/// and no entry of the menu is active until somebody names it.
fn own_words(mut frame: Frame, title: &str) -> Frame {
    for attr in frame.iter_mut().flat_map(|link| &mut link.attrs) {
        let name = attr.split('=').next().unwrap_or_default().trim();
        let own = if name.eq_ignore_ascii_case(part::TITLE) {
            title
        } else if name.eq_ignore_ascii_case(part::CURRENT) {
            ""
        } else {
            continue;
        };
        *attr = format!("{name}=\"{}\"", escape_attr(own));
    }
    frame
}

/// The id of an instance of the frame: `shell` for the app shell (as every screen names it),
/// `<screen>.<master>` for the others.
fn link_id(id: &str, master: &str) -> String {
    if master == part::SHELL {
        part::SHELL_ID.to_string()
    } else {
        [id, master].join(".")
    }
}

/// The frame as markup; `indent` is the white space in front of its first line. The innermost
/// instance is empty; without a `page` instance an empty body `<div>` (laid out by the
/// template's style) sits inside it.
fn frame_markup(id: &str, frame: &Frame, indent: &str) -> String {
    let pad = |depth: usize| format!("{indent}{}", part::INDENT.repeat(depth));
    let close = format!("</{}>", part::USE);
    let has_page = frame.iter().any(|l| l.master == part::PAGE);
    let mut lines: Vec<String> = Vec::new();
    for (depth, link) in frame.iter().enumerate() {
        let open = format!(
            "<{} {} {}=\"{}\">",
            part::USE,
            link.attrs.join(" "),
            attr::ID,
            link_id(id, &link.master)
        );
        let innermost = depth + 1 == frame.len();
        lines.push(if innermost && has_page {
            format!("{}{open}{close}", pad(depth))
        } else {
            format!("{}{open}", pad(depth))
        });
    }
    if !has_page {
        lines.push(format!(
            "{}<div class=\"{}\" {}=\"{}\"></div>",
            pad(frame.len()),
            part::BODY_CLASS,
            attr::DFW_ID,
            [id, part::BODY_SUFFIX].join(".")
        ));
    }
    let open_left = if has_page {
        frame.len().saturating_sub(1)
    } else {
        frame.len()
    };
    for depth in (0..open_left).rev() {
        lines.push(format!("{}{close}", pad(depth)));
    }
    lines.join("\n").trim_start().to_string()
}

/// What the skeleton is filled with.
struct Skeleton<'a> {
    title: &'a str,
    product: Option<&'a str>,
    lang: Option<&'a str>,
    frame: &'a Frame,
}

/// The head of an idea's file on an exploration, in the place of the template's.
const SKETCH_RULES: &str = "<!--
  dfw idea skeleton: one idea, drawn as a screen people can try on desktop and phone.
  - Make the main interaction work; a little script is fine. Real content.
  - Style it here, with colours, type, space and radii by tokens only (var(--...)), so that a theme changes its look and nothing else.
  - No component masters yet: they are designed for the chosen idea only.
  - Every meaningful element gets a stable, unique data-dfw-id (\"area.element\", lowercase).
-->";

/// The first file of the idea `id` named `title`: the skeleton of a screen that no other screen
/// frames.
pub(super) fn idea_skeleton(
    root: &Project,
    manifest: &Value,
    screen: &str,
    id: &str,
    title: &str,
) -> Result<String, DfwError> {
    let template = crate::assets::template_text(&root.places, TEMPLATE)?;
    // On an exploration there is no design system yet: the rules of the template do not hold.
    let template = match (
        screen.starts_with('_'),
        template.find("<!--"),
        template.find("-->"),
    ) {
        (true, Some(from), Some(to)) => {
            format!("{}{SKETCH_RULES}{}", &template[..from], &template[to + 3..])
        }
        _ => template,
    };
    let frame = own_words(new_frame(None, &load_components(root)?, None), title);
    Ok(skeleton(
        &template,
        id,
        &Skeleton {
            title,
            product: manifest.get(key::PRODUCT).and_then(Value::as_str),
            lang: manifest.get(key::LANG).and_then(Value::as_str),
            frame: &frame,
        },
    ))
}

/// The screen template with the new screen's title, language and frame, by byte splices of the
/// parts found with the tokenizer; every other byte as in the template. The template's frame
/// (its first `<dfw-use>` in the body) is replaced by [`Skeleton::frame`], and its style (the
/// layout of the body `<div>`) is emptied when a `page` instance lays the screen out instead.
fn skeleton(template: &str, id: &str, s: &Skeleton) -> String {
    let mut splices: Vec<Splice> = Vec::new();
    let has_page = s.frame.iter().any(|l| l.master == part::PAGE);
    let mut in_body = false;
    let mut tokens = Tokenizer::new(template);
    while let Some(token) = tokens.next() {
        let Token::Open(tag) = token else { continue };
        if tag.is(template, part::HTML) {
            if let Some(lang) = s.lang.filter(|l| !l.is_empty()) {
                splices.extend(set_attr(template, &tag, part::LANG, Some(lang)));
            }
        } else if tag.is(template, part::TITLE) {
            if let Some(Token::Text(text)) = tokens.clone().next() {
                let title = match s.product.filter(|p| !p.is_empty()) {
                    Some(product) => format!("{} - {product}", s.title),
                    None => s.title.to_string(),
                };
                splices.push(Splice {
                    range: text,
                    text: escape_text(&title),
                });
            }
        } else if tag.is(template, part::STYLE) && has_page {
            if let Some(Token::RawText(css)) = tokens.clone().next() {
                splices.push(Splice {
                    range: css,
                    text: "\n  ".into(),
                });
            }
        } else if tag.is(template, part::BODY) {
            in_body = true;
        } else if in_body && tag.is(template, part::USE) {
            let Some(el) = element_at(template, tag.range.start) else {
                continue;
            };
            let line = template[..el.range.start].rfind('\n').map_or(0, |n| n + 1);
            splices.push(Splice {
                range: el.range.clone(),
                text: frame_markup(id, s.frame, &template[line..el.range.start]),
            });
            break;
        }
    }
    // From the end, so each range still points at the bytes it was computed on.
    splices.sort_by_key(|s| std::cmp::Reverse(s.range.start));
    splices
        .iter()
        .fold(template.to_string(), |text, splice| splice.apply(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::rel;
    use crate::core::util::test_dir;
    use std::fs;

    const LIST: &str = "order-list";
    const DETAIL: &str = "order-detail";
    const REVIEW: &str = "order-review";
    const HISTORY: &str = "order-history";
    const BILLING: &str = "billing";
    const PAGE: &str = "orders";
    const OTHER_PAGE: &str = "settings";
    const ROUTE: &str = "/orders/review";
    /// What a refused id says.
    const NOT_VALID: &str = "not valid";
    const EMPTY_PAGE: &str = "<p></p>";
    /// A sibling: a shell with every kind of prop around a `split` page, with content.
    const LIST_HTML: &str = "<!doctype html><html><body><dfw-use c=\"app-shell\" variant=\"counter\" current=\"orders\" cart='2' id=\"shell\"><dfw-use c=\"page\" variant=\"split\" id=\"list.page\"><dfw-use c=\"text\" id=\"list.title\">Orders</dfw-use></dfw-use></dfw-use></body></html>";
    /// The masters of the test project.
    const SHELL_MASTER: &str = "<dfw-component name=\"app-shell\" variants=\"main counter\" props=\"current cart=0\"><template><div class=\"shell\"><dfw-slot></dfw-slot></div></template></dfw-component>";
    const PAGE_MASTER: &str = "<dfw-component name=\"page\" variants=\"task flow split\"><template><div class=\"page\"><dfw-slot></dfw-slot></div></template></dfw-component>";
    const TEXT_MASTER: &str = "<dfw-component name=\"text\"><template><p class=\"text\"><dfw-slot></dfw-slot></p></template></dfw-component>";

    /// A master file of the test project.
    fn master(root: &Path, name: &str, text: &str) {
        write(
            root,
            &[rel::COMPONENTS, &[name, HTML_EXT].join(".")].join("/"),
            text,
        );
    }

    /// The `<body>` of a skeleton.
    fn body(html: &str) -> &str {
        let start = html.find("<body>").unwrap();
        &html[start..html.find("</body>").unwrap() + "</body>".len()]
    }

    /// The first variant file of the screen `id`, relative to `design/`.
    fn in_design(id: &str) -> String {
        [file::SCREENS, id, &page_file()].join("/")
    }

    /// The same, relative to the project.
    fn in_project(id: &str) -> String {
        rel::design(&in_design(id))
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let f = root.join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, text).unwrap();
    }

    fn project() -> crate::core::test_dir::TestDir {
        let root = test_dir("screen-add");
        write(&root, &in_project(LIST), LIST_HTML);
        write(&root, &in_project(DETAIL), EMPTY_PAGE);
        master(&root, part::SHELL, SHELL_MASTER);
        master(&root, part::PAGE, PAGE_MASTER);
        master(&root, "text", TEXT_MASTER);
        let m = json!({
            "schema": 1, "product": "Shop", "lang": "vi",
            "pages": [{ "id": PAGE, "title": "Orders", "screens": [LIST, DETAIL] }, { "id": OTHER_PAGE, "screens": [] }],
            "screens": [
                { "id": LIST, "variants": [{ "id": "a", "file": in_design(LIST) }], "blueprint": { "layout": "task" } },
                { "id": DETAIL, "variants": [{ "id": "a", "file": in_design(DETAIL) }] }
            ]
        });
        write(
            &root,
            rel::MANIFEST,
            &serde_json::to_string_pretty(&m).unwrap(),
        );
        root
    }

    fn manifest(root: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(root.join(rel::MANIFEST)).unwrap()).unwrap()
    }

    fn req(id: &str) -> NewScreen {
        NewScreen {
            id: id.into(),
            page: PAGE.into(),
            ..NewScreen::default()
        }
    }

    fn files(root: &Project) -> Vec<(String, Vec<u8>)> {
        let design = project_paths(root).design;
        let mut out: Vec<_> = crate::core::util::list_files(&design, &[])
            .unwrap()
            .into_iter()
            .map(|f| {
                let bytes = fs::read(design.join(&f)).unwrap();
                (f, bytes)
            })
            .collect();
        out.sort();
        out
    }

    fn page_screens(m: &Value, page: usize) -> Vec<String> {
        id_list(m["pages"][page]["screens"].as_array().unwrap())
    }

    fn screen_ids(m: &Value) -> Vec<String> {
        m["screens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_screen_added_after_a_sibling_sits_between_it_and_the_next_one() {
        let root = project();
        let list_file = root.join(in_project(LIST));
        let list_before = fs::read(&list_file).unwrap();
        let added = add_screen(
            &root,
            &NewScreen {
                after: Some(LIST.into()),
                from: vec![LIST.into()],
                title: Some("Review <order> & pay".into()),
                route: Some(ROUTE.into()),
                ..req(REVIEW)
            },
        )
        .unwrap();
        let m = manifest(&root);
        assert_eq!(page_screens(&m, 0), [LIST, REVIEW, DETAIL]);
        assert_eq!(screen_ids(&m), [LIST, REVIEW, DETAIL]);
        let e = &m["screens"][1];
        assert_eq!(e["route"], ROUTE);
        assert_eq!(e["variants"][0]["file"], in_design(REVIEW));
        assert_eq!(
            e["blueprint"],
            json!({ "layout": "task" }),
            "the sibling's layout pattern"
        );
        assert_eq!(added.file, in_project(REVIEW));
        assert_eq!(added.link_from, [in_project(LIST)]);
        assert_eq!(added.shell_from.as_deref(), Some(LIST));
        let html = fs::read_to_string(root.join(&added.file)).unwrap();
        assert!(html.contains("<html lang=\"vi\">"), "{html}");
        assert!(
            html.contains("<title>Review &lt;order&gt; &amp; pay - Shop</title>"),
            "{html}"
        );
        // The sibling's frame with every prop as written, its content left out.
        assert_eq!(
            body(&html),
            "<body>\n  <dfw-use c=\"app-shell\" variant=\"counter\" current=\"\" cart='2' id=\"shell\">\n    <dfw-use c=\"page\" variant=\"split\" id=\"order-review.page\"></dfw-use>\n  </dfw-use>\n</body>"
        );
        assert!(
            html.contains("<style>\n  </style>"),
            "the page master lays it out: {html}"
        );
        // The screens that lead to it are named, not edited.
        assert_eq!(fs::read(&list_file).unwrap(), list_before);
    }

    #[test]
    fn the_skeleton_uses_only_masters_of_the_project_and_passes_the_lint() {
        let root = project();
        let added = add_screen(&root, &req(REVIEW)).unwrap();
        let findings =
            crate::design::lint::lint_design(&root, Some(std::slice::from_ref(&added.file)))
                .unwrap()
                .into_iter()
                .filter(|f| f["file"] == added.file)
                .collect::<Vec<_>>();
        assert!(findings.is_empty(), "{findings:?}");
        // Without a page master: the shell holds a body laid out by the skeleton's own style.
        let root = project();
        fs::remove_file(root.join(rel::COMPONENTS).join("page.html")).unwrap();
        let added = add_screen(&root, &req(REVIEW)).unwrap();
        let html = fs::read_to_string(root.join(&added.file)).unwrap();
        assert_eq!(
            body(&html),
            "<body>\n  <dfw-use c=\"app-shell\" variant=\"counter\" current=\"\" cart='2' id=\"shell\">\n    <div class=\"screen-body\" data-dfw-id=\"order-review.body\"></div>\n  </dfw-use>\n</body>"
        );
        assert!(html.contains(".screen-body {"), "{html}");
        // Without any master: only the body.
        let root = project();
        fs::remove_dir_all(root.join(rel::COMPONENTS)).unwrap();
        let added = add_screen(&root, &req(REVIEW)).unwrap();
        let html = fs::read_to_string(root.join(&added.file)).unwrap();
        assert_eq!(
            body(&html),
            "<body>\n  <div class=\"screen-body\" data-dfw-id=\"order-review.body\"></div>\n</body>"
        );
    }

    #[test]
    fn a_frame_without_a_sibling_is_the_projects_shell_and_page_in_the_blueprint_layout() {
        let lib = |names: &[(&str, &str)]| {
            let mut lib = Library::default();
            for (name, text) in names {
                for def in crate::design::compose::parse_component_file(text, name) {
                    lib.insert(def);
                }
            }
            lib
        };
        const PAGE_C: &str = "c=\"page\"";
        let both = lib(&[("s", SHELL_MASTER), ("p", PAGE_MASTER)]);
        let masters = |f: &Frame| f.iter().map(|l| l.master.clone()).collect::<Vec<_>>();
        let none = new_frame(None, &both, Some("task"));
        assert_eq!(masters(&none), [part::SHELL, part::PAGE]);
        assert_eq!(none[1].attrs, [PAGE_C, "variant=\"task\""]);
        // A layout that is no variant of the page master is left to the master's default.
        assert_eq!(new_frame(None, &both, Some("grid"))[1].attrs, [PAGE_C]);
        // A sibling's instance of a master the project lacks is dropped; the shell is added.
        let sibling =
            frame_of("<dfw-use c=\"frame-x\" id=\"x\"><dfw-use c=\"page\" variant=\"flow\">")
                .unwrap();
        assert_eq!(masters(&sibling), ["frame-x", part::PAGE]);
        let f = new_frame(Some(&sibling), &both, None);
        assert_eq!(masters(&f), [part::SHELL, part::PAGE]);
        assert_eq!(f[1].attrs, [PAGE_C, "variant=\"flow\""]);
        assert!(new_frame(Some(&sibling), &Library::default(), None).is_empty());
        let named = frame_of("<dfw-use c=\"page\" title='Orders' current=\"orders\">").unwrap();
        let own = own_words(named, "Say \"yes\"");
        let want = [PAGE_C, "title=\"Say &quot;yes&quot;\"", "current=\"\""];
        assert_eq!(own[0].attrs, want);
    }

    #[test]
    fn the_frame_is_read_with_the_tokenizer() {
        let html = "<!-- <dfw-use c=\"page\" variant=\"old\"> --><dfw-use c='app-shell' current='items' id=\"shell\" data-dfw-id=\"s\"><dfw-use c=\"card\"></dfw-use><div><dfw-use component=\"page\" variant=\"flow\"></dfw-use></div></dfw-use>";
        let frame = frame_of(html).unwrap();
        assert_eq!(
            frame,
            [
                Link {
                    master: part::SHELL.into(),
                    attrs: vec!["c='app-shell'".into(), "current='items'".into()]
                },
                Link {
                    master: part::PAGE.into(),
                    attrs: vec!["component=\"page\"".into(), "variant=\"flow\"".into()]
                }
            ]
        );
        // A shell without a page.
        let frame =
            frame_of("<dfw-use c=\"app-shell\" variant=\"focus\"><p></p></dfw-use>").unwrap();
        assert_eq!(frame.len(), 1);
        assert_eq!(frame_of(EMPTY_PAGE), None);
    }

    #[test]
    fn without_after_the_screen_goes_to_the_end_of_its_page() {
        let root = project();
        let added = add_screen(&root, &req(HISTORY)).unwrap();
        let m = manifest(&root);
        assert_eq!(page_screens(&m, 0), [LIST, DETAIL, HISTORY]);
        assert_eq!(screen_ids(&m), [LIST, DETAIL, HISTORY]);
        assert_eq!(added.after, None);
        assert_eq!(
            added.shell_from.as_deref(),
            Some(LIST),
            "the nearest screen with a shell"
        );
        assert_eq!(
            m[key::SCREENS][2][key::BLUEPRINT],
            json!({ "layout": "task" })
        );
        // An empty page: first on it, last in the screen list.
        add_screen(
            &root,
            &NewScreen {
                page: OTHER_PAGE.into(),
                ..req(BILLING)
            },
        )
        .unwrap();
        let m = manifest(&root);
        assert_eq!(page_screens(&m, 1), [BILLING]);
        assert_eq!(screen_ids(&m)[3], BILLING);
        assert!(m[key::SCREENS][3].get(key::BLUEPRINT).is_none());
    }

    #[test]
    fn refused_input_writes_nothing() {
        let root = project();
        let before = files(&root);
        let cases: Vec<(NewScreen, &str)> = vec![
            (req("../escape"), NOT_VALID),
            (req("_dir"), NOT_VALID),
            (req("a/b"), NOT_VALID),
            (req("Order"), NOT_VALID),
            (req(""), NOT_VALID),
            (req(LIST), "already exists"),
            (
                NewScreen {
                    page: "nope".into(),
                    ..req(REVIEW)
                },
                "pages: orders, settings",
            ),
            (
                NewScreen {
                    page: OTHER_PAGE.into(),
                    after: Some(LIST.into()),
                    ..req(REVIEW)
                },
                "its screens: none",
            ),
            (
                NewScreen {
                    from: vec![BILLING.into()],
                    ..req(REVIEW)
                },
                "--from names \"billing\"",
            ),
        ];
        for (new, says) in cases {
            let err = add_screen(&root, &new).unwrap_err();
            assert!(err.message().contains(says), "{new:?}: {}", err.message());
            assert_eq!(files(&root), before, "{new:?}");
        }
        // A file already there under the new id.
        write(&root, &in_project(REVIEW), "mine");
        let before = files(&root);
        let err = add_screen(&root, &req(REVIEW)).unwrap_err();
        assert!(
            err.message()
                .contains(&format!("{} already exists", in_project(REVIEW))),
            "{}",
            err.message()
        );
        assert_eq!(files(&root), before);
    }

    #[test]
    fn a_locked_design_refuses_until_it_is_reopened() {
        let root = project();
        write(
            &root,
            rel::STATE,
            r#"{"active":true,"design":{"version":2,"locked":true}}"#,
        );
        let before = files(&root);
        let err = add_screen(&root, &req(REVIEW)).unwrap_err();
        assert!(
            err.message()
                .contains("Design v2 is approved and locked (G2)"),
            "{}",
            err.message()
        );
        assert!(err.message().contains("dfw reopen"));
        assert_eq!(files(&root), before);
        // Open for another screen: what is open, and that a new screen needs all of it.
        write(
            &root,
            rel::STATE,
            r#"{"active":true,"design":{"version":2,"locked":true,"open":{"screens":["cart"],"shared":true,"files":[],"folders":[],"manifest":""}}}"#,
        );
        let err = add_screen(&root, &req(REVIEW)).unwrap_err();
        assert!(!err.message().contains("is approved"), "{}", err.message());
        assert!(
            err.message().contains("open only for cart") && err.message().contains("a new screen")
        );
        // After reopen the design is unlocked.
        write(
            &root,
            rel::STATE,
            r#"{"active":true,"design":{"version":3,"locked":false}}"#,
        );
        add_screen(&root, &req(REVIEW)).unwrap();
    }

    #[test]
    fn a_missing_or_malformed_manifest_is_refused() {
        let root = test_dir("screen-add-none");
        assert!(add_screen(&root, &req(REVIEW))
            .unwrap_err()
            .message()
            .contains("dfw init"));
        write(&root, rel::MANIFEST, r#"{"screens":[{"id":7}]}"#);
        let err = add_screen(&root, &req(REVIEW)).unwrap_err();
        assert!(err.message().contains("screens.0.id"), "{}", err.message());
        write(&root, rel::MANIFEST, r#"{"screens":[],"pages":{"x":1}}"#);
        assert!(add_screen(&root, &req(REVIEW)).is_err());
    }

    #[test]
    fn neighbours_are_the_nearest_screens_of_the_page_first() {
        let page: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        assert_eq!(neighbours(&page, Some("b")), ["b", "a", "c", "d"]);
        assert_eq!(neighbours(&page, None), ["d", "c", "b", "a"]);
        assert!(neighbours(&[], None).is_empty());
    }
}
