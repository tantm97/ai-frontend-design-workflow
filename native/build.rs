//! Passes the telemetry collector address from the build environment into the crate, and
//! tells cargo which embedded folders (src/assets.rs) to watch and how to link on macOS.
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
