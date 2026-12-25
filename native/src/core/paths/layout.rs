//! The layout of a project: the names of its folders and files, one home for every path
//! `dfw` reads or writes in a project. The binary tests build their fixture paths from it too
//! (`dfw::testing::layout`).

/// Names of the folders and files of a project, one level each: what a `join` takes. A tokens
/// folder (`design/tokens`, or an approved copy of it) holds [`file::TOKENS_JSON`],
/// [`file::TOKENS_CSS`] and [`file::THEMES`]; a snapshot (`design/approved/v1`) holds a copy of
/// `design/` and [`file::APPROVAL_LOCK`]; `.dfw/penpot` holds the `PENPOT_*` files.
pub mod file {
    pub const DESIGN: &str = "design";
    pub const SYSTEM: &str = "system";
    pub const TOKENS: &str = "tokens";
    pub const COMPONENTS: &str = "components";
    pub const ICONS: &str = "icons";
    pub const THEMES: &str = "themes";
    pub const HEAD: &str = "head.html";
    pub const STYLE: &str = "style.json";
    pub const INVENTORY: &str = "inventory.json";
    pub const COMPONENTS_CSS: &str = "components.css";
    pub const TOKENS_JSON: &str = "tokens.json";
    pub const TOKENS_CSS: &str = "tokens.css";
    /// The design manifest.
    pub const MANIFEST: &str = "design.json";
    pub const SCREENS: &str = "screens";
    pub const STYLES: &str = "styles";
    pub const BASE_CSS: &str = "base.css";
    /// Brand images: logos, ornaments, photography.
    pub const ASSETS: &str = "assets";
    /// Frozen snapshots, one folder per version.
    pub const APPROVED: &str = "approved";
    pub const HANDOFF: &str = "handoff";
    /// The hashes of a snapshot's files.
    pub const APPROVAL_LOCK: &str = "approval.lock.json";
    /// The history of the approvals, in [`DESIGN`].
    pub const CHANGELOG: &str = "CHANGELOG.md";
    /// The links and the implementation status of the screens, in [`DESIGN`].
    pub const TRACKING: &str = "tracking.json";

