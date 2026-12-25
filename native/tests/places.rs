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
const NEEDED: &str = "0.9.0";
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
        if (design, docs) != (file::DESIGN, ".") {
            shop.runs(&[command::CONFIG, sub::SET, DOCS, docs]);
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

/// The files move first, by the user's hand; then the config says so. v1 is read back from its own
/// place, v2 from the new one.
#[test]
fn a_draft_moves_and_older_versions_are_read_back() {
    let shop = Shop::locked("move", file::DESIGN, ".");
    shop.reopen();
    let set = [command::CONFIG, sub::SET, DESIGN, THERE];
    shop.refuses(&set, &["git mv design ui/design", "folder ui"]);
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
    // The project as a whole in another folder of the repository, from a clone's point of view.
    shop.reopen();
    shop.write(&at(THERE, PAGE), "<main>three</main>");
    shop.approve();
    for version in ["v1", "v2", "v3"] {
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
    shop.dfw(&[command::DOCTOR], "");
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
