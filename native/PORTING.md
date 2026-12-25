# Porting map

The Node core (`core/lib`, `core/bin/dfw.mjs`, `core/studio/server.mjs` and `pages.mjs`) was deleted in 0.6.0, when
the binary became the only runtime; the recorded results of its behaviour are the golden tests (`tests/golden`). This
map stays so a Rust module can be traced to the Node file it came from (Rust test doc comments keep the JavaScript test
titles). Every Node file belonged to exactly one Rust module of `native/src`.
A file that is split by job lists its other modules under "Also".

| Node file | Rust module | Also | Owner group | Status |
|---|---|---|---|---|
| `core/lib/a11y.mjs` | `browser/a11y` |  | browser | done (callers: `check`, `approve G2`, doctor, install, `setup --a11y`) |
| `core/lib/binary.mjs` | `tools/binary` |  | tools | done |
| `core/lib/cdp.mjs` | `browser/cdp` | findBrowser, launch, guard: browser/launch; installBrowser, checkedDownloadUrl: browser/download | browser | done |
| `core/lib/check.mjs` | `tools/check` | the report: tools/check/report | tools | done (the engine lookup is review/locate, the project env filter core/config) |
| `core/lib/cli.mjs` | `cli (mod.rs + one file per group)` | decision log cases: workflow/decisions | every group, its own `cli/<group>.rs` | done (every command native) |
| `core/lib/color.mjs` | `design/color` |  | design | done |
| `core/lib/comments.mjs` | `review/comments` |  | review | done |
| `core/lib/compose.mjs` | `design/compose` | parsing moves to design/html | design | done |
| `core/lib/config.mjs` | `core/config` |  | core | done |
| `core/lib/dsaudit.mjs` | `design/dsaudit` |  | design | done |
| `core/lib/edit.mjs` | `design/edit` | split by job: edit/locate, edit/style, edit/moves, edit/layout | design | done (callers: the Studio server; `__debug edit\|undo`) |
| `core/lib/extract.mjs` | `browser/extract` |  | browser | done |
| `core/lib/fonts.mjs` | `design/fonts` |  | design | done |
| `core/lib/freeze.mjs` | `workflow/freeze` |  | workflow | done |
| `core/lib/gate.mjs` | `workflow/gates` |  | workflow | done |
| `core/lib/hooks.mjs` | `hooks (one file per handler)` | session_start, pre_tool_use, post_tool_use, user_prompt_submit, stop | hooks | done |
| `core/lib/host.mjs` | `core/host` |  | core | done |
| `core/lib/icons.mjs` | `design/icons` |  | design | done |
| `core/lib/inbox.mjs` | `review/inbox` |  | review | done |
| `core/lib/inspector.mjs` | `tools/inspector` |  | tools | done |
| `core/lib/install.mjs` | `tools/install` |  | tools | done |
| `core/lib/inventory.mjs` | `design/inventory` |  | design | done |
| `core/lib/lang.mjs` | `workflow/lang` |  | workflow | done |
| `core/lib/layout.mjs` | `browser/layout_check` | changedScreens, markChecked: design/layout_cache | browser | done |
| `core/lib/lighthouse.mjs` | `tools/lighthouse` |  | tools | done |
| `core/lib/lint.mjs` | `design/lint` | JavaScript regular expressions for the regex crate: core/js/regex | design | done |
| `core/lib/live.mjs` | `studio/live_proxy` | the server half: studio/live_proxy/proxy; WebSocket upgrades: studio/live_proxy/tunnel; the wire: studio/http | studio | done |
| `core/lib/locate.mjs` | `review/locate` |  | review | done, with the engine lookup of 0.5.2 (`resolveEngine`, `verifyEngine`, `engineAssets`, `launcherCommand`); callers: doctor and the check runner |
| `core/lib/mcp.mjs` | `tools/mcp` | install and uninstall: tools/mcp_install | tools | done |
| `core/lib/penpot-tokens.mjs` | `penpot/tokens` |  | penpot | done |
| `core/lib/penpot.mjs` | `penpot/export` | split by job: penpot/diff, penpot/import, penpot/live; `snapshotPage` stays JavaScript in `penpot/snapshot_page.js` | penpot | done (the Studio's Penpot routes call it from studio/penpot_routes) |
| `core/lib/pixeldiff.mjs` | `browser/pixeldiff` |  | browser | done (pixelmatch ported: no browser needed) |
| `core/lib/runtime.mjs` | `browser/launch` | installBrowser: browser/download; screenshot: browser/screenshot | browser | done |
| `core/lib/stack.mjs` | `workflow/stack` |  | workflow | done |
| `core/lib/state.mjs` | `workflow/state` | decision log entry: workflow/decisions | workflow | done |
| `core/lib/style.mjs` | `design/style` |  | design | done |
| `core/lib/system-page.mjs` | `design/system_page` | the CSS literal: design/system_page.css | design | done (callers: Studio server and layout check) |
| `core/lib/system.mjs` | `design/system` |  | design | done |
| `core/lib/tokens.mjs` | `design/tokens` |  | design | done |
| `core/lib/util.mjs` | `core/util` | paths: core/paths; DfwError: core/error; JavaScript value rules: core/js; child processes: core/process | core | done |
| `core/studio/pages.mjs` | `design/pages` (the links between screens: `design/links`) |  | studio | done |
| `core/studio/server.mjs` | `studio/server` | split by job: studio/api, studio/watch (polling only: no OS watcher without a crate), studio/sse, studio/penpot_routes, studio/http (the HTTP/1.1 layer shared with the proxy); browser files embedded by `assets` | studio | done |

Rust modules with no Node file of their own: `design/html` (the tokenizer, design decision 2, owner design, done),
`assets` (embedded files, design decision 6: core/studio, core/templates, core/kits, core/assets, core/workflow (the MCP
guide) and core/manifest.json; nothing is read from the plugin folder, `DFW_PLUGIN_ROOT` only overrides them), `core/js` (the JavaScript value and regular expression rules every module follows), `core/process`
(spawn plans, pids, Node.js on PATH), `tools/handoff` (`cmdHandoff` of cli.mjs, owner tools, done) and `telemetry`
(the `telemetry` change: events, otlp, spool, flush, wire; with `build.rs` and `cli/telemetry.rs`; done).
Also with no Node file of their own: `design/screen_add` (`dfw screen add`), the modules that name a
file's keys or a list of words once (`design/manifest`, `design/written`, `core/state`, `core/presence`, `core/word`,
`core/level`, `core/fixture`, `review/status`, `workflow/names`, `workflow/server`, `studio/paths`, `penpot/threads`),
`workflow/shell` (what a shell command writes, for the write gate's shell check; added after 0.6.11)
and the shared helpers `core/lock`, `core/http`, `core/platform` and `core/encoding`.

## Commands

| Group file | Commands | State |
|---|---|---|
| `cli/mod.rs` | version, help | native |
| `cli/debug.rs` | __debug (hidden helpers for the golden tests; its own: `config`, `host-format`, `host-render`) | native |
| `cli/workflow.rs` | init, status, mode, phase, approve, reopen, pause, resume, decide, decisions, config, lang, verify-snapshot (hidden: `__debug hot`) | native |
| `cli/hook.rs` | hook | native |
| `cli/comments.rs` | comments | native (every subcommand, incl. wait and inbox) |
| `cli/design.rs` | build, tokens, lint, check, system, style, type, palette, icons, fonts, blueprint (hidden: `__debug compose`, `__debug color`, `__debug lint`) | native |
| `cli/screen.rs` | screen (`add`, in `design/screen_add`) | native; the Node CLI has no such command |
| `cli/edit.rs` | none (hidden: `__debug edit`, `undo`, `system-page`, `changed-screens`, `mark-checked`) | native |
| `cli/studio.rs` | studio, review, __studio-server, __review-server | native |
| `cli/browser.rs` | shoot (job list in `browser/shoot`), diff, layout, verify (`tools/verify`) (hidden: `__debug a11y`, `__debug png-info`) | native |
| `cli/penpot.rs` | penpot (export, plugin, import); `tokens export\|import`, called from `cli/design.rs` (hidden: `__debug penpot-build-export`, `__debug penpot-sync`) | native |
| `cli/tools.rs` | inspector, install, uninstall, setup, doctor, mcp, stack, handoff (`cmdHandoff` of cli.mjs is `tools/handoff`, `cmdDoctor` is `tools/doctor`; hidden: `__debug insp-path`) | native |
| `cli/telemetry.rs` | telemetry (new: status, on, off, endpoint, show, flush; hidden: `__debug telemetry-build`) | native; the Node CLI has no such command |

The `HELP` text is `src/cli/help.txt`; it began as the Node CLI's text, and the lines of what was added since (telemetry,
`setup --binary`, `approve --accept-unverified`, `screen add`, `init --canvas`, and every flag a command reads) are
re-recorded in the golden tests. `cli/help_check.rs` fails when a command reads a flag its help lines do not name (or a
`dfw comments` subcommand has no line), unless its `HIDDEN` list says why.
