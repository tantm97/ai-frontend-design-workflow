use crate::core::fixture::rel;
use std::cell::RefCell;
use std::fs;
use std::time::Duration;

use super::*;
use crate::browser::visit::{Answer, Reply, Target};
use crate::core::fixture::{screen_page, variant_page, SCREEN};
use crate::core::paths::dfw_paths;
use crate::core::test_dir::TestDir;
use crate::core::util::{design_files, test_dir, write_atomic, write_json};
use crate::workflow::lock::{content_hash, field as lock_key, hash_of, LockedFile};
use crate::workflow::state::{field as state_key, mode_name, new_state, save_state};

const CART: &str = "cart";
const FIRST: &str = "v1";
const APP: &str = "http://localhost:3000";
const STUDIO: &str = "http://127.0.0.1:4600/";
const NARROW: &str = "mobile";
const WIDE: &str = "desktop";

/// A design of two screens with routes and two breakpoints, approved, and a Studio that runs.
fn project(label: &str) -> TestDir {
    let root = test_dir(label);
    let screen = |id: &str| json!({ "id": id, "route": format!("/{id}"), "variants": [{ "id": "a", "file": rel::join(file::SCREENS, &screen_page(id)) }] });
    let size = |id: &str, width: u32| json!({ "id": id, "width": width, "height": 10 });
    let manifest = json!({ "screens": [screen(SCREEN), screen(CART)], "breakpoints": [size(NARROW, 4), size(WIDE, 8)] });
    write_json(&root.join(rel::MANIFEST), &manifest).unwrap();
    for id in [SCREEN, CART] {
        write_atomic(&root.join(rel::screen(&screen_page(id))), id).unwrap();
    }
    let studio = json!({ "pid": std::process::id(), "url": STUDIO });
    write_json(&project_paths(&root).studio, &studio).unwrap();
    approve(&root, FIRST);
    root
}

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
    let mut state = new_state(mode_name::DESIGN, "".into()).unwrap();
    state[state_key::DESIGN][state_key::APPROVED] =
        json!([{ (state_key::VERSION): version, (state_key::HASH): hash }]);
    save_state(root, &mut state).unwrap();
}

/// Change `design/design.json` and approve it.
fn redesign(root: &Project, change: impl FnOnce(&mut Value)) {
    let file = root.join(rel::MANIFEST);
    let mut manifest = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    change(&mut manifest);
    write_json(&file, &manifest).unwrap();
    approve(root, FIRST);
}

/// Write one row of `width` pixels of which the first `dark` are black.
fn picture(job: &Job, dark: u32) -> ShotResult {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, job.width, 1);
    encoder.set_color(png::ColorType::Grayscale);
    let row: Vec<u8> = (0..job.width)
        .map(|x| if x < dark { 0 } else { 255 })
        .collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&row).unwrap();
    writer.finish().unwrap();
    write_atomic(&job.out, bytes).unwrap();
    ShotResult {
        out: job.out.clone(),
        ok: true,
        ..ShotResult::default()
    }
}

fn failure(job: &Job, why: &str) -> ShotResult {
    ShotResult {
        out: job.out.clone(),
        error: Some(why.to_string()),
        ..ShotResult::default()
    }
}

/// Set a value of the second screen.
fn set_cart(root: &Project, name: &str, value: impl Into<Value>) {
    redesign(root, |m| m[key::SCREENS][1][name] = value.into());
}

/// Where an image of a screen is, from the project's folder.
fn image_of(screen: &str, name: &str) -> String {
    [rel::SHOTS, file::SHOTS_VERIFY, screen, name].join("/")
}

fn is_app(job: &Job) -> bool {
    job.url.starts_with(APP)
}

/// The design is white, and the app has two dark pixels.
fn draw(job: &Job) -> ShotResult {
    picture(job, if is_app(job) { 2 } else { 0 })
}

fn ask(screens: &[&str]) -> Request {
    Request {
        screens: screens.iter().map(|id| id.to_string()).collect(),
        whole_app: false,
        url: APP.into(),
        route: None,
        session: None,
        script: Script::default(),
    }
}

/// Run with `one` for each shot.
fn run(
    root: &Project,
    request: &Request,
    one: impl Fn(&Job) -> ShotResult,
) -> Result<Vec<Compared>, String> {
    verify_screens(root, request, &|jobs| Ok(jobs.iter().map(&one).collect()))
        .map_err(|err| err.message().to_string())
}

/// The refusal of a request; the browser must not have started.
fn refused(root: &Project, request: &Request) -> String {
    let why = run(root, request, |_| panic!("the browser started")).unwrap_err();
    assert!(!root.join(rel::TRACKING).exists(), "{why}");
    why
}

fn recorded(root: &Path) -> String {
    fs::read_to_string(root.join(rel::TRACKING)).unwrap_or_default()
}

/// The record without the note that the page of the screen `id` was not seen since; it must be there.
fn before_the_note(root: &Path, id: &str) -> String {
    let mut doc: Value = serde_json::from_str(&recorded(root)).unwrap();
    let check = &mut doc[tracking::field::SCREENS][id][tracking::field::CHECK];
    let note = check
        .as_object_mut()
        .unwrap()
        .shift_remove(tracking::field::NOT_SEEN_AT);
    assert!(note.is_some_and(|at| at.is_string()), "{doc}");
    crate::core::util::to_json_pretty(&doc) + "\n"
}

/// When the page of the second screen was last tried and not seen.
fn not_seen_at(root: &Project) -> Option<String> {
    let row = tracking::overview(root).unwrap().rows.remove(1);
    row.check.unwrap().not_seen_at
}

