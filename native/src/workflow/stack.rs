//! Detect the technology stack of an existing project, which the handoff names.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::util::{glob_to_regex, iso_from_millis, read_json};

/// The keys of `.dfw/stack.json`: what [`detect_stack`] finds, and what `dfw stack` adds.
pub mod field {
    pub const DETECTED_AT: &str = "detectedAt";
    /// `javascript`, `static`, `php`, ... or `unknown`.
    pub const KIND: &str = "kind";
    /// `{ name, package?, version? }`.
    pub const FRAMEWORK: &str = "framework";
    /// A list of `{ name, package, version }`.
    pub const STYLING: &str = "styling";
    /// A list of `{ name, package, version? }`.
    pub const UI_LIBRARIES: &str = "uiLibraries";
    pub const LANGUAGE: &str = "language";
    pub const PACKAGE_MANAGER: &str = "packageManager";
    /// The files the detection read.
    pub const EVIDENCE: &str = "evidence";
    pub const IS_NEW_PROJECT: &str = "isNewProject";
    /// The display name of a framework or library.
    pub const NAME: &str = "name";
    /// The package (or the file) a framework or library was found by.
    pub const PACKAGE: &str = "package";
    /// The version range the project asks for.
    pub const VERSION: &str = "version";
    /// `proposed` or `approved` in a file of 0.6, with [`PROPOSED_AT`] and [`APPROVED_AT`]: nothing
    /// reads them, and `dfw stack set` drops them.
    pub const STATUS: &str = "status";
    /// `detected` for a proposal from `dfw stack detect --write`.
    pub const SOURCE: &str = "source";
    pub const PROPOSED_AT: &str = "proposedAt";
    pub const APPROVED_AT: &str = "approvedAt";
    /// A list of `{ name, version?, dev?, license?, purpose? }`: what the user agreed to add.
    pub const DEPENDENCIES: &str = "dependencies";
    /// Of a dependency: needed in development only.
    pub const DEV: &str = "dev";
    pub const LICENSE: &str = "license";
    /// Of a dependency: why the project needs it.
    pub const PURPOSE: &str = "purpose";
}

/// The shortest stack `dfw stack set` takes, for its refusals; the guide has the whole shape.
const EXAMPLE: &str =
    r#"{"framework":{"name":"Vue"},"styling":[{"name":"Tailwind CSS"}],"uiLibraries":[]}"#;

/// The name of a framework, a library or a dependency: text, or an object with a `name`. `None`
/// for anything else.
pub fn name_of(item: &Value) -> Option<&str> {
    item.as_str()
        .or_else(|| item.get(field::NAME).and_then(Value::as_str))
        .filter(|name| !name.trim().is_empty())
}

/// The name of the recorded framework, also from a file an earlier version took as text.
pub fn framework_name(stack: &Value) -> Option<&str> {
    stack.get(field::FRAMEWORK).and_then(name_of)
}

/// Refuse a stack its readers (the status, the handoff) could not read, naming the field.
pub fn check_stack(stack: &Value) -> Result<(), DfwError> {
    let refuse = |what: String| {
        Err(DfwError::new(format!(
            "The stack was not written: {what}. Example: {EXAMPLE}"
        )))
    };
    let Value::Object(map) = stack else {
        return refuse("it must be a JSON object".into());
    };
    let framework = map.get(field::FRAMEWORK);
    if !framework.is_some_and(|f| f.is_object() && name_of(f).is_some()) {
        return refuse(format!(
            "\"{}\" must be an object with a \"{}\"",
            field::FRAMEWORK,
            field::NAME
        ));
    }
    for key in [field::STYLING, field::UI_LIBRARIES, field::DEPENDENCIES] {
        let fits = match map.get(key) {
            None | Some(Value::Null) => true,
            Some(Value::Array(items)) => items.iter().all(|item| name_of(item).is_some()),
            Some(_) => false,
        };
        if !fits {
            return refuse(format!(
                "\"{key}\" must be a list of names, or of objects with a \"{}\"",
                field::NAME
            ));
        }
    }
    Ok(())
}

