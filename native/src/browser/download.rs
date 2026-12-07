//! Ports `installBrowser` and `checkedDownloadUrl` of `core/lib/cdp.mjs`: the one-time download
//! of Google's chrome-headless-shell ("dfw setup --browser") for machines without Chrome, Edge
//! or Chromium.

use std::fs;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use super::launch::{
    browser_dir, browser_next_step, current, find_browser_on, status, FoundBrowser,
};
use crate::core::error::DfwError;
use crate::core::http::{self, Failed, Source, Verify};
use crate::core::platform::{node_arch, node_platform, system_libc, Libc};
use crate::core::util::{sha256, to_json_compact, to_json_pretty};

const CFT_URL: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const DOWNLOAD_HOST: &str = "storage.googleapis.com";

/// Where the index and the archive come from: Chrome for Testing publishes no checksum, so the
/// archive's is recorded (`archive.json`).
struct Sources {
    index: Source,
    archive: Source,
}

const CFT: Sources = Sources {
    index: Source {
        host: "googlechromelabs.github.io",
        redirects: &[],
        verify: Verify::Read,
    },
    archive: Source {
        host: DOWNLOAD_HOST,
        redirects: &[],
        verify: Verify::RecordedOnly,
    },
};
/// The archive is about 100 MB: 20 minutes is a slow line, not a hung one.
const ZIP_TIMEOUT_S: u64 = 20 * 60;
/// Size caps: the index is a few hundred kB, an archive about 100 MB.
const INDEX_LIMIT: u64 = 16 << 20;
const ZIP_LIMIT: u64 = 1 << 30;

/// The keys of the Chrome for Testing index dfw reads:
/// `{ channels: { Stable: { version, downloads: { chrome-headless-shell: [{ platform, url }] } } } }`.
mod index {
    pub const CHANNELS: &str = "channels";
    pub const STABLE: &str = "Stable";
    pub const VERSION: &str = "version";
    pub const DOWNLOADS: &str = "downloads";
    pub const HEADLESS_SHELL: &str = "chrome-headless-shell";
    /// Chrome for Testing's name of the platform (`mac-arm64`).
    pub const PLATFORM: &str = "platform";
    pub const URL: &str = "url";
}

/// The keys of `archive.json` next to the unpacked shell: what was downloaded, since Chrome for
/// Testing publishes no checksum.
mod archive {
    /// The URL dfw asked for.
    pub const URL: &str = "url";
    /// The URL the download ended at, after redirects.
    pub const LANDED: &str = "landed";
    pub const BYTES: &str = "bytes";
    pub const SHA256: &str = "sha256";
}

/// Chrome for Testing's name of this platform, or `None` when it has no build for it (or none
/// that starts on this system's C library).
fn cft_platform(libc: Libc) -> Option<&'static str> {
    if !libc.runs_glibc_programs() {
        return None;
    }
    match (node_platform(), node_arch()) {
        ("darwin", "arm64") => Some("mac-arm64"),
        ("darwin", _) => Some("mac-x64"),
        ("win32", "ia32") => Some("win32"),
        ("win32", _) => Some("win64"),
        ("linux", "arm64") => Some("linux-arm64"),
        ("linux", "x64") => Some("linux64"),
        _ => None,
    }
}

/// `checkedDownloadUrl(url)`: the archive is unpacked and run, so it is accepted only over
/// https from Google's storage host, whatever the index says. Returns the URL, or an error.
///
/// Stricter than `new URL()` in Node on purpose: a URL the WHATWG parser would first repair
/// (backslashes, an empty user name, a percent-encoded host, tabs) is refused, never repaired.
// The tests prove the URL rules with it; the download itself checks the index entry as it
// came (`checked`).
#[cfg(test)]
pub fn checked_download_url(url: &str) -> Result<String, DfwError> {
    checked(&Value::String(url.to_string()))
}

fn checked(url: &Value) -> Result<String, DfwError> {
    url.as_str().and_then(storage_href).ok_or_else(|| {
        DfwError::new(format!(
            "refusing to download a browser from {}: expected https://{DOWNLOAD_HOST}/...",
            // JSON.stringify(undefined) is "undefined".
            if url.is_null() {
                "undefined".to_string()
            } else {
                to_json_compact(url)
            }
        ))
    })
}

