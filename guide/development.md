# Working on dfw itself

[Back to the README](../README.md). This page is for people who change this repository.

## Build and test

The binary is the Rust crate in `native/` (Rust 1.100.0, pinned by `native/rust-toolchain.toml`). Development needs Rust and Node.js 22+ for the scripts and tests; `npm ci` installs the pinned dev tools (esbuild for the Studio bundles, the linters, the DOM the browser-code tests use).

```bash
npm ci && npm run check  # the checks of a change in CI's order: lint, tests, build, Rust, golden, smoke, Chrome, e2e
cd native && cargo build # the debug binary native/target/debug/dfw
cargo test               # Rust unit tests and the tests that run the binary (in native/)
cargo test --lib         # the unit tests alone; they are in the library: --bin dfw finds none and still ends green
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo build --release    # release build for this machine (native/target/release/dfw)
node --test tests/golden/           # golden tests: the binary against recorded results (from the repo root)
DFW_TEST_CHROME=1 node --test tests/golden/   # also the cases that render in Chrome
DFW_GOLDEN_UPDATE=1 node --test tests/golden/ # record what the binary does now, after a deliberate behaviour change; review the diff
node --test 'tests/smoke/*.test.mjs'          # one user's path with the binary: install.sh, dfw install, the launchers, each host's hook lines, the Studio, uninstall
npm test                 # unit tests of the scripts, the marketplace and the browser code
DFW_BIN=native/target/debug/dfw npm run test:e2e   # studio end-to-end (needs the playwright package, here or in $DFW_RUNTIME_DIR)
node scripts/demo-gif.mjs   # re-record media/demo.gif after a Studio change (Playwright, ffmpeg)
node scripts/films/make.mjs --voice DIR --out DIR   # make the films of the README again; the head of the file says what it needs
npm run lint             # ESLint, Prettier and tsc on the Studio code, scripts and tests
npm run build            # the Studio bundles, plugins/dfw and the vendored plugins from the lock
npm run build:check      # committed plugins/ must equal a clean build
npm run validate         # structure, cross-references, no upstream hooks or hook installers, no unresolved <skill-dir>, no pipe into grep -q in CI workflows, the conflict lint against its baseline (a line that is not recorded fails; for the rule `imposes-stack` it is a warning), only named skills and agents, size limits, claude plugin validate
npm run check            # every check above in CI's order; on macOS and Linux also clippy for Windows (once: rustup target add x86_64-pc-windows-gnu); on Linux also the Rust tests on the musl target of the release binaries (once: rustup target add x86_64-unknown-linux-musl, apt-get install musl-tools; reported as not run without them)
npm run styles           # regenerate the 12 style guides with the binary's colour maths (fails on any senior-audit error)
npm run presets          # regenerate the neutral presets
npm run icons -- --tag <lucide tag>   # re-vendor the Lucide icon bundle
node scripts/make-seeds.mjs   # after a change of the ideas or layouts that concept-seed deals (overlays/files/impeccable/*.txt); then npm run build
npm run bench            # check benchmark: seeded defects -> detection, false positives, time (tests/bench/README.md)
npm run knowledge -- check|sync|bump <id>   # vendored knowledge files (registry "knowledge")
```

When you change `core/` or an adapter, run `npm run build`; a change to files the binary embeds (`core/studio`, `templates`, `kits`, `assets`, `workflow`) also needs a new `cargo build` (`DFW_PLUGIN_ROOT=core` makes a debug binary read them from the source instead).

Between two releases a build still has the version of the last one. `dfw version` then adds the commit it was built from (on stderr) and `dfw doctor` names it too; a build of the tag `v<version>` says nothing. So the next `cargo build` after a commit compiles the crate again.

To raise the version, edit it in `native/Cargo.toml` only and run `npm run build`: it writes `core/manifest.json`, `package.json`, `package-lock.json` and `native/Cargo.lock`, and the plugin manifests follow (`node scripts/validate.mjs` fails when one differs). Installed copies update when it changes.

A release tag builds binaries only after the `verify` job passes: the tagged commit is on `main`, lint, unit tests, `build --check`, validate, `cargo fmt`, `cargo test`, clippy and the golden tests pass; then each runner builds its own target with cargo and the release gets `SHA256SUMS`.

Every pull request and every release checks the crates of `native/Cargo.lock` with `cargo deny check` (known vulnerabilities, licences, sources; the rules are `native/deny.toml`). Workflow actions are pinned by commit SHA.

## Module map

The binary is one library (`native/src/lib.rs`) that `main.rs` calls. A module uses only the layers below its own (`native/tests/layers.rs` checks it); the comment at the head of each file says what the file does.

