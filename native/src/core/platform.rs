//! What this build is and runs on: the dfw version, the platform and architecture under the names
//! that release assets, browser downloads and messages use (`darwin`, `win32`, `x64`: Node.js's
//! names), and the C library of the running Linux system.

use std::path::Path;

use super::paths::{env_nonempty, MANIFEST_VERSION};
use super::util::plugin_manifest;

/// The version of the program that runs, whatever plugin started it.
pub const PROGRAM_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The commit of a build that is no release (`build.rs`); empty for a release.
const BUILT_FROM: &str = env!("DFW_BUILT_FROM");

/// What the version does not say of this build: between two releases it is that of the last one.
pub fn unreleased() -> Option<String> {
    unreleased_note(BUILT_FROM)
}

fn unreleased_note(commit: &str) -> Option<String> {
    (!commit.is_empty())
        .then(|| format!("built from commit {commit}, which is not the release {PROGRAM_VERSION}"))
}

/// The GitHub repository whose releases carry the binaries (also the default marketplace source):
/// `repository` of `core/manifest.json`, fixed when the binary is built (`build.rs`).
pub const RELEASE_REPO: &str = env!("DFW_RELEASE_REPO");

/// The version of the plugin that started dfw, whose binary "dfw setup --binary" fetches: the plugin manifest's version, else `DFW_VERSION`, else the version this
/// binary was built as.
pub fn dfw_version() -> String {
    let manifest = plugin_manifest(None).ok();
    let from_manifest = manifest
        .as_ref()
        .and_then(|m| m.get(MANIFEST_VERSION))
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty());
    match from_manifest {
        Some(v) => v.to_string(),
        None => env_nonempty("DFW_VERSION").unwrap_or_else(|| PROGRAM_VERSION.to_string()),
    }
}

/// Platforms, as release assets name them.
pub mod os {
    pub const DARWIN: &str = "darwin";
    pub const LINUX: &str = "linux";
    pub const WIN32: &str = "win32";
}

/// Architectures, as release assets name them.
pub mod arch {
    pub const ARM64: &str = "arm64";
    pub const X64: &str = "x64";
    pub const IA32: &str = "ia32";
}

/// The platform of this build, as in [`os`].
pub fn node_platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => os::DARWIN,
        "windows" => os::WIN32,
        other => other,
    }
}

/// The architecture of this build, as in [`arch`].
pub fn node_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => arch::ARM64,
        "x86_64" => arch::X64,
        "x86" => arch::IA32,
        other => other,
    }
}

/// The C library of the running system. The Linux binary is static and runs on any of them, but the
/// programs dfw downloads (Chrome for Testing, the Impeccable engine) are glibc builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Libc {
    Glibc,
    Musl,
    /// Linux, and neither could be told: treated as "no glibc", so nothing is downloaded that
    /// might not start.
    Unknown,
    /// macOS or Windows: the question does not apply.
    NotLinux,
}

impl Libc {
    /// Whether a program built for glibc (or for this OS, off Linux) can start here.
    pub fn runs_glibc_programs(self) -> bool {
        matches!(self, Libc::Glibc | Libc::NotLinux)
    }
}

/// The program every Linux system has, whose interpreter names the system's own C library.
const SYSTEM_SHELL: &str = "/bin/sh";
/// How much of `/bin/sh` is read: the ELF header and the program headers sit at its start.
const ELF_HEAD: usize = 64 * 1024;
/// The longest interpreter path read (`PATH_MAX`).
const INTERP_MAX: usize = 4096;
/// Where glibc's `libc.so.6` lives when the shell cannot tell (a static busybox, say).
const GLIBC_LIBS: [&str; 7] = [
    "/lib/x86_64-linux-gnu/libc.so.6",
    "/lib/aarch64-linux-gnu/libc.so.6",
    "/usr/lib/x86_64-linux-gnu/libc.so.6",
    "/usr/lib/aarch64-linux-gnu/libc.so.6",
    "/lib64/libc.so.6",
    "/usr/lib64/libc.so.6",
    "/lib/libc.so.6",
];

/// The C library of the system dfw runs on, read now (never from how dfw was built: the static
/// binary also runs on glibc systems).
pub fn system_libc() -> Libc {
    if node_platform() != os::LINUX {
        return Libc::NotLinux;
    }
    linux_libc(&read_at, &|p: &Path| p.is_file())
}