/// The keys of an app's `package.json` that dfw reads or writes (the stack detection and
/// `dfw inspector setup`).
pub mod package_json {
    /// The packages the app needs, by name.
    pub const DEPENDENCIES: &str = "dependencies";
    /// The packages needed in development only, by name.
    pub const DEV_DEPENDENCIES: &str = "devDependencies";
    /// The npm scripts, by name.
    pub const SCRIPTS: &str = "scripts";
    /// The script that starts the development server.
    pub const DEV_SCRIPT: &str = "dev";
}

/// The stack guides of the workflow skill, by a word of the framework's name.
const GUIDES: [(&str, &str); 10] = [
    ("react", "stacks/react.md"),
    ("next", "stacks/react.md"),
    ("remix", "stacks/react.md"),
    ("vue", "stacks/vue.md"),
    ("nuxt", "stacks/vue.md"),
    ("angular", "stacks/angular.md"),
    ("svelte", "stacks/svelte.md"),
    ("sveltekit", "stacks/svelte.md"),
    ("flutter", "stacks/flutter.md"),
    ("html", "stacks/html.md"),
];

/// A stack that is only the framework `name`, for `dfw stack set <name>`. The name goes into one
/// line of the handoff, so it is one line itself.
pub fn named(name: &str) -> Result<Value, DfwError> {
    let name = name.trim();
    if name.is_empty()
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err(DfwError::new(
            "The stack was not written: the name must be one line of text, for example dfw stack set Vue",
        ));
    }
    Ok(json!({ (field::FRAMEWORK): { (field::NAME): name } }))
}

/// What the handoff will point at for the framework `name`, in a sentence.
pub fn guide_note(name: &str) -> String {
    match guide(name) {
        Some(file) => format!("Guide the handoff names: {file} in the dfw skill."),
        None => {
            let words = GUIDES.map(|(word, _)| word).join(", ");
            format!("No guide for \"{name}\"; the handoff names the stack without one. There are guides for: {words}.")
        }
    }
}

/// The skill's guide for a framework, by the display name in `.dfw/stack.json` (`Next.js (React)`);
/// `None` for a framework without one.
pub fn guide(framework: &str) -> Option<&'static str> {
    let name = framework.to_lowercase();
    name.split(|c: char| !c.is_alphanumeric())
        .find_map(|word| GUIDES.iter().find(|(w, _)| *w == word))
        .map(|(_, file)| *file)
}

/// The package whose presence makes a project TypeScript (with `tsconfig.json`).
const TYPESCRIPT: &str = "typescript";

const FRAMEWORKS: [(&str, &str); 13] = [
    ("next", "Next.js (React)"),
    ("nuxt", "Nuxt (Vue)"),
    ("@sveltejs/kit", "SvelteKit"),
    ("@angular/core", "Angular"),
    ("@remix-run/react", "Remix (React)"),
    ("@builder.io/qwik", "Qwik"),
    ("astro", "Astro"),
    ("solid-js", "Solid"),
    ("svelte", "Svelte"),
    ("vue", "Vue"),
    ("preact", "Preact"),
    ("react", "React"),
    ("lit", "Lit (Web Components)"),
];

const STYLING: [(&str, &str); 9] = [
    ("tailwindcss", "Tailwind CSS"),
    ("styled-components", "styled-components"),
    ("@emotion/react", "Emotion"),
    ("@vanilla-extract/css", "vanilla-extract"),
    ("@pandacss/dev", "Panda CSS"),
    ("unocss", "UnoCSS"),
    ("sass", "Sass"),
    ("less", "Less"),
    ("bootstrap", "Bootstrap"),
];

const UI_LIBS: [(&str, &str); 16] = [
    ("@mui/material", "MUI"),
    ("antd", "Ant Design"),
    ("@chakra-ui/react", "Chakra UI"),
    ("@mantine/core", "Mantine"),
    ("@radix-ui/react-slot", "Radix (likely shadcn/ui)"),
    ("@headlessui/react", "Headless UI"),
    ("react-aria-components", "React Aria"),
    ("vuetify", "Vuetify"),
    ("primevue", "PrimeVue"),
    ("primereact", "PrimeReact"),
    ("element-plus", "Element Plus"),
    ("naive-ui", "Naive UI"),
    ("@angular/material", "Angular Material"),
    ("primeng", "PrimeNG"),
    ("bits-ui", "Bits UI"),
    ("@skeletonlabs/skeleton", "Skeleton"),
];