/// The normalised URL when it is `https://storage.googleapis.com[:port]/...` without credentials.
fn storage_href(url: &str) -> Option<String> {
    let url = url.trim_matches(|c: char| c <= ' ');
    if url.chars().any(|c| c.is_control() || c == '\\' || c == ' ') {
        return None;
    }
    let rest = url
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("https://"))
        .map(|_| &url[8..])?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if !host.eq_ignore_ascii_case(DOWNLOAD_HOST) {
        return None;
    }
    let port = match port {
        None | Some("") | Some("443") => String::new(),
        Some(p) if p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok() => {
            format!(":{}", p.trim_start_matches('0'))
        }
        Some(_) => return None,
    };
    let slash = if tail.starts_with('/') { "" } else { "/" };
    Some(format!("https://{DOWNLOAD_HOST}{port}{slash}{tail}"))
}

/// `installBrowser({ log })`: download Google's chrome-headless-shell (Chrome for Testing,
/// stable) into `~/.config/dfw/browser`. Returns `{ installed, path, source, version }`.
pub fn install_browser(log: &dyn Fn(&str)) -> Result<Value, DfwError> {
    let libc = system_libc();
    if !libc.runs_glibc_programs() {
        return found_instead(libc, find_browser_on(libc), log);
    }
    let plat = cft_platform(libc).ok_or_else(|| no_build(libc))?;
    install_from(&CFT, CFT_URL, plat, libc, &browser_dir(), checked, log)
}

/// On a system the headless shell cannot start on: the browser renders use instead, or the
/// refusal with the next step.
fn found_instead(
    libc: Libc,
    found: Option<FoundBrowser>,
    log: &dyn Fn(&str),
) -> Result<Value, DfwError> {
    let b = found.ok_or_else(|| no_build(libc))?;
    log(&format!(
        "No download: renders use {} ({}).",
        b.path.display(),
        b.source
    ));
    Ok(json!({
        (status::INSTALLED): true,
        (status::PATH): b.path.to_string_lossy(),
        (status::SOURCE): b.source,
        (status::VERSION): b.version,
    }))
}

/// Why no headless Chrome is downloaded here, and what to do instead.
fn no_build(libc: Libc) -> DfwError {
    if libc.runs_glibc_programs() {
        DfwError::new(format!(
            "No headless Chrome build for {}-{}; install Chromium with your package manager (it is found automatically) or set DFW_BROWSER.",
            node_platform(),
            node_arch()
        ))
    } else {
        DfwError::new(format!(
            "No headless Chrome download: {}.",
            browser_next_step(libc)
        ))
    }
}