#[test]
fn every_breakpoint_is_compared_and_the_largest_share_is_kept() {
    let root = project("verify-all");
    let urls = RefCell::new(Vec::new());
    let all = run(&root, &ask(&[CART, SCREEN, CART]), |job| {
        assert!(job.stays && job.inside.is_some());
        urls.borrow_mut().push(job.url.clone());
        draw(job)
    })
    .unwrap();
    assert_eq!(all.len(), 2, "a screen named twice counts once");
    let cart = format!("{STUDIO}{}", rel::screen(&screen_page(CART)));
    assert_eq!(urls.borrow()[..2], [cart, format!("{APP}/cart")]);
    let shots = all[0].outcome.as_ref().unwrap();
    let shares: Vec<_> = shots
        .iter()
        .map(|shot| (shot.picture.breakpoint.as_str(), shot.differs))
        .collect();
    assert_eq!(shares, [(NARROW, 0.5), (WIDE, 0.25)]);
    assert_eq!(shots[0].diff, image_of(CART, "mobile-diff.png"));
    for file in [&shots[1].design, &shots[1].picture.app, &shots[1].diff] {
        assert!(root.join(file).is_file(), "{file}");
    }
    let rows = tracking::overview(&root).unwrap().rows;
    for row in rows {
        let check = row.check.unwrap();
        assert_eq!((check.version.as_str(), check.differs), (FIRST, 0.5));
        assert_eq!(check.route, format!("/{}", row.id));
        assert_eq!(row.progress, None, "it marks nothing");
    }
    let printed = all[0].to_json();
    assert_eq!(printed[tracking::field::DIFFERS], 0.5);
    assert_eq!(printed[field::BREAKPOINTS].as_array().unwrap().len(), 2);
}

/// With `paths.design` the pages, the lock and the record are in that folder, and nothing is written
/// where the design would be without it.
#[test]
fn a_design_at_another_place_is_compared_and_recorded_there() {
    let moved = project("verify-places");
    let places = Places::named("ui/design", ".").unwrap();
    fs::create_dir_all(moved.join("ui")).unwrap();
    fs::rename(moved.join(file::DESIGN), moved.join(places.folder())).unwrap();
    let root = Project::with(moved.to_path_buf(), places);
    let mut state = crate::workflow::state::load_state(&moved).unwrap().unwrap();
    save_state(&root, &mut state).unwrap();
    let urls = RefCell::new(Vec::new());
    let all = run(&root, &ask(&[CART]), |job| {
        urls.borrow_mut().push(job.url.clone());
        draw(job)
    })
    .unwrap();
    let shots = all[0].outcome.as_ref().unwrap();
    assert_eq!((shots.len(), largest(shots)), (2, 0.5));
    let page = rel::join(file::SCREENS, &screen_page(CART));
    assert!(urls.borrow()[0].ends_with(&page), "{:?}", urls.borrow());
    let check = tracking::overview(&root).unwrap().rows[1].check.clone();
    assert_eq!(check.unwrap().route, "/cart");
    assert!(root.design_path(file::TRACKING).is_file());
    assert!(!root.join(file::DESIGN).exists());
}