    /// The workflow folder.
    pub const DFW: &str = ".dfw";
    /// The manifest of a JavaScript project: its dependencies and scripts.
    pub const PACKAGE_JSON: &str = "package.json";
    pub const STATE: &str = "state.json";
    /// The project config in `.dfw`, and the global config in the dfw home.
    pub const CONFIG: &str = "config.json";
    pub const CONFIG_LOCAL: &str = "config.local.json";
    /// The Impeccable engine's verification stamp, in the dfw home.
    pub const ENGINE_VERIFIED: &str = "engine-verified.json";
    /// The installed dfw binaries, in the dfw home (`bin/<version>/dfw`).
    pub const BIN: &str = "bin";
    pub const DECISIONS: &str = "decisions.jsonl";
    /// In a code repository: where its design project is (`core::link`).
    pub const LINK: &str = "link.json";
    pub const STACK: &str = "stack.json";
    pub const STUDIO: &str = "studio.json";
    pub const STUDIO_LOG: &str = "studio.log";
    pub const REVIEW: &str = "review.json";
    pub const REVIEW_LOG: &str = "review.log";
    pub const REVIEWS: &str = "reviews";
    /// The comment ids already handed to the agent, in [`REVIEWS`].
    pub const REVIEWS_DELIVERED: &str = ".delivered.json";
    /// Whether an agent session listens for comments, in [`REVIEWS`].
    pub const REVIEWS_LISTENING: &str = ".listening.json";
    /// The lock folder of [`REVIEWS`] (`core::lock`).
    pub const REVIEWS_LOCK: &str = ".lock";
    /// The file in a lock folder that names who holds it (`core::lock`).
    pub const LOCK_OWNER: &str = "owner";
    pub const CHECKS: &str = "checks";
    /// The setup page written in [`CHECKS`].
    pub const SETUP_PAGE: &str = "setup.html";
    pub const BUILD: &str = "build";
    pub const SHOTS: &str = "shots";
    /// The undo journal of direct edits.
    pub const EDITS: &str = "edits";
    pub const PRESENCE: &str = "presence.json";
    pub const LAYOUT_CACHE: &str = "layout-cache.json";
    /// The lock of [`LAYOUT_CACHE`] (`core::lock`).
    pub const LAYOUT_CACHE_LOCK: &str = "layout-cache.lock";
    pub const GITIGNORE: &str = ".gitignore";
    pub const PENPOT: &str = "penpot";
    pub const PENPOT_EXPORT: &str = "export.json";
    pub const PENPOT_EXPORTS: &str = "exports";
    pub const PENPOT_TOKENS: &str = "tokens.penpot.json";
    pub const PENPOT_TOKENS_IMPORTED: &str = "tokens.from-penpot.json";
    pub const PENPOT_IMPORTED: &str = "imported.json";
    pub const PENPOT_THREADS: &str = "threads.json";
    pub const PENPOT_CHANGES: &str = "changes";
    /// The lock of the Penpot ledgers (`threads.json`, `imported.json`), in `.dfw/penpot`.
    pub const PENPOT_LOCK: &str = ".lock";
    /// The lock of a Penpot export (CLI and Studio), in `.dfw/penpot`.
    pub const PENPOT_EXPORT_LOCK: &str = ".export.lock";
    /// The extension of a JSON file, without its dot.
    pub const JSON_EXT: &str = "json";
    /// Studio screenshots in [`SHOTS`].
    pub const SHOTS_STUDIO: &str = "studio";
    /// Screenshots of a URL in [`SHOTS`].
    pub const SHOTS_URL: &str = "url";
    /// The images of `dfw verify` in [`SHOTS`], a folder for each screen.
    pub const SHOTS_VERIFY: &str = "verify";

    /// The file of the icon `name` (`search.svg`), in [`ICONS`].
    pub fn icon(name: &str) -> String {
        format!("{name}.svg")
    }

    /// The file of the theme `name` (`dark.json`), in [`THEMES`].
    pub fn theme(name: &str) -> String {
        format!("{name}.json")
    }

    /// The master file of the component `name` (`button.html`), in [`COMPONENTS`].
    pub fn master(name: &str) -> String {
        format!("{name}.html")
    }
}

/// The environment variables that name the project folder.
pub mod project_env {
    /// dfw's own, for every host.
    pub const DFW_PROJECT_DIR: &str = "DFW_PROJECT_DIR";
    /// The one Claude Code sets.
    pub const CLAUDE_PROJECT_DIR: &str = "CLAUDE_PROJECT_DIR";
    /// In the order they are read: the first one set wins.
    pub const PROJECT_DIR: [&str; 2] = [DFW_PROJECT_DIR, CLAUDE_PROJECT_DIR];
}

