//! A project with its design and its documents at other places (`paths` in `.dfw/config.json`),
//! end to end: the commands that set them, the gate of a locked design, and versions read back.

#![allow(
    clippy::disallowed_methods,
    reason = "binary tests build fixtures with std::fs directly"
)]

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

use dfw::testing::test_dir::TestDir;
use dfw::testing::{fixture, host_id, layout, mcp_names, wire, word};
use layout::{doc, file, rel};
use wire::{input, tool};
use word::{command, flag, hook_name, sub};

#[path = "support/home.rs"]
mod home;
#[path = "support/repo.rs"]
mod repo;
#[path = "support/run.rs"]
mod run;

const DFW: &str = env!("CARGO_BIN_EXE_dfw");
const DESIGN: &str = "paths.design";
const DOCS: &str = "paths.docs";
/// Where the design and the documents are in these tests.
const THERE: &str = "ui/design";
const DOCS_THERE: &str = "docs";
const PAGE: &str = "screens/home/a.html";
const PATHS: &str = "paths";
/// Code of the app beside the design.
const APP: &str = "ui/app.ts";
/// Code of the app in a folder that would be the design's by default.
const TOKENS: &str = "tokens.ts";
const VERSIONS: [&str; 3] = ["v1", "v2", "v3"];
const NEEDED: &str = "0.9.0";
const FROM: &str = "--from";
const PRD: &str = "prd.md";
const REQUIREMENTS: &str = "requirements";
/// What `dfw init --from` says of a `PRODUCT.md` that it did not write.
const STAYS: &str = "was there and stays as it is";
const HOW_TO_OPEN: &str = "dfw reopen --reason";

struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

struct Shop {
    top: TestDir,
    root: PathBuf,
}

impl Shop {
    /// A folder with a repository and no workflow.
    fn empty(label: &str) -> Shop {
        let top = TestDir::new(&format!("places-{label}"));
        let root = top.join("shop");
        fs::create_dir_all(&root).unwrap();
        repo::init(&root);
        Shop { top, root }
    }

    /// A project whose design is a draft in `design`.
    fn draft(label: &str, design: &str, docs: &str) -> Shop {
        let shop = Shop::empty(label);
        if docs != "." {
            shop.runs(&[command::CONFIG, sub::SET, DOCS, docs]);
        }
        shop.with_design(design)
    }

    /// The project with a draft in `design`.
    fn with_design(self, design: &str) -> Shop {
        let shop = self;
        if design != file::DESIGN {
            shop.runs(&[command::CONFIG, sub::SET, DESIGN, design]);
        }
        shop.runs(&[command::INIT]);
        shop.write(&format!("{design}/{PAGE}"), "<main>one</main>");
        let screen = json!({ "id": "home", "title": "Home", "chosen": "a", "variants": [{ "id": "a", "file": PAGE }] });
        let manifest = json!({ "screens": [screen] }).to_string();
        shop.write(&format!("{design}/{}", file::MANIFEST), &manifest);
        shop
    }

    /// The same with v1 approved and committed.
    fn locked(label: &str, design: &str, docs: &str) -> Shop {
        let shop = Shop::draft(label, design, docs);
        shop.approve();
        shop
    }

    fn approve(&self) {
        let accepted = [flag::ACCEPT_FINDINGS, flag::ACCEPT_UNVERIFIED];
        self.runs(&[&[command::APPROVE, "G2", flag::NOTE, "ok"][..], &accepted].concat());
        repo::commit(&self.root);
    }

    fn reopen(&self) {
        self.runs(&[command::REOPEN, flag::REASON, "x"]);
    }

