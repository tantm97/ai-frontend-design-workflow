//! Passes the telemetry collector address from the build environment into the crate, and
//! tells cargo which embedded folders (src/assets.rs) to watch. Also passes on the release
//! repository, the `repository` of `core/manifest.json`.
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