/// Up to `len` bytes of `file` from `offset`.
fn read_at(file: &Path, offset: u64, len: usize) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(file).ok()?;
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut out = Vec::new();
    f.take(u64::try_from(len).ok()?)
        .read_to_end(&mut out)
        .ok()?;
    Some(out)
}

/// Reads up to `len` bytes of a file from an offset (`None` when the file cannot be read).
pub type ReadAt<'a> = dyn Fn(&Path, u64, usize) -> Option<Vec<u8>> + 'a;

/// The C library of a Linux system, from the program interpreter of `/bin/sh` (`ld-musl-*`: musl,
/// `ld-linux*`: glibc), else from the presence of glibc's `libc.so.6`. Loader file names alone do
/// not decide: Debian's `musl` package puts a musl loader on a glibc system, and Alpine's
/// `gcompat` puts glibc loader names on a musl one.
pub fn linux_libc(read_at: &ReadAt, is_file: &dyn Fn(&Path) -> bool) -> Libc {
    let shell = Path::new(SYSTEM_SHELL);
    let interp = read_at(shell, 0, ELF_HEAD)
        .and_then(|head| elf_interpreter(&head, &|offset, len| read_at(shell, offset, len)));
    match interp {
        Some(i) if i.contains("ld-musl-") => Libc::Musl,
        Some(i) if i.contains("ld-linux") => Libc::Glibc,
        _ if GLIBC_LIBS.iter().any(|l| is_file(Path::new(l))) => Libc::Glibc,
        _ => Libc::Unknown,
    }
}

/// An ELF file's byte order and word size, and how it reads numbers.
struct Elf<'a> {
    bytes: &'a [u8],
    little: bool,
}

impl Elf<'_> {
    /// `N` bytes at `at`, or `None` past the end (`get` checks the range; nothing indexes).
    fn take<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.bytes.get(at..at.checked_add(N)?)?.try_into().ok()
    }
    fn u16(&self, at: usize) -> Option<usize> {
        let b = self.take::<2>(at)?;
        Some(usize::from(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }))
    }
    fn u32(&self, at: usize) -> Option<u64> {
        let b = self.take::<4>(at)?;
        Some(u64::from(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }))
    }
    fn u64(&self, at: usize) -> Option<u64> {
        let b = self.take::<8>(at)?;
        Some(if self.little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        })
    }
}

