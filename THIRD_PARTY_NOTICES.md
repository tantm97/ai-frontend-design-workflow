# Third-party notices

This repository vendors copies of the following projects at the commits listed, adapted at build time by the declarative overlays in `overlays/`. Each plugin directory contains the upstream license file(s), an `UPSTREAM.json` with the exact commit and, when at least one file was adapted, a `MODIFICATIONS.md` that lists every changed file and why; each changed Markdown file ends with a comment line that points at it.

| Plugin | Upstream | Commit | License | Author |
|---|---|---|---|---|
| frontend-design | https://github.com/anthropics/skills | `2c5958ecac7c` | Apache-2.0 | Anthropic |
| ux-research | https://github.com/anthropics/knowledge-work-plugins | `02717ef04446` | Apache-2.0 | Anthropic |
| ui-ux-pro-max | https://github.com/nextlevelbuilder/ui-ux-pro-max-skill | `6ae86f61f520` | MIT | Next Level Builder |
| impeccable | https://github.com/pbakaus/impeccable | `c4cd1924c389` | Apache-2.0 | Paul Bakaus |
| emil-design-eng | https://github.com/emilkowalski/skills | `f7ce8c02d6e3` | MIT | Emil Kowalski |
| hallmark | https://github.com/nutlope/hallmark | `04977e15f3df` | MIT | Nutlope |
| taste-reference | https://github.com/Leonxlnx/taste-skill | `f6b76575f949` | MIT | Leonxlnx |

The `dfw` plugin, the `dfw` binary (the Rust crate in `native/`), scripts, overlays and policies are original work under the MIT license (see LICENSE).

## Code and data in the dfw binary

| Item | Upstream | License | How it is used |
|---|---|---|---|
| pixelmatch 8.0.0 | https://github.com/mapbox/pixelmatch (Copyright (c) 2025, Mapbox) | ISC | Ported to Rust for `dfw diff` (`native/src/browser/pixeldiff.rs`); the original is kept in `core/assets/vendor/pixelmatch.js` with its licence |
| Lucide icons | https://github.com/lucide-icons/lucide (Copyright (c) Lucide Icons and Contributors) | ISC | The icon set of `dfw icons`, vendored at tag 1.64.0 in `core/assets/icons/` (licence in `LICENSE-lucide`) and embedded in the binary |
| musl libc 1.2.5 | https://musl.libc.org (Copyright © 2005-2020 Rich Felker, et al.) | MIT (some parts under other permissive notices, see musl's COPYRIGHT below) | The C library and its start files (`crt1.o`, `crti.o`, `crtn.o`), linked statically into the Linux binaries only, from the Rust musl target |
| LLVM libunwind | https://github.com/llvm/llvm-project (libunwind) | Apache-2.0 WITH LLVM-exception | Stack unwinding for Rust panics, linked statically into the Linux binaries only, from the Rust musl target |
| LLVM compiler-rt crtbegin.o, crtend.o | https://github.com/llvm/llvm-project (compiler-rt) | Apache-2.0 WITH LLVM-exception | Constructor and destructor start files, linked statically into the Linux binaries only, from the Rust musl target |

Downloaded on the user's machine, not shipped: axe-core 4.14.0 (https://github.com/dequelabs/axe-core, MPL-2.0), fetched by `dfw setup --a11y` (or `dfw install`) from the npm registry with its integrity hash checked and injected unmodified into rendered pages by `dfw check`; Google's chrome-headless-shell (Chrome for Testing, BSD-3-Clause and its own notices), fetched only by `dfw setup --browser`, or by `dfw install` when no Chromium-based browser is found (`--no-runtime` skips it), and not on Linux systems without glibc, where it cannot run. dfw otherwise drives an already-installed Chromium-based browser.

## Rust crates in the dfw binary

Every crate of `native/Cargo.lock` (108), with the licence its own manifest declares (`cargo metadata` for each release target: aarch64-apple-darwin, x86_64-apple-darwin, x86_64-unknown-linux-musl, aarch64-unknown-linux-musl, x86_64-pc-windows-msvc). Direct dependencies are marked. Regenerate with `node scripts/crate-licenses.mjs`.