    fn dfw(&self, args: &[&str], stdin: &str) -> Ran {
        let homes = &self.top;
        let mut cmd = home::command(DFW, &self.root, &homes.join(".user"), &homes.join(".home"));
        cmd.args(args);
        let out = run::run(cmd, stdin);
        Ran {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// What a command that has to succeed printed.
    fn runs(&self, args: &[&str]) -> String {
        let ran = self.dfw(args, "");
        assert_eq!(ran.code, 0, "{args:?}: {}{}", ran.stdout, ran.stderr);
        ran.stdout
    }

    /// The error of a command that has to refuse, with each of `parts` in it, and no record changed.
    fn refuses(&self, args: &[&str], parts: &[&str]) {
        let records = || [rel::STATE, rel::CONFIG].map(|f| fs::read(self.root.join(f)).ok());
        let before = records();
        let ran = self.dfw(args, "");
        assert_eq!(ran.code, 1, "{args:?}: {}{}", ran.stdout, ran.stderr);
        for part in parts {
            assert!(
                ran.stderr.contains(part),
                "{args:?}: no {part}: {}",
                ran.stderr
            );
        }
        assert_eq!(records(), before, "{args:?}");
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn json(&self, path: &str) -> Value {
        serde_json::from_slice(&fs::read(self.root.join(path)).unwrap()).unwrap()
    }

    /// The config file as a hand edit or a merge leaves it.
    fn config(&self, paths: &Value) {
        self.write(rel::CONFIG, &json!({ PATHS: paths }).to_string());
    }

    /// The answer of the hook to a tool call, empty when it lets it pass; and its standard error.
    fn hook(&self, name: &str, given: Value) -> (String, String) {
        let payload = json!({ (input::CWD): self.root, (input::TOOL_NAME): name, (input::TOOL_INPUT): given });
        let args = [
            command::HOOK,
            hook_name::PRE_TOOL_USE,
            flag::HOST,
            host_id::CLAUDE,
        ];
        let ran = self.dfw(&args, &payload.to_string());
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        (ran.stdout, ran.stderr)
    }

    /// Whether every way to write `path` is refused, or none; and what the file tool's call said.
    fn closed(&self, path: &str) -> (bool, String) {
        let (file, said) = self.hook(
            "Write",
            json!({ "file_path": self.root.join(path), "content": "x" }),
        );
        let shell = json!({ (input::COMMAND): format!("echo x > {path}") });
        let shell = self.hook(tool::alias::BASH, shell).0;
        let call = json!({
            (mcp_names::key::JSONRPC): "2.0",
            (mcp_names::key::ID): 1,
            (mcp_names::key::METHOD): "tools/call",
            (mcp_names::key::PARAMS): {
                (mcp_names::key::NAME): mcp_names::tool::CAN_WRITE,
                "arguments": { "files": [path], "cwd": self.root },
            },
        });
        let mcp = self.dfw(&[command::MCP], &format!("{call}\n")).stdout;
        let ways = [
            !file.is_empty(),
            !shell.is_empty(),
            mcp.contains("\"isError\":true"),
        ];
        assert!(
            ways.iter().all(|way| *way == ways[0]),
            "{path}: {ways:?} {file}{shell}{mcp}"
        );
        (ways[0], said)
    }

    fn assert_closed(&self, paths: &[&str], what: &str) {
        for path in paths {
            assert!(self.closed(path).0, "{what}: {path} is open");
        }
    }

    fn assert_open(&self, paths: &[&str], what: &str) {
        for path in paths {
            assert!(!self.closed(path).0, "{what}: {path} is closed");
        }
    }

    /// Move a file or folder as the user does.
    fn moves(&self, from: &str, to: &str) {
        let to = self.root.join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.root.join(from), to).unwrap();
    }
}

fn at(design: &str, below: &str) -> String {
    format!("{design}/{below}")
}

#[test]
fn a_locked_design_is_protected_where_it_was_approved() {
    let shop = Shop::locked("gate", THERE, DOCS_THERE);
    let own = [
        at(THERE, PAGE),
        at(THERE, file::APPROVAL_LOCK),
        at(THERE, file::CHANGELOG),
        "UI/Design/screens/new.html".into(),
        at(DOCS_THERE, doc::DESIGN),
        at(DOCS_THERE, doc::PRODUCT),
    ];
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let page = rel::design(fixture::HTML_FILE);
    let approved = "as approved";
    let code = [&rel::design(TOKENS), doc::DESIGN, "docs/guide.md", APP];
    shop.assert_closed(&own, approved);
    shop.assert_open(&code, approved);
    shop.assert_open(&[&at(THERE, "handoff/v1.md")], approved);
    for (paths, also) in [
        (
            json!({ "design": file::DESIGN, "docs": "." }),
            page.as_str(),
        ),
        (
            json!({ "design": "elsewhere", "docs": DOCS_THERE }),
            "elsewhere/a.html",
        ),
        (json!({ "design": "../x" }), rel::STATE),
        (json!({ "design": 4 }), rel::STATE),
        (json!("ui"), rel::STATE),
        (json!({ "design": "ui", "docs": DOCS_THERE }), APP),
    ] {
        shop.config(&paths);
        shop.assert_closed(&own, &paths.to_string());
        shop.assert_closed(&[also], &paths.to_string());
        shop.assert_open(&[fixture::APP_MODULE], &paths.to_string());
    }
    shop.write(rel::CONFIG, "{}");
    shop.assert_closed(&own, "no paths");
    // The gate reads no other file of dfw.
    for other in [rel::DECISIONS, rel::STACK, rel::LINK] {
        let other = shop.root.join(other);
        let _ = fs::remove_file(&other);
        fs::create_dir_all(other).unwrap();
    }
    shop.assert_closed(&own, "no other file");
    shop.write(rel::CONFIG, "<<<<<<< HEAD\n{}\n");
    shop.assert_closed(&own, "a broken config");
    let lists = json!({ PATHS: { "design": "x" }, "gate": { "designPaths": [], "allow": ["ui/**", "docs/**"] } });
    shop.write(rel::CONFIG, &lists.to_string());
    shop.assert_closed(&own, "own lists");
}

/// `gate.allow` has the handoff notes: a config must not make them of the design.
#[test]
fn the_config_makes_no_part_of_a_locked_design_writable() {
    let folder = "ui/handoff";
    let shop = Shop::locked("handoff", folder, ".");
    shop.config(&json!({ "design": "ui" }));
    shop.assert_closed(&[&at(folder, PAGE), "ui/handoff/handoff/../a.html"], "ui");
    shop.assert_open(&["ui/handoff/handoff/v1.md"], "ui");
    let shop = Shop::locked("handoff-screen", file::DESIGN, ".");
    shop.config(&json!({ "design": rel::SCREENS }));
    shop.assert_closed(
        &[
            &rel::screen(&at(file::HANDOFF, fixture::HTML_FILE)),
            &rel::screen(file::TRACKING),
        ],
        "screens",
    );
}

/// The state is a file people merge: what it says is no path before it was checked.
#[test]
fn places_in_the_state_that_break_the_rules_protect_the_default_ones() {
    let shop = Shop::locked("state", file::DESIGN, ".");
    let good = shop.json(rel::STATE);
    for paths in [
        json!({ "design": "../x" }),
        json!({ "design": "//host/share" }),
        json!({ "design": THERE, "docs": "ui" }),
        json!(THERE),
    ] {
        let mut state = good.clone();
        state["design"]["approved"][0][PATHS] = paths.clone();
        shop.write(rel::STATE, &state.to_string());
        let (closed, said) = shop.closed(&rel::design(fixture::HTML_FILE));
        assert!(closed, "{paths}");
        assert!(said.contains(rel::STATE) && said.contains("v1"), "{said}");
        shop.assert_closed(&[&at(file::DESIGN, PAGE), doc::DESIGN], &paths.to_string());
        for args in [
            &[command::CHECK][..],
            &[command::REOPEN, flag::REASON, "x"],
            &[command::CONFIG, sub::SET, DESIGN, THERE],
        ] {
            shop.refuses(args, &[file::STATE, "v1", "git checkout <commit>"]);
        }
        shop.runs(&[command::STATUS]);
    }
}

#[test]
fn a_design_locked_by_an_older_dfw_is_at_the_default_places() {
    let shop = Shop::locked("older", file::DESIGN, ".");
    assert_eq!(shop.json(rel::STATE)["schema"], 2);
    assert_eq!(
        shop.json(rel::STATE)["design"]["approved"][0].get(PATHS),
        None
    );
    shop.config(&json!({ "design": THERE }));
    shop.assert_closed(
        &[&at(file::DESIGN, PAGE), &at(THERE, "x.html"), doc::DESIGN],
        "by hand",
    );
}

/// A draft follows the config, and only its records are closed.
#[test]
fn a_draft_is_open_at_its_place_and_its_records_are_not() {
    let draft = "draft";
    let shop = Shop::draft(draft, THERE, DOCS_THERE);
    shop.assert_open(
        &[
            &at(THERE, PAGE),
            &at(DOCS_THERE, doc::DESIGN),
            &rel::design(TOKENS),
        ],
        draft,
    );
    let lock = at(THERE, file::APPROVAL_LOCK);
    shop.assert_closed(&[&lock, &at(THERE, "approved/v1/a.html")], draft);
}

#[test]
fn a_locked_design_does_not_move() {
    let shop = Shop::locked("set-locked", file::DESIGN, ".");
    let set = [command::CONFIG, sub::SET, DESIGN, THERE];
    shop.refuses(&set, &["design v1", "\"design\"", HOW_TO_OPEN]);
    shop.refuses(
        &[command::CONFIG, sub::SET, DOCS, DOCS_THERE],
        &["dfw reopen"],
    );
    shop.runs(&[command::REOPEN, flag::REASON, "x", flag::SCREENS, "home"]);
    shop.refuses(&set, &["is locked", HOW_TO_OPEN]);
}

#[test]
fn a_place_is_set_for_everyone_and_only_when_it_can_be_one() {
    let shop = Shop::empty("values");
    for (key, value, why) in [
        (DESIGN, "../x", "below the project"),
        (DESIGN, "7", "a text"),
        (DOCS, "product", ".agents/context"),
        ("paths.screens", "x", DOCS),
        (PATHS, "{\"design\":\"ui\"}", DOCS),
    ] {
        shop.refuses(&[command::CONFIG, sub::SET, key, value], &[why]);
    }
    for scope in ["--global", "--local"] {
        shop.refuses(&[command::CONFIG, sub::SET, DESIGN, THERE, scope], &[scope]);
    }
    let said = shop.runs(&[command::CONFIG, sub::SET, DESIGN, THERE]);
    assert!(said.contains(NEEDED), "{said}");
    let said = shop.runs(&[command::CONFIG, sub::SET, DESIGN, file::DESIGN]);
    assert!(!said.contains(NEEDED), "{said}");
}

/// `null` takes the document of requirements away again: no command names it any more, and the
/// document stays.
#[test]
fn the_document_of_requirements_can_be_taken_away() {
    const KEY: &str = "requirements.file";
    const REQUIREMENTS: &str = "requirements";
    const PRD: &str = "prd.md";
    let shop = Shop::empty("no-document");
    shop.write(PRD, "# Requirements\n");
    shop.runs(&[command::INIT, "--from", PRD]);
    let status = || {
        let text = shop.runs(&[command::STATUS]);
        let all = shop.runs(&[command::STATUS, flag::JSON]);
        let all: Value = serde_json::from_str(&all).unwrap();
        (text.contains(PRD), all.get(REQUIREMENTS).is_some())
    };
    assert_eq!(status(), (true, true));
    shop.runs(&[command::CONFIG, sub::SET, KEY, "null"]);
    assert_eq!(status(), (false, false));
    assert!(shop.root.join(PRD).is_file());
    // A value that is no document is refused as before.
    shop.refuses(&[command::CONFIG, sub::SET, KEY, "7"], &[KEY, "no text"]);
    shop.runs(&[command::CONFIG, sub::SET, KEY, PRD]);
    assert_eq!(status(), (true, true));
}

/// The files move first, by the user's hand; then the config says so. v1 is read back from its own
/// place, v2 from the new one.
#[test]
fn a_draft_moves_and_older_versions_are_read_back() {
    let mut shop = Shop::locked("move", file::DESIGN, ".");
    shop.reopen();
    let set = [command::CONFIG, sub::SET, DESIGN, THERE];
    shop.refuses(&set, &["git mv design ui/design", "folder ui"]);
    let note = json!({ "comment": "bigger", "file": PAGE, "screen": "home" }).to_string();
    shop.runs(&[command::COMMENTS, sub::ADD, flag::JSON, &note]);
    let studio = json!({ "pid": std::process::id(), "url": "http://127.0.0.1:9/" });
    let record = &format!("{}/{}", rel::DFW, file::STUDIO);
    shop.write(record, &studio.to_string());
    shop.refuses(&set, &["dfw studio stop"]);
    fs::remove_file(shop.root.join(record)).unwrap();
    shop.write(&at(THERE, file::MANIFEST), "{}");
    shop.refuses(
        &set,
        &["/ still has the design", "ui/design/ has a design too"],
    );
    fs::remove_dir_all(shop.root.join("ui")).unwrap();
    shop.moves(file::DESIGN, THERE);
    let said = shop.runs(&set);
    assert!(said.contains(NEEDED), "{said}");
    assert_eq!(shop.json(rel::STATE)["schema"], 3);
    let comments = shop.runs(&[command::COMMENTS, sub::LIST]);
    assert!(comments.contains(&at(THERE, PAGE)), "{comments}");
    shop.runs(&[command::COMMENTS, "dismiss", "fb_001", "--message", "x"]);
    shop.refuses(
        &[command::CONFIG, sub::SET, DOCS, DOCS_THERE],
        &["git mv PRODUCT.md docs/PRODUCT.md"],
    );
    for name in doc::ALL {
        shop.moves(name, &at(DOCS_THERE, name));
    }
    shop.runs(&[command::CONFIG, sub::SET, DOCS, DOCS_THERE]);
    shop.write(&at(THERE, PAGE), "<main>two</main>");
    // Code of another kind in the old folder stays as it is.
    shop.write(&rel::design(TOKENS), "x");
    shop.approve();
    let approved = &shop.json(rel::STATE)["design"]["approved"];
    assert_eq!(approved[0].get(PATHS), None);
    assert_eq!(
        approved[1][PATHS],
        json!({ "design": THERE, "docs": DOCS_THERE })
    );
    for version in ["v1", "v2"] {
        shop.runs(&[command::VERIFY_SNAPSHOT, version]);
    }
    shop.reopen();
    shop.write(&at(THERE, PAGE), "<main>three</main>");
    shop.approve();
    for version in VERSIONS {
        shop.runs(&[command::VERIFY_SNAPSHOT, version]);
    }
    assert_eq!(
        fs::read_to_string(shop.root.join(rel::design(TOKENS))).unwrap(),
        "x"
    );
    assert_eq!(
        fs::read_dir(shop.root.join(file::DESIGN)).unwrap().count(),
        1
    );
    // The project as a whole goes to another folder of the repository.
    let repository = shop.root.clone();
    let apps = "apps";
    shop.root = repository.join(apps).join("shop");
    fs::create_dir_all(&shop.root).unwrap();
    for entry in fs::read_dir(&repository).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if name != apps && name != ".git" {
            fs::rename(&path, shop.root.join(name)).unwrap();
        }
    }
    repo::commit(&repository);
    fs::remove_dir_all(shop.root.join(rel::CACHE)).unwrap();
    for version in VERSIONS {
        shop.runs(&[command::VERIFY_SNAPSHOT, version]);
    }
}

/// A merge that kept both folders and the other config.
#[test]
fn the_way_out_when_config_and_approval_differ() {
    let shop = Shop::locked("differ", THERE, DOCS_THERE);
    shop.write(rel::MANIFEST, "{}");
    shop.config(&json!({ "design": file::DESIGN, "docs": DOCS_THERE }));
    let back = "dfw config set paths.design ui/design";
    for args in [
        &[command::CHECK][..],
        &[command::APPROVE, "G4", flag::NOTE, "ok"],
        &[command::REOPEN, flag::REASON, "x"],
        &[command::REOPEN, flag::REASON, "x", flag::SCREENS, "home"],
        &[command::HANDOFF],
    ] {
        shop.refuses(args, &["\"design\"", back]);
    }
    let status = shop.runs(&[command::STATUS]);
    assert!(status.contains(THERE) && status.contains(back), "{status}");
    shop.write(doc::PRODUCT, "x");
    let doctor = shop.dfw(&[command::DOCTOR], "").stdout;
    for part in [back, "WARN product documents - PRODUCT.md"] {
        assert!(doctor.contains(part), "{doctor}");
    }
    let studio = json!({ "pid": std::process::id(), "url": "http://127.0.0.1:9/" });
    shop.write(
        &format!("{}/{}", rel::DFW, file::STUDIO),
        &studio.to_string(),
    );
    shop.runs(&[command::CONFIG, sub::SET, DESIGN, THERE]);
    let all: Value = serde_json::from_str(&shop.runs(&[command::STATUS, flag::JSON])).unwrap();
    assert_eq!(all[PATHS], json!({ "design": THERE, "docs": DOCS_THERE }));
    shop.reopen();
}

/// A lock the state does not know: an approval that was interrupted, or another project's folder.
#[test]
fn a_design_with_a_foreign_lock_is_not_taken() {
    let other = Shop::locked("foreign-other", file::DESIGN, ".");
    let shop = Shop::draft("foreign", file::DESIGN, ".");
    shop.moves(file::DESIGN, THERE);
    let lock = fs::read_to_string(other.root.join(rel::design(file::APPROVAL_LOCK))).unwrap();
    shop.write(&at(THERE, file::APPROVAL_LOCK), &lock);
    let set = [command::CONFIG, sub::SET, DESIGN, THERE];
    shop.refuses(&set, &[file::APPROVAL_LOCK, "dfw approve G2"]);
    fs::remove_file(shop.root.join(at(THERE, file::APPROVAL_LOCK))).unwrap();
    shop.runs(&set);
}

/// A config that cannot be read says nothing about places, so `status` adds nothing about them.
#[test]
fn status_is_silent_about_places_nobody_named() {
    let shop = Shop::empty("silent");
    shop.runs(&[command::INIT]);
    let before = shop.runs(&[command::STATUS]);
    shop.write(rel::CONFIG, "[1]");
    assert_eq!(shop.runs(&[command::STATUS]), before);
    shop.write(rel::CONFIG, "{\"paths\": {\"design\": \"../x\"}}");
    let said = shop.runs(&[command::STATUS]);
    assert!(said.contains("places: ") && said.contains("../x"), "{said}");
}

/// `dfw init --from`: `PRODUCT.md` and `DESIGN.md` go where the config says, and the document stays
/// where it is, named from the project, also in a `design/` that is not the design's.
#[test]
fn a_start_from_a_document_goes_to_the_places_of_the_project() {
    const TEXT: &str = "# Requirements\n";
    let prd = rel::design(PRD);
    let shop = Shop::empty("from");
    shop.runs(&[command::CONFIG, sub::SET, DOCS, DOCS_THERE]);
    shop.runs(&[command::CONFIG, sub::SET, DESIGN, THERE]);
    shop.write(&prd, TEXT);
    let said = shop.runs(&[command::INIT, FROM, &prd]);
    let docs = doc::ALL.map(|name| format!("{DOCS_THERE}/{name}"));
    let made = format!("Created: {}, {}, {THERE}/", docs[0], docs[1]);
    assert!(said.contains(&made), "{said}");
    let names = format!("{REQUIREMENTS}: {prd}");
    assert!(said.contains(&names) && !said.contains(STAYS), "{said}");

    let read = |path: &str| fs::read_to_string(shop.root.join(path)).unwrap();
    assert_eq!(read(&prd), TEXT);
    for (text, inputs) in docs.iter().map(|name| read(name)).zip([false, true]) {
        assert!(text.contains(&format!("`{prd}`")), "{text}");
        assert_eq!(text.contains("## Inputs the requirements"), inputs);
    }
    assert!(read(&docs[1]).contains("ui/design/assets/"));
    for name in doc::ALL {
        assert!(!shop.root.join(name).exists(), "{name}");
    }
    let config = shop.json(rel::CONFIG);
    assert_eq!(config[REQUIREMENTS], json!({ "file": prd }));

    let next = format!("read \"{prd}\", ask the user for what it does not say and finish discovery ({} says where to find what, {} has the rest)", docs[0], docs[1]);
    let status = shop.runs(&[command::STATUS]);
    assert!(
        status.contains(&names) && status.contains(&next),
        "{status}"
    );
    let all: Value = serde_json::from_str(&shop.runs(&[command::STATUS, flag::JSON])).unwrap();
    assert_eq!(all[REQUIREMENTS], json!({ "file": prd, "found": true }));
    assert!(all["next"].as_str().unwrap().starts_with(&next), "{all}");
}

/// Only a `PRODUCT.md` at the place of the project stays; one elsewhere is another file.
#[test]
fn a_start_from_a_document_leaves_the_product_page_of_the_project() {
    const OWN: &str = "ours\n";
    let start = |label: &str, product: &str| {
        let shop = Shop::empty(label);
        shop.runs(&[command::CONFIG, sub::SET, DOCS, DOCS_THERE]);
        shop.write(PRD, "# Requirements\n");
        shop.write(product, OWN);
        let said = shop.runs(&[command::INIT, FROM, PRD]);
        let text = fs::read_to_string(shop.root.join(product)).unwrap();
        assert_eq!(text, OWN, "{product}");
        (shop, said)
    };
    let there = format!("{DOCS_THERE}/{}", doc::PRODUCT);
    let (_, said) = start("from-there", &there);
    assert!(said.contains(&format!("{there} {STAYS}")), "{said}");
    let (shop, said) = start("from-root", doc::PRODUCT);
    assert!(!said.contains(STAYS), "{said}");
    assert!(shop.root.join(there).is_file());
}

/// The same project twice: at the default places, and at others beside a `design/` that is the
/// app's own. What a command prints and writes has to be the same, but for the places' names.
struct Twins([Shop; 2]);

impl Twins {
    /// `text` of the project `shop` as the one at the default places has it.
    fn plain(shop: &Shop, text: &str) -> String {
        let real = shop.root.canonicalize().unwrap();
        let mut text = text.to_string();
        for root in [&real, &shop.root] {
            let root = root.to_string_lossy();
            for form in [root.replace('\\', "\\\\"), root.into_owned()] {
                text = text.replace(form.trim_start_matches(r"\\?\"), "ROOT");
            }
        }
        let text = text.replace(THERE, file::DESIGN);
        let text = doc::ALL
            .iter()
            .fold(text, |text, name| text.replace(&at(DOCS_THERE, name), name));
        // Only a project at other places says where they are.
        let lines = text.split_inclusive('\n');
        let text: String = lines.filter(|line| !line.starts_with("places: ")).collect();
        // The time of a record, and a hash of texts that hold the folder's name.
        let mut out = String::new();
        for word in text.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
            let (body, end) = word.split_at(
                word.len()
                    - word.chars().last().map_or(0, |c| {
                        if c.is_ascii_alphanumeric() {
                            0
                        } else {
                            c.len_utf8()
                        }
                    }),
            );
            let hash = body.len() >= 12 && body.bytes().all(|b| b.is_ascii_hexdigit());
            let digits = body.bytes().filter(u8::is_ascii_digit).count();
            let time = body.len() >= 2 && digits * 2 > body.len();
            out.push_str(if hash {
                "HASH"
            } else if time {
                "N"
            } else {
                body
            });
            out.push_str(end);
        }
        out
    }

    fn write(&self, below: &str, text: &str) {
        self.0[0].write(&rel::design(below), text);
        self.0[1].write(&at(THERE, below), text);
    }

    /// Run `args` in both; `@` stands for the design folder.
    fn run(&self, args: &[&str], stdin: &Value) {
        let [here, there] =
            [(&self.0[0], file::DESIGN), (&self.0[1], THERE)].map(|(shop, folder)| {
                let args: Vec<String> = args.iter().map(|arg| arg.replace('@', folder)).collect();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                let root = serde_json::to_string(&shop.root).unwrap();
                let stdin = stdin
                    .to_string()
                    .replace("ROOT", root.trim_matches('"'))
                    .replace('@', folder);
                let ran = shop.dfw(&args, &stdin);
                (
                    ran.code,
                    Twins::plain(shop, &ran.stdout),
                    Twins::plain(shop, &ran.stderr),
                )
            });
        assert_eq!(here, there, "{args:?} {stdin}");
    }

    /// Every file of both, by its name in the project at the default places.
    fn assert_same_files(&self) {
        let [mut here, mut there] = [&self.0[0], &self.0[1]].map(|shop| {
            let mut all = std::collections::BTreeMap::new();
            let mut folders = vec![shop.root.clone()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        if path.file_name().unwrap() != ".git" {
                            folders.push(path);
                        }
                        continue;
                    }
                    let name = path
                        .strip_prefix(&shop.root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                    all.insert(name, Twins::plain(shop, &text));
                }
            }
            all
        });
        let own = there.remove(&rel::design(TOKENS));
        assert_eq!(own.as_deref(), Some(OF_THE_APP), "the app's own folder");
        let there: std::collections::BTreeMap<String, String> = std::mem::take(&mut there)
            .into_iter()
            .map(|(name, text)| (Twins::plain(&self.0[1], &name), text))
            .collect();
        // These two say where the places are.
        for told in [rel::CONFIG, rel::STATE] {
            here.remove(told);
        }
        let names = |all: &std::collections::BTreeMap<String, String>| {
            all.keys().cloned().collect::<Vec<_>>()
        };
        let mut found = names(&there);
        found.retain(|name| ![rel::CONFIG, rel::STATE].contains(&name.as_str()));
        let here: std::collections::BTreeMap<_, _> = here
            .into_iter()
            .map(|(name, text)| (Twins::plain(&self.0[0], &name), text))
            .collect();
        assert_eq!(names(&here), found);
        for (name, text) in &here {
            // A composed page has the way back to the design folder in it.
            if !name.starts_with(rel::BUILD) {
                assert_eq!(text, &there[name], "{name}");
            }
        }
    }
}

/// Files of the design a tool tries to write: a page, a page of another screen, dfw's records.
const WRITTEN: [&str; 6] = [
    PAGE,
    "screens/cart/a.html",
    file::APPROVAL_LOCK,
    "approved/v1/x",
    "handoff/v1.md",
    file::TRACKING,
];
/// The master of a component.
const BUTTON: &str = "<dfw-component name=\"button\" variants=\"primary\">\n<style>.btn{color:var(--color-text-primary)}</style>\n<template><button class=\"btn\"><dfw-slot></dfw-slot></button></template>\n</dfw-component>\n";
const OF_THE_APP: &str = "export const app = true;";

#[test]
fn every_command_does_the_same_at_other_places() {
    let here = Shop::empty("twin-here");
    let there = Shop::empty("twin-there");
    there.runs(&[command::CONFIG, sub::SET, DOCS, DOCS_THERE]);
    there.runs(&[command::CONFIG, sub::SET, DESIGN, THERE]);
    there.write(&rel::design(TOKENS), OF_THE_APP);
    let twins = Twins([here, there]);
    let none = Value::Null;
    let import = format!("tokens import {}", rel::PENPOT_TOKENS);
    let approve = "approve G2 --note ok --accept-findings --accept-unverified";
    let run = |lines: &[&str]| {
        for line in lines {
            twins.run(&line.split(' ').collect::<Vec<_>>(), &none);
        }
        twins.assert_same_files();
    };
    run(&[
        "init --product Shop",
        "system init --preset crisp",
        "icons add plus",
        "system inventory",
        "style match",
    ]);
    twins.write(&at(file::SYSTEM, "components/button.html"), BUTTON);
    for (shop, folder) in twins.0.iter().zip([file::DESIGN, THERE]) {
        let file = at(folder, file::MANIFEST);
        let mut manifest = shop.json(&file);
        manifest["pages"] = json!([{ "id": "main", "title": "Main", "description": "d" }]);
        shop.write(&file, &serde_json::to_string_pretty(&manifest).unwrap());
    }
    run(&[
        command::BUILD,
        "system list",
        "system audit",
        "tokens export --format penpot",
        &format!("{import} --dry-run"),
        "screen add home --page main",
        "screen add cart --page main --from home --route /cart",
        "lint",
        "lint --json",
        "lint @/screens/home/a.html",
        "approve G1 --note ok",
        "approve DS --note ok --accept-findings",
    ]);
    let note =
        json!({ "comment": "bigger", "file": PAGE, "screen": "home", "variant": "a" }).to_string();
    twins.run(&[command::COMMENTS, sub::ADD, flag::JSON, &note], &none);
    run(&[
        "comments list",
        "comments list --json",
        "comments inbox",
        "comments fixed fb_001 --message x",
        "comments resolve fb_001 --by user",
    ]);
    for shop in &twins.0 {
        repo::commit(&shop.root);
    }
    run(&[approve, "reopen --reason x"]);
    let commit = || twins.0.iter().for_each(|shop| repo::commit(&shop.root));
    commit();
    run(&[
        command::VERIFY_SNAPSHOT,
        "handoff",
        "handoff --screens home --json",
        "screen link home --ticket T-1",
        "screen mark home --status implemented",
        "status --screens",
        command::BUILD,
        "screen add more --page main",
        &import,
    ]);
    let hook = |event: &str, name: &str, given: Value| {
        let call = json!({ (input::CWD): "ROOT", (input::SESSION_ID): "s", (input::TOOL_NAME): name, (input::TOOL_INPUT): given });
        twins.run(&[command::HOOK, event, flag::HOST, host_id::CLAUDE], &call);
    };
    let writes = |below: &str| {
        let path = format!("ROOT/@/{below}");
        for event in [hook_name::PRE_TOOL_USE, "post-tool-use"] {
            hook(event, "Write", json!({ "file_path": path, "content": "x" }));
        }
        hook(
            hook_name::PRE_TOOL_USE,
            tool::alias::BASH,
            json!({ (input::COMMAND): format!("echo x > @/{below}") }),
        );
    };
    WRITTEN.into_iter().for_each(writes);
    for shell in ["mv @ old", "rm -rf @", "rm -rf @/screens"] {
        hook(
            hook_name::PRE_TOOL_USE,
            tool::alias::BASH,
            json!({ (input::COMMAND): shell }),
        );
    }
    run(&[
        "reopen --screens home --catch-up --reason x",
        command::STATUS,
    ]);
    WRITTEN.into_iter().for_each(writes);
    hook("session-start", "", json!({}));
    twins.write(PAGE, "<main data-dfw-id=\"m\">two</main>");
    run(&[approve]);
    commit();
    run(&[
        "verify-snapshot v1",
        command::VERIFY_SNAPSHOT,
        "handoff v2",
        "decisions",
        "migrate",
    ]);
    twins.write(PAGE, "<main>three</main>");
    run(&[
        command::VERIFY_SNAPSHOT,
        "reopen --reason y --accept-lost",
        "phase direction --force --reason x",
    ]);
}

/// One folder of the user, with each accent in its letter, and with letter and accents apart.
const COMPOSED: &str = "thi\u{1ebf}t k\u{1ebf}";
const APART: &str = "thie\u{302}\u{301}t ke\u{302}\u{301}";

/// git on macOS keeps the composed name of a folder. A place in the other form would give an
/// approval with file names that nothing has.
#[test]
fn a_place_has_each_letter_and_its_accent_as_one_character() {
    const WHY: &str = "as one character";
    let shop = Shop::empty("forms");
    fs::create_dir_all(shop.root.join(APART)).unwrap();
    let apart = at(APART, "ui");
    shop.refuses(&[command::CONFIG, sub::SET, DESIGN, &apart], &[WHY]);
    let shop = Shop::draft("forms-by-hand", &at(COMPOSED, "ui"), ".");
    shop.config(&json!({ "design": apart }));
    let accepted = [flag::ACCEPT_FINDINGS, flag::ACCEPT_UNVERIFIED];
    let approve = [&[command::APPROVE, "G2", flag::NOTE, "ok"][..], &accepted].concat();
    shop.refuses(&approve, &[WHY]);
    shop.refuses(&[command::CHECK], &[WHY]);
}

/// The folder on the disk can be in the other form than the config: the approval has the right
/// names, and is read back.
#[test]
fn a_design_below_a_folder_with_accents_is_approved_and_read_back() {
    for on_disk in [COMPOSED, APART] {
        let shop = Shop::empty("forms-approved");
        fs::create_dir_all(shop.root.join(on_disk)).unwrap();
        let design = at(COMPOSED, "ui");
        let shop = shop.with_design(&design);
        shop.approve();
        let lock = shop.json(&at(&design, file::APPROVAL_LOCK));
        let files = lock["files"].as_array().unwrap();
        assert!(files.iter().any(|f| f["path"] == PAGE), "{lock}");
        shop.runs(&[command::VERIFY_SNAPSHOT]);
        shop.write(&at(&design, PAGE), "<main>two</main>");
        shop.reopen();
    }
}

/// Whatever name a command gives the folder above a locked design, when the disk takes that name
/// for this folder. On a disk that keeps the names apart it is another folder.
#[test]
fn no_other_name_of_the_folder_above_a_locked_design_removes_it() {
    const STREET: &str = "stra\u{df}e";
    for (on_disk, set, typed) in [
        (COMPOSED, COMPOSED, APART),
        (APART, COMPOSED, COMPOSED),
        (APART, COMPOSED, APART),
        (STREET, STREET, "strasse"),
    ] {
        let shop = Shop::empty("names-above");
        fs::create_dir_all(shop.root.join(on_disk)).unwrap();
        let shop = shop.with_design(&at(set, "ui"));
        shop.approve();
        let one = shop.root.join(typed).join("ui").join(PAGE).exists();
        for command in [
            format!("rm -rf '{typed}'"),
            format!("mv '{typed}' old"),
            format!("rm -rf '{typed}/ui'"),
            format!("cd '{typed}' && rm -rf ui"),
        ] {
            let said = shop
                .hook(tool::alias::BASH, json!({ (input::COMMAND): command }))
                .0;
            assert_eq!(!said.is_empty(), one, "{on_disk:?}: {command:?} {said}");
        }
        let free = format!("rm -rf '{typed}-old'");
        let said = shop
            .hook(tool::alias::BASH, json!({ (input::COMMAND): free }))
            .0;
        assert!(said.is_empty(), "{said}");
    }
}