/// [`install_browser`] with the sources, index URL, platform, target folder and URL check given.
fn install_from(
    sources: &Sources,
    index_url: &str,
    plat: &str,
    libc: Libc,
    browser_dir: &Path,
    check: fn(&Value) -> Result<String, DfwError>,
    log: &dyn Fn(&str),
) -> Result<Value, DfwError> {
    // Before any network call: a glibc build cannot start here.
    if !libc.runs_glibc_programs() {
        return Err(no_build(libc));
    }
    let index: Value =
        serde_json::from_slice(&fetch(&sources.index, index_url, 30, INDEX_LIMIT)?.1)?;
    let stable = index
        .get(index::CHANNELS)
        .and_then(|c| c.get(index::STABLE));
    let dl = stable
        .and_then(|s| {
            s.get(index::DOWNLOADS)?
                .get(index::HEADLESS_SHELL)?
                .as_array()
        })
        .and_then(|list| {
            list.iter()
                .find(|d| d.get(index::PLATFORM).and_then(Value::as_str) == Some(plat))
        })
        .ok_or_else(|| {
            DfwError::new(format!(
                "Chrome for Testing has no headless shell for {plat}."
            ))
        })?;
    let from = check(dl.get(index::URL).unwrap_or(&Value::Null))?;
    let version = stable
        .and_then(|s| s.get(index::VERSION))
        .unwrap_or(&Value::Null);
    // The version becomes a folder name: digits and dots only.
    let version = version
        .as_str()
        .filter(|v| {
            !v.is_empty()
                && v.split('.')
                    .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .ok_or_else(|| {
            DfwError::new(format!(
                "unexpected Chrome version {} in the Chrome for Testing index.",
                if version.is_null() {
                    "undefined".to_string()
                } else {
                    to_json_compact(version)
                }
            ))
        })?;
    let dir = browser_dir.join(version);
    let exe = dir
        .join(format!("chrome-headless-shell-{plat}"))
        .join(if plat.starts_with("win") {
            "chrome-headless-shell.exe"
        } else {
            "chrome-headless-shell"
        });
    if !exe.exists() {
        fs::create_dir_all(&dir)?;
        let host = from.split('/').nth(2).unwrap_or_default();
        log(&format!(
            "Downloading headless Chrome {version} ({plat}) from {host} ..."
        ));
        // A redirect must stay on the same host (`http::download`). Chrome for Testing
        // publishes no checksum for its archives: what was unpacked is recorded instead, so a
        // later question "which file was this" has an answer.
        let (landed, zip) = fetch(&sources.archive, &from, ZIP_TIMEOUT_S, ZIP_LIMIT)?;
        crate::core::util::write_atomic(
            &dir.join("archive.json"),
            to_json_pretty(
                &json!({ (archive::URL): from, (archive::LANDED): landed, (archive::BYTES): zip.len(), (archive::SHA256): sha256(&zip) }),
            ),
        )?;
        let extracted = unpack(&zip, &dir);
        if extracted.is_err() || !exe.exists() {
            let why = extracted
                .err()
                .map_or_else(|| format!("no {} in it", exe.display()), |e| e.to_string());
            return Err(DfwError::new(format!(
                "could not extract the headless Chrome archive ({why})."
            )));
        }
    }
    let exe_text = exe.display().to_string();
    crate::core::util::write_atomic(
        &browser_dir.join("current.json"),
        to_json_pretty(
            &json!({ (current::VERSION): version, (current::PLATFORM): plat, (current::PATH): exe_text }),
        ),
    )?;
    Ok(
        json!({ (status::INSTALLED): true, (status::PATH): exe_text, (status::SOURCE): "downloaded", (status::VERSION): version }),
    )
}

/// GET a URL from `source`: the URL it ended at (after redirects) and the body. `HTTP <status>`
/// and a URL off the source's host are errors.
fn fetch(
    source: &Source,
    url: &str,
    timeout_s: u64,
    limit: u64,
) -> Result<(String, Vec<u8>), DfwError> {
    let res = http::download(
        source,
        url,
        None,
        &[],
        Duration::from_secs(timeout_s),
        limit,
    )
    .map_err(|e| match e {
        Failed::Transport(e) => DfwError::internal(format!("fetch failed: {url}: {e}")),
        Failed::Status(status) => DfwError::new(format!("download failed: HTTP {status}")),
        Failed::Refused { url, host } => DfwError::new(format!(
            "refusing to download a browser from {}: expected https://{host}/...",
            to_json_compact(&Value::String(url))
        )),
        other @ Failed::Mismatch { .. } => DfwError::new(other.to_string()),
    })?;
    Ok((res.landed, res.body))
}

/// Unpack a zip archive into `dir`, keeping executable bits. An entry that would climb out of
/// `dir` (`..`) or a symbolic link fails the whole archive; an absolute name (`/x`, `C:\x`)
/// loses its root and lands under `dir` (`enclosed_name`). Links are refused
/// outright: a link checked on its own can still be chained (`d/l -> ..`, then `e -> d/l/..`,
/// then `e/x`) to write outside `dir`, and the headless shell archives hold none (plain files
/// and folders: the binary, its libraries and resources).
///
/// The one archive reader of the crate (`zip::ZipArchive::new` is a `disallowed-methods` entry,
/// §0 row 41). Each entry of the downloaded archive is streamed into the fresh folder it unpacks
/// to (symbolic links refused); no reader looks at it before the unpack ends.
#[allow(
    clippy::disallowed_methods,
    reason = "the one archive reader, streaming each entry into a fresh private folder"
)]
fn unpack(zip_bytes: &[u8], dir: &Path) -> io::Result<()> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(io::Error::other)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        let rel: PathBuf = entry
            .enclosed_name()
            .ok_or_else(|| bad("an entry points outside the archive"))?;
        let to = dir.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&to)?;
            continue;
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        if entry.is_symlink() {
            return Err(bad("the archive holds a symbolic link"));
        }
        let mode = entry.unix_mode();
        let mut file = fs::File::create(&to)?;
        io::copy(&mut entry, &mut file)?;
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&to, fs::Permissions::from_mode(mode & 0o777))?;
        }
        #[cfg(not(unix))]
        let _ = mode;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::util::serve_routes as serve;
    use crate::core::util::test_dir;
    use std::collections::HashMap;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use zip::write::SimpleFileOptions;

    /// The platform the fixture index has a headless shell for.
    const PLATFORM: &str = "test-plat";
    /// The good index of the fixture server.
    const INDEX: &str = "index.json";

    /// cdp: the headless Chrome download is https on storage.googleapis.com only
    #[test]
    fn download_is_https_on_storage_googleapis_com_only() {
        let ok = "https://storage.googleapis.com/chrome-for-testing-public/131.0.6778.85/mac-arm64/chrome-headless-shell-mac-arm64.zip";
        assert_eq!(checked_download_url(ok).unwrap(), ok);
        for bad in [
            "http://storage.googleapis.com/chrome-for-testing-public/x.zip",
            "https://storage.googleapis.com.evil.example/x.zip",
            "https://evil.example/storage.googleapis.com/x.zip",
            "https://user:pw@storage.googleapis.com/x.zip",
            "https://storage.googleapis.com@evil.example/x.zip",
            "file:///tmp/x.zip",
            "not a url",
        ] {
            let err = checked_download_url(bad).unwrap_err();
            assert!(
                err.message().starts_with("refusing to download a browser"),
                "{bad}"
            );
        }
        // `undefined` in the JS test: the index entry has no url.
        assert_eq!(
            checked(&Value::Null).unwrap_err().message(),
            "refusing to download a browser from undefined: expected https://storage.googleapis.com/..."
        );
        assert_eq!(
            checked_download_url("http://x/\"y").unwrap_err().message(),
            "refusing to download a browser from \"http://x/\\\"y\": expected https://storage.googleapis.com/..."
        );
    }

    #[test]
    fn url_check_normalises_like_the_url_parser_and_refuses_what_it_would_repair() {
        assert_eq!(
            checked_download_url("HTTPS://Storage.GoogleAPIs.com").unwrap(),
            "https://storage.googleapis.com/"
        );
        assert_eq!(
            checked_download_url("https://storage.googleapis.com:443/a?b#c").unwrap(),
            "https://storage.googleapis.com/a?b#c"
        );
        // Another port stays: the URL is already in its normal form.
        const OTHER_PORT: &str = "https://storage.googleapis.com:8443/a";
        assert_eq!(checked_download_url(OTHER_PORT).unwrap(), OTHER_PORT);
        for bad in [
            "https://storage.googleapis.com\\@evil.example/x.zip",
            "https:\\\\storage.googleapis.com/x.zip",
            "https://storage.googleapis.com:99999/x.zip",
            "https://storage.googleapis.com:80x/x.zip",
            "https://storage.googleapis.com./x.zip",
            "https://storage%2Egoogleapis.com/x.zip",
            "https://@storage.googleapis.com/x.zip",
            "https://storage.googleapis.com/a b.zip",
            "https://storage.googleapis.com/a\tb.zip",
            "https:/storage.googleapis.com/x.zip",
            "",
        ] {
            assert!(checked_download_url(bad).is_err(), "{bad}");
        }
    }

    fn zip_of(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body, mode) in files {
            writer
                .start_file(*name, SimpleFileOptions::default().unix_permissions(*mode))
                .unwrap();
            writer.write_all(body).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn index(version: &Value, url: &str) -> Vec<u8> {
        json!({ "channels": { "Stable": { "version": version, "downloads": { "chrome-headless-shell": [
            { "platform": "other-plat", "url": "https://storage.googleapis.com/other.zip" },
            { "platform": PLATFORM, "url": url },
        ] } } } })
        .to_string()
        .into_bytes()
    }

    /// The fixture servers, as the index's and the archive's sources.
    const LOCAL: Sources = Sources {
        index: Source {
            host: http::LOOPBACK,
            redirects: &[],
            verify: Verify::Read,
        },
        archive: Source {
            host: http::LOOPBACK,
            redirects: &[],
            verify: Verify::RecordedOnly,
        },
    };

    /// The test's stand-in for the host check: the local fixture server only.
    fn local_only(url: &Value) -> Result<String, DfwError> {
        url.as_str()
            .filter(|u| u.starts_with("http://127.0.0.1:"))
            .map(str::to_string)
            .ok_or_else(|| DfwError::new("not the fixture server"))
    }

    /// A browser folder and two local servers: one with the archive, one with the indexes that
    /// point at it (the index names its own server, so it is built once the port is known).
    struct LocalIndex {
        _root: crate::core::test_dir::TestDir,
        home: PathBuf,
        base: String,
        files: String,
        file_hits: Arc<AtomicUsize>,
        /// The C library the install sees (glibc unless a test sets another).
        libc: std::cell::Cell<Libc>,
    }

    impl LocalIndex {
        fn new() -> Self {
            let root = test_dir("download");
            let home = root.join("browser");
            let (files, file_hits) = serve(HashMap::from([(
                "/shell.zip".to_string(),
                (200, shell_archive()),
            )]));
            let (base, _) = serve(index_routes(&files));
            Self {
                _root: root,
                home,
                base,
                files,
                file_hits,
                libc: std::cell::Cell::new(Libc::Glibc),
            }
        }

        /// `install_from` with the index `name` of the fixture server.
        fn install(
            &self,
            name: &str,
            plat: &str,
            check: fn(&Value) -> Result<String, DfwError>,
            log: &dyn Fn(&str),
        ) -> Result<Value, DfwError> {
            install_from(
                &LOCAL,
                &format!("{}/{name}", self.base),
                plat,
                self.libc.get(),
                &self.home,
                check,
                log,
            )
        }

        /// How many times the archive was downloaded.
        fn hits(&self) -> usize {
            self.file_hits.load(Ordering::SeqCst)
        }

        /// Where the installed shell lands.
        fn exe(&self) -> PathBuf {
            self.home
                .join("131.0.6778.85")
                .join("chrome-headless-shell-test-plat")
                .join("chrome-headless-shell")
        }
    }

    /// The headless shell archive: an executable and a licence.
    fn shell_archive() -> Vec<u8> {
        zip_of(&[
            (
                "chrome-headless-shell-test-plat/chrome-headless-shell",
                b"#!/bin/sh\necho shell\n",
                0o755,
            ),
            ("chrome-headless-shell-test-plat/LICENSE", b"license", 0o644),
        ])
    }

    /// The indexes: a good one, a look-alike host, a version that is a path, a missing archive.
    fn index_routes(files: &str) -> HashMap<String, (u16, Vec<u8>)> {
        HashMap::from([
            (
                format!("/{INDEX}"),
                (
                    200,
                    index(&json!("131.0.6778.85"), &format!("{files}/shell.zip")),
                ),
            ),
            (
                "/evil.json".to_string(),
                (
                    200,
                    index(
                        &json!("131.0.6778.85"),
                        "https://storage.googleapis.com.evil.example/x.zip",
                    ),
                ),
            ),
            (
                "/version.json".to_string(),
                (
                    200,
                    index(&json!("../../131"), &format!("{files}/shell.zip")),
                ),
            ),
            (
                "/gone.json".to_string(),
                (
                    200,
                    index(&json!("132.0.1.2"), &format!("{files}/gone.zip")),
                ),
            ),
        ])
    }

    /// The first install: its result, the files and their modes, `current.json`, the log line,
    /// one download, and the record of the archive.
    fn assert_installed(fx: &LocalIndex, r: &Value, logged: &[String]) {
        let exe = fx.exe();
        assert_eq!(
            *r,
            json!({ "installed": true, "path": exe.display().to_string(), "source": "downloaded", "version": "131.0.6778.85" })
        );
        assert_eq!(fs::read(&exe).unwrap(), b"#!/bin/sh\necho shell\n");
        #[cfg(unix)]
        assert_unix_modes(&exe);
        assert_eq!(
            fs::read_to_string(fx.home.join("current.json")).unwrap(),
            // The path as a JSON string: a Windows path has its backslashes escaped.
            format!("{{\n  \"version\": \"131.0.6778.85\",\n  \"platform\": \"test-plat\",\n  \"path\": {}\n}}", json!(exe.display().to_string()))
        );
        assert_eq!(
            logged,
            [format!(
                "Downloading headless Chrome 131.0.6778.85 (test-plat) from {} ...",
                fx.files.trim_start_matches("http://")
            )]
        );
        assert_eq!(fx.hits(), 1);
        // No checksum is published: the archive that was unpacked is recorded.
        let record: Value = serde_json::from_str(
            &fs::read_to_string(fx.home.join("131.0.6778.85/archive.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(record["url"], json!(format!("{}/shell.zip", fx.files)));
        assert!(record["bytes"].as_u64().unwrap() > 0);
        assert_eq!(record["sha256"].as_str().unwrap().len(), 64);
    }

    /// The archive's modes survive the unpacking.
    #[cfg(unix)]
    fn assert_unix_modes(exe: &Path) {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(exe).unwrap().permissions().mode() & 0o777,
            0o755
        );
        assert_eq!(
            fs::metadata(exe.with_file_name("LICENSE"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o644
        );
    }

    /// What is refused, each with its message, and nothing more downloaded.
    fn assert_refusals(fx: &LocalIndex, log: &dyn Fn(&str)) {
        // The real check refuses the fixture server and any look-alike host, before any download.
        for name in [INDEX, "evil.json"] {
            let err = fx.install(name, PLATFORM, checked, log).unwrap_err();
            assert!(
                err.message()
                    .starts_with("refusing to download a browser from \"http"),
                "{err}"
            );
        }
        assert_eq!(fx.hits(), 1);

        let err = fx
            .install("version.json", PLATFORM, local_only, log)
            .unwrap_err();
        assert_eq!(
            err.message(),
            "unexpected Chrome version \"../../131\" in the Chrome for Testing index."
        );
        let err = fx.install(INDEX, "mars-x1", local_only, log).unwrap_err();
        assert_eq!(
            err.message(),
            "Chrome for Testing has no headless shell for mars-x1."
        );
        let err = fx
            .install("gone.json", PLATFORM, local_only, log)
            .unwrap_err();
        assert_eq!(err.message(), "download failed: HTTP 404");
        assert!(fx
            .install("missing.json", PLATFORM, local_only, log)
            .is_err());
    }

    /// The whole download against a local HTTP server: index, archive, unzip, where it is
    /// stored, and no second download once it is there.
    #[test]
    fn nothing_is_fetched_on_a_system_without_glibc() {
        let fx = LocalIndex::new();
        let log = |_: &str| {};
        for libc in [Libc::Musl, Libc::Unknown] {
            fx.libc.set(libc);
            // The index does not exist: a fetch would fail with another message.
            let err = fx
                .install("not-served.json", PLATFORM, local_only, &log)
                .unwrap_err();
            assert!(err.message().contains(browser_next_step(libc)), "{err}");
            assert!(!err.message().contains("dfw setup --browser"), "{err}");
            assert!(
                err.message().contains("apk add chromium") && err.message().contains("DFW_BROWSER")
            );
            assert_eq!(fx.hits(), 0);
            assert!(!fx.home.join("current.json").exists());
            assert_eq!(cft_platform(libc), None);
        }
    }

    #[test]
    fn without_glibc_setup_names_the_browser_found_instead() {
        let logged = std::cell::RefCell::new(Vec::new());
        let log = |m: &str| logged.borrow_mut().push(m.to_string());
        /// A browser the system package manager installed.
        const CHROMIUM: &str = "/usr/bin/chromium";
        /// Its source.
        const SYSTEM: &str = "system";
        let chromium = FoundBrowser {
            path: PathBuf::from(CHROMIUM),
            source: SYSTEM,
            version: None,
        };
        let r = found_instead(Libc::Musl, Some(chromium), &log).unwrap();
        assert_eq!(r[status::INSTALLED], true);
        assert_eq!(r[status::SOURCE], SYSTEM);
        assert!(logged.borrow()[0].contains(CHROMIUM));
        let err = found_instead(Libc::Musl, None, &log).unwrap_err();
        assert!(err.message().contains("apk add chromium"), "{err}");
    }

    #[test]
    fn install_from_a_local_index() {
        let fx = LocalIndex::new();
        let logged = std::cell::RefCell::new(Vec::new());
        let log = |m: &str| logged.borrow_mut().push(m.to_string());

        let r = fx.install(INDEX, PLATFORM, local_only, &log).unwrap();
        assert_installed(&fx, &r, &logged.borrow());

        // Already there: the index is read again, the archive is not.
        fx.install(INDEX, PLATFORM, local_only, &log).unwrap();
        assert_eq!(fx.hits(), 1);

        assert_refusals(&fx, &log);
    }

    #[test]
    fn archive_entries_stay_inside_the_folder() {
        let dir = test_dir("unzip");
        let inside = dir.join("in");
        fs::create_dir(&inside).unwrap();
        /// A plain entry next to the one under test.
        const PLAIN: &str = "ok.txt";
        let evil = zip_of(&[(PLAIN, b"ok", 0o644), ("../escaped.txt", b"no", 0o644)]);
        assert!(unpack(&evil, &inside).is_err());
        assert!(!dir.join("escaped.txt").exists());
        // Absolute names, in both forms (and one naming a real place outside): the root is
        // dropped, so each lands under the folder and never where it points.
        /// The file the absolute entries name.
        const FILE: &str = "absolute.txt";
        let absolute_at = dir.join(FILE);
        let absolute = absolute_at.to_string_lossy().into_owned();
        let short = [
            format!("/{FILE}"),
            format!("C:\\{FILE}"),
            format!("C:/{FILE}"),
        ];
        for name in std::iter::once(&absolute).chain(&short) {
            let at = test_dir("unzip-absolute");
            let archive = zip_of(&[(PLAIN, b"ok", 0o644), (name, b"in", 0o644)]);
            let unpacked = unpack(&archive, &at);
            assert!(!absolute_at.exists(), "{name}: written outside");
            if *name != absolute {
                assert!(unpacked.is_ok(), "{name}: {unpacked:?}");
                assert_eq!(fs::read(at.join(FILE)).unwrap(), b"in", "{name}");
            }
        }
        assert!(unpack(b"not a zip", &inside).is_err());

        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .add_directory("d/", SimpleFileOptions::default())
            .unwrap();
        writer
            .add_symlink("d/out", "../../outside", SimpleFileOptions::default())
            .unwrap();
        let link_out = writer.finish().unwrap().into_inner();
        assert!(unpack(&link_out, &inside).is_err());

        // A link checked on its own looks inside; chained, the next entry lands outside.
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .add_symlink("d/l", "..", SimpleFileOptions::default())
            .unwrap();
        writer
            .add_symlink("e", "d/l/..", SimpleFileOptions::default())
            .unwrap();
        writer
            .start_file("e/x", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"escaped").unwrap();
        let chained = writer.finish().unwrap().into_inner();
        let chain = dir.join("chain");
        fs::create_dir(&chain).unwrap();
        let err = unpack(&chained, &chain).unwrap_err();
        assert_eq!(err.to_string(), "the archive holds a symbolic link");
        assert!(!dir.join("x").exists(), "nothing written outside");

        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        // A file and a link next to it that points at it.
        const LINKED: &str = "real";
        writer
            .start_file(format!("d/{LINKED}"), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(LINKED.as_bytes()).unwrap();
        writer
            .add_symlink("d/link", LINKED, SimpleFileOptions::default())
            .unwrap();
        let link_in = writer.finish().unwrap().into_inner();
        let fine = dir.join("fine");
        fs::create_dir(&fine).unwrap();
        assert!(
            unpack(&link_in, &fine).is_err(),
            "even a link that stays inside"
        );
    }
}