/// The files and folders of the design, named below the design folder, as pages link them
/// (`{base}tokens/tokens.css`) and the manifest writes them. `Places::design` makes the path.
pub mod in_design {
    pub const MANIFEST: &str = "design.json";
    pub const SCREENS: &str = "screens";
    pub const STYLES: &str = "styles";
    pub const BASE_CSS: &str = "styles/base.css";
    pub const APPROVED: &str = "approved";
    pub const ASSETS: &str = "assets";
    pub const HANDOFF: &str = "handoff";
    /// The generated handoff of each screen (`dfw handoff --screens`).
    pub const HANDOFF_SCREENS: &str = "handoff/screens";
    pub const SYSTEM: &str = "system";
    pub const TOKENS: &str = "tokens";
    pub const COMPONENTS: &str = "system/components";
    pub const ICONS: &str = "system/icons";
    pub const THEMES: &str = "tokens/themes";
    pub const HEAD: &str = "system/head.html";
    pub const STYLE: &str = "system/style.json";
    pub const INVENTORY: &str = "system/inventory.json";
    pub const COMPONENTS_CSS: &str = "system/components.css";
    pub const TOKENS_CSS: &str = "tokens/tokens.css";
    pub const TOKENS_JSON: &str = "tokens/tokens.json";
    /// The brief `dfw init` creates and `dfw style match` reads.
    pub const BRIEF: &str = "system/brief.json";
    /// A project's own style guide file (core/workflow/references/phase-direction.md).
    pub const STYLE_SOURCE: &str = "system/style-source.json";
    /// Where `dfw tokens extract` writes its seed by default.
    pub const EXTRACTED_TOKENS: &str = "system/extracted.tokens.json";
    /// The built Design System page.
    pub const SYSTEM_PAGE: &str = "system/index.html";
    /// The lock of the approved version: which files it has, with their hashes.
    pub const APPROVAL_LOCK: &str = "approval.lock.json";
    /// The history of the approvals.
    pub const CHANGELOG: &str = "CHANGELOG.md";
    /// The links of the screens and where their implementation stands.
    pub const TRACKING: &str = "tracking.json";
    /// The records of the approvals: dfw writes them, nobody else.
    pub const RECORDS: [&str; 2] = [APPROVAL_LOCK, CHANGELOG];

    /// The master file `name` (`button.html`).
    pub fn component(name: &str) -> String {
        super::rel::join(COMPONENTS, name)
    }

    /// A file or folder of the screens (`home/a.html`).
    pub fn screen(rest: &str) -> String {
        super::rel::join(SCREENS, rest)
    }

    /// A file or folder of the frozen snapshots (`v1`, `v1/design.json`).
    pub fn approved(rest: &str) -> String {
        super::rel::join(APPROVED, rest)
    }
}

/// The routes of the Studio that more than the Studio names.
pub mod route {
    /// Files of the design folder (`/design/<file>`), wherever that folder is in the project.
    pub const DESIGN: &str = "/design/";
}

/// The canonical product and design documents, by name: they are in the project's root, because
/// Impeccable and Hallmark read them there, and are frozen with the design. `Places::doc` makes the
/// path.
pub mod doc {
    /// The product brief.
    pub const PRODUCT: &str = "PRODUCT.md";
    /// The design notes.
    pub const DESIGN: &str = "DESIGN.md";
    pub const ALL: [&str; 2] = [PRODUCT, DESIGN];
}

/// What lies in `design/` and is not design content, by the first part of its path: what dfw
/// writes about the design. Its one home (`design-files.md`): the hash of an approval, the
/// checks, the Studio and the hooks ask [`is_content`].
pub const NOT_CONTENT: [&str; 5] = [
    file::APPROVED,
    file::HANDOFF,
    file::APPROVAL_LOCK,
    file::CHANGELOG,
    file::TRACKING,
];

/// `.dfw/.gitignore` of a new project: what belongs to one machine. The rest of `.dfw` is committed,
/// with `written.json`, which keeps a clone from replacing the user's edits.
pub fn machine_files() -> String {
    let reviews = |name: &str| rel::join(file::REVIEWS, name);
    let penpot = |name: &str| rel::join(file::PENPOT, name);
    let lines = [
        file::CONFIG_LOCAL.to_string(),
        file::STUDIO.to_string(),
        file::STUDIO_LOG.to_string(),
        file::REVIEW.to_string(),
        file::REVIEW_LOG.to_string(),
        file::PRESENCE.to_string(),
        format!("{}/", file::SHOTS),
        format!("{}/", file::CHECKS),
        file::LAYOUT_CACHE.to_string(),
        file::LAYOUT_CACHE_LOCK.to_string(),
        format!("{}/", file::BUILD),
        format!("{}/", file::EDITS),
        reviews(file::REVIEWS_LOCK),
        reviews(file::REVIEWS_LISTENING),
        reviews(file::REVIEWS_DELIVERED),
        penpot(file::PENPOT_LOCK),
        penpot(file::PENPOT_EXPORT_LOCK),
        // What a process that was stopped leaves: a file or a lock on its way to its name.
        "*.tmp".to_string(),
    ];
    lines.map(|line| line + "\n").concat()
}