| Layer | Folder in `native/src` | What is in it |
|---|---|---|
| 5 | `cli/` | one file per group of commands; `mod.rs` holds the table of commands, `help.txt` the help (`help_check.rs` compares it with the flags the commands read), `debug.rs` the hidden `__debug` commands of the golden tests |
| 5 | `telemetry/` | usage events, off unless a collector address exists |
| 4 | `hooks/` | one file per hook event |
| 4 | `studio/` | the Studio server (`server`, `api`, `sse`, `watch`, `penpot_routes`), the proxy of `dfw review` (`live_proxy`), the HTTP layer of both (`http`) |
| 3 | `penpot/` | export, import (`diff` finds the changes), tokens, live comment threads |
| 3 | `tools/` | `dfw check` and Lighthouse, verify and tracking, handoff, install, doctor, the MCP server, the inspector setup |
| 2 | `browser/` | finding and driving Chrome (`launch`, `cdp`, `download`) and what runs in it: screenshots, layout check, axe; and the pixel diff, which needs no browser |
| 2 | `review/` | the comments, their delivery to the agent (`inbox`), the lookup of the other design skills (`locate`) |
| 1 | `design/` | tokens, colour, components (`compose` on the tokenizer in `html`), lint, Studio edits (`edit`), styles, the Design System page |
| 1 | `workflow/` | state, phases and gates, the write gate (`gates`, `shell`), freeze and reopen, decisions, language |
| 0 | `core/` | paths, config, hosts, processes, JSON and file writes, locks; `js` holds the rules of JavaScript that project files and output keep |
| any | `assets.rs` | the files of `core/` that the binary embeds; `DFW_PLUGIN_ROOT` replaces them |

A few `.js` files lie next to the module that uses them (`browser/`, `penpot/`): they run inside the rendered page.

## Maintaining external skills

```bash
node scripts/skills.mjs status
node scripts/skills.mjs check                 # what changed upstream
node scripts/skills.mjs propose impeccable    # isolated build + report in reports/proposals/
node scripts/skills.mjs apply impeccable --to <sha>   # only after you approve the report
node scripts/skills.mjs rollback impeccable
node scripts/skills.mjs baseline              # record new conflict-lint lines in registry/conflict-baseline.json; you write each reason
node scripts/skills.mjs baseline --prune impeccable   # drop entries that match nothing, once the previous pin is no rollback point
npm test && npm run build:check && npm run validate
```

Proposal reports cover: trigger/description changes, added/changed executable code and hooks, files dfw depends on (cross-reference check), new conflict-lint hits (each with the baseline entry to write), and instruction size.

What dfw changes in an external skill stands in its overlay (`overlays/<skill>.json`, whole files under `overlays/files/`), as text that is looked for and replaced; `count` says exactly how often it must be found (1 when left out). The build gives the plugin the version `0.0.0-<upstream commit>-<digest of the shipped files>`, so a changed overlay reaches the people who installed the plugin before. Two branches that change the same skill conflict on that line: take either side and run `npm run build`.

A proposal is blocked by an overlay op that no longer applies, a new line of a conflict-lint rule that is not in `registry/conflict-baseline.json` (only a warning for `imposes-stack`), a skill or agent the dfw workflow does not name, or a file over its size limit; a failed `apply` leaves the lock and the plugin as they were, and so does a `rollback` whose build fails (a rollback that builds and then fails validation stays at the old pin and says why).

A weekly GitHub Action (`.github/workflows/upstream-check.yml`) opens one PR per update (merging is the approval) and starts `validate.yml` on it, or opens an issue when an update is blocked (one issue per upstream commit). An update counts as proposed when a PR exists for its branch `upstream/<skill>-<sha>`: an open PR is left alone, a closed one is not proposed again (reopen it to take the update), and a branch for the same upstream commit without a PR is rebuilt (a branch left for an older commit is not touched: delete it by hand). A skill that fails does not stop the others; the run then ends red with a summary.

The repository needs Settings -> Actions -> General -> Workflow permissions -> "Allow GitHub Actions to create and approve pull requests" (in an organization, its Actions settings must allow it first); without it the action removes the branch it pushed, opens one issue that names the setting and fails.

After merging: in Claude Code `claude plugin marketplace update dfw-marketplace`, `claude plugin update <plugin>@dfw-marketplace` and `/reload-plugins`; in GitHub Copilot CLI `copilot plugin marketplace update dfw-marketplace` and `copilot plugin update <plugin>` (`skills.mjs apply` prints both).
