use super::*;
use crate::core::fixture::rel;
use crate::core::fixture::{screen_page, BUTTON_MASTER, SCREEN};
use crate::core::paths::{file, in_design};
use crate::core::test_dir::TestDir;
use crate::core::util::{design_files, test_dir, write_json};
use crate::workflow::lock::field as lock_key;
use crate::workflow::state::{new_state, save_state};

/// The second screen, which uses the master, and one the design does not have.
const CART: &str = "cart";
const GONE: &str = "gone";
const TICKET: &str = "T-1";
const OTHER_TICKET: &str = "T-2";
const FIRST: &str = "v1";

fn write_page(root: &Path, id: &str, text: &str) {
    let file = root.join(rel::screen(&screen_page(id)));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// A design of two screens; nothing approved.
fn project(label: &str) -> TestDir {
    let root = test_dir(label);
    let screen = |id: &str| json!({ "id": id, "variants": [{ "id": "a", "file": rel::join(file::SCREENS, &screen_page(id)) }] });
    let mut screens: Vec<Value> = [SCREEN, CART, "_try", "old"].map(screen).to_vec();
    screens[3]["archived"] = true.into();
    write_json(&root.join(rel::MANIFEST), &json!({ "screens": screens })).unwrap();
    write_page(&root, SCREEN, "<p>home</p>");
    write_page(&root, CART, r#"<dfw-use c="button"></dfw-use>"#);
    for (place, text) in [
        (
            rel::component(BUTTON_MASTER),
            "<dfw-component name=\"button\"><template><button></button></template></dfw-component>",
        ),
        (rel::TOKENS_JSON.to_string(), "{}"),
    ] {
        let place = root.join(place);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }
    save_state(&root, &mut new_state("design", "".into()).unwrap()).unwrap();
    root
}

/// Approve the design as it is: its lock, and the state.
fn approve(root: &Project, version: &str) {
    let design = project_paths(root).design;
    let files: Vec<LockedFile> = design_files(&design)
        .unwrap()
        .into_iter()
        .map(|path| LockedFile {
            sha256: content_hash(&fs::read(design.join(&path)).unwrap()),
            path,
            blob: None,
        })
        .collect();
    let hash = hash_of(&files);
    let listed: Vec<Value> = files
        .iter()
        .map(|f| json!({ (lock_key::PATH): f.path, (lock_key::SHA256): f.sha256 }))
        .collect();
    let lock =
        json!({ (lock_key::VERSION): version, (lock_key::HASH): hash, (lock_key::FILES): listed });
    write_json(&root.join(rel::APPROVAL_LOCK), &lock).unwrap();
    let mut state = require_state(root).unwrap();
    let approved = json!([{ (state_key::VERSION): version, (state_key::HASH): hash }]);
    state[state_key::DESIGN][state_key::APPROVED] = approved;
    save_state(root, &mut state).unwrap();
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|id| id.to_string()).collect()
}

fn mark(root: &Project, names: &[&str], progress: Option<Progress>) -> Result<Vec<Row>, DfwError> {
    let route = None;
    edit(root, &ids(names), &Edit::Mark { progress, route })
}

fn tickets(values: &[&str]) -> Vec<(&'static str, Vec<String>)> {
    vec![(field::TICKETS, ids(values))]
}

/// `id: standing` of every screen in scope.
fn told(root: &Project) -> Vec<String> {
    let rows = overview(root).unwrap().rows;
    rows.iter()
        .map(|r| format!("{}: {}", r.id, standing(r)))
        .collect()
}

#[test]
fn links_are_kept_once_and_can_be_taken_away() {
    let root = project("track-links");
    for _ in 0..2 {
        edit(
            &root,
            &ids(&[CART]),
            &Edit::Link(tickets(&[TICKET, OTHER_TICKET])),
        )
        .unwrap();
    }
    let rows = edit(
        &root,
        &ids(&[CART, SCREEN]),
        &Edit::Unlink(tickets(&[OTHER_TICKET])),
    )
    .unwrap();
    assert_eq!(rows[0].links[1], (field::TICKETS, ids(&[TICKET])));
    edit(&root, &ids(&[SCREEN]), &Edit::Link(tickets(&[TICKET]))).unwrap();
    let text = fs::read_to_string(root.join(rel::TRACKING)).unwrap();
    assert!(
        text.find(CART).unwrap() < text.find(SCREEN).unwrap(),
        "{text}"
    );
    edit(
        &root,
        &ids(&[CART, SCREEN]),
        &Edit::Unlink(tickets(&[TICKET])),
    )
    .unwrap();
    assert!(read(&root).unwrap().is_empty(), "nothing is left of them");
}

#[test]
fn a_mark_needs_the_screen_as_it_was_approved() {
    let root = project("track-mark");
    mark(&root, &[CART], Some(Progress::Started)).unwrap();
    let early = mark(&root, &[CART], Some(Progress::Implemented)).unwrap_err();
    assert!(early.message().contains("G2"), "{}", early.message());
    approve(&root, FIRST);
    write_page(&root, CART, "<p>other</p>");
    let err = mark(&root, &[SCREEN, CART], Some(Progress::Verified)).unwrap_err();
    assert!(err.message().contains(&rel::screen(&screen_page(CART))));
    let standing_now = ["home: not started", "cart: in-progress"];
    assert_eq!(told(&root), standing_now, "all of them or none");
    mark(&root, &[SCREEN], Some(Progress::Verified)).unwrap();
    // A file the screen names that is gone is a change too.
    write_page(&root, CART, r#"<dfw-use c="button"></dfw-use>"#);
    fs::remove_file(root.join(rel::component(BUTTON_MASTER))).unwrap();
    assert!(mark(&root, &[CART], Some(Progress::Verified)).is_err());
    mark(&root, &[SCREEN], Some(Progress::Verified)).unwrap();
}

/// The screens nobody compared with the design as it is.
fn unchecked(root: &Project) -> Vec<String> {
    let rows = overview(root).unwrap().rows.into_iter();
    rows.filter(|r| !r.is_checked()).map(|r| r.id).collect()
}

#[test]
fn a_mark_is_stale_when_its_own_design_changed() {
    let root = project("track-stale");
    approve(&root, FIRST);
    let both = [SCREEN, CART];
    mark(&root, &both, Some(Progress::Verified)).unwrap();
    assert!(unchecked(&root).is_empty());
    let master = root.join(rel::component(BUTTON_MASTER));
    let before = fs::read_to_string(&master).unwrap();
    fs::write(&master, before.replace("<button>", "<button class=\"x\">")).unwrap();
    approve(&root, "v2");
    let changed = "cart: verified at v1, and a part it shares with other screens (a component, a token or a style) has changed since";
    assert_eq!(told(&root), ["home: verified at v1", changed]);
    assert_eq!(unchecked(&root), [CART]);
    write_page(&root, CART, "<p>other</p>");
    let own = "cart: verified at v1, and its design has changed since";
    assert_eq!(told(&root)[1], own, "its own page too");
    approve(&root, "v2");
    mark(&root, &[CART], Some(Progress::Implemented)).unwrap();
    assert_eq!(told(&root)[1], "cart: implemented at v2");
    assert_eq!(unchecked(&root), [CART], "built is not compared");
    // Another machine's line ends change nothing; a token changes every screen.
    write_page(&root, SCREEN, "<p>home</p>\r\n");
    approve(&root, "v3");
    mark(&root, &[SCREEN], Some(Progress::Verified)).unwrap();
    write_page(&root, SCREEN, "<p>home</p>\n");
    assert_eq!(told(&root)[0], "home: verified at v3");
    fs::write(root.join(rel::design(in_design::TOKENS_JSON)), "{ }").unwrap();
    assert!(overview(&root).unwrap().rows.iter().all(|r| r.stale));
}

#[test]
fn a_route_stays_until_the_mark_is_removed() {
    let root = project("track-route");
    let started = Some(Progress::Started);
    let with = |route: Option<&str>| {
        let route = route.map(str::to_string);
        let edits = Edit::Mark {
            progress: started,
            route,
        };
        edit(&root, &ids(&[CART]), &edits).unwrap().remove(0).route
    };
    let route = Some("/cart".to_string());
    assert_eq!(with(route.as_deref()), route);
    assert_eq!(with(None), route);
    mark(&root, &[CART], None).unwrap();
    assert_eq!(with(None), None);
}

#[test]
fn an_unknown_screen_is_refused_but_its_rest_can_be_cleared() {
    let root = project("track-unknown");
    let link = Edit::Link(tickets(&[TICKET]));
    let err = edit(&root, &ids(&[CART, GONE]), &link).unwrap_err();
    assert!(err.message().contains(GONE) && err.message().contains(CART));
    assert!(!root.join(rel::TRACKING).exists());
    let rest = json!({ (field::SCHEMA): SCHEMA, (field::SCREENS): { (GONE): { (field::LINKS): { (field::TICKETS): [TICKET] } } } });
    write_json(&root.join(rel::TRACKING), &rest).unwrap();
    assert_eq!(overview(&root).unwrap().unknown, [GONE]);
    edit(&root, &ids(&[GONE]), &Edit::Unlink(tickets(&[TICKET]))).unwrap();
    assert!(overview(&root).unwrap().unknown.is_empty());
}

#[test]
fn a_file_of_another_shape_is_refused_and_stays() {
    let root = project("track-shape");
    let place = root.join(rel::TRACKING);
    let link = Edit::Link(tickets(&[TICKET]));
    let entry = |entry: Value| {
        json!({ (field::SCHEMA): SCHEMA, (field::SCREENS): { (CART): entry } }).to_string()
    };
    for (text, named) in [
        ("<<<<<<< ours\n{}".to_string(), "one block of the two"),
        ("{".into(), "version control"),
        (
            r#"{"schema":1,"screens":{"cart":{},"cart":{}}}"#.into(),
            "\"cart\" is there twice",
        ),
        (r#"{"schema":2,"screens":{}}"#.into(), "newer dfw"),
        ("[]".into(), "\"schema\""),
        (
            r#"{"schema":0,"screens":{}}"#.into(),
            "\"schema\" must be 1",
        ),
        (r#"{"schema":1,"screens":[]}"#.into(), "\"screens\" must be"),
        (entry(json!([])), "\"screens.cart\""),
        (
            entry(json!({ "links": { "tickets": TICKET } })),
            "\"screens.cart.links.tickets\"",
        ),
        (
            entry(json!({ "links": { "changes": ["a\u{1b}[2J"] } })),
            "links.changes",
        ),
        (
            entry(json!({ "implementation": { "status": "stale" } })),
            "implementation.status",
        ),
        (
            entry(json!({ "implementation": { "status": "verified", "version": FIRST } })),
            "implementation.designHash",
        ),
    ] {
        fs::write(&place, &text).unwrap();
        let err = edit(&root, &ids(&[CART]), &link).unwrap_err();
        assert!(err.message().contains(named), "{text}: {}", err.message());
        assert!(err.message().contains(rel::TRACKING), "{}", err.message());
        assert!(overview(&root).is_err(), "{text}");
        assert_eq!(fs::read_to_string(&place).unwrap(), text);
    }
}

#[test]
fn keys_dfw_does_not_know_stay() {
    let root = project("track-keys");
    let own = json!({ "team": "x", (field::SCHEMA): SCHEMA, (field::SCREENS): { (CART): { "note": 1 } } });
    write_json(&root.join(rel::TRACKING), &own).unwrap();
    edit(&root, &ids(&[CART]), &Edit::Link(tickets(&[TICKET]))).unwrap();
    let after = read_json(&root.join(rel::TRACKING), None).unwrap();
    assert_eq!(
        (&after["team"], &after[field::SCREENS][CART]["note"]),
        (&json!("x"), &json!(1))
    );
}

#[test]
fn a_value_is_one_short_line() {
    let root = project("track-values");
    let long = "x".repeat(MAX_TEXT + 1);
    for bad in [
        "",
        " ",
        "a\nb",
        "\u{1b}[31m",
        "a\u{202e}b",
        "a\u{61c}b",
        "a\u{200b}b",
        "a\u{180e}b",
        "a\u{e0041}b",
        "\u{1f3f4}\u{e0067}\u{e0062}\u{e007f}",
        long.as_str(),
    ] {
        let err = edit(&root, &ids(&[CART]), &Edit::Link(tickets(&[bad]))).unwrap_err();
        assert!(!err.message().contains('\u{1b}'));
    }
    assert!(!root.join(rel::TRACKING).exists());
}

#[test]
fn writers_at_one_moment_all_count() {
    const WRITERS: usize = 6;
    let root = project("track-writers");
    approve(&root, FIRST);
    std::thread::scope(|scope| {
        // A comparison (`dfw verify`) among them.
        scope.spawn(|| assert!(compare(&root, CART, 0.5)));
        for i in 0..WRITERS {
            let root: &Project = &root;
            scope.spawn(move || {
                let ticket = format!("T-{i}");
                edit(root, &ids(&[CART]), &Edit::Link(tickets(&[&ticket]))).unwrap();
            });
        }
    });
    let rows = overview(&root).unwrap().rows;
    assert_eq!(rows[1].links[1].1.len(), WRITERS);
    assert!(rows[1].check.is_some());
}

/// Change the manifest entry of the screen `id`.
fn change_entry(root: &Path, id: &str, key: &str, value: Value) {
    let place = root.join(rel::MANIFEST);
    let mut manifest = read_json(&place, None).unwrap();
    for screen in manifest["screens"].as_array_mut().unwrap() {
        if screen["id"] == id {
            screen[key] = value.clone();
        }
    }
    write_json(&place, &manifest).unwrap();
}

/// What the manifest asks of a screen is a part of its design; another screen's entry, the place
/// in the list and the order of the keys are not.
#[test]
fn a_mark_is_stale_when_the_entry_of_its_screen_changed() {
    for (key, value) in [
        ("states", json!(["empty"])),
        ("route", json!("/x")),
        ("approvedVariant", json!("a")),
        ("breakpoints", json!(["mobile"])),
    ] {
        let root = project("track-entry");
        approve(&root, FIRST);
        mark(&root, &[SCREEN, CART], Some(Progress::Verified)).unwrap();
        change_entry(&root, CART, key, value);
        approve(&root, "v2");
        let rows = overview(&root).unwrap().rows;
        assert_eq!((rows[0].stale, rows[1].stale), (false, true), "{key}");
    }
}

#[test]
fn a_mark_stays_when_the_manifest_is_only_put_in_another_order() {
    let root = project("track-entry-order");
    approve(&root, FIRST);
    mark(&root, &[SCREEN, CART], Some(Progress::Verified)).unwrap();
    let place = root.join(rel::MANIFEST);
    let mut manifest = read_json(&place, None).unwrap();
    let screens = manifest[field::SCREENS].as_array_mut().unwrap();
    screens.reverse();
    for screen in screens {
        let entry = screen.as_object_mut().unwrap();
        let id = entry.shift_remove("id").unwrap();
        entry.insert(field::ID.into(), id);
    }
    write_json(&place, &manifest).unwrap();
    let rows = overview(&root).unwrap().rows;
    assert_eq!(rows[0].id, CART);
    assert!(rows.iter().all(|r| r.is_checked()));
    // All screens are shown in the breakpoints of the design.
    manifest["breakpoints"] = json!([{ "id": "tablet", "width": 800 }]);
    write_json(&place, &manifest).unwrap();
    assert!(overview(&root).unwrap().rows.iter().all(|r| r.stale));
}

/// The manifest and the generated files are in no screen's list, and change every screen.
#[test]
fn a_mark_needs_the_approved_manifest_and_generated_files() {
    const CSS: &str = "a{}";
    let css = in_design::TOKENS_CSS;
    let master = rel::join(file::SYSTEM, file::COMPONENTS);
    let root = project("track-generated");
    let write = |path: &str, text: &str| fs::write(root.join(rel::design(path)), text).unwrap();
    write(css, CSS);
    write(in_design::COMPONENTS_CSS, "b{}");
    approve(&root, FIRST);
    let verify = || mark(&root, &[SCREEN], Some(Progress::Verified));
    write(css, "a{display:none}");
    assert!(verify().unwrap_err().message().contains(css));
    fs::remove_file(root.join(rel::design(css))).unwrap();
    assert!(verify().is_err());
    write(css, CSS);
    write(in_design::COMPONENTS_CSS, "b{display:none}");
    assert!(verify().is_err());
    // Written again from a master another screen uses: this one is as it was approved.
    write(
        &rel::join(&master, BUTTON_MASTER),
        "<dfw-component name=\"button\"></dfw-component>",
    );
    verify().unwrap();
    assert!(mark(&root, &[CART], Some(Progress::Verified)).is_err());
    change_entry(&root, CART, "route", json!("/x"));
    assert!(verify().unwrap_err().message().contains(rel::MANIFEST));
}

/// Someone wrote the hash of a changed page into the lock.
#[test]
fn a_mark_needs_a_lock_nobody_edited() {
    const OTHER: &str = "<p>another</p>";
    let root = project("track-lock-edited");
    approve(&root, FIRST);
    let page = root.join(rel::screen(&screen_page(SCREEN)));
    let hash = |text: &str| content_hash(text.as_bytes());
    let before = hash(&fs::read_to_string(&page).unwrap());
    fs::write(&page, OTHER).unwrap();
    let lock = root.join(rel::APPROVAL_LOCK);
    let text = fs::read_to_string(&lock).unwrap();
    assert!(text.contains(&before));
    fs::write(&lock, text.replace(&before, &hash(OTHER))).unwrap();
    let err = mark(&root, &[SCREEN], Some(Progress::Verified)).unwrap_err();
    assert!(
        err.message().contains(rel::APPROVAL_LOCK),
        "{}",
        err.message()
    );
}

/// Reading a device or a pipe can last for ever.
#[test]
fn what_is_no_file_is_not_read() {
    let root = project("track-device");
    let place = root.join(rel::TRACKING);
    fs::create_dir(&place).unwrap();
    assert!(overview(&root).is_err());
    fs::remove_dir(&place).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/dev/zero", &place).unwrap();
        let err = overview(&root).err().unwrap();
        assert!(err.message().contains("it is not a file"));
    }
}

/// An id the file could not be read with is refused before it is written.
#[test]
fn an_id_that_is_no_plain_name_is_refused() {
    for id in ["x\ny", "constructor"] {
        let root = project("track-id");
        change_entry(&root, CART, "id", id.into());
        let link = Edit::Link(tickets(&[TICKET]));
        let err = edit(&root, &ids(&[id]), &link).unwrap_err();
        assert!(err.message().contains("plain one"), "{}", err.message());
        assert!(!root.join(rel::TRACKING).exists());
    }
}

#[test]
fn approved_screens_are_given_with_their_version_or_refused_in_the_callers_words() {
    let root = project("track-approved");
    let words = Refusal {
        unapproved: "nothing can be shown.",
        changed: "nothing is shown",
        end: "No image was made.",
    };
    let ask = |names: &[&str]| {
        approved_screens(&root, &Design::read(&root).unwrap(), &ids(names), &words)
            .map_err(|err| err.message().to_string())
    };
    assert_eq!(
        ask(&[CART]).unwrap_err(),
        "No design is approved yet (G2), so nothing can be shown."
    );
    approve(&root, FIRST);
    let stamps = ask(&[CART, SCREEN, CART]).unwrap();
    assert_eq!(stamps.keys().collect::<Vec<_>>(), [CART, SCREEN]);
    assert!(stamps.values().all(|s| s.version == FIRST));
    assert_ne!(stamps[CART].design_hash, stamps[SCREEN].design_hash);
    assert!(ask(&[CART, GONE]).unwrap_err().contains(GONE));
    write_page(&root, CART, "<p>other</p>");
    assert!(ask(&[SCREEN]).is_ok(), "the others stay as approved");
    let why = ask(&[SCREEN, CART]).unwrap_err();
    assert!(why.contains("so nothing is shown:\n  cart: "), "{why}");
    assert!(why.ends_with(words.end) && !why.contains("home: "), "{why}");
}

/// Keep a comparison of `id` with its design as it is.
fn compare(root: &Project, id: &str, differs: f64) -> bool {
    let design = Design::read(root).unwrap();
    let stamp = approved_screens(root, &design, &ids(&[id]), &MARK).unwrap()[id].clone();
    let route = "/cart".to_string();
    let checked = Checked {
        stamp,
        route,
        differs,
        states: Vec::new(),
        lost: Vec::new(),
    };
    record_check(root, id, &checked).unwrap()
}

fn row_of(root: &Project, id: &str) -> Row {
    let mut rows = overview(root).unwrap().rows.into_iter();
    rows.find(|row| row.id == id).unwrap()
}

#[test]
fn a_comparison_is_kept_beside_the_mark_and_the_links() {
    let root = project("track-check");
    approve(&root, FIRST);
    edit(&root, &ids(&[CART]), &Edit::Link(tickets(&[TICKET]))).unwrap();
    mark(&root, &[CART], Some(Progress::Implemented)).unwrap();
    let before = row_of(&root, CART);
    assert!(compare(&root, CART, 0.5) && compare(&root, CART, 0.25));
    let row = row_of(&root, CART);
    let check = row.check.clone().unwrap();
    assert_eq!((check.differs, check.stale), (0.25, false), "the last one");
    assert!(!row.is_checked(), "it is no mark");
    let without = Row { check: None, ..row };
    assert_eq!(without, before);
    // A mark leaves it; a removed mark takes it along.
    mark(&root, &[CART], Some(Progress::Verified)).unwrap();
    assert_eq!(row_of(&root, CART).check, Some(check));
    mark(&root, &[CART], None).unwrap();
    assert_eq!(row_of(&root, CART).check, None);
}

#[test]
fn a_comparison_is_stale_when_its_own_design_changed() {
    let root = project("track-check-stale");
    approve(&root, FIRST);
    assert!(compare(&root, CART, 0.0) && compare(&root, SCREEN, 1.0));
    write_page(&root, CART, "<p>other</p>");
    approve(&root, "v2");
    let stale = |id: &str| row_of(&root, id).check.unwrap().stale;
    assert!(stale(CART) && !stale(SCREEN));
}

#[test]
fn a_comparison_with_a_design_that_changed_meanwhile_is_not_kept() {
    let root = project("track-check-moved");
    approve(&root, FIRST);
    let design = Design::read(&root).unwrap();
    let stamps = approved_screens(&root, &design, &ids(&[CART]), &MARK).unwrap();
    let checked = Checked {
        stamp: stamps[CART].clone(),
        route: "/".into(),
        differs: 0.0,
        states: Vec::new(),
        lost: Vec::new(),
    };
    let odd = Checked {
        route: "/\u{202e}".into(),
        ..checked.clone()
    };
    let why = record_check(&root, CART, &odd).unwrap_err();
    assert!(why.message().contains("cannot be kept"), "unreadable");
    write_page(&root, CART, "<p>other</p>");
    assert!(!record_check(&root, CART, &checked).unwrap(), "edited");
    approve(&root, "v2");
    assert!(!record_check(&root, CART, &checked).unwrap(), "approved");
    assert!(!root.join(rel::TRACKING).exists());
}

#[test]
fn a_comparison_of_another_shape_is_refused_and_stays() {
    let root = project("track-check-shape");
    let good = json!({ (field::VERSION): FIRST, (field::AT): "x", (field::DESIGN_HASH): "h", (field::ROUTE): "/", (field::DIFFERS): 0 });
    let file = root.join(rel::TRACKING);
    let store = |check: &Value| {
        let doc = json!({ (field::SCHEMA): SCHEMA, (field::SCREENS): { (CART): { (field::CHECK): check } } });
        write_json(&file, &doc).unwrap();
        fs::read(&file).unwrap()
    };
    store(&good);
    assert!(row_of(&root, CART).check.is_some());
    for (key, value) in [
        (field::DIFFERS, json!("2%")),
        (field::DIFFERS, json!(-0.1)),
        (field::DIFFERS, json!(1.5)),
        (field::DIFFERS, Value::Null),
        (field::VERSION, json!(1)),
        (field::AT, Value::Null),
        (field::DESIGN_HASH, json!([])),
        (field::ROUTE, json!("/\u{202e}")),
        (field::NOT_SEEN_AT, json!(1)),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        let bytes = store(&bad);
        let err = mark(&root, &[CART], Some(Progress::Started)).unwrap_err();
        let at = format!("screens.cart.check.{key}");
        assert!(err.message().contains(&at), "{}", err.message());
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }
    store(&json!([]));
    assert!(overview(&root).is_err());
}

/// The overview of one app; the labels come with a new approval and make no mark stale.
#[test]
fn an_app_has_its_own_overview() {
    const SHOP: &str = "shop";
    let root = project("track-app");
    approve(&root, FIRST);
    mark(&root, &[CART], Some(Progress::Verified)).unwrap();
    assert!(overview_of(&root, Some(SHOP)).is_err());
    let file = root.join(rel::MANIFEST);
    let mut manifest = read_json(&file, None).unwrap();
    manifest["pages"] = json!([{ "id": "p", "app": SHOP, "screens": [CART, "old"] }]);
    write_json(&file, &manifest).unwrap();
    approve(&root, "v2");
    let shop = overview_of(&root, Some(SHOP)).unwrap();
    let rows: Vec<&str> = shop.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(rows, [CART]);
    assert!(shop.rows[0].is_checked(), "not stale");
    let app = shop.app.unwrap();
    assert_eq!((app.name.as_str(), app.without), (SHOP, ids(&[SCREEN])));
    let all = overview(&root).unwrap();
    assert!(all.rows.len() == 2 && all.app.is_none());
}

/// A mark of an older dfw does not hold which part was the screen's own: nothing is claimed then.
#[test]
fn a_mark_without_the_hash_of_its_own_part_is_stale_as_before() {
    let root = project("track-old-mark");
    approve(&root, FIRST);
    mark(&root, &[SCREEN], Some(Progress::Verified)).unwrap();
    let file = root.join(rel::TRACKING);
    let mut doc = read_json(&file, None).unwrap();
    let mark = &mut doc[field::SCREENS][SCREEN][field::IMPLEMENTATION];
    mark.as_object_mut().unwrap().shift_remove(field::OWN_HASH);
    write_json(&file, &doc).unwrap();
    fs::write(root.join(rel::design(in_design::TOKENS_JSON)), "{ }").unwrap();
    let row = row_of(&root, SCREEN);
    assert!(row.stale && !row.stale_shared);
    let told = standing(&row);
    assert!(told.ends_with("and its design has changed since"), "{told}");
}

/// Without a comparison every state is one nobody compared.
#[test]
fn a_verified_screen_names_the_states_that_were_not_compared() {
    const EMPTY: &str = "empty";
    let root = project("track-states");
    let file = root.join(rel::MANIFEST);
    let mut manifest = read_json(&file, None).unwrap();
    manifest["states"] = json!([EMPTY]);
    write_json(&file, &manifest).unwrap();
    approve(&root, FIRST);
    assert!(row_of(&root, CART).not_compared.is_empty(), "not started");
    mark(&root, &[CART], Some(Progress::Verified)).unwrap();
    let row = row_of(&root, CART);
    assert_eq!(row.not_compared, [EMPTY]);
    assert_eq!(row.to_json()[field::NOT_COMPARED], json!([EMPTY]));
}