/// Files an operating system drops into any folder.
pub const OS_FILES: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// Whether `rel`, a path relative to `design/` with `/`, belongs to the design's content.
pub fn is_content(rel: &str) -> bool {
    let first = rel.split('/').next().unwrap_or_default();
    let name = rel.rsplit('/').next().unwrap_or_default();
    !NOT_CONTENT.contains(&first) && !OS_FILES.contains(&name)
}

/// Project paths relative to the project root, with `/` as messages, output and
/// project-relative targets write them. `ProjectPaths` has the same places as paths.
pub mod rel {
    pub const DFW: &str = ".dfw";
    /// What dfw can make again: approved versions read back from git, one folder each.
    pub const CACHE: &str = ".dfw/cache";
    pub const APPROVED_CACHE: &str = ".dfw/cache/approved";
    pub const STATE: &str = ".dfw/state.json";
    pub const CONFIG: &str = ".dfw/config.json";
    pub const CONFIG_LOCAL: &str = ".dfw/config.local.json";
    pub const DECISIONS: &str = ".dfw/decisions.jsonl";
    pub const STACK: &str = ".dfw/stack.json";
    pub const LINK: &str = ".dfw/link.json";
    pub const REVIEWS: &str = ".dfw/reviews";
    pub const BUILD: &str = ".dfw/build";
    /// The SHA-256 of each design file dfw last wrote whole (`design/written.rs`): a file that
    /// differs from it holds the user's edits.
    pub const WRITTEN: &str = ".dfw/written.json";
    pub const SHOTS: &str = ".dfw/shots";
    pub const EDITS: &str = ".dfw/edits";
    pub const PENPOT: &str = ".dfw/penpot";
    pub const PENPOT_EXPORT: &str = ".dfw/penpot/export.json";
    pub const PENPOT_TOKENS: &str = ".dfw/penpot/tokens.penpot.json";
    /// The files that hold the gates, approvals, decisions, settings and review comments: dfw
    /// commands write them, the agent's own file tools never do (`design-files.md` D11). A
    /// folder of [`GATE_STATE_DIRS`] stands for everything under it.
    pub const GATE_STATE: [&str; 6] = [STATE, CONFIG, CONFIG_LOCAL, DECISIONS, STACK, REVIEWS];
    /// The folders of [`GATE_STATE`].
    pub const GATE_STATE_DIRS: [&str; 1] = [REVIEWS];
    /// Claude Code's settings of a project: `hooks` and `disableAllHooks` in them decide whether
    /// the write gate runs at all.
    pub const HOST_SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
    /// Git's folder of a project.
    pub const GIT: &str = ".git";
    /// Where git keeps the history, which holds the approved versions: its objects and names. The
    /// rest of [`GIT`] (hooks, `info/exclude`, a stale `index.lock`) is not dfw's business.
    pub const GIT_STORE: [&str; 3] = [".git/objects/**", ".git/refs/**", ".git/packed-refs"];

    /// The glob of everything under the folder `dir` (`design/**`).
    pub fn all_under(dir: &str) -> String {
        format!("{dir}/**")
    }

    /// `rest` (one or more `/`-separated parts) inside the folder `dir`.
    pub fn join(dir: &str, rest: &str) -> String {
        format!("{dir}/{rest}")
    }

    /// `rel` is inside the folder `dir` (a `/`-separated project-relative path).
    pub fn under(dir: &str, rel: &str) -> bool {
        inside(dir, rel).is_some()
    }

    /// The part of `rel` inside the folder `dir` (`design/a/b.html` in `design` is `a/b.html`).
    pub fn inside<'a>(dir: &str, rel: &'a str) -> Option<&'a str> {
        rel.strip_prefix(dir)?.strip_prefix('/')
    }
}