#[test]
fn a_page_that_was_not_seen_records_nothing_and_stops_no_other() {
    let root = project("verify-failed");
    let request = Request {
        route: Some("/cart?key=s3cret#top".into()),
        ..ask(&[CART])
    };
    run(&root, &request, draw).unwrap();
    let mark = tracking::Edit::Mark {
        progress: Some(tracking::Progress::Verified),
        route: None,
    };
    tracking::edit(&root, &[CART.to_string()], &mark).unwrap();
    let before = recorded(&root);
    assert!(before.contains(r#""/cart""#), "{before}");
    for part in ["s3cret", "top", "localhost"] {
        assert!(!before.contains(part), "{before}");
    }
    let all = run(&root, &request, |job| {
        if is_app(job) {
            failure(job, &format!("cannot open {}: refused", job.url))
        } else {
            draw(job)
        }
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    let want = "the app: cannot open http://localhost:3000/cart: refused (mobile, desktop)";
    assert_eq!(why, want);
    // The numbers, the mark and the links stay; nothing but the time of the try is added.
    assert_eq!(before_the_note(&root, CART), before);
    let row = tracking::overview(&root).unwrap().rows.remove(1);
    assert!(row.is_checked(), "{row:?}");
    let told = row.to_json()[tracking::field::CHECK].clone();
    assert!(told[tracking::field::NOT_SEEN_AT].is_string(), "{told}");
    // The design alone, at one breakpoint, is enough; the other screen is recorded.
    let all = run(&root, &ask(&[CART, SCREEN]), |job| {
        let design = job.url.ends_with(&screen_page(CART));
        if design && job.width == 8 {
            failure(job, "answered 500")
        } else {
            draw(job)
        }
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert_eq!(why, "the design: answered 500 (desktop)");
    assert!(all[0].to_json()[tracking::field::DIFFERS].is_null());
    assert!(all[1].outcome.is_ok() && recorded(&root).contains(SCREEN));
}

/// An empty page, or one that still loads, would hardly differ from a mostly white design.
#[test]
fn a_page_that_shows_nothing_is_not_compared() {
    let root = project("verify-blank");
    let all = run(&root, &ask(&[CART, SCREEN]), |job| {
        let blank = job.url.ends_with(CART) && job.width == 8;
        picture(job, if is_app(job) && !blank { 2 } else { 0 })
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert!(why.starts_with("the app: the page is one plain colour"));
    assert!(why.ends_with("(desktop)"), "{why}");
    assert!(all[1].outcome.is_ok() && !recorded(&root).contains(CART));
}

#[test]
fn the_images_of_the_run_before_do_not_stay_beside_a_page_that_was_not_seen() {
    let root = project("verify-old-images");
    run(&root, &ask(&[CART, SCREEN]), draw).unwrap();
    run(&root, &ask(&[CART]), |job| failure(job, "gone")).unwrap();
    for name in ["mobile-design.png", "mobile-app.png", "desktop-diff.png"] {
        assert!(!root.join(image_of(CART, name)).exists(), "{name}");
        assert!(root.join(image_of(SCREEN, name)).exists(), "{name}");
    }
}

/// What is accepted can be read again, wherever the route came from; the rest is refused first.
#[test]
fn every_route_that_is_accepted_can_be_read_again() {
    const UNSEEN: &str = "invisible";
    let root = project("verify-routes");
    let long = format!("/{}", "a".repeat(5000));
    for good in ["/", "/a b", "/é/\"x\"", "/می\u{200c}خواهم", long.as_str()] {
        set_cart(&root, key::ROUTE, good);
        run(&root, &ask(&[CART]), draw).unwrap()[0]
            .outcome
            .as_ref()
            .unwrap();
        let row = &tracking::overview(&root).unwrap().rows[1];
        assert_eq!(row.check.as_ref().unwrap().route, good);
    }
    fs::remove_file(root.join(rel::TRACKING)).unwrap();
    let all = (0..=0x10_ffff).filter_map(char::from_u32);
    let odd: Vec<char> = all.filter(|c| !tracking::plain(&c.to_string())).collect();
    assert!(odd.contains(&'\u{202e}') && odd.contains(&'\u{85}'));
    for c in odd {
        let with = |route: String| Request {
            route: Some(route),
            ..ask(&[CART])
        };
        assert!(refused(&root, &with(format!("/a{c}b"))).contains(UNSEEN));
        assert!(refused(&root, &with(format!("/a?{c}"))).contains(UNSEEN));
    }
    set_cart(&root, key::ROUTE, "/\u{202e}");
    assert!(refused(&root, &ask(&[CART])).contains(UNSEEN));
}

#[test]
fn a_design_that_changes_during_the_run_is_not_recorded() {
    let root = project("verify-moved");
    let page = root.join(rel::screen(&screen_page(CART)));
    let all = run(&root, &ask(&[CART, SCREEN]), |job| {
        fs::write(&page, "other").unwrap();
        draw(job)
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert!(why.contains("changed while"), "{why}");
    assert!(all[1].outcome.is_ok());
    assert!(!recorded(&root).contains(CART));
}

#[test]
fn a_wrong_request_starts_no_browser() {
    let root = project("verify-wrong");
    let with = |screens: &[&str], route: &str| Request {
        route: Some(route.into()),
        ..ask(screens)
    };
    let gone = "gone";
    assert!(refused(&root, &ask(&[CART, gone])).contains(gone));
    assert!(refused(&root, &with(&[CART, SCREEN], "/x")).contains("one screen"));
    let evil = "//evil.example";
    assert!(refused(&root, &with(&[CART], evil)).contains(evil));
    let url = "http://user:s3cret@localhost".into();
    let why = refused(
        &root,
        &Request {
            url,
            ..ask(&[CART])
        },
    );
    assert!(!why.contains("s3cret"), "{why}");
    let many = "/orders/:id";
    set_cart(&root, key::ROUTE, many);
    assert!(refused(&root, &ask(&[CART])).contains(many));
    set_cart(&root, key::ROUTE, Value::Null);
    assert!(refused(&root, &ask(&[CART])).contains("no route"));
    let rename = |id: &str| redesign(&root, |m| m[key::BREAKPOINTS][1][key::ID] = id.into());
    for bad in ["../x", "Mobile"] {
        rename(bad);
        let why = refused(&root, &with(&[CART], "/"));
        assert!(why.contains(key::BREAKPOINTS), "{bad}: {why}");
    }
    fs::remove_file(dfw_paths(&root).studio).unwrap();
    rename(WIDE);
    assert!(refused(&root, &with(&[CART], "/")).contains("dfw studio start"));
}

#[test]
fn a_screen_that_is_being_changed_stops_only_itself() {
    let root = project("verify-changed");
    let page = rel::screen(&screen_page(CART));
    fs::write(root.join(&page), "other").unwrap();
    let why = refused(&root, &ask(&[CART, SCREEN]));
    assert!(why.contains(&page) && why.ends_with(REFUSAL.end), "{why}");
    assert!(run(&root, &ask(&[SCREEN]), draw).unwrap()[0]
        .outcome
        .is_ok());
}

#[test]
fn the_route_of_the_mark_comes_before_the_one_of_the_design() {
    let root = project("verify-route");
    let ids = [CART.to_string()];
    let basket = "/basket";
    let mark = tracking::Edit::Mark {
        progress: Some(tracking::Progress::Implemented),
        route: Some(basket.into()),
    };
    tracking::edit(&root, &ids, &mark).unwrap();
    let page = |request: &Request| run(&root, request, draw).unwrap()[0].page.clone();
    assert_eq!(
        page(&ask(&[CART])).as_deref(),
        Some("http://localhost:3000/basket")
    );
    let route = Some("/other".into());
    let asked = Request {
        route,
        ..ask(&[CART])
    };
    assert_eq!(page(&asked).as_deref(), Some("http://localhost:3000/other"));
    let row = &tracking::overview(&root).unwrap().rows[1];
    assert_eq!(row.route.as_deref(), Some(basket), "the mark keeps its");
}

#[test]
fn the_approved_variant_is_the_one_to_look_like() {
    let root = project("verify-variant");
    let second = rel::join(file::SCREENS, &variant_page(CART, "b"));
    write_atomic(&root.join(rel::design(&second)), "b").unwrap();
    redesign(&root, |m| {
        let variants = m[key::SCREENS][1][key::VARIANTS].as_array_mut().unwrap();
        variants.push(json!({ "id": "b", "file": second }));
    });
    assert!(refused(&root, &ask(&[CART])).contains(key::APPROVED_VARIANT));
    set_cart(&root, key::APPROVED_VARIANT, "z");
    refused(&root, &ask(&[CART]));
    set_cart(&root, key::APPROVED_VARIANT, "b");
    let urls = RefCell::new(Vec::new());
    run(&root, &ask(&[CART]), |job| {
        urls.borrow_mut().push(job.url.clone());
        draw(job)
    })
    .unwrap();
    assert!(urls.borrow()[0].ends_with(&variant_page(CART, "b")));
}

#[test]
fn what_was_not_shot_is_named() {
    let root = project("verify-rest");
    let (shared, own, themes) = (["empty"], ["error", "loading"], ["dark"]);
    redesign(&root, |m| {
        m[key::STATES] = json!(shared);
        m[key::THEMES] = json!(themes);
        m[key::SCREENS][1][key::STATES] = json!(own);
    });
    let all = run(&root, &ask(&[SCREEN, CART]), draw).unwrap();
    assert_eq!(all[0].states, shared);
    assert_eq!(all[1].states, own);
    assert_eq!(all[1].themes, themes);
}

#[test]
fn an_id_becomes_a_folder_only_when_it_is_a_plain_name() {
    let root = project("verify-id");
    let [out, home, nested] = ["../out", "Home", "orders/list"];
    set_cart(&root, key::ID, out);
    assert!(refused(&root, &ask(&[out])).contains("name of a file"));
    set_cart(&root, key::ID, home);
    assert!(refused(&root, &ask(&[SCREEN, home])).contains("letter case"));
    set_cart(&root, key::ID, nested);
    let all = run(&root, &ask(&[nested]), draw).unwrap();
    let shots = all[0].outcome.as_ref().unwrap();
    assert_eq!(shots[0].picture.app, image_of(nested, "mobile-app.png"));
}

/// The images of a project never leave it, and nothing is recorded without them.
#[cfg(unix)]
#[test]
fn a_folder_that_leads_out_of_the_project_gets_no_image() {
    let root = project("verify-link");
    let outside = test_dir("verify-link-outside");
    std::os::unix::fs::symlink(&*outside, dfw_paths(&root).shots).unwrap();
    // The screenshots of the real browser refuse the link themselves; here they are there.
    let all = run(&root, &ask(&[CART]), draw).unwrap();
    assert!(all[0].outcome.is_err());
    let diff = outside.join("verify/cart/mobile-diff.png");
    assert!(!diff.exists() && !root.join(rel::TRACKING).exists());
}

/// One of several screens without a page of its own stops only itself; alone it is refused.
#[test]
fn several_named_screens_are_compared_without_the_one_that_has_no_single_page() {
    let root = project("verify-several");
    set_cart(&root, key::ROUTE, "/cart/:id");
    let all = run(&root, &ask(&[CART, SCREEN]), draw).unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert!(why.contains("has a placeholder"), "{why}");
    assert!(!all[0].is_kept() && all[1].is_kept());
    assert!(recorded(&root).contains(SCREEN) && !recorded(&root).contains(CART));
}

/// Of a whole app the screens without one page are reported and the others compared; the same
/// screen by its name is refused.
#[test]
fn an_app_is_compared_without_the_screens_that_name_no_single_page() {
    let root = project("verify-app");
    set_cart(&root, key::ROUTE, "/cart/:id");
    let whole = Request {
        whole_app: true,
        ..ask(&[CART, SCREEN])
    };
    let named = refused(&root, &ask(&[CART]));
    let kept = root.join(image_of(CART, "mobile-app.png"));
    write_atomic(&kept, "of a run with --route").unwrap();
    let all = run(&root, &whole, |job| {
        assert!(!job.url.contains(CART), "{}", job.url);
        draw(job)
    })
    .unwrap();
    let [cart, home] = &all[..] else {
        panic!("{all:?}")
    };
    let why = cart.outcome.as_ref().unwrap_err();
    assert!(named == *why && why.contains("has a placeholder"), "{why}");
    assert_eq!((&cart.page, &cart.route), (&None, &None));
    assert_eq!(cart.to_json()[tracking::field::ROUTE], Value::Null);
    assert_eq!(
        home.page.as_deref(),
        Some(format!("{APP}/{SCREEN}").as_str())
    );
    assert_eq!(home.outcome.as_ref().unwrap().len(), 2);
    let file = recorded(&root);
    assert!(file.contains(SCREEN) && !file.contains(CART), "{file}");
    assert!(
        kept.is_file(),
        "the images of the screen that was not compared"
    );

    // Nothing to open: neither a Studio nor a browser is needed to say so.
    fs::remove_file(&project_paths(&root).studio).unwrap();
    let only = Request {
        whole_app: true,
        ..ask(&[CART])
    };
    let all = run(&root, &only, |_| panic!("a shot")).unwrap();
    assert!(all.len() == 1 && all[0].outcome.is_err());
}

/// The share of a page that was still loading is shown and not kept, and says why; the comparison
/// of before and the other screens stay as they are.
#[test]
fn a_page_that_was_still_loading_is_not_recorded() {
    const AFTER: Duration = Duration::from_secs(10);
    let root = project("verify-loading");
    run(&root, &ask(&[SCREEN]), draw).unwrap();
    let before = recorded(&root);
    let with = |screens: &[&str], busy: Busy| {
        run(&root, &ask(screens), |job| {
            assert_eq!(job.settles.is_some(), is_app(job), "{}", job.url);
            let here = is_app(job) && job.url.ends_with(SCREEN) && job.width == 4;
            let busy = here.then(|| busy.clone());
            ShotResult {
                busy,
                ..picture(job, u32::from(is_app(job)))
            }
        })
        .unwrap()
    };
    let open = vec!["http://localhost:3000/never".to_string()];
    let all = with(&[SCREEN], Busy::Loading { open, after: AFTER });
    assert_eq!(before_the_note(&root, SCREEN), before, "its numbers stay");
    let told = all[0].to_json();
    let why = "the app was still loading after 10 s (http://localhost:3000/never) at mobile";
    assert_eq!(told[field::NOT_RECORDED], why);
    assert_eq!(told[tracking::field::DIFFERS], 0.25, "the share is shown");
    let (narrow, wide) = (&told[field::BREAKPOINTS][0], &told[field::BREAKPOINTS][1]);
    let still = "still loading after 10 s (http://localhost:3000/never)";
    assert_eq!(narrow[field::STILL_BUSY], still);
    assert!(wide.get(field::STILL_BUSY).is_none());

    // Everything has come and the page goes on changing: kept, with the note.
    let all = with(&[SCREEN, CART], Busy::Changing { after: AFTER });
    let now = recorded(&root);
    assert!(now != before && now.contains("0.25") && now.contains(CART));
    assert!(!now.contains(tracking::field::NOT_SEEN_AT), "{now}");
    let told = all[0].to_json();
    assert!(told.get(field::NOT_RECORDED).is_none());
    let note = &told[field::BREAKPOINTS][0][field::STILL_BUSY];
    assert_eq!(note, "still changing after 10 s");
}

const EMPTY: &str = "empty";
const ERROR: &str = "error";
/// The page of a state that is not the page of the screen.
const OTHER: &str = "/cart/7";

/// The way into a state: an answer, and another page when `route` names one.
fn way(state: &str, route: Option<&str>) -> Way {
    Way {
        state: state.into(),
        route: route.map(str::to_string),
        answers: vec![Answer {
            method: None,
            path: "/api/*".into(),
            reply: Reply::Fails,
            times: None,
            from_step: 0,
        }],
        steps: Vec::new(),
        drawn: true,
    }
}

fn with_ways(screen: &str, ways: Vec<Way>) -> Request {
    Request {
        script: Script(BTreeMap::from([(screen.to_string(), ways)])),
        ..ask(&[CART])
    }
}

/// A state is compared with the drawing of that state, and the one nobody said how to get into is
/// named as before.
#[test]
fn a_state_with_a_way_into_it_is_compared_and_kept_with_the_default_one() {
    const LOADING: &str = "loading";
    let root = project("verify-states");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR, LOADING]));
    let request = with_ways(
        CART,
        vec![way(ERROR, Some("/cart/7?x=1")), way(EMPTY, None)],
    );
    let seen = RefCell::new(Vec::new());
    let all = run(&root, &request, |job| {
        seen.borrow_mut()
            .push((job.url.clone(), job.visit.answers.len()));
        let dark = if job.url.contains(OTHER) { 1 } else { 2 };
        picture(job, if is_app(job) { dark } else { 0 })
    })
    .unwrap();
    let page = format!("{STUDIO}{}", rel::screen(&screen_page(CART)));
    let app = format!("{APP}/cart");
    let seen = seen.into_inner();
    let narrow: Vec<_> = seen.chunks(2).step_by(2).flatten().cloned().collect();
    let want = [
        (page.clone(), 0),
        (app.clone(), 0),
        (format!("{page}?state=empty"), 0),
        (app, 1),
        (format!("{page}?state=error"), 0),
        (format!("{APP}/cart/7?x=1"), 1),
    ];
    assert_eq!(narrow, want);
    assert_eq!(all[0].states, [LOADING]);
    assert!(all[0].is_kept());
    let told = all[0].to_json();
    let states = told[field::COMPARED_STATES].as_array().unwrap();
    assert_eq!(states[1][field::STATE], ERROR);
    assert_eq!(states[1][tracking::field::DIFFERS], 0.25);
    assert_eq!(states[1][tracking::field::ROUTE], OTHER);
    let shot = &states[0][field::BREAKPOINTS][0][field::APP];
    assert_eq!(*shot, image_of(CART, "mobile__empty-app.png"));
    let check = tracking::overview(&root).unwrap().rows[1].check.clone();
    let check = check.unwrap();
    assert_eq!((check.differs, check.route.as_str()), (0.5, "/cart"));
    let shares = [(EMPTY.to_string(), 0.5), (ERROR.to_string(), 0.25)];
    assert_eq!(check.states, shares);
}

/// A run with fewer states says nothing of the others: their shares stay, with the time they were
/// compared, until the design of the screen is another one.
#[test]
fn a_run_with_fewer_states_keeps_the_shares_of_the_others() {
    const LOADING: &str = "loading";
    let root = project("verify-fewer");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR, LOADING]));
    run(
        &root,
        &with_ways(CART, vec![way(EMPTY, None), way(ERROR, None)]),
        draw,
    )
    .unwrap();
    let row = || tracking::overview(&root).unwrap().rows.remove(1);
    let first = row().check.unwrap();
    assert!(first.states_at.is_empty(), "all of one run");
    assert_eq!(row().not_compared, [LOADING]);
    run(&root, &with_ways(CART, vec![way(ERROR, None)]), |job| {
        picture(job, u32::from(is_app(job)))
    })
    .unwrap();
    let check = row().check.unwrap();
    let shares = [(EMPTY.to_string(), 0.5), (ERROR.to_string(), 0.25)];
    assert_eq!(check.states, shares);
    assert_eq!(check.states_at, [(EMPTY.to_string(), first.at)]);
    // What was tried now and not reached is no longer true.
    run(&root, &with_ways(CART, vec![way(ERROR, None)]), |job| {
        if job.visit.answers.is_empty() {
            draw(job)
        } else {
            failure(job, "step 1")
        }
    })
    .unwrap();
    assert_eq!(row().not_compared, [ERROR, LOADING]);
    set_cart(&root, key::TITLE, "Another");
    run(&root, &ask(&[CART]), draw).unwrap();
    assert!(!recorded(&root).contains(EMPTY), "of another drawing");
}

#[test]
fn a_state_that_was_not_reached_is_not_kept_and_the_others_are() {
    let root = project("verify-state-failed");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    let request = with_ways(CART, vec![way(ERROR, Some(OTHER)), way(EMPTY, None)]);
    let all = run(&root, &request, |job| {
        if job.url.ends_with(OTHER) {
            failure(job, "step 1 (wait \"h1\"): no such element")
        } else {
            draw(job)
        }
    })
    .unwrap();
    assert!(all[0].outcome.is_ok() && !all[0].is_kept());
    let file = recorded(&root);
    assert!(file.contains(EMPTY) && !file.contains(ERROR), "{file}");
    let told = all[0].to_json();
    let why = told[field::COMPARED_STATES][1][field::ERROR].as_str();
    assert!(why.unwrap().starts_with("the app: step 1"), "{why:?}");

    // Without the default state nothing is kept, and each state says so.
    let all = run(&root, &request, |job| {
        if is_app(job) && job.visit.answers.is_empty() {
            failure(job, "gone")
        } else {
            draw(job)
        }
    })
    .unwrap();
    assert_eq!(before_the_note(&root, CART), file, "its numbers stay");
    let told = all[0].to_json();
    let why = &told[field::COMPARED_STATES][0][field::NOT_RECORDED];
    assert_eq!(*why, WITHOUT_DEFAULT);
}

#[test]
fn ways_into_what_the_design_does_not_have_start_no_browser() {
    const SPACED: &str = "loading state";
    let root = project("verify-ways-wrong");
    set_cart(&root, key::STATES, json!([EMPTY, SPACED]));
    let gone = "gone";
    assert!(refused(&root, &with_ways(gone, vec![way(EMPTY, None)])).contains(gone));
    let why = refused(&root, &with_ways(CART, vec![way(gone, None)]));
    assert!(
        why.contains(gone) && why.contains("Its states: empty"),
        "{why}"
    );
    let why = refused(&root, &with_ways(CART, vec![way(SPACED, None)]));
    assert!(why.contains("name of an image"), "{why}");
    let evil = "//evil.example";
    let why = refused(&root, &with_ways(CART, vec![way(EMPTY, Some(evil))]));
    assert!(why.contains(evil), "{why}");
}

/// The session goes to the app alone: the Studio is another program on the same machine.
#[test]
fn only_the_app_gets_the_session() {
    const ENDED: &str = "ended at /login";
    const SECRET: &str = "s3cret";
    let root = project("verify-session");
    let session = Session {
        cookies: vec![json!({ "value": SECRET })],
        storage: Vec::new(),
    };
    let request = Request {
        session: Some(session),
        ..ask(&[CART])
    };
    let all = run(&root, &request, |job| {
        assert_eq!(job.visit.session.is_some(), is_app(job), "{}", job.url);
        if is_app(job) {
            failure(job, ENDED)
        } else {
            draw(job)
        }
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert!(
        why.contains("nothing in the session file is for localhost"),
        "{why}"
    );
    assert!(!format!("{all:?}{request:?}").contains(SECRET));

    let mut request = request;
    let own = request.session.as_mut().unwrap();
    own.cookies = vec![json!({ "domain": "localhost" })];
    let all = run(&root, &request, |job| failure(job, ENDED)).unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    assert!(why.contains("save the session again"), "{why}");
}

fn wait() -> Step {
    Step::Wait(Target {
        css: "h1".into(),
        text: None,
    })
}

/// `default` is the state a screen opens in: its own answers and steps, and the same drawing.
#[test]
fn the_default_state_can_have_a_way_too() {
    const DEFAULT_PAGE: &str = "default";
    let root = project("verify-default");
    set_cart(&root, key::STATES, json!([EMPTY]));
    let mut own = way(DEFAULT_PAGE, None);
    own.steps = vec![wait()];
    let request = with_ways(CART, vec![own.clone()]);
    let all = run(&root, &request, |job| {
        assert!(!job.url.contains("state="), "{}", job.url);
        assert_eq!(job.visit.steps.len(), usize::from(is_app(job)));
        draw(job)
    })
    .unwrap();
    assert!(all[0].in_states.is_empty() && !all[0].no_wait);
    assert_eq!(all[0].states, [EMPTY]);
    assert!(recorded(&root).contains(CART));

    own.route = Some(OTHER.into());
    let elsewhere = project("verify-default-route");
    let why = refused(&elsewhere, &with_ways(CART, vec![own]));
    assert!(why.contains("--route"), "{why}");
}

/// A request that was made is not yet a state that was drawn.
#[test]
fn a_state_without_a_wait_at_its_end_is_told() {
    let root = project("verify-no-wait");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    let mut waits = way(ERROR, None);
    waits.steps = vec![wait()];
    let all = run(&root, &with_ways(CART, vec![way(EMPTY, None), waits]), draw).unwrap();
    let told: Vec<bool> = all[0].in_states.iter().map(|state| state.no_wait).collect();
    assert_eq!((told, all[0].no_wait), (vec![true, false], false));
    let told = all[0].to_json();
    assert_eq!(told[field::COMPARED_STATES][0][field::NO_WAIT], true);
    assert!(all[0].is_kept(), "it fails nothing");
}

/// The images of a state stay as long as its share does; beside another drawing they would look like
/// its.
#[test]
fn images_of_states_do_not_outlive_the_next_run() {
    let root = project("verify-old-images");
    set_cart(&root, key::STATES, json!([EMPTY]));
    let all = run(&root, &with_ways(CART, vec![way(EMPTY, None)]), draw).unwrap();
    let shots = all[0].in_states[0].outcome.as_ref().unwrap();
    let of_state = root.join(&shots[0].picture.app);
    let other = root.join(image_of(CART, "my__notes.txt"));
    write_atomic(&other, "mine").unwrap();
    assert!(of_state.is_file());
    run(&root, &ask(&[CART]), draw).unwrap();
    assert!(of_state.is_file(), "its share is kept");
    set_cart(&root, key::TITLE, "Another");
    run(&root, &ask(&[CART]), draw).unwrap();
    assert!(!of_state.exists() && other.is_file());
}

/// The image of the page at the step that failed is named, when there is one.
#[test]
fn the_page_at_a_failed_step_is_named() {
    let root = project("verify-pictured");
    let all = run(&root, &ask(&[CART]), |job| {
        let mut shot = draw(job);
        if is_app(job) {
            (shot.ok, shot.pictured) = (false, job.width == 4);
            shot.error = Some("step 1".into());
        }
        shot
    })
    .unwrap();
    let why = all[0].outcome.as_ref().unwrap_err();
    let image = image_of(CART, "mobile-app.png");
    assert!(why.ends_with(&format!("showed then: {image}")), "{why}");
}

/// A page with its frame and no content differs from a mostly white design by very little. It is
/// kept as before, and told.
#[test]
fn a_page_that_lacks_the_text_of_the_drawing_is_told() {
    const ROW: &str = "Blue vase, 12 cm";
    const FRAME: &str = "Items on hold";
    let root = project("verify-lack");
    let all = run(&root, &ask(&[CART, SCREEN]), |job| {
        let rows = [ROW, "Reserved by Ann Lee", "Cancel or hand over"];
        let bare = is_app(job) && job.url.ends_with(CART);
        let rows = if bare { &rows[..0] } else { &rows[..] };
        let texts = [&[FRAME], rows].concat();
        ShotResult {
            texts: Some(texts.iter().map(|text| text.to_string()).collect()),
            ..picture(job, u32::from(is_app(job)))
        }
    })
    .unwrap();
    let told = all[0].to_json();
    let lack = &told[field::BREAKPOINTS][0][field::LACKS_TEXT];
    assert_eq!(lack[field::MISSING][0], ROW);
    assert_eq!(lack[field::EMPTY], false);
    assert!(all[0].is_kept() && recorded(&root).contains(CART));
    let other = all[1].to_json();
    assert!(other[field::BREAKPOINTS][0]
        .get(field::LACKS_TEXT)
        .is_none());
}

/// An app that is not there says nothing of its states: their shares stay with the default one, and
/// the note is for all of them.
#[test]
fn a_state_that_is_lost_with_the_default_one_keeps_its_share() {
    let root = project("verify-lost-both");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    let request = with_ways(CART, vec![way(ERROR, None)]);
    run(&root, &request, draw).unwrap();
    run(&root, &request, |job| failure(job, "HTTP 500")).unwrap();
    let row = tracking::overview(&root).unwrap().rows.remove(1);
    assert_eq!(row.not_compared, [EMPTY]);
    let check = row.check.unwrap();
    assert_eq!(check.states, [(ERROR.to_string(), 0.5)]);
    assert!(check.differs > 0.0 && check.not_seen_at.is_some());
}

/// The note is for the page and the drawing that were tried, and goes with the next comparison.
#[test]
fn numbers_are_told_as_old_until_the_page_is_compared_again() {
    let root = project("verify-note");
    let fails = |request: &Request| {
        run(&root, request, |job| failure(job, "HTTP 500")).unwrap();
    };
    fails(&ask(&[CART]));
    assert_eq!(recorded(&root), "", "nothing to tell anything of");
    run(&root, &ask(&[CART]), draw).unwrap();
    assert_eq!(not_seen_at(&root), None);
    let elsewhere = Request {
        route: Some(OTHER.into()),
        ..ask(&[CART])
    };
    fails(&elsewhere);
    assert_eq!(not_seen_at(&root), None, "another page");
    fails(&ask(&[CART]));
    assert!(not_seen_at(&root).is_some());
    run(&root, &ask(&[CART]), draw).unwrap();
    assert_eq!(not_seen_at(&root), None, "compared again");
    set_cart(&root, key::TITLE, "Another");
    fails(&ask(&[CART]));
    assert_eq!(not_seen_at(&root), None, "of another drawing");
}

/// The share of a state on one page says nothing of another page.
#[test]
fn another_route_keeps_no_share_of_before() {
    let root = project("verify-other-route");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    run(&root, &with_ways(CART, vec![way(ERROR, None)]), draw).unwrap();
    let image = root.join(image_of(CART, "mobile__error-app.png"));
    assert!(image.is_file());
    let request = Request {
        route: Some(OTHER.into()),
        ..ask(&[CART])
    };
    run(&root, &request, draw).unwrap();
    let row = tracking::overview(&root).unwrap().rows.remove(1);
    assert_eq!(row.not_compared, [EMPTY, ERROR]);
    assert!(!image.exists());
}

/// The states every screen has are no part of the design of one.
#[test]
fn a_state_taken_out_of_the_design_keeps_no_share() {
    let root = project("verify-state-gone");
    redesign(&root, |m| m[key::STATES] = json!([EMPTY, ERROR]));
    let request = with_ways(CART, vec![way(ERROR, None), way(EMPTY, None)]);
    run(&root, &request, draw).unwrap();
    redesign(&root, |m| m[key::STATES] = json!([EMPTY]));
    run(&root, &ask(&[CART]), draw).unwrap();
    let file = recorded(&root);
    assert!(file.contains(EMPTY) && !file.contains(ERROR), "{file}");
}

/// What a run leaves out and an earlier one compared is not told as never compared.
#[test]
fn a_state_with_a_share_of_before_is_told_as_such() {
    const EARLIER: &str = "fromEarlierRun";
    let root = project("verify-earlier");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    run(&root, &with_ways(CART, vec![way(ERROR, None)]), draw).unwrap();
    let all = run(&root, &ask(&[CART]), draw).unwrap();
    let told = all[0].to_json();
    assert_eq!(told[field::NOT_COMPARED][field::STATES], json!([EMPTY]));
    assert!(told[EARLIER][ERROR].is_string(), "{told}");
    let other = Request {
        route: Some(OTHER.into()),
        ..ask(&[CART])
    };
    let told = run(&root, &other, draw).unwrap()[0].to_json();
    assert_eq!(
        told[field::NOT_COMPARED][field::STATES],
        json!([EMPTY, ERROR])
    );
    assert!(told.get(EARLIER).is_none());
}

/// A share of another drawing compares nothing, also when the screen was marked since.
#[test]
fn shares_of_an_older_design_count_as_not_compared() {
    let root = project("verify-old-shares");
    set_cart(&root, key::STATES, json!([EMPTY, ERROR]));
    let ways = vec![way(ERROR, None), way(EMPTY, None)];
    run(&root, &with_ways(CART, ways), draw).unwrap();
    let row = || tracking::overview(&root).unwrap().rows.remove(1);
    assert!(row().not_compared.is_empty());
    run(&root, &ask(&[CART]), draw).unwrap();
    let earlier = || row().to_json()[tracking::field::CHECK][tracking::field::STATES_AT].clone();
    assert!(earlier().is_object());
    set_cart(&root, key::TITLE, "Another");
    assert_eq!(row().not_compared, [EMPTY, ERROR]);
    assert!(
        earlier().is_null(),
        "not both of an earlier run and not compared"
    );
    let built = tracking::Edit::Mark {
        progress: Some(tracking::Progress::Implemented),
        route: None,
    };
    tracking::edit(&root, &[CART.to_string()], &built).unwrap();
    let row = row();
    assert_eq!((row.stale, row.not_compared.len()), (false, 2));
    assert!(row.check.unwrap().stale, "the mark is no comparison");
}

/// The request with a steps file of these states of the second screen.
fn with_file(root: &Project, states: Value) -> Request {
    let file = root.join("steps.json");
    write_json(
        &file,
        &json!({ "schema": 1, "screens": { (CART): states } }),
    )
    .unwrap();
    Request {
        script: script::read(&file).unwrap(),
        ..ask(&[CART])
    }
}

const OFFLINE: &str = "offline";

/// The app can have a state that the design does not draw: its picture is taken and nothing is
/// compared, so it is no share, no failure and no sign that the screen was looked at.
#[test]
fn a_state_that_is_not_drawn_is_pictured_and_never_compared() {
    const STATES: &str = "undrawnStates";
    let root = project("verify-undrawn");
    set_cart(&root, key::STATES, json!([EMPTY]));
    let answers = json!([{ "url": "/api/*", "fails": true }]);
    let undrawn = json!({ "drawn": false, "route": OTHER, "answers": answers });
    let ways = json!({ (OFFLINE): undrawn, (EMPTY): { "answers": answers } });
    let request = with_file(&root, ways);
    let urls = RefCell::new(Vec::new());
    let all = run(&root, &request, |job| {
        urls.borrow_mut().push(job.url.clone());
        draw(job)
    })
    .unwrap();
    let urls = urls.into_inner();
    let page = [APP, OTHER].concat();
    assert_eq!(urls.iter().filter(|url| **url == page).count(), 2);
    assert_eq!(urls.len(), 2 * (2 + 2 + 1), "no drawing is asked for");
    assert!(all[0].is_kept() && all[0].states.is_empty());
    let told = all[0].to_json();
    let app = image_of(CART, "mobile__offline-app.png");
    assert!(root.join(&app).is_file());
    let one = &told[STATES][0];
    assert_eq!(
        (&one[field::STATE], &one[field::NO_WAIT]),
        (&json!(OFFLINE), &json!(true))
    );
    let shot = json!({ (tracking::field::ID): NARROW, (field::APP): app });
    assert_eq!(one[field::BREAKPOINTS][0], shot);
    assert_eq!(told[field::COMPARED_STATES].as_array().unwrap().len(), 1);
    assert!(!recorded(&root).contains(OFFLINE));
    // A page that is not seen fails nothing here, and the picture of before is gone.
    let undrawn = json!({ "drawn": false, "route": OTHER });
    let request = with_file(&root, json!({ (OFFLINE): undrawn }));
    let all = run(&root, &request, |job| {
        if job.url == page {
            failure(job, "HTTP 500")
        } else {
            draw(job)
        }
    })
    .unwrap();
    assert!(all[0].is_kept());
    let told = all[0].to_json();
    let why = told[STATES][0][field::ERROR].as_str().unwrap();
    assert!(why.contains("the app: HTTP 500"), "{why}");
    assert!(!root.join(&app).exists());
}

/// With only such a picture nothing of the screen was compared.
#[test]
fn a_picture_of_a_state_does_not_stand_for_the_screen() {
    let root = project("verify-undrawn-only");
    let undrawn = json!({ "drawn": false, "route": OTHER });
    let request = with_file(&root, json!({ (OFFLINE): undrawn }));
    let all = run(&root, &request, |job| {
        if job.url.ends_with(CART) {
            failure(job, "HTTP 404")
        } else {
            draw(job)
        }
    })
    .unwrap();
    assert!(!all[0].is_kept());
    let row = tracking::overview(&root).unwrap().rows.remove(1);
    assert!(row.check.is_none());
}

/// `drawn: false` on what the design has would hide a drawing that nobody compared.
#[test]
fn a_state_the_design_has_is_not_told_as_undrawn() {
    const HAS_IT: &str = "the design has it";
    const NO_NAME: &str = "cannot be a part of the name";
    let root = project("verify-undrawn-wrong");
    set_cart(&root, key::STATES, json!([EMPTY]));
    for (state, says) in [
        (EMPTY, HAS_IT),
        (DEFAULT, HAS_IT),
        ("Empty", NO_NAME),
        ("a/b", NO_NAME),
    ] {
        let ways = json!({ (state): { "drawn": false, "route": OTHER } });
        let why = refused(&root, &with_file(&root, ways));
        assert!(why.contains(says), "{state}: {why}");
    }
    let ways = json!({ (OFFLINE): { "route": OTHER } });
    let why = refused(&root, &with_file(&root, ways));
    assert!(why.contains("\"drawn\": false"), "{why}");
}

/// A state that fails on one page says nothing of its share on another.
#[test]
fn a_state_lost_on_another_route_keeps_its_share() {
    let root = project("verify-lost-elsewhere");
    set_cart(&root, key::STATES, json!([ERROR]));
    let request = with_ways(CART, vec![way(ERROR, None)]);
    run(&root, &request, draw).unwrap();
    let before = recorded(&root);
    let elsewhere = Request {
        route: Some(OTHER.into()),
        ..request
    };
    run(&root, &elsewhere, |job| failure(job, "HTTP 500")).unwrap();
    assert_eq!(recorded(&root), before);
}