/// The manifest of a JavaScript project.
use crate::core::paths::file::PACKAGE_JSON;
/// The config of shadcn/ui.
const SHADCN_CONFIG: &str = "components.json";
const YARN_LOCK: &str = "yarn.lock";
/// The manifest of a Dart package: a Flutter app, or a program without widgets.
const PUBSPEC: &str = "pubspec.yaml";
const DJANGO_MARKER: &str = "manage.py";
const PYPROJECT: &str = "pyproject.toml";
const CARGO_TOML: &str = "Cargo.toml";

const LOCK_FILES: [(&str, &str); 5] = [
    ("pnpm-lock.yaml", "pnpm"),
    (YARN_LOCK, "yarn"),
    ("bun.lockb", "bun"),
    ("bun.lock", "bun"),
    ("package-lock.json", "npm"),
];

/// Marker file, kind and name of the stacks that are not JavaScript.
const OTHER: [(&str, &str, &str); 7] = [
    (
        "composer.json",
        "php",
        "PHP (Composer; check for Laravel/Symfony)",
    ),
    ("Gemfile", "ruby", "Ruby (check for Rails)"),
    ("go.mod", "go", "Go"),
    (PUBSPEC, "dart", "Dart"),
    (DJANGO_MARKER, "python", "Django"),
    (PYPROJECT, "python", "Python"),
    (CARGO_TOML, "rust", "Rust"),
];