| Crate | Version | License | Direct | Linked on |
|---|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |  | all release targets |
| aho-corasick | 1.1.5 | Unlicense OR MIT |  | all release targets |
| alloc-no-stdlib | 3.0.0 | BSD-3-Clause |  | all release targets |
| alloc-stdlib | 0.3.0 | BSD-3-Clause |  | all release targets |
| ascii | 1.1.0 | Apache-2.0 OR MIT |  | no release target (a test-only, build-time or other-platform crate) |
| base64 | 0.23.1 | MIT OR Apache-2.0 |  | all release targets |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |  | all release targets |
| block-buffer | 0.12.1 | MIT OR Apache-2.0 |  | all release targets |
| brotli-decompressor | 6.3.2 | BSD-3-Clause/MIT | yes | all release targets |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 |  | all release targets |
| bytes | 1.12.2 | MIT |  | all release targets |
| cc | 1.11.2 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |  | all release targets |
| cfg_aliases | 0.2.2 | MIT |  | no release target (a test-only, build-time or other-platform crate) |
| chacha20 | 0.10.2 | MIT OR Apache-2.0 |  | all release targets |
| chunked_transfer | 1.5.0 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| const-oid | 0.10.3 | Apache-2.0 OR MIT |  | all release targets |
| constant_time_eq | 0.6.1 | CC0-1.0 OR MIT-0 OR Apache-2.0 |  | all release targets |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 |  | all release targets |
| crc32fast | 1.5.5 | MIT OR Apache-2.0 |  | all release targets |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 |  | all release targets |
| data-encoding | 2.11.1 | MIT |  | all release targets |
| digest | 0.11.3 | MIT OR Apache-2.0 |  | all release targets |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |  | all release targets |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |  | all release targets |
| find-msvc-tools | 0.1.15 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | yes | all release targets |
| foldhash | 0.2.0 | Zlib |  | all release targets |
| getrandom | 0.2.17 | MIT OR Apache-2.0 |  | all release targets |
| getrandom | 0.4.3 | MIT OR Apache-2.0 |  | all release targets |
| hashbrown | 0.17.1 | MIT OR Apache-2.0 |  | all release targets |
| http | 1.5.0 | MIT OR Apache-2.0 |  | all release targets |
| httparse | 1.10.1 | MIT OR Apache-2.0 |  | all release targets |
| httpdate | 1.0.3 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| hybrid-array | 0.4.15 | MIT OR Apache-2.0 |  | all release targets |
| include_dir | 0.7.4 | MIT | yes | all release targets |
| include_dir_macros | 0.7.4 | MIT |  | all release targets |
| indexmap | 2.14.2 | Apache-2.0 OR MIT |  | all release targets |
| itoa | 1.0.19 | MIT OR Apache-2.0 |  | all release targets |
| js-sys | 0.3.107 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| libc | 0.2.191 | MIT OR Apache-2.0 |  | aarch64-apple-darwin, aarch64-unknown-linux-musl, x86_64-apple-darwin, x86_64-unknown-linux-musl |
| log | 0.4.35 | MIT OR Apache-2.0 |  | all release targets |
| memchr | 2.8.3 | Unlicense OR MIT |  | all release targets |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |  | all release targets |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |  | all release targets |
| nix | 0.32.0 | MIT |  | aarch64-apple-darwin, x86_64-apple-darwin |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |  | all release targets |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |  | all release targets |
| png | 0.18.1 | MIT OR Apache-2.0 | yes | all release targets |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |  | all release targets |
| quote | 1.0.47 | MIT OR Apache-2.0 |  | all release targets |
| r-efi | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |  | no release target (a test-only, build-time or other-platform crate) |
| rand | 0.10.4 | MIT OR Apache-2.0 |  | all release targets |
| rand_core | 0.10.1 | MIT OR Apache-2.0 |  | all release targets |
| regex | 1.13.2 | MIT OR Apache-2.0 | yes | all release targets |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 |  | all release targets |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 |  | all release targets |
| ring | 0.17.14 | Apache-2.0 AND ISC |  | all release targets |
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT |  | all release targets |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 |  | all release targets |
| rustls-webpki | 0.103.17 | ISC |  | all release targets |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| serde | 1.0.229 | MIT OR Apache-2.0 | yes | all release targets |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |  | all release targets |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |  | all release targets |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | yes | all release targets |
| sha1 | 0.11.0 | MIT OR Apache-2.0 |  | all release targets |
| sha2 | 0.11.1 | MIT OR Apache-2.0 | yes | all release targets |
| shlex | 2.0.1 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| simd-adler32 | 0.3.10 | MIT |  | all release targets |
| subtle | 2.6.1 | BSD-3-Clause |  | all release targets |
| syn | 2.0.119 | MIT OR Apache-2.0 |  | all release targets |
| syn | 3.0.10 | MIT OR Apache-2.0 |  | all release targets |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |  | all release targets |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |  | all release targets |
| tiny_http | 0.12.0 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| tungstenite | 0.30.0 | MIT OR Apache-2.0 | yes | all release targets |
| typed-path | 0.13.0 | MIT OR Apache-2.0 |  | all release targets |
| typenum | 1.20.1 | MIT OR Apache-2.0 |  | all release targets |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |  | all release targets |
| untrusted | 0.9.0 | ISC |  | all release targets |
| ureq | 3.5.2 | MIT OR Apache-2.0 | yes | all release targets |
| ureq-proto | 0.7.1 | MIT OR Apache-2.0 |  | all release targets |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 |  | all release targets |
| wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |  | no release target (a test-only, build-time or other-platform crate) |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| wasm-bindgen-macro | 0.2.130 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| wasm-bindgen-macro-support | 0.2.130 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| wasm-bindgen-shared | 0.2.130 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 |  | all release targets |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |  | x86_64-pc-windows-msvc |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |  | x86_64-pc-windows-msvc |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 |  | no release target (a test-only, build-time or other-platform crate) |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |  | all release targets |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT |  | all release targets |
| zip | 9.7.0 | MIT | yes | all release targets |
| zlib-rs | 0.6.8 | Zlib |  | all release targets |
| zmij | 1.0.23 | MIT |  | all release targets |
| zopfli | 0.8.4 | Apache-2.0 |  | all release targets |


