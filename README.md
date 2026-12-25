# AI Frontend Design Workflow

**An AI-powered UI/UX and frontend design workflow for AI coding agents: Claude Code and GitHub Copilot as plugins, OpenCode, Codex and Cursor through MCP.** It takes a product from requirements to an approved, frozen visual design with a handoff: UX research, a reasoned design direction, a design system built first, a local Figma-like design studio with live click-to-comment review, approval gates, and a check of the finished app against the approved design.

**dfw does not lead the coding.** Since 0.7.0 it has no stack or implementation phase, and its write gate does not stop code that is written before the design is approved: your project's own process decides that. dfw designs, freezes, hands over (`dfw handoff`) and, when you ask, checks an app against the design (`dfw phase verify`), in any stack. Everybody on one project updates to 0.7.0 together: 0.6 does not know the new names in `.dfw/state.json`, goes on refusing code, and can lose an approved version; see "Approved versions and git" below.

```
discovery -> direction (G1) -> design system (DS) -> pages of screens + review (G2: design frozen)
          -> handoff -> done

any time later: a running app -> verify against the design (G4)
```

![The dfw Studio: a canvas of screens, pan and zoom, the inspector, a direct text edit, then a comment sent to the AI](media/demo.gif)

## Install (one command)

macOS and Linux. It downloads the `dfw` binary for your OS from the GitHub release, checks its SHA-256 against the release's `SHA256SUMS`, links it as `~/.local/bin/dfw`, then registers everything with Claude Code and GitHub Copilot, whichever is installed:

```bash
curl -fsSL https://raw.githubusercontent.com/tantm97/ai-frontend-design-workflow/main/install.sh | sh
```

Options go after `sh -s --`, for example `curl -fsSL .../install.sh | sh -s -- --scope project`. `DFW_VERSION=<version>` installs a given release.

On Windows: run the same line in Git Bash. There `install.sh` installs `dfw-<version>-win32-x64.exe` as `~/.config/dfw/bin/<version>/dfw.exe` and writes `~/.local/bin/dfw` as a small script that runs it (Git Bash would copy the file instead of linking it). CI runs install.sh under Git Bash on Windows against a fake release that serves the real binary, then the hand-off to `dfw install` and `dfw uninstall`, both launchers, each host's hook command lines and the Studio (see Known limitations for what is not tested). Or download `dfw-<version>-win32-x64.exe` from the [releases](https://github.com/tantm97/ai-frontend-design-workflow/releases), check it against `SHA256SUMS`, save it as `%USERPROFILE%\.config\dfw\bin\<version>\dfw.exe` and run `dfw.exe install`. If you already have Node.js 22+, `npx github:tantm97/ai-frontend-design-workflow` does the same download and check on any OS.

The installer adds the `dfw-marketplace` to each tool, installs `dfw` (its plugin dependencies pull in the seven design skills), sets up the Impeccable engine (telemetry off) and runs `dfw doctor`. Screenshots and the layout check use the Chrome, Edge or Chromium already on your machine; only when none is found does the installer download Google's headless Chrome once. Options of `dfw install`: `--host auto|claude|copilot|all`, `--scope user|project|local` (`project` shares it via `.claude/settings.json`), `--source <path|owner/repo>` (another marketplace source, for example a local clone; a `dfw-marketplace` registered from a different source is replaced, unless something else is still installed from the old one: then dfw changes nothing and says what; without `--source` the registered source stays), `--marketplace <name>` (see "From another marketplace"), `--no-runtime` (no browser check, no Impeccable engine), `--quiet` (does not echo the commands it runs). `dfw uninstall` (`--host`, `--scope`, `--marketplace`) removes dfw and the seven skills from the tools again; project files, `~/.config/dfw` and `~/.local/bin/dfw` stay. It fails (exit 1) and says why when there was nothing to remove, or when a tool did not remove everything: then it names what is left, and you can run it again. Both commands stop before they change anything when a tool's list of installed plugins cannot be read. Running the installer again upgrades an installed dfw to the newest release. Then restart Claude Code (or `/reload-plugins`) and type `/dfw`.

How dfw runs: dfw is one native program (written in Rust, 8 to 10 MB depending on the OS, no runtime to install). It carries the Studio, the templates, the starter kit, the style guides, the icons and the workflow guide inside, so it runs from any folder. The plugin's `bin/dfw` launcher (`bin/dfw.cmd` on Windows), which Claude Code puts on `PATH` and every hook calls (`dfw hook <name>`), starts the binary installed for the plugin's version, `~/.config/dfw/bin/<version>/dfw` (`DFW_HOME` or `XDG_CONFIG_HOME` move that folder). When the plugin was updated before the matching binary was installed, it runs the newest installed binary and says so on stderr; when none is installed it prints how to install one and exits with 127. A `dfw` of another version earlier on `PATH` (often an old `~/.local/bin/dfw`) would make typed commands and hooks run different versions; `dfw doctor` and the start of a session say so, with the command that mends it. `dfw setup --binary` downloads the binary of the plugin's version; `DFW_BIN=<path>` runs another build (development).

Without the installer: Claude Code `claude plugin marketplace add tantm97/ai-frontend-design-workflow` then `claude plugin install dfw@dfw-marketplace`; GitHub Copilot CLI `copilot plugin marketplace add tantm97/ai-frontend-design-workflow` then `copilot plugin install dfw@dfw-marketplace` (and the seven skills the same way). Both tools install the same plugin folder, `plugins/dfw`: Claude Code reads `.claude-plugin/plugin.json`, Copilot the root `plugin.json`, and each loads only its own skill, agents and hooks from `hosts/claude/` or `hosts/copilot/`.

**Upgrading GitHub Copilot from 0.6.1 or earlier** (when Copilot had its own `dfw-copilot` plugin folder): run `dfw install --host copilot` once with a newer dfw. It replaces the old dfw with the one from `plugins/dfw`; `dfw doctor` warns while the old layout is installed. By hand: `copilot plugin uninstall dfw`, then `copilot plugin install dfw@dfw-marketplace`.

OpenCode, Codex, Cursor: `dfw mcp install opencode|codex|cursor|all` adds dfw's MCP server (workflow guide, CLI and a write-gate check) to that tool's config (`--print` to preview). MCP cannot block the tool's own file writes, so the approval gates are advisory there. While the design is locked, the server refuses `dfw pause` and `dfw reopen` and gives you the command to run in a terminal; an agent that also has a shell can run them there, and nobody is asked.

The workflow is called **dfw** (design-first workflow): `/dfw` in Claude Code, `dfw` on the command line.