/// Whether a pubspec takes a package from the Flutter SDK (`sdk: flutter`), as every Flutter project
/// does (docs.flutter.dev, "Flutter pubspec options"). Quotes, spaces and comments do not count.
fn is_flutter(pubspec: &str) -> bool {
    const FROM_THE_SDK: &str = "sdk:flutter";
    pubspec.lines().any(|line| {
        let code = line.split('#').next().unwrap_or_default();
        let bare: String = code
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
            .collect();
        bare.match_indices(FROM_THE_SDK).any(|(at, found)| {
            !bare[at + found.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
        })
    })
}

/// The members a pub workspace root lists under `workspace:`, as a block or in brackets.
fn pub_members(pubspec: &str) -> Vec<String> {
    const LIST: &str = "workspace:";
    let mut lines = pubspec
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim_end())
        .skip_while(|line| !line.starts_with(LIST));
    let first = lines.next().unwrap_or_default().trim_start_matches(LIST);
    std::iter::once(first)
        .chain(lines.take_while(|line| line.is_empty() || line.starts_with([' ', '\t', '-', ']'])))
        .flat_map(|line| line.split([',', '[', ']']))
        .map(|item| {
            item.trim()
                .trim_start_matches("- ")
                .trim_matches([' ', '"', '\''])
        })
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// The folders a member of a pub workspace names: `apps/shop`, or with a pattern `apps/*`. A part
/// of a pattern stands for one level, `**` too, and nothing goes through a link.
fn member_folders(root: &Path, member: &str) -> Vec<PathBuf> {
    let named = |folder: PathBuf, part: &str| match glob_to_regex(part) {
        Ok(pattern) if part.contains(['*', '?']) => {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            entries
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .filter(|entry| pattern.is_match(&entry.file_name().to_string_lossy()))
                .map(|entry| entry.path())
                .collect()
        }
        _ => vec![folder.join(part)],
    };
    let parts = member.split('/').filter(|part| !part.is_empty());
    parts.fold(vec![root.to_path_buf()], |folders, part| {
        let next = folders.into_iter().flat_map(|folder| named(folder, part));
        next.collect()
    })
}

/// Whether the pubspec in `root`, or one of a member of its pub workspace, is Flutter's. One that
/// cannot be read says nothing about Flutter.
fn has_flutter(root: &Path) -> bool {
    let read = |dir: &Path| fs::read_to_string(dir.join(PUBSPEC)).unwrap_or_default();
    let own = read(root);
    is_flutter(&own)
        || pub_members(&own)
            .iter()
            .flat_map(|member| member_folders(root, member))
            .any(|folder| is_flutter(&read(&folder)))
}

/// Every listed package the project depends on, as `{ name, package, version }`.
fn found(deps: &Map<String, Value>, table: &[(&str, &str)]) -> Vec<Value> {
    table
        .iter()
        .filter_map(|(dep, name)| {
            let version = deps.get(*dep).filter(|v| js::truthy(v))?;
            Some(json!({ (field::NAME): name, (field::PACKAGE): dep, (field::VERSION): version }))
        })
        .collect()
}

/// What the files at the project root say about its stack. The time is the real clock (`DFW_NOW` is
/// not read here).
pub fn detect_stack(root: &Path) -> Result<Value, DfwError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let mut kind = "unknown";
    let mut framework = Value::Null;
    let mut styling = Vec::new();
    let mut ui_libraries = Vec::new();
    let mut language = Value::Null;
    let mut package_manager = Value::Null;
    let mut evidence: Vec<String> = Vec::new();

    let pkg_path = root.join(PACKAGE_JSON);
    if pkg_path.exists() {
        let pkg = read_json(&pkg_path, Some(json!({})))?;
        let mut deps = js::spread(pkg.get(package_json::DEPENDENCIES));
        deps.extend(js::spread(pkg.get(package_json::DEV_DEPENDENCIES)));
        kind = "javascript";
        evidence.push(PACKAGE_JSON.into());
        framework = found(&deps, &FRAMEWORKS)
            .into_iter()
            .next()
            .unwrap_or(Value::Null);
        styling = found(&deps, &STYLING);
        ui_libraries = found(&deps, &UI_LIBS);
        if root.join(SHADCN_CONFIG).exists() {
            ui_libraries
                .push(json!({ (field::NAME): "shadcn/ui", (field::PACKAGE): SHADCN_CONFIG }));
            evidence.push(SHADCN_CONFIG.into());
        }
        let typescript = deps.get(TYPESCRIPT).is_some_and(js::truthy);
        language = if typescript || root.join("tsconfig.json").exists() {
            "TypeScript"
        } else {
            "JavaScript"
        }
        .into();
        if let Some((file, pm)) = LOCK_FILES.iter().find(|(f, _)| root.join(f).exists()) {
            package_manager = (*pm).into();
            evidence.push((*file).into());
        }
    }
    for (file, other_kind, name) in OTHER {
        if root.join(file).exists() {
            evidence.push(file.into());
            if kind == "unknown" {
                kind = other_kind;
                let flutter = file == PUBSPEC && has_flutter(root);
                framework = json!({ (field::NAME): if flutter { "Flutter" } else { name } });
            }
        }
    }
    if kind == "unknown" && root.exists() {
        let mut html = Vec::new();
        for entry in fs::read_dir(root)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.ends_with(".html") {
                html.push(name);
            }
        }
        if !html.is_empty() {
            kind = "static";
            framework = json!({ (field::NAME): "Plain HTML/CSS/JS" });
            evidence.extend(html.into_iter().take(3));
        }
    }
    let is_new_project = evidence.is_empty();
    Ok(json!({
        (field::DETECTED_AT): iso_from_millis(now),
        (field::KIND): kind,
        (field::FRAMEWORK): framework,
        (field::STYLING): styling,
        (field::UI_LIBRARIES): ui_libraries,
        (field::LANGUAGE): language,
        (field::PACKAGE_MANAGER): package_manager,
        (field::EVIDENCE): evidence,
        (field::IS_NEW_PROJECT): is_new_project,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::fixture::INDEX_FILE;
    use crate::core::util::{test_dir, to_json_compact};

    /// Each wrong shape is refused by the field it is in; the example and the guide's are taken.
    #[test]
    fn a_stack_of_the_wrong_shape_is_refused_by_its_field() {
        let check = |text: &str| check_stack(&serde_json::from_str(text).unwrap());
        check(EXAMPLE).unwrap();
        check(r#"{"framework":{"name":"A"},"styling":["css"],"uiLibraries":null}"#).unwrap();
        let quoted = |key: &str| format!("\"{key}\"");
        let framework = quoted(field::FRAMEWORK);
        let styling = quoted(field::STYLING);
        let object = "a JSON object".to_string();
        for (text, named) in [
            ("[1]", &object),
            ("null", &object),
            ("{}", &framework),
            (r#"{"framework":"React"}"#, &framework),
            (r#"{"framework":{"name":" "}}"#, &framework),
            (r#"{"framework":{"name":"A"},"styling":"css"}"#, &styling),
            (r#"{"framework":{"name":"A"},"styling":[{}]}"#, &styling),
            (
                r#"{"framework":{"name":"A"},"uiLibraries":{}}"#,
                &quoted(field::UI_LIBRARIES),
            ),
            (
                r#"{"framework":{"name":"A"},"dependencies":[1]}"#,
                &quoted(field::DEPENDENCIES),
            ),
        ] {
            let err = check(text).unwrap_err();
            assert!(
                err.message().contains(named.as_str()),
                "{text}: {}",
                err.message()
            );
        }
    }

    #[test]
    fn a_name_alone_is_a_stack() {
        const NEXT: &str = "Next.js (React)";
        let stack = named(&format!("  {NEXT} ")).unwrap();
        check_stack(&stack).unwrap();
        assert_eq!(framework_name(&stack), Some(NEXT));
        for bad in ["", "  ", "React\n- Stack: x", "a\u{7}b", "a\u{2028}b"] {
            assert!(named(bad).is_err(), "{bad:?}");
        }
        assert!(guide_note(NEXT).contains("stacks/react.md"));
        let none = guide_note("Qwik");
        assert!(none.starts_with("No guide for \"Qwik\"") && none.contains("svelte, "));
    }

    // The fields of the detected stack.
    const KIND: &str = "kind";
    const FRAMEWORK: &str = "framework";
    const EVIDENCE: &str = "evidence";
    const IS_NEW_PROJECT: &str = "isNewProject";

    /// A name finds its guide by a whole word.
    #[test]
    fn a_framework_name_finds_its_guide() {
        for (word, file) in GUIDES {
            assert_eq!(guide(word), Some(file));
        }
        assert_eq!(guide("Next.js (React)"), Some("stacks/react.md"));
        for none in ["Preact", "Qwik", ""] {
            assert_eq!(guide(none), None, "{none}");
        }
    }

    /// Every guide of the skill has a name that finds it, and the detected name of a Flutter
    /// project is one.
    #[test]
    fn every_guide_file_has_a_name() {
        let mut named: Vec<&str> = GUIDES.iter().map(|(_, file)| *file).collect();
        named.sort_unstable();
        named.dedup();
        let mut files: Vec<String> =
            crate::assets::file_names(crate::assets::Folder::Workflow, "stacks")
                .iter()
                .map(|name| format!("stacks/{name}"))
                .collect();
        files.sort_unstable();
        assert_eq!(named, files);

        // The name 0.11 and earlier recorded.
        assert_eq!(guide("Flutter/Dart"), Some("stacks/flutter.md"));
    }

    /// A pubspec is Flutter's when it takes a package from the Flutter SDK; a server in Dart has no
    /// widgets, so it has no guide.
    #[test]
    fn a_pubspec_is_flutter_only_with_the_flutter_sdk() {
        const FLUTTER: (&str, Option<&str>) = ("Flutter", Some("stacks/flutter.md"));
        const DART: (&str, Option<&str>) = ("Dart", None);
        for (text, (name, page)) in [
            (
                "name: a\ndependencies:\n  flutter:\n    sdk: flutter\n",
                FLUTTER,
            ),
            (
                "dependencies:\r\n  flutter:\r\n    sdk:   \"flutter\" # the SDK\r\n",
                FLUTTER,
            ),
            (
                "dependencies: { flutter: { sdk: flutter } }\n",
                FLUTTER,
            ),
            (
                "name: server\nenvironment:\n  sdk: ^3.13.0\ndependencies:\n  shelf: ^1.4.0\n",
                DART,
            ),
            (
                "name: server\n# flutter: { sdk: flutter }\ndependencies:\n  x: { sdk: flutter_x }\n",
                DART,
            ),
            ("", DART),
        ] {
            let root = test_dir("stack-pubspec");
            fs::write(root.join(PUBSPEC), text).unwrap();
            let detected = detect_stack(&root).unwrap();
            assert_eq!(framework_name(&detected), Some(name), "{text}");
            assert_eq!(detected[KIND], "dart");
            assert_eq!(guide(name), page, "{text}");
        }
    }

    /// The root of a pub workspace names its members; the SDK stands in theirs.
    #[test]
    fn a_pub_workspace_is_flutter_when_a_member_is() {
        const APP: &str = "apps/shop";
        for (text, flutter) in [
            (
                "name: all\nworkspace:\n  - tool # ours\n  - apps/shop\n",
                true,
            ),
            ("workspace: [tool, 'apps/shop']\ndev_dependencies:\n", true),
            ("workspace:\n  - apps/*\n", true),
            ("workspace: ['*/s?op/']\n", true),
            ("workspace:\n  - apps/**\n", true),
            ("workspace:\n  - tools/*\n  - apps/x*\n  - '*'\n", false),
            ("workspace:\n- tool\ndependencies:\n  - apps/shop\n", false),
            ("# workspace: [apps/shop]\n", false),
        ] {
            let root = test_dir("stack-pub-workspace");
            fs::create_dir_all(root.join(APP)).unwrap();
            fs::write(
                root.join(APP).join(PUBSPEC),
                "dependencies: { flutter: { sdk: flutter } }",
            )
            .unwrap();
            fs::write(root.join(PUBSPEC), text).unwrap();
            let detected = detect_stack(&root).unwrap();
            let found = guide(framework_name(&detected).unwrap());
            assert_eq!(found.is_some(), flutter, "{text}");
        }
    }

    #[test]
    fn an_empty_folder_is_a_new_project() {
        let root = test_dir("stack-empty");
        let d = detect_stack(&root).unwrap();
        let keys: Vec<&str> = d.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "detectedAt",
                KIND,
                FRAMEWORK,
                "styling",
                "uiLibraries",
                "language",
                "packageManager",
                EVIDENCE,
                IS_NEW_PROJECT
            ]
        );
        assert_eq!(d[KIND], "unknown");
        assert_eq!(d[IS_NEW_PROJECT], true);
        assert_eq!(d[FRAMEWORK], Value::Null);
    }

    #[test]
    fn a_javascript_project_names_framework_styling_libraries_and_package_manager() {
        let root = test_dir("stack-js");
        fs::write(
            root.join(PACKAGE_JSON),
            r#"{"dependencies":{"react":"^19.0.0","next":"15.1.0","@mui/material":"6"},"devDependencies":{"tailwindcss":"4.0.0","sass":"1","typescript":"5.7"}}"#,
        )
        .unwrap();
        fs::write(root.join(SHADCN_CONFIG), "{}").unwrap();
        fs::write(root.join(YARN_LOCK), "").unwrap();
        fs::write(root.join("package-lock.json"), "{}").unwrap();
        fs::write(root.join(CARGO_TOML), "").unwrap();
        let d = detect_stack(&root).unwrap();
        assert_eq!(d[KIND], "javascript");
        assert_eq!(
            to_json_compact(&d[FRAMEWORK]),
            r#"{"name":"Next.js (React)","package":"next","version":"15.1.0"}"#
        );
        let names = |key: &str| -> Vec<String> {
            d[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(names("styling"), ["Tailwind CSS", "Sass"]);
        assert_eq!(names("uiLibraries"), ["MUI", "shadcn/ui"]);
        assert_eq!(d["language"], "TypeScript");
        assert_eq!(d["packageManager"], "yarn");
        assert_eq!(
            d[EVIDENCE],
            json!([PACKAGE_JSON, SHADCN_CONFIG, YARN_LOCK, CARGO_TOML])
        );
        assert_eq!(d[IS_NEW_PROJECT], false);
    }

    #[test]
    fn other_stacks_and_plain_html() {
        let root = test_dir("stack-other");
        fs::write(root.join(DJANGO_MARKER), "").unwrap();
        fs::write(root.join(PYPROJECT), "").unwrap();
        fs::write(root.join(INDEX_FILE), "").unwrap();
        let d = detect_stack(&root).unwrap();
        assert_eq!(d[KIND], "python");
        assert_eq!(d[FRAMEWORK], json!({ "name": "Django" }));
        assert_eq!(d[EVIDENCE], json!([DJANGO_MARKER, PYPROJECT]));

        let site = test_dir("stack-static");
        fs::write(site.join(INDEX_FILE), "").unwrap();
        let d = detect_stack(&site).unwrap();
        assert_eq!(d[KIND], "static");
        assert_eq!(d[FRAMEWORK], json!({ "name": "Plain HTML/CSS/JS" }));
        assert_eq!(d[EVIDENCE], json!([INDEX_FILE]));
        assert_eq!(d["language"], Value::Null);
    }
}
