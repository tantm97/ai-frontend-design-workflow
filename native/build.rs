//! Passes the telemetry collector address from the build environment into the crate, and
//! tells cargo which embedded folders (src/assets.rs) to watch and how to link on macOS. Also passes
//! on the release repository, the `repository` of `core/manifest.json`, and the commit of a build
//! that is no release.
//!
//! `DFW_OTLP_ENDPOINT` and `DFW_OTLP_HEADERS` are set by the release workflow from repository
//! secrets (see README-telemetry.md). Unset or empty means the binary has no address and
//! telemetry is off. Nothing in the repository holds an address or a token.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Embedded by src/assets.rs: a change there must rebuild the binary.
    for folder in [
        "studio",
        "templates",
        "kits",
        "assets",
        "workflow",
        "manifest.json",
    ] {
        println!("cargo:rerun-if-changed=../core/{folder}");
    }
    let Some(repo) = release_repo() else {
        eprintln!("core/manifest.json: repository must be https://github.com/<owner>/<repo>.");
        std::process::exit(1);
    };
    println!("cargo:rustc-env=DFW_RELEASE_REPO={repo}");
    println!(
        "cargo:rustc-env=DFW_BUILT_FROM={}",
        unreleased_commit().unwrap_or_default()
    );
    // The macOS linker writes the name of every public symbol into a program, and nothing reads them
    // there: with the crate as a library that was 0.8 MB of the release binary.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-Wl,-no_exported_symbols");
    }
    for name in ["DFW_OTLP_ENDPOINT", "DFW_OTLP_HEADERS"] {
        println!("cargo:rerun-if-env-changed={name}");
        let value = std::env::var(name).unwrap_or_default();
        let value = value.trim();
        if value.contains(['\n', '\r']) {
            eprintln!("{name} must be one line.");
            std::process::exit(1);
        }
        println!("cargo:rustc-env={name}={value}");
    }
}

/// The commit this is built from, when it is not the one of the release of its version: between two
/// releases the version is still that of the last. `None` also where git does not know.
fn unreleased_commit() -> Option<String> {
    // The release workflow builds a tag, and checks that it is the version.
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    if std::env::var("GITHUB_REF_TYPE").as_deref() == Ok("tag") {
        return None;
    }
    // The sources can lie inside another repository, whose commits say nothing of them.
    if git(&["rev-parse", "--show-prefix"])? != "native/" {
        return None;
    }
    for name in ["HEAD", "logs/HEAD"] {
        let file = git(&["rev-parse", "--git-path", name])?;
        if std::path::Path::new(&file).exists() {
            println!("cargo:rerun-if-changed={file}");
        }
    }
    let tag = format!("v{}", std::env::var("CARGO_PKG_VERSION").ok()?);
    let tags = git(&["tag", "--points-at", "HEAD"])?;
    if tags.lines().any(|name| name == tag) {
        return None;
    }
    git(&["rev-parse", "--short=12", "HEAD"]).filter(|commit| !commit.is_empty())
}

/// What `git <args>` prints in this folder, when it can answer.
#[allow(
    clippy::disallowed_methods,
    reason = "a build script cannot use the crate it builds"
)]
fn git(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.trim().to_string())
}

/// `owner/repo` from the one `"repository"` line of the manifest. The binary downloads and runs what
/// this repository releases, so anything but a plain GitHub address stops the build.
fn release_repo() -> Option<String> {
    let text = std::fs::read_to_string("../core/manifest.json").ok()?;
    let value = text.split_once("\"repository\"")?.1.split('"').nth(1)?;
    let repo = value.strip_prefix("https://github.com/")?;
    let (owner, name) = repo.split_once('/')?;
    let plain = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    (plain(owner) && plain(name)).then(|| repo.to_string())
}