- **Design system first, like Figma.** Tokens (W3C DTCG) and component masters with every variant and state come first; screens are composed from component instances (`<dfw-use>`), so changing a master updates every screen. Each product gets only the components it needs: `dfw system init` starts with an empty inventory, and a read-only starter kit (24 reference components with their states and accessibility checklist, `dfw system ref`; 3 neutral presets) is a checklist, never copied. 12 curated style guides (concept, named palette with usage rules, display type, motifs) and a curated icon set (Lucide) make the first version fast.
- **Pages and a canvas.** Screens are grouped in pages per module. The local **Design Studio** shows the Design System page and every page as an infinite canvas of frames (screen × variant × breakpoint × state/theme): pan/zoom, layers, an inspector that shows which tokens and component an element uses, direct edits written back to the source (with undo), a full-window **Present** mode and an **Interact** tool for clickable prototypes, and click-to-comment review. Pages are laid out like a pencil.dev file: a section per module with rows per breakpoint, variants, states and annotation notes. `dfw screen add` puts a new screen next to its siblings in a page and says which screens should link to it.
- **Which screens the app has.** `dfw screen link checkout --ticket SHOP-41` and `dfw screen mark checkout --status implemented` keep the tickets and the state of each screen in `design/tracking.json`, beside the locked design. `dfw status --screens` lists them (`--app admin`: those of one app) and says which were built from a design that has changed since: its page, the components it uses, the tokens, its entry in `design.json`. `dfw approve G4` names the screens that are not `verified`, and refuses only when the design on disk is not the approved one.
- **Several apps, one design system.** A page in `design/design.json` can name its app (`"app": "admin"`). `dfw status`, `dfw handoff` and `dfw verify` take `--app admin` for the screens on those pages. Tokens, components, breakpoints and approvals stay common to all apps.
- **Live review.** Comments you leave in the Studio are drafts until you press **Send to AI**, which wakes the agent at once: it keeps a background `dfw comments wait` running while you review, and hooks on your next message and before it stops are the safety net. The Studio shows whether the agent is **Listening**, **working on your comments** or **Not listening** (then **Copy request** gives you a line to paste in the chat), each comment's live status (sent → received → working → fixed, please verify), and you answer the agent's questions with **Reply**, without the terminal. You can review in [Penpot](#penpot) instead of the Studio.
- **Senior design reasoning, not taste by accident.** A design brief (use context + 7 personality axes) ranks 12 curated style guides (`dfw style match`). Palettes are generated as perceptual OKLCH ramps with roles picked by contrast targets (`dfw palette build`), type follows a modular scale (`dfw type scale`), and `dfw system audit` reviews the system like a senior designer: contrast, accent vs error/success hues, neutral temperature, hue budget, type rhythm, usage rules per colour, and a written rationale for every decision (required at the DS gate).
- **Quality loop.** Two self-critique rounds against a rubric before you see anything, 2-3 options where a real choice exists, and automated checks on the composed HTML:
  - dfw lint, with AI-default tells, interface guidelines and missing states;
  - a rendered layout check (overlaps, parts sticking out of their component, clipped text, voids), including 320px with text at 125%;
  - axe-core for rendered accessibility;
  - Impeccable and Hallmark sloplint, each finding at the screen, stylesheet or master line it comes from, once;
  - `dfw verify --screens checkout --url http://localhost:3000` compares single screens of the running app with the approved design at every breakpoint: how much differs, and three images each. It keeps the last comparison in `design/tracking.json` (never the host or the query) and marks nothing; somebody looks at the images first. It does not sign in, and it names the states and themes it did not compare.
  - `dfw diff` for a pixel diff of any two images or folders (pixelmatch: % changed plus a diff image).

  A check that could not run is reported as NOT VERIFIED, never as passing. `npm run bench` measures the checks on seeded defects.
- **Hard gates.** Direction (G1), design system (DS), design (G2) and the check of the app (G4) are yours to approve. A PreToolUse hook refuses writes to a locked design, to its lock and change log, to dfw's own records, to the project's Claude Code settings (they can switch the hook off) and to git's store, and every write in `review-only`; it does not refuse app code. An approval locks the design where it is: `design/approval.lock.json` holds a sha256 of every file, `design/CHANGELOG.md` says what each version changed, and git holds the versions (see "Approved versions and git"). G2 also needs every configured check to have run; `dfw approve G2 --accept-unverified` freezes without them only when the user accepts that. Every override of a gate check (`--accept-findings` at DS and G2, `--accept-unverified` and `--accept-open-comments` at G2, `approve DS --force` with option themes left, `phase --force`) is recorded in `.dfw/decisions.jsonl` with the flag, what it let through and the note; `dfw decisions` lists them.
- **You confirm what records your decision.** When the agent runs `dfw approve`, `dfw reopen`, `dfw phase --force`, `dfw pause`, `dfw mode` or `dfw decide --level 1` in its shell, dfw has Claude Code ask you first, with a sentence that says what the command records and in which project. Where dfw cannot count on that question (GitHub Copilot, and Claude Code in `bypassPermissions`, `dontAsk` or an unknown permission mode) it refuses the command, and the agent asks you to run it in a terminal. It also refuses it, in every mode, when the project's `.dfw/state.json` cannot be read, and in a folder without a workflow when another part of the same call may bring one. Pause, resume, mode changes and reopens are in the decision log too. The log says how a command ran, not who typed it: `cli` for a shell (the agent's or yours), `agent` through the MCP server.
- **No silent stack choices.** The design phase never assumes React/Tailwind/etc.; the stack is yours to name. dfw only records it (`dfw stack set <name>`, `dfw stack detect --write`) so the handoff can point at a guide for it.
- **One orchestrator, curated skills.** dfw routes to at most one lead + at most two supporting skills per phase, with written precedence rules and conflict rulings.
- **Your AI coding agent is the only paid service.** Everything else is open source and local. Telemetry and update checks of bundled tools are off; dfw's own usage counts are described under [Telemetry and privacy](#telemetry-and-privacy).

## What is in this repository