/// The `PT_INTERP` path of an ELF file whose first bytes are `head`, or `None` for a static
/// program or anything that is not a well-formed ELF file. The program headers must lie in
/// `head`; the path is read from `head`, or through `read_at` when it lies beyond.
fn elf_interpreter(head: &[u8], read_at: &dyn Fn(u64, usize) -> Option<Vec<u8>>) -> Option<String> {
    const PT_INTERP: u64 = 3;
    if head.get(..4)? != b"\x7fELF" {
        return None;
    }
    let wide = match head.get(4)? {
        1 => false,
        2 => true,
        _ => return None,
    };
    let little = match head.get(5)? {
        1 => true,
        2 => false,
        _ => return None,
    };
    let elf = Elf {
        bytes: head,
        little,
    };
    let to = |v: u64| usize::try_from(v).ok();
    let (phoff, phentsize, phnum) = if wide {
        (to(elf.u64(0x20)?)?, elf.u16(0x36)?, elf.u16(0x38)?)
    } else {
        (to(elf.u32(0x1c)?)?, elf.u16(0x2a)?, elf.u16(0x2c)?)
    };
    for n in 0..phnum {
        let ph = phoff.checked_add(n.checked_mul(phentsize)?)?;
        if elf.u32(ph)? != PT_INTERP {
            continue;
        }
        let (offset, size) = if wide {
            (elf.u64(ph.checked_add(8)?)?, elf.u64(ph.checked_add(32)?)?)
        } else {
            (elf.u32(ph.checked_add(4)?)?, elf.u32(ph.checked_add(16)?)?)
        };
        let size = to(size)?.min(INTERP_MAX);
        let start = to(offset)?;
        let raw = match head.get(start..start.checked_add(size)?) {
            Some(raw) => raw.to_vec(),
            None => read_at(offset, size).filter(|r| r.len() == size)?,
        };
        let path = raw.split(|b| *b == 0).next()?;
        return Some(String::from_utf8_lossy(path).into_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_between_two_releases_names_its_commit() {
        const COMMIT: &str = "0123456789ab";
        assert_eq!(unreleased_note(""), None);
        let note = unreleased_note(COMMIT).unwrap();
        assert!(note.contains(COMMIT) && note.ends_with(PROGRAM_VERSION));
    }

    #[test]
    fn names_are_the_ones_node_uses() {
        assert!([os::DARWIN, os::LINUX, os::WIN32].contains(&node_platform()));
        assert!([arch::ARM64, arch::X64, arch::IA32].contains(&node_arch()));
    }

    /// A 64-bit little-endian ELF header with one program header: `PT_INTERP` naming `interp`, or
    /// `PT_LOAD` when `interp` is `None` (a static program).
    fn elf64(interp: Option<&str>) -> Vec<u8> {
        let mut e = vec![0u8; 0x40 + 0x38];
        e[..4].copy_from_slice(b"\x7fELF");
        e[4] = 2;
        e[5] = 1;
        e[0x20..0x28].copy_from_slice(&0x40u64.to_le_bytes());
        e[0x36..0x38].copy_from_slice(&0x38u16.to_le_bytes());
        e[0x38..0x3a].copy_from_slice(&1u16.to_le_bytes());
        let ph = 0x40;
        let kind: u32 = if interp.is_some() { 3 } else { 1 };
        e[ph..ph + 4].copy_from_slice(&kind.to_le_bytes());
        if let Some(i) = interp {
            let off = e.len() as u64;
            e[ph + 8..ph + 16].copy_from_slice(&off.to_le_bytes());
            e[ph + 32..ph + 40].copy_from_slice(&(i.len() as u64 + 1).to_le_bytes());
            e.extend_from_slice(i.as_bytes());
            e.push(0);
        }
        e
    }

    /// `elf` with the little-endian `u64` at `at` set to `v`.
    fn set(mut elf: Vec<u8>, at: usize, v: u64) -> Vec<u8> {
        elf[at..at + 8].copy_from_slice(&v.to_le_bytes());
        elf
    }

    /// `elf` whose `PT_INTERP` size leaves out the closing NUL.
    fn no_nul(elf: Vec<u8>) -> Vec<u8> {
        let size = u64::from_le_bytes(elf[0x40 + 32..0x40 + 40].try_into().unwrap());
        let mut elf = set(elf, 0x40 + 32, size - 1);
        elf.pop();
        elf
    }

    /// `elf` claiming `n` program headers (only the first is there).
    fn phnum(mut elf: Vec<u8>, n: u16) -> Vec<u8> {
        elf[0x38..0x3a].copy_from_slice(&n.to_le_bytes());
        elf
    }

    /// An ELF file whose interpreter path lies past the first 64 KiB (read separately).
    fn far_interp(interp: &str) -> Vec<u8> {
        let mut elf = elf64(None);
        elf[0x40..0x44].copy_from_slice(&3u32.to_le_bytes());
        elf.resize(ELF_HEAD + 100, 0);
        let off = elf.len() as u64;
        let elf = set(set(elf, 0x40 + 8, off), 0x40 + 32, interp.len() as u64 + 1);
        let mut elf = elf;
        elf.extend_from_slice(interp.as_bytes());
        elf.push(0);
        elf
    }

    /// A 32-bit big-endian ELF file whose interpreter is `interp`.
    fn elf32_be(interp: &str) -> Vec<u8> {
        let mut e = vec![0u8; 0x34 + 0x20];
        e[..4].copy_from_slice(b"\x7fELF");
        e[4] = 1;
        e[5] = 2;
        e[0x1c..0x20].copy_from_slice(&0x34u32.to_be_bytes());
        e[0x2a..0x2c].copy_from_slice(&0x20u16.to_be_bytes());
        e[0x2c..0x2e].copy_from_slice(&1u16.to_be_bytes());
        let ph = 0x34;
        e[ph..ph + 4].copy_from_slice(&3u32.to_be_bytes());
        let off = e.len() as u32;
        e[ph + 4..ph + 8].copy_from_slice(&off.to_be_bytes());
        e[ph + 16..ph + 20].copy_from_slice(&(interp.len() as u32 + 1).to_be_bytes());
        e.extend_from_slice(interp.as_bytes());
        e.push(0);
        e
    }

    /// Files of a fake system and their contents.
    type Files = Vec<(&'static str, Vec<u8>)>;

    /// A system of these files and their contents: what `linux_libc` reads of it.
    fn libc_of(files: Files) -> Libc {
        let find = |p: &Path| files.iter().find(|(f, _)| Path::new(f) == p);
        let read_at = |p: &Path, offset: u64, len: usize| {
            let bytes = &find(p)?.1;
            let start = usize::try_from(offset).ok()?.min(bytes.len());
            Some(bytes[start..(start + len).min(bytes.len())].to_vec())
        };
        linux_libc(&read_at, &|p: &Path| find(p).is_some())
    }

    #[test]
    fn the_c_library_is_read_from_the_system_shell_not_from_loader_names() {
        let glibc_sh = elf64(Some("/lib64/ld-linux-x86-64.so.2"));
        /// The x86_64 musl loader (Alpine's, and the one Debian's musl package installs).
        const MUSL_X64: &str = "/lib/ld-musl-x86_64.so.1";
        let musl_sh = elf64(Some("/lib/ld-musl-aarch64.so.1"));
        let musl_loader = (MUSL_X64, vec![1]);
        let gcompat_loader = ("/lib/ld-linux-aarch64.so.1", vec![1]);
        let cases: Vec<(&str, Files, Libc)> = vec![
            ("glibc", vec![(SYSTEM_SHELL, glibc_sh.clone())], Libc::Glibc),
            (
                "glibc with Debian's musl package",
                vec![(SYSTEM_SHELL, glibc_sh), musl_loader],
                Libc::Glibc,
            ),
            ("Alpine", vec![(SYSTEM_SHELL, musl_sh.clone())], Libc::Musl),
            (
                "Alpine with gcompat",
                vec![
                    (SYSTEM_SHELL, musl_sh),
                    gcompat_loader,
                    ("/lib/libc.so.6", vec![1]),
                ],
                Libc::Musl,
            ),
            (
                "NixOS",
                vec![(
                    SYSTEM_SHELL,
                    elf64(Some("/nix/store/abc-glibc-2.40/lib/ld-linux-x86-64.so.2")),
                )],
                Libc::Glibc,
            ),
            (
                "32-bit big-endian glibc",
                vec![(SYSTEM_SHELL, elf32_be("/lib/ld-linux.so.3"))],
                Libc::Glibc,
            ),
            (
                "static shell, glibc's libc.so.6 present",
                vec![(SYSTEM_SHELL, elf64(None)), ("/lib64/libc.so.6", vec![1])],
                Libc::Glibc,
            ),
            (
                "static shell, nothing else",
                vec![(SYSTEM_SHELL, elf64(None))],
                Libc::Unknown,
            ),
            ("no shell", vec![], Libc::Unknown),
            (
                "not ELF",
                vec![(SYSTEM_SHELL, b"#!/bin/busybox".to_vec())],
                Libc::Unknown,
            ),
            (
                "truncated ELF",
                vec![(SYSTEM_SHELL, elf64(Some(MUSL_X64))[..0x50].to_vec())],
                Libc::Unknown,
            ),
            (
                "e_phoff past the end",
                vec![(SYSTEM_SHELL, set(elf64(Some(MUSL_X64)), 0x20, u64::MAX / 2))],
                Libc::Unknown,
            ),
            (
                "p_offset + p_filesz past the end",
                vec![(SYSTEM_SHELL, set(elf64(Some(MUSL_X64)), 0x40 + 32, 1 << 20))],
                Libc::Unknown,
            ),
            (
                "p_offset + p_filesz overflows",
                vec![(SYSTEM_SHELL, set(elf64(Some(MUSL_X64)), 0x40 + 8, u64::MAX))],
                Libc::Unknown,
            ),
            (
                "interpreter without a NUL",
                vec![(SYSTEM_SHELL, no_nul(elf64(Some(MUSL_X64))))],
                Libc::Musl,
            ),
            (
                "phnum 0xffff",
                vec![(SYSTEM_SHELL, phnum(elf64(Some(MUSL_X64)), 0xffff))],
                Libc::Musl,
            ),
            (
                "phnum 0xffff, no interpreter",
                vec![(SYSTEM_SHELL, phnum(elf64(None), 0xffff))],
                Libc::Unknown,
            ),
            (
                "interpreter beyond the first 64 KiB",
                vec![(SYSTEM_SHELL, far_interp(MUSL_X64))],
                Libc::Musl,
            ),
        ];
        for (name, files, want) in cases {
            assert_eq!(libc_of(files), want, "{name}");
        }
        assert!(Libc::Glibc.runs_glibc_programs() && Libc::NotLinux.runs_glibc_programs());
        assert!(!Libc::Musl.runs_glibc_programs() && !Libc::Unknown.runs_glibc_programs());
    }

    #[test]
    fn the_running_system_is_read() {
        let libc = system_libc();
        if cfg!(target_os = "linux") {
            assert_ne!(libc, Libc::NotLinux);
        } else {
            assert_eq!(libc, Libc::NotLinux);
        }
    }
}