## musl libc 1.2.5 COPYRIGHT (Linux binaries)

```text
musl as a whole is licensed under the following standard MIT license:

----------------------------------------------------------------------
Copyright © 2005-2020 Rich Felker, et al.

Permission is hereby granted, free of charge, to any person obtaining
a copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so, subject to
the following conditions:

The above copyright notice and this permission notice shall be
included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
----------------------------------------------------------------------

Authors/contributors include:

A. Wilcox
Ada Worcester
Alex Dowad
Alex Suykov
Alexander Monakov
Andre McCurdy
Andrew Kelley
Anthony G. Basile
Aric Belsito
Arvid Picciani
Bartosz Brachaczek
Benjamin Peterson
Bobby Bingham
Boris Brezillon
Brent Cook
Chris Spiegel
Clément Vasseur
Daniel Micay
Daniel Sabogal
Daurnimator
David Carlier
David Edelsohn
Denys Vlasenko
Dmitry Ivanov
Dmitry V. Levin
Drew DeVault
Emil Renner Berthing
Fangrui Song
Felix Fietkau
Felix Janda
Gianluca Anzolin
Hauke Mehrtens
He X
Hiltjo Posthuma
Isaac Dunham
Jaydeep Patil
Jens Gustedt
Jeremy Huntwork
Jo-Philipp Wich
Joakim Sindholt
John Spencer
Julien Ramseier
Justin Cormack
Kaarle Ritvanen
Khem Raj
Kylie McClain
Leah Neukirchen
Luca Barbato
Luka Perkov
M Farkas-Dyck (Strake)
Mahesh Bodapati
Markus Wichmann
Masanori Ogino
Michael Clark
Michael Forney
Mikhail Kremnyov
Natanael Copa
Nicholas J. Kain
orc
Pascal Cuoq
Patrick Oppenlander
Petr Hosek
Petr Skocik
Pierre Carrier
Reini Urban
Rich Felker
Richard Pennington
Ryan Fairfax
Samuel Holland
Segev Finer
Shiz
sin
Solar Designer
Stefan Kristiansson
Stefan O'Rear
Szabolcs Nagy
Timo Teräs
Trutz Behn
Valentin Ochs
Will Dietz
William Haddon
William Pitcock

Portions of this software are derived from third-party works licensed
under terms compatible with the above MIT license:

The TRE regular expression implementation (src/regex/reg* and
src/regex/tre*) is Copyright © 2001-2008 Ville Laurikari and licensed
under a 2-clause BSD license (license text in the source files). The
included version has been heavily modified by Rich Felker in 2012, in
the interests of size, simplicity, and namespace cleanliness.

Much of the math library code (src/math/* and src/complex/*) is
Copyright © 1993,2004 Sun Microsystems or
Copyright © 2003-2011 David Schultz or
Copyright © 2003-2009 Steven G. Kargl or
Copyright © 2003-2009 Bruce D. Evans or
Copyright © 2008 Stephen L. Moshier or
Copyright © 2017-2018 Arm Limited
and labelled as such in comments in the individual source files. All
have been licensed under extremely permissive terms.

The ARM memcpy code (src/string/arm/memcpy.S) is Copyright © 2008
The Android Open Source Project and is licensed under a two-clause BSD
license. It was taken from Bionic libc, used on Android.

The AArch64 memcpy and memset code (src/string/aarch64/*) are
Copyright © 1999-2019, Arm Limited.

The implementation of DES for crypt (src/crypt/crypt_des.c) is
Copyright © 1994 David Burren. It is licensed under a BSD license.

The implementation of blowfish crypt (src/crypt/crypt_blowfish.c) was
originally written by Solar Designer and placed into the public
domain. The code also comes with a fallback permissive license for use
in jurisdictions that may not recognize the public domain.

The smoothsort implementation (src/stdlib/qsort.c) is Copyright © 2011
Valentin Ochs and is licensed under an MIT-style license.

The x86_64 port was written by Nicholas J. Kain and is licensed under
the standard MIT terms.

The mips and microblaze ports were originally written by Richard
Pennington for use in the ellcc project. The original code was adapted
by Rich Felker for build system and code conventions during upstream
integration. It is licensed under the standard MIT terms.

The mips64 port was contributed by Imagination Technologies and is
licensed under the standard MIT terms.

The powerpc port was also originally written by Richard Pennington,
and later supplemented and integrated by John Spencer. It is licensed
under the standard MIT terms.

All other files which have no copyright comments are original works
produced specifically for use as part of this library, written either
by Rich Felker, the main author of the library, or by one or more
contibutors listed above. Details on authorship of individual files
can be found in the git version control history of the project. The
omission of copyright and license comments in each file is in the
interest of source tree size.

In addition, permission is hereby granted for all public header files
(include/* and arch/*/bits/*) and crt files intended to be linked into
applications (crt/*, ldso/dlstart.c, and arch/*/crt_arch.h) to omit
the copyright notice and permission notice otherwise required by the
license, and to use these files without any requirement of
attribution. These files include substantial contributions from:

Bobby Bingham
John Spencer
Nicholas J. Kain
Rich Felker
Richard Pennington
Stefan Kristiansson
Szabolcs Nagy

all of whom have explicitly granted such permission.

This file previously contained text expressing a belief that most of
the files covered by the above exception were sufficiently trivial not
to be subject to copyright, resulting in confusion over whether it
negated the permissions granted in the license. In the spirit of
permissive licensing, and of not having licensing issues being an
obstacle to adoption, that text has been removed.
```