| Plugin | Origin | Role in dfw |
|---|---|---|
| `dfw` | original (MIT), assembled from `core/` + `adapters/claude-code/` + `adapters/copilot/` (one folder for both hosts) | Orchestrator skill `/dfw`, CLI, hooks, Design Studio, starter kit + style guides + icons, agents (design-director, screen-builder, visual-reviewer, skill-steward), policies |
| `frontend-design` | [anthropics/skills](https://github.com/anthropics/skills) (Apache-2.0) | Aesthetic base in design phases |
| `ux-research` | [anthropics/knowledge-work-plugins](https://github.com/anthropics/knowledge-work-plugins) (Apache-2.0) | Discovery research and UX copy |
| `ui-ux-pro-max` | [nextlevelbuilder/ui-ux-pro-max-skill](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill) (MIT) | Data: palettes, font pairings, UX guidelines (core skill only) |
| `impeccable` | [pbakaus/impeccable](https://github.com/pbakaus/impeccable) (Apache-2.0) | Critique/audit/polish; detector used by `dfw check` (hooks stripped; its agents are not shipped) |
| `emil-design-eng` | [emilkowalski/skills](https://github.com/emilkowalski/skills) (MIT) | Motion craft and review; library picks when you ask (three skills: `animate`, `review-animations`, `pick-ui-library`) |
| `hallmark` | [nutlope/hallmark](https://github.com/nutlope/hallmark) (MIT) | Lead for marketing/landing pages; `sloplint` used by `dfw check` |
| `taste-reference` | [Leonxlnx/taste-skill](https://github.com/Leonxlnx/taste-skill) (MIT) | Reference mode only: website copy/section references + `copy-lint` |

Also used, pinned and unmodified:

| Item | Source | Use |
|---|---|---|
| Knowledge | [vercel-labs/web-interface-guidelines](https://github.com/vercel-labs/web-interface-guidelines) (MIT) | `references/web-interface-guidelines.md` (interactions), `-visual.md` (concepts and review) and `-performance.md` (verify), split by phase |
| Tool | [axe-core](https://github.com/dequelabs/axe-core) 4.14.0 (MPL-2.0) | Downloaded once by `dfw setup --a11y` with its npm integrity hash checked; injected into rendered screens by `dfw check` |
| Code | [pixelmatch](https://github.com/mapbox/pixelmatch) 8.0.0 (ISC) | Ported into the binary for `dfw diff` (`native/src/browser/pixeldiff.rs`); the original is kept in `core/assets/vendor/pixelmatch.js` |
| Data | [Lucide](https://github.com/lucide-icons/lucide) icons (ISC) | The icon set of `dfw icons`, embedded in the binary (`core/assets/icons/`) |
| Tool, optional | [Lighthouse](https://github.com/GoogleChrome/lighthouse) 13.6.0 (Apache-2.0) | `dfw check --url <u> --lighthouse` at G4 only, through npx, error reporting off |

Vendored plugins are built from pinned commits (`registry/skills.lock.json`) with declarative overlays (`overlays/`); upstream files are never edited by hand. Each plugin an overlay changed lists every changed file and the reason in `plugins/<plugin>/MODIFICATIONS.md`, and each changed Markdown file ends with a comment line that points at it. Only the skills the dfw workflow names are shipped. See `THIRD_PARTY_NOTICES.md`.

## Requirements

- Claude Code with a Claude subscription (no API key needed), or GitHub Copilot CLI.
- The `dfw` binary (installed by `install.sh`). Python 3 (UI UX Pro Max search), git (G2 needs the project to be a git repository).
- Optional, Node.js 22+ for two tools only: the vendored skills' own scripts (Hallmark sloplint, Taste copy-lint), which `dfw check` reports as NOT VERIFIED without it, and Lighthouse (`dfw check --lighthouse`, through `npx`). dfw itself never needs it.
- Release binaries: macOS (Apple silicon, Intel), Linux (x64, arm64; static, so any distribution runs them, with glibc of any version or musl as on Alpine) and Windows (x64).
- A Chromium-based browser for screenshots and the layout check: your installed Chrome / Edge / Chromium / Brave (driven headless over the DevTools protocol, no npm packages), `DFW_BROWSER=/path/to/chrome`, or `dfw setup --browser` (Google's chrome-headless-shell, once, into `~/.config/dfw/browser`). The headless shell needs glibc: on Linux without it (Alpine), install the system Chromium (`apk add chromium`) or set `DFW_BROWSER`; `dfw setup --browser` and `dfw doctor` say so. Web fonts used by designs are cached in `~/.config/dfw/cache/fonts`.
- The Studio updates frames and comment status when files change. It polls modification times every 250 ms (every second with `DFW_STUDIO_WATCH=poll`), so it also works where file events are unreliable (network drives, WSL, Docker bind mounts). A changed design file is patched into the frame in place (no reload, scroll position kept; a frame whose scripts changed reloads). The frames near the view are patched first, three at a time; frames far off screen or on another page catch up when they come into view. With many screens the canvas keeps at most 48 frames loaded, the ones nearest the view (the selected frame always among them); the others show a placeholder and load again when you come near. While the agent edits, the canvas shows where: a dashed box and a cursor on the element it is about to edit (announced by the pre-tool-use hook through `.dfw/presence.json`), then a solid mark on what changed, which fades after a few seconds. On the Design System page each component is documented in rows (summary, variants, sizes and props with their meaning, rules, tokens, master file).

If you already installed any of these skills from their original marketplaces, disable those copies (`dfw doctor` warns about duplicates), otherwise both load.

Per project you can turn dfw off in `.claude/settings.json`:

```json
{ "enabledPlugins": { "dfw@dfw-marketplace": false } }
```

Do not turn off one of the seven design plugins while dfw is on. dfw depends on them, and Claude Code then loads nothing of dfw: no command, no hook, so no approval gate, and it says so only on its plugin screen (`/plugin`). The same happens when one of them is not installed. `dfw doctor` says so. It answers for a session in the folder you run it in, and says ok only when it has proof that dfw's hooks run there; what it cannot read or does not know it names, with the reason.

**From another marketplace.** Another marketplace can carry dfw under its own name. It must carry the seven design plugins too, under the same names, because Claude Code looks for them in the marketplace dfw came from. Install dfw from it with the tool's own `plugin install dfw@<name>`, or with `dfw install --marketplace <name> --source <owner/repo or folder>` (without `--source` when the marketplace is already registered). After that `dfw install`, `dfw uninstall` and `dfw doctor` work with that marketplace by themselves; they never remove or replace it, and touch only plugins that are provably dfw's: another plugin that is also called `dfw` stays as it is. Use one marketplace: with dfw from two, every hook runs twice (`dfw doctor` says so). The binaries come from the `repository` in `core/manifest.json`; a fork that releases its own changes it there and in `install.sh`, then runs `npm run build` (`npm run validate` compares the two).

## Use

Open Claude Code or GitHub Copilot CLI in a project and ask, for example:

> /dfw Design a professional inventory management application based on these requirements, screenshots and brand assets.

When the requirements are already in a document, name it (`dfw init --from docs/prd.md`): it stays the one source, dfw copies and changes nothing of it, and you are asked only for what it does not say.

dfw asks your communication language once per session (artifacts stay in English), detects whether the project is new or existing, and walks the phases. Modes: `new`, `existing`, `refine`, `quick`, `review`, `skills`.

Review loop: the agent starts the Studio (`dfw studio start`, default http://127.0.0.1:4600), writes its link in the reply (after the design system step also the Design System page, `http://127.0.0.1:4600/?page=system`) and listens for your comments. `dfw studio status` prints both links again. `start`, `status` and `stop` act only on a Studio that serves this project folder, so a copied project (with the original's `.dfw/studio.json`) starts its own.

| In the Studio | How |
|---|---|
| Move around | scroll / space-drag (H), Cmd/Ctrl-scroll, pinch or +/- to zoom, 0 to 100%, Shift+1 fit, Shift+2 zoom to selection, F fullscreen, ? lists every shortcut |
| Pages | Design System, one page per module, Explorations, or **All pages** on one canvas |
| Inspect | click an element (Cmd/Alt-click for the exact one): layers, tokens in use, component + variant, "Go to master" |
| Edit directly | double-click text; change variant/size/props or spacing tokens in the inspector; Cmd/Ctrl+Z undoes (the newest 200 edits are kept) |
| Rearrange and resize | select an element with a `data-dfw-id`, then drag it among its flex/grid siblings (a blue line shows where it lands; the source is moved) or into an empty flex/grid container that has a `data-dfw-id` (dashed highlight), or drag its handles: in a grid the width snaps to a column span (`span 2 / 4`), elsewhere to a `size.*` token or 25/33/50/67/75/100%, and the height to a `min-height` spacing/size token. Keyboard: Alt+arrows move, Alt+Shift+arrows step the size, Alt+Shift+0 resets it to auto (so do double-clicking a handle and the inspector's "Reset size to auto"). Resizes go to a `<style data-dfw-layout>` block in the screen with selectors that outrank class-based screen rules; in a narrower breakpoint frame they go inside `@media (max-width: <frame width>px)`, so they apply there and below. If a stronger rule (id selector, inline style, `!important`) still wins, the Studio names it. Slot content of a component (e.g. an app shell) can be rearranged; elements that only exist in a master are refused with a pointer to the master. Edits are refused once the design is approved (G2) |
| Clickable preview | **P** (or double-click a frame title) for full-window Present; **I** to interact on the canvas; ← → between screens. Present hides comment pins unless you press **Pins** (Shift+C) or comment |
| Comment | **C**, click an element, write (Cmd/Ctrl+Enter), then **Send to AI** when you are done (the agent gets the drafts at once; with nobody listening they wait in a queue). Each comment shows its status (sent, received, fixed); **Reply** answers the agent; fixed comments appear under **To verify** where you resolve or reopen them |
| Breakpoints and states | top-bar menus with checkboxes and **All** (default: all shown); only checked breakpoints/states get frames |
| Screenshot | top-bar camera: pick the screens to shoot (grouped by page, all checked by default, choice remembered), at the shown breakpoints/states and theme, to PNG in `.dfw/shots/studio/<time>/`; **Screenshot** in Present (also fullscreen): the screen being shown, saved and downloaded |
| Comment pins | click a pin to read the comment and its thread, and resolve or reopen it in place. **Shift+C** (or the **Pins** chip) cycles open → all → off; resolved comments are hidden by default |

Useful commands (`dfw help` for all, with every flag; `-h`, `--help` or `dfw help <command>` only print help and never run the command). A command works on the project of the current folder (the nearest folder with `.dfw/state.json`); `DFW_PROJECT_DIR`, else Claude Code's `CLAUDE_PROJECT_DIR`, names another one, for `dfw init` as for every other command and hook.

| Area | Commands |
|---|---|
| Workflow | `dfw init [--mode <m>] [--canvas studio\|penpot] [--from <file>]`, `dfw status [--screens\|--app <name>]`, `dfw mode <m> --reason`, `dfw phase`, `dfw approve <gate> --note`, `dfw reopen [--screens <ids>] [--shared] [--catch-up] --reason`, `dfw decide`, `dfw decisions`, `dfw pause`, `dfw resume`, `dfw version` |
| Design system | `dfw style match\|list\|show\|apply`, `dfw system init\|inventory\|ref\|options\|choose\|audit\|list`, `dfw palette build`, `dfw type scale`, `dfw icons search\|add`, `dfw fonts check`, `dfw build`, `dfw tokens build\|extract` |
| Screens | `dfw blueprint`, `dfw screen add <id> --page <p> [--after <s>]`, `dfw screen link <id> --ticket <t>`, `dfw screen mark <id> --status <s>`, `dfw layout check`, `dfw lint`, `dfw check`, `dfw shoot --page <id> --states`, `dfw verify --screens <id>\|--app <name> --url <address>`, `dfw diff`, `dfw verify-snapshot`, `dfw handoff [--screens <ids>\|--app <name>]` |
| Review | `dfw studio start\|stop\|status`, `dfw comments list\|wait\|ack\|fixed\|reply`, `dfw review start --url <u>`, `dfw inspector setup` |
| Stack and setup | `dfw stack detect\|set`, `dfw lang`, `dfw config get\|set`, `dfw doctor`, `dfw setup --browser\|--a11y\|--binary`, `dfw telemetry`, `dfw mcp` |

Review the running app (phase verify): `dfw review start --url http://localhost:5173` opens a local proxy (loopback only; HMR passes through; printed as `http://localhost:<port>/` for a localhost app so its login cookies still apply, and a strict CSP is extended only for the injected review scripts) with a **Comment** button (or Alt/Option+C; change it with `--shortcut <combo>` or `dfw config set review.shortcut <combo>`, `off` for the button only; never while typing in a field) on the app itself. Comments go to the same inbox as Studio comments, with the route, a screenshot, and the element's `file:line:col` when the project has [code-inspector-plugin](https://github.com/zh-lx/code-inspector) (MIT, dev builds only). dfw never adds that dependency silently: `dfw inspector setup` prints the pinned devDependency and the Vite/webpack/Next config change to show you; `--write` applies it after you agreed and keeps your original config as `<config>.dfw-backup` (other bundlers, and a config written as a function with a body: printed instructions). Without it, comments carry selector + text. `dfw review start`, `status` and `stop` act only on a review proxy that serves this project folder, so a copied project (with the original's `.dfw/review.json`) starts its own.

### Penpot

Penpot is an optional bridge; dfw's HTML and DTCG tokens stay the source of truth. No Penpot account token or cloud call is used.

- **Tokens.** `dfw tokens export --format penpot` writes a file for Penpot's Tokens panel (sets `base` + `themes/<name>`, themes, aliases); `dfw tokens import <file> [--dry-run]` brings Penpot token edits back with a diff summary (refused while the design is frozen). Token names `__proto__`, `constructor` and `prototype` are refused.
- **Boards.** `dfw penpot export` renders every screen x breakpoint (`.dfw/penpot/exports/` keeps the newest 20), and the **dfw bridge** Penpot plugin (served by the Studio on 127.0.0.1; `dfw penpot plugin` prints its URL) builds one board per screen x breakpoint, with `data-dfw-id` layer names, text layers, token-linked colours and component instances. **Update boards** redraws them in place after a fix.
- **Comments.** While the plugin panel is open, a new comment thread on a board reaches the agent like a Studio comment; its ack, fix or reply comes back as a `[dfw]` reply in the thread; resolving the thread accepts the fix and replying reopens it. The panel shows the same three states as the Studio: **Listening**, **working on your comments** or **Not listening**. Layer edits and token changes come back as dfw comments (`provider: "penpot"`) and a token diff when the designer presses Send (`dfw penpot import <changes.json>` for a downloaded file); dfw never overwrites its HTML from Penpot.
- **Penpot as the review canvas.** `dfw init --canvas penpot` (or `dfw config set review.canvas penpot`; the default is `studio`) turns on **Keep boards up to date automatically** in the panel: once the design has been quiet for 10 seconds, the panel sends the designer's pending edits to dfw, then updates the boards by itself. The design system page, states and themes are still reviewed in the Studio.
- **Which Penpot.** Only the origins in the global config may drive the bridge: `penpot.origins` (default `["https://design.penpot.app"]`; a self-hosted one with `dfw config set penpot.origins '["https://penpot.example.com"]' --global`). Every write of the plugin carries a token the Studio makes when it starts.

Mapping, data flow and limits: `core/workflow/references/penpot.md` and the job files it links.

## Telemetry and privacy

dfw can send anonymous usage counts to help decide what to improve. It is off in every build until you run `dfw telemetry on`.

- **Off until you turn it on.** Until then dfw records nothing, writes nothing and sends nothing. `dfw telemetry on` prints what is sent and turns it on for your user on this machine; it needs a collector address. A binary you build yourself, and any fork, has none (`dfw telemetry status` says so); release binaries may carry one: the release workflow compiles it in from the repository's build secrets (`DFW_OTLP_ENDPOINT`, `DFW_OTLP_HEADERS`), so the address is not in the source.
- **What is sent:** a random install id, the dfw version, OS and CPU type, the host (Claude Code, Copilot...), command and hook names, a duration range, the exit code, the workflow mode and phase, approved gate ids, and check names with finding counts. Every text field is a name from a list built into the binary.
- **Never sent:** project names, paths, file names or contents, comments, design tokens, URLs, usernames, environment variables.
- **When:** after `dfw telemetry on`, each command and hook records. Events wait in `~/.config/dfw/telemetry/spool.jsonl` (at most 1 MB) and are sent at most once a minute, in the background, with a 3 second timeout.
- **See and control it:** `dfw telemetry show` prints what is waiting to be sent; `dfw telemetry off` turns it off and deletes the install id; `DO_NOT_TRACK=1` or `DFW_TELEMETRY=off` turn it off for a session, and it is always off when `CI` is set. `dfw telemetry endpoint <url>` sends to your own collector instead (it does not turn telemetry on).
- **If you used 0.6 or older:** a release build turned telemetry on by itself after a printed notice. From 0.7.0 that no longer counts: it is off, and the install id and the events still waiting are deleted unsent. If you ran `dfw telemetry on` yourself, it stays on.

The Studio and the review proxy listen on 127.0.0.1 only, and no other part of dfw calls home. The downloads it makes are the ones listed above (the release binary, Chrome only when none is installed, axe-core, the Impeccable engine), each from a fixed host and verified before use.

## Why plain HTML/CSS as the design format

Designs are framework-neutral HTML/CSS composed from design-system components, not a proprietary canvas format. Any stack can implement them (dfw does not choose it), the browser renders them directly (Studio, screenshots, Impeccable and sloplint all read HTML), they diff cleanly in git, and HTML/CSS is what language models write best. The Studio adds the Figma/pencil.dev experience on top: pages, canvas, layers, inspector, direct edits and comments.

## Project files created by dfw

```
PRODUCT.md, DESIGN.md        canonical product and design docs (also read by Impeccable and Hallmark)
design/                      design.json manifest (pages, sections, screens), tokens/ (DTCG), system/ (brief.json,
                             style.json, component masters, icons, head.html), screens/, assets/,
                             approval.lock.json, CHANGELOG.md, handoff/vN.md, handoff/screens/<id>.md
.dfw/                        state.json, config.json, decisions.jsonl, stack.json, reviews/rv_*.json (feedback
                             contract), shots/ (screenshots), penpot/ (exports)
```

**What of `.dfw/` goes into git.** `dfw init` writes `.dfw/.gitignore` with the files that belong to one machine: the local config, records and logs of running servers, screenshots, checks, built pages, the undo journal, the layout cache and lock files. Commit the rest: the state, `config.json`, the decisions, the stack, the comments and `written.json` (it tells dfw which generated files you edited, also in a clone). A project that already has a `.dfw/.gitignore` keeps its own; these are the lines of today, to add by hand (and `git rm --cached <file>` for one that git already tracks): `config.local.json`, `studio.json`, `studio.log`, `review.json`, `review.log`, `presence.json`, `shots/`, `checks/`, `layout-cache.json`, `layout-cache.lock`, `build/`, `edits/`, `reviews/.lock`, `reviews/.listening.json`, `reviews/.delivered.json`, `penpot/.lock`, `penpot/.export.lock`, `*.tmp`. `history` in `state.json` holds the last 10 events and those dfw still needs, so that branches conflict less; the whole story is in `design/CHANGELOG.md` and `dfw decisions`.

**The design in another folder.** `paths` in `.dfw/config.json` says where the design folder is, and where PRODUCT.md and DESIGN.md are:

```
dfw config set paths.design ui/design    any folder below the project; the default is design
dfw config set paths.docs docs           . (the default), docs or .agents/context
```

The two documents stay together, in one of these three folders, because Impeccable looks for them nowhere else. Set the places before `dfw init`, or later while the design is a draft: move the files yourself (`git mv design ui/design`), then run the command; it moves nothing and refuses while the old folder still has the design, or while the Studio runs. A locked design does not move: `dfw reopen` first. An approval records where the design was, so the write gate protects that place even when a merge or a hand edit changes the config; the commands then stop and print the way back. Approved versions stay readable from their old place. Wherever this page says `design/`, read your folder.

Everybody on such a project needs dfw 0.9.0 or later. An older dfw says that it is too old in every command, but **its hook does not protect the design at another place**. `.dfw/` itself always stays at the root of the project.

**Code in another repository.** Put a `.dfw/link.json` in the code repository, with the path to the design project relative to the folder that holds `.dfw`, written with `/`:

```json
{ "schema": 1, "design": "../shop-design" }
```

`dfw status`, `dfw handoff` and `dfw verify` then work on that design project, from any folder of the code repository, and name it on stderr. They write nothing into the code repository. Every other command, and every hook, leaves the link alone: to work on the design, run the command in its project or with `--root`.

### Approved versions and git

`dfw approve G2` writes the lock and the change log and copies nothing, so commit `design/`, `.dfw/` and the product docs after each approval; the command prints the line to run. `dfw reopen` checks that the approved version is in a commit of the branch and refuses otherwise. `--accept-lost` opens it anyway and records that the version was given up. `dfw reopen --screens <id>[,<id>] --reason <why>` opens only the files that belong to these screens alone: the rest stays locked, the phase stays, and `dfw approve G2` refuses when anything else changed since the last approval. `--shared` also opens tokens, styles, components, PRODUCT.md and DESIGN.md and names the other screens that use the components, but not `design/assets/`: a new picture goes into the folder of the opened screen, and changing one that others may show needs the whole design. Run it again to open more; without `--screens` and `--shared` it opens everything. An older dfw treats such a design as locked.

When a small fix was made in the app first, `dfw reopen --screens <id> --catch-up --reason <why>` opens the same files and records that the design of these screens follows the app. dfw draws nothing: the agent draws the screens again after pictures of the app. It approves nothing either. The question before `dfw approve G2` names these screens and says that the drawn pages become the approved design, not the app; dfw does not compare the two. The change log then says "Caught up with the implementation" for each of them of which a file, a component, a token or a style changed. `dfw status --json` lists them under `design.catchUp` until the approval.

- **Variants that were not chosen.** `dfw approve G2` lists the other variants of the screens with an `approvedVariant` and the direction explorations (`_` screens). With `--prune` it deletes them before it locks the design, and only when the last commit has each of them and `design/design.json` as they are, so git can give them back. A file stays when a comment on it is not closed, when it is not in `design/screens/`, or when a file that stays, the manifest or one of the product docs has its file name (`b.html`, in whatever folder) or cannot be read as text; the output says why. Three things are not seen: a link that a script puts together from pieces (git has the file); a file you save in the very moment before the deletion; and text that a clean filter of git leaves out of the commit. The last two are then lost, so save nothing in `design/` while the command runs, and do not use `--prune` with such a filter.
- **Formatters.** A formatter that rewrites `design/` when you commit changes the approved files: `dfw verify-snapshot` then reports them and `reopen` does not find the version. Format before you approve, or keep `design/` out of the formatter.
- **Links.** An approval covers only files that are in the design itself: `dfw approve G2` refuses a symbolic link in `design/`, or in the place of `design/` itself or of one of the two product docs. Put a copy there. When `design/` is made a link after the approval, the write gate protects the folder it leads to as well. When that folder lies outside the project, a write to it from a session in another project is not seen. In a design that was approved with a link, `dfw verify-snapshot`, `dfw check` and `dfw handoff` report the link; `dfw reopen`, replace it and approve again.
- **Merging.** Two branches that both approved a version conflict in the lock. Keep either side, then `dfw reopen` and approve the merged design; it gets a free number. `design/CHANGELOG.md merge=union` in `.gitattributes` keeps the entries of both sides.
- **An earlier version.** `dfw verify-snapshot v1` looks for v1 in the commits and prints a folder with its files (in `.dfw/cache/`, which git ignores and you may delete), also when the project was in another folder of the repository then; `dfw handoff v1` writes its handoff. `dfw doctor` lists the versions that cannot be read back.
- **Squash merges and amended commits.** A squash merge keeps only the last approved version in the history of the target branch, and `git commit --amend` drops what the commit had before. The versions that are gone keep their entry in the change log only. If every version must stay, merge without squashing, or tag the commits that hold them.
- **Projects of dfw 0.6** go on without a command of their own: dfw reads the lock in the old copy, the next approval writes the new one, and the old `design/approved/vN/` folders stay until you remove them: `dfw migrate` prints the `git rm` command for those git can give back, and deletes nothing. Everybody on a project upgrades together: dfw 0.6 does not stop at the new lock, and 0.7 cannot make it. On a project approved with 0.7.0, 0.6 reopens the design without looking whether the approved version is committed, so an uncommitted one can be lost for good, and its handoff is written without a check.

Configuration layers: plugin defaults < `~/.config/dfw/config.json` < `.dfw/config.json` < `.dfw/config.local.json`; explicit decisions in `.dfw/decisions.jsonl` take precedence when the orchestrator applies rules. The write gate also refuses the agent's writes to `config.json`, `engine-verified.json` and `bin/` in dfw's global folder (`~/.config/dfw`): that layer can widen `gate.allow`, so only `dfw config set ... --global` changes it. By default the write gate keeps `design/approval.lock.json`, `design/CHANGELOG.md`, `design/approved/**`, `.dfw/state.json`, `.dfw/config.json`, `.dfw/config.local.json`, `.dfw/decisions.jsonl`, `.dfw/stack.json` and `.dfw/reviews/**` immutable for the agent's own tools (`gate.immutable`, a union across layers that a project cannot shrink): dfw commands change them. `gate.designPaths` and `gate.allow` do not open an approved, locked design, and a config file that cannot be read does not switch its gate off; `dfw reopen` and `dfw pause` do. (A `.dfw/state.json` that cannot be read still lets a write pass, with a line on stderr.) Schemas: `plugins/dfw/schemas/`.

**For other tools:** `dfw status --json` says where a design stands: `phase`, `mode`, `active`, `gates`, `design` (the version in work, the last approved one, what is open for changes) and `next`; with `--screens` also every screen with its links and marks. `schemas/status.schema.json` says which keys stay as they are; build on these, not on `.dfw/state.json`.

## Repository layout

```
core/                     agent-agnostic workflow core (files the binary embeds, and the plugin launcher)
  bin/dfw, bin/dfw.cmd    plugin launchers: run the installed native binary
  studio/                 local Design Studio browser code (plain HTML/CSS/JS; overlay/ and live/ are bundled by esbuild) and the Penpot plugin
  schemas/                JSON Schemas: state, status output, config, design manifest, feedback contract
  templates/              PRODUCT.md, DESIGN.md, design/ workspace, handoff, screen skeleton
  kits/base/              starter kit: 24 read-only reference components + presets (crisp, soft, industrial)
  kits/styles/            12 generated style guides (OKLCH palettes, rationale, personality axes)
  assets/icons/           Lucide icon bundle (ISC, pinned tag)
  workflow/               SKILL.md, agents, phase guides, precedence + conflict policies, stack guides (host placeholders rendered at build)
  manifest.json           name, version, dependencies: source of every host's plugin manifest
native/                   the dfw binary (Rust): CLI, hooks, gates, design tools, Studio server, review proxy, MCP
                          server, browser driver, Penpot bridge (native/PORTING.md: module map)
adapters/core-copy.json   core files of plugins/dfw: shared ones once at its root, host text per host
adapters/claude-code/     Claude Code packaging: hooks + assemble.json -> plugins/dfw/hosts/claude + .claude-plugin/plugin.json
adapters/copilot/         GitHub Copilot packaging: hooks + assemble.json -> plugins/dfw/hosts/copilot + plugin.json
plugins/                  GENERATED marketplace plugins (dfw, one folder for both hosts, and the vendored skills); do not edit by hand
.claude-plugin/, .github/plugin/  GENERATED marketplaces for Claude Code and GitHub Copilot
registry/                 vendored skill registry, lock (pinned commits), xref and size limits, conflict-lint rules and their baseline
overlays/                 declarative adaptations applied to vendored skills at build time
scripts/                  build, validate, the checks (check.mjs), the npx installer, the demo GIF (demo-gif.mjs), skill update management, presets, style guides, icon vendoring, CI helper
tests/                    golden tests of the binary (tests/golden), unit tests of the scripts and browser code,
                          a browser end-to-end test of the studio, the user-flow smoke test (tests/smoke, with
                          its fakes in tests/support), the check benchmark, fixtures
media/                    the demo GIF of this README
```

Other AI coding agents can be supported by adding an adapter under `adapters/` (see `adapters/README.md`); `core/` stays shared.

## Development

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
npm run lint             # ESLint, Prettier and tsc on the Studio code, scripts and tests
npm run build            # the Studio bundles, plugins/dfw and the vendored plugins from the lock
npm run build:check      # committed plugins/ must equal a clean build
npm run validate         # structure, cross-references, no upstream hooks or hook installers, no unresolved <skill-dir>, no pipe into grep -q in CI workflows, the conflict lint against its baseline (a line that is not recorded fails; for the rule `imposes-stack` it is a warning), only named skills and agents, size limits, claude plugin validate
npm run check            # every check above in CI's order; on macOS and Linux also clippy for Windows (once: rustup target add x86_64-pc-windows-gnu); on Linux also the Rust tests on the musl target of the release binaries (once: rustup target add x86_64-unknown-linux-musl, apt-get install musl-tools; reported as not run without them)
npm run styles           # regenerate the 12 style guides with the binary's colour maths (fails on any senior-audit error)
npm run presets          # regenerate the neutral presets
npm run icons -- --tag <lucide tag>   # re-vendor the Lucide icon bundle
npm run bench            # check benchmark: seeded defects -> detection, false positives, time (tests/bench/README.md)
npm run knowledge -- check|sync|bump <id>   # vendored knowledge files (registry "knowledge")
```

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

Proposal reports cover: trigger/description changes, added/changed executable code and hooks, files dfw depends on (cross-reference check), new conflict-lint hits (each with the baseline entry to write), and instruction size. A proposal is blocked by an overlay op that no longer applies, a new line of a conflict-lint rule that is not in `registry/conflict-baseline.json` (only a warning for `imposes-stack`), a skill or agent the dfw workflow does not name, or a file over its size limit; a failed `apply` leaves the lock and the plugin as they were, and so does a `rollback` whose build fails (a rollback that builds and then fails validation stays at the old pin and says why). A weekly GitHub Action (`.github/workflows/upstream-check.yml`) opens one PR per update (merging is the approval) and starts `validate.yml` on it, or opens an issue when an update is blocked (one issue per upstream commit). An update counts as proposed when a PR exists for its branch `upstream/<skill>-<sha>`: an open PR is left alone, a closed one is not proposed again (reopen it to take the update), and a branch for the same upstream commit without a PR is rebuilt (a branch left for an older commit is not touched: delete it by hand). A skill that fails does not stop the others; the run then ends red with a summary. The repository needs Settings -> Actions -> General -> Workflow permissions -> "Allow GitHub Actions to create and approve pull requests" (in an organization, its Actions settings must allow it first); without it the action removes the branch it pushed, opens one issue that names the setting and fails. After merging: in Claude Code `claude plugin marketplace update dfw-marketplace` and `/reload-plugins`; in GitHub Copilot CLI `copilot plugin marketplace update dfw-marketplace` and `copilot plugin update <plugin>` (`skills.mjs apply` prints both).

When you change `core/` or an adapter, run `npm run build`; a change to files the binary embeds (`core/studio`, `templates`, `kits`, `assets`, `workflow`) also needs a new `cargo build` (`DFW_PLUGIN_ROOT=core` makes a debug binary read them from the source instead). To raise the version, edit it in `native/Cargo.toml` only and run `npm run build`: it writes `core/manifest.json`, `package.json`, `package-lock.json` and `native/Cargo.lock`, and the plugin manifests follow (`node scripts/validate.mjs` fails when one differs). Installed copies update when it changes. A release tag builds binaries only after the `verify` job passes: the tagged commit is on `main`, lint, unit tests, `build --check`, validate, `cargo fmt`, `cargo test`, clippy and the golden tests pass; then each runner builds its own target with cargo and the release gets `SHA256SUMS`. Every pull request and every release checks the crates of `native/Cargo.lock` with `cargo deny check` (known vulnerabilities, licences, sources; the rules are `native/deny.toml`). Workflow actions are pinned by commit SHA.

## Known limitations

- Release binaries are not code-signed. Releases after 0.7.0 have a signed provenance attestation instead: `gh attestation verify dfw-<version>-<platform> --repo tantm97/ai-frontend-design-workflow --signer-workflow tantm97/ai-frontend-design-workflow/.github/workflows/release-binaries.yml` shows that a file was built by this repository's release workflow. `install.sh` checks the SHA-256 only. The Linux binaries are static (musl) and run on any distribution, but the programs dfw downloads are glibc builds: on Linux without glibc (Alpine) rendering needs the system Chromium (`apk add chromium`), and the Impeccable engine has no build, so `dfw check` reports Impeccable as not verified there. On every pull request CI runs one user's path on Windows (windows-latest), macOS and Linux with the real binary: install.sh under Git Bash, `dfw install` and `dfw uninstall` with fake `claude.cmd`/`copilot.cmd`, both launchers (`bin/dfw` under Git Bash, `bin\dfw.cmd` from cmd.exe), each host's hook command lines as written in its hooks file (bash; Windows PowerShell and pwsh for Copilot) and the Studio, in folders whose names hold a space and a non-ASCII letter. Not tested: a real Windows desktop with the Claude Code or Copilot apps, how Copilot itself starts its PowerShell hook, a non-admin user, antivirus, a real download from the release, and ARM64 Windows. Through `dfw.cmd`, a value typed inside double quotes that holds no `"` and no `%name%` reaches dfw unchanged (`&`, `!`, `%`, `^`, parentheses and spaces included); an unquoted or `^`-escaped value, a `"` inside a value, and `%name%` (cmd.exe expands it before dfw sees it) are not supported.
- Limits of install, uninstall and `dfw doctor`:
  - On Windows, Copilot's PowerShell hook runs the first `dfw` on `PATH`, not the plugin's own. With another version there, the version `dfw doctor` gives for the hooks can be wrong.
  - `dfw doctor` does not see switches of the command line (`claude --settings`, `--bare`), Claude Code policies in the Windows registry, an organization's Copilot policies, or what a session that is already open has loaded.
  - `--scope` is for Claude Code only; Copilot has one installation. `dfw uninstall --scope project` (or `local`) removes only the dfw of the current folder, leaves Copilot alone, and refuses `--host copilot` and `--host all`. The `dfw-marketplace` registration stays while anything Claude Code has installed comes from it, in any scope or folder, because Claude Code removes those plugins with it; dfw lists what is left and how to remove it. Without `--scope`, once nothing comes from it, the registration also goes from the `.claude/settings.json` of the current folder.
- Version 0.5.x was the last Node.js-based dfw. Reinstalling 0.5.x (`DFW_VERSION=0.5.2 sh install.sh`) brings the Node runtime back; project files are unchanged between the two.
- The write gate decides every write of the file tools (Edit, Write, MultiEdit, NotebookEdit, apply_patch), also from a session opened in a folder above the project or in another one: the projects a written path lies in decide. A path is decided by where it leads: a `..` after a link counts from the folder the link leads to, as the system does it, and also as plain text, as a shell's `cd` does it; one of the two in a protected place is enough to refuse. While a design is locked, the gate also refuses what it has no room to check, and says so: a path longer than the system takes, a call that writes more than 1000 paths, a shell command nested more than 32 levels deep or that writes a relative path after a `cd` to a wildcard, and a write it could not decide within 8 seconds. One such write can still pass: a call that names more than 1000 files, made from a session in another project, when neither that project nor one that holds any of the first 1000 files has a locked design. A hook that the host itself ends before that (or that cannot start) refuses nothing. The other hooks (checks after an edit, Studio comments) serve the project the session is in. From such a folder a command that removes a whole folder with projects inside (`rm -rf projects`) is not seen, and neither is a wildcard above them (`sed -i ... */design/...`). For shell commands (Claude Code's Bash, Copilot's bash tool on macOS and Linux; on Windows Copilot names its PowerShell tool `Bash` too, so the check does not run there) it is a guard rail that catches common shell writes early, not a protection against a determined agent: it reads the command text and refuses the usual forms (redirections, `tee`, `sed -i`, `perl -i`, `cp`, `mv`, `rm`, `ln`, `touch`, `mkdir`, `chmod` and the like, `dd of=`, `git checkout -- <paths>`, `git restore`, `git rm`, `git mv`, through `;`, `&&`, pipes, `if`/`for`/`case`, functions, wrappers such as `sudo`, `env` and `timeout`, a `cd`, one level of `sh -c` and `$( )`). It also refuses a command on a protected folder itself, a link or not: `rm`, `unlink`, `chmod` (and `chown`, `chgrp`, `chflags`, `setfacl`) without `-R`, and an `ln`, `mv` or `install` that replaces a link (`ln -sfn`, `mv -T`) on `design/approved`, `.dfw` or `.dfw/reviews`, and a mode change of the project folder or a folder that holds it or dfw's global folder (`chmod 000 .`); a glob is decided for each match, so `rm design/*` or `chmod 644 *` at the project root is refused when it matches `design/approved` or `design`. It does not read: a path made of a variable or a substitution's output, here-strings, `eval`, `source`, a command piped into a shell, a second level of `sh -c`, `$'...'` with a backslash, `sed` scripts that write with `w`, interpreter code (`python -c`, `node -e`, scripts), any program not in its table (`xargs`, `find -delete`/`-exec`, `curl -o`, `sort -o`, `patch`, `gawk -i inplace`, formatters such as `npx prettier --write`, archive tools, `npm install`, `git switch`, `git checkout <path>` without `--`, `git checkout <branch>`, `git merge`, `git pull`, `git rebase`, `git cherry-pick`, `git revert`, `git reset`, `git clean`, `git stash`, `git apply`), a link made in the same command as the write through it, `cd -P` and `cd` mixed in one command across links, a protected folder's own entry reached through a link (`rm here/.dfw` with `here -> .`), what a link inside a locked `design/` leads to (`dfw approve G2` refuses such a link, so it can only be put there later), a locked `design/` that is a link to the project folder itself, abbreviated GNU long options (`--no-deref`), the real folder a linked `.dfw` leads to (written by its own name), a mode change of the host's plugin launcher, PowerShell, and Git Bash paths such as `/c/...`. A shell command longer than 1 MB is not read and goes through, also while a design is locked; the hook says so on stderr. Real enforcement needs the host's operating-system sandbox. Each shell call starts the hook: about 5 ms for the binary itself and about 14 ms through the plugin's launcher script (median, Apple M1 Pro).
- The question before a dfw command that records your decision is the same kind of guard rail. These forms run without a question and are recorded `cli`: a program name that holds a variable (`"$HOME/.local/bin/dfw"`), `eval`, `source`, a command piped into a shell, a second level of `sh -c`, an alias, a script, interpreter code, a substitution in the head of a `for` or in `[[ ]]`, any other program that starts dfw (`npx dfw`, `xargs`, `find -exec`), PowerShell, and a tool the hook does not run for (a shell of another MCP server, Claude Code's Monitor tool before v2.1.314). `dfw config set`, `dfw comments resolve` and `dismiss`, and `dfw penpot import` are not asked about yet.
- The agent's file tools and visible shell writes may not change `config.json`, `engine-verified.json` or `bin/` in dfw's global folder (`DFW_HOME`, else `$XDG_CONFIG_HOME/dfw`, else `~/.config/dfw`); other files there (caches) stay writable. An interpreter or a shell form the gate does not read can still write them, and the agent can still run `dfw config set ... --global` itself.
- Impeccable is not fully offline. dfw itself runs only `impeccable detect` (no network call observed) and, once, the engine download from GitHub (sha256 pinned in this repo; dfw verifies the binary again before every run). Telemetry and the update check are off. The other calls below happen only when the Impeccable skill, or a user, runs more of it. "Observed" means seen at runtime in the network audit of engine 0.1.23 (2026-11-16); "read" means taken from the skill text or the engine's strings and not exercised.
  - Observed: `impeccable.style/api/roll`, an anonymous card-catalog request from `concept-seed` (Impeccable's own new-design flow). It carries a random key and no project data; no variable turns it off.
  - Observed: `impeccable.style/api/commands` from `impeccable help`; no variable turns it off. Neither dfw nor the skill text runs `help`.
  - Observed, and off under dfw: `impeccable.style/api/version` (update check in `context`) and `impeccable.style/api/chosen` (choice ping after `concept-seed`).
  - Read: card images under `impeccable.style/worlds/cards/`, fetched only when the agent or a browser opens the URLs `concept-seed` prints.
  - Read: `api.openai.com` from `generate-image` when `OPENAI_API_KEY` is set and the host has no image tool.
  - Read: `fonts.googleapis.com` from the pages the engine builds for its own screenshots (`comp-*`, `component-review`).
  - Read: `api.impeccable.style` for account features (`login`, `health`, `critiques`, `setup`, `loop connect`), which can upload scan counts and saved critiques once signed in; the skill bundle from `impeccable.style` on `impeccable install`/`update`; a GitHub release zip on `impeccable loop install`.
  - Local only: `live` commands and the overlay step of `critique` open a server on `localhost`; `detect <url>` (`dfw check --url`) loads your own dev server.
- The Impeccable engine is a closed binary that runs with your user's rights, not in a sandbox. dfw runs it only from `~/.impeccable/bin/<version>/` and only when its sha256 matches `engine-checksums.txt`. To run an engine you built yourself (`IMPECCABLE_BIN`, `~/.impeccable/bin/impeccable`, or `impeccable` on `PATH`), opt in for your user: `dfw config set impeccable.allowUnverifiedEngine true --global`. A project config cannot grant this.
- `env` in a project's `.dfw/config.json` or `.dfw/config.local.json` is limited to `NO_COLOR`, `FORCE_COLOR`, `TZ`, `LANG` and `LC_ALL`; other keys are ignored with a warning, so an opened repository cannot switch telemetry back on or choose what dfw runs. Set anything else in the global config (`dfw config set env.<NAME> <value> --global`).
- Canvas drag and resize are constrained: you can reorder elements among their flex/grid siblings and resize with snapping to grid spans and tokens, but free-form absolute positioning is intentionally not supported (designs are responsive flow layouts that become real code). Dropping into a container works only for an empty flex/grid container with a `data-dfw-id`; other layout changes (new grid templates, nested containers, a component master's own layout) go through comments or the code. Colors and typography are changed in the design system (tokens or masters), by Claude or by hand.
- The Studio and the `dfw review` proxy serve the local user only. A request whose `Host` is not the server's own local address (Studio: `127.0.0.1:<port>` or `localhost:<port>`; review: `localhost`, `127.0.0.1` or `[::1]`) gets 403, and so does a write (any method other than GET, HEAD or OPTIONS) whose `Origin` is another site. Without this, a web page you visit could post comments the agent reads as yours, or edit design files. Opening them through another hostname, a tunnel or a reverse proxy therefore does not work.
- `dfw system init --style <id>` and `dfw system init --preset <name>` stop (exit 1, nothing written) when `design/tokens/tokens.json` already holds a design system; `--force` replaces the tokens (and the style's fonts and motif master). `dfw system init` without either keeps the tokens and only adds what is missing.
- Penpot is an optional bridge, not a second source of truth: Penpot edits return as comments for the agent to apply, not as HTML. The plugin follows Penpot's documented plugin API but is tested here on fixtures and a fake of that API only (no running Penpot in CI). Live comments need the plugin panel open; replies appear under the Penpot user who has it open.
