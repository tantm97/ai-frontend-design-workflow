# AI Frontend Design Workflow

**English** · [Tiếng Việt](README.vi.md)

**Design the app first, together with your AI coding agent. Approve it. Then let the code follow it.**

When an agent builds screens straight from a requirement, every screen looks a little different, and you see the design for the first time when the code is there. With dfw the agent first draws the screens with you, in a studio on your own machine. You comment, it changes them, and when you approve, the design is locked. Your project then builds it in any stack, and dfw can compare the running app with what you approved.

It is a plugin for **Claude Code** and **GitHub Copilot**. OpenCode, Codex and Cursor can use it through MCP, with [fewer guarantees](guide/install.md#opencode-codex-and-cursor).

https://github.com/user-attachments/assets/ee5d57b7-8692-4b69-b29d-74a4dc530ddc

*GitHub starts the film muted: press the speaker to hear it.*

![The way of a design: requirements, direction (three ideas, then two or three looks: you choose, G1), design system (you approve, DS), screens (you approve, G2, then they are locked), your code in any stack, and a comparison of the running app with the approved screens (you decide, G4)](media/workflow.svg)

| Step | What happens | What you do |
|---|---|---|
| **Requirements** | The agent reads your document, pictures or description, and asks only for what is missing | Answer |
| **Direction** (G1) | It draws a real screen as three ideas that work differently, then the chosen one in two or three looks | Choose an idea, then a look |
| **Design system** (DS) | Colours, type and every component with its states come first, on one page with a list of contents, examples and what each one is for | Approve it |
| **Screens** (G2) | Every screen is put together from those components, and checked for contrast, overlaps and missing states | Comment, then approve: the design is locked as a version |
| **Handoff** | dfw writes down what a developer or an agent needs to build it | Build it the way your project does |
| **Compare** (G4) | At any time later, dfw puts the running app beside the approved screens | Look, and decide |

The direction, from three ideas to one look:

https://github.com/user-attachments/assets/98e109df-efd7-43b1-b222-18f7b7bb572d

**dfw does not lead the coding.** It has no stack and no implementation phase, and it does not stop code that is written before the design is approved: your project's own process decides that.

## Your first run

https://github.com/user-attachments/assets/22add24d-e464-46ad-95c2-2d580807bde2

The film goes through these steps with an invented bakery, Morning Loaf. To repeat it, take [its page of requirements](scripts/films/shop/docs/prd.md) as your `docs/prd.md`.

**1. Install it** (macOS and Linux; on Windows in Git Bash):

```bash
curl -fsSL https://raw.githubusercontent.com/tantm97/ai-frontend-design-workflow/main/install.sh | sh
```

This downloads one program, checks its SHA-256, and adds the plugin to Claude Code and GitHub Copilot, whichever is installed. You need a Claude subscription (no API key) or GitHub Copilot CLI, git, Python 3, and a Chrome, Edge or Chromium; without such a browser the installer downloads a small Chrome. [Everything about installing](guide/install.md).

Rather add the plugin with Claude Code itself? One line is enough:

```bash
claude plugin install dfw --marketplace tantm97/ai-frontend-design-workflow
```

It brings the skills, agents and hooks, but not the program they call. At your first `/dfw` the agent says what is missing and asks; after your yes it downloads the program from this repository's release and checks its SHA-256. Until then the approval locks do not work; in a project that has a dfw design, Claude Code tells you so when a session starts. For `dfw` in your own terminal, use the installer above.

**2. Restart Claude Code** (or `/reload-plugins`) and open it in your project, a git repository.

**3. Say what you want:**

> /dfw Design an app where the guests of a bakery order bread for tomorrow. The requirements are in docs/prd.md.

That document stays the one source: dfw copies and changes nothing of it. Without one, describe the app, or add screenshots and brand files. The agent then walks the steps above and stops at each gate until you answer.

**4. Look at it in the Studio.** The agent gives you a link to `http://127.0.0.1:4600`. Press **C**, click on anything, write what should change, and press **Send to AI**.

![The dfw Studio: a canvas of screens, zoom, the inspector, a direct text edit, then a comment sent to the AI](media/demo.gif)

**5. Approve.** Tell the agent. It runs `dfw approve G2`, Claude Code asks you first, and you commit `design/`, `.dfw/` and the product documents. Not sure where you are? `dfw status` says so:

```
dfw: product="Morning Loaf" mode=design phase=done
design: v2 approved (locked), approved v2
gates: G1=approved DS=approved G2=approved G4=open
```

## Review in the Studio

https://github.com/user-attachments/assets/603238c6-978d-48d9-af91-15f36abf56e9

- **One canvas** has every screen, on every breakpoint and in every state. **P** shows them full-window, to click through.
- **Ideas** for a screen stand side by side, each with what is special, what it costs and for whom. Try them, then choose one.
- **The Flow page** is a map of the steps from screen to screen, and names links that lead nowhere. **Play** walks through it.
- **Sound, film and moving pictures** can be part of a screen. The canvas shows them still; they play full-window.
- **Click** on any element, also a small one inside a component, and see its component and its tokens. **Double-click** a text to change it: that is saved in the design file, and you can undo it.
- **Comments** are drafts until you press **Send to AI**. The agent gets them at once, says when it has fixed or answered them, and you decide whether that is right.

The Flow page, and a walk through the design:

https://github.com/user-attachments/assets/47941a51-6c08-40e4-a7b8-02113827ff3e

[All of the Studio](guide/studio.md): shortcuts, dragging and resizing, screenshots, comments on the running app, and [Penpot](guide/studio.md#penpot) as another place to review.

## After the approval

https://github.com/user-attachments/assets/4785b2cb-2ea8-4564-832a-50109f9677cf

The lock catches mistakes; it does not stop a determined agent: [what gets past it](guide/locks.md).

| You want to | Command |
|---|---|
| Change one screen | `dfw reopen --screens breads --reason "Guests ask when the bread is back"` opens that screen; the rest stays locked. Approve again and you have the next version |
| Change everything | `dfw reopen --reason "<why>"` |
| Give the design to whoever builds it | `dfw handoff` |
| Compare the running app with the design | `dfw studio start`, then `dfw verify --screens breads --url http://localhost:3000` |
| Let the design follow a small fix that was made in the app | `dfw reopen --screens breads --catch-up --reason "<why>"` |

`dfw verify` gives a number and three images for each breakpoint, and marks nothing: look at the images. For a page behind a sign-in give it a saved session (`--session <file>`, kept out of git); `--steps <file>` says how the app gets into the other states of a screen, so that they are compared too. It names what it did not compare, and warns when the app shows little of the drawing's text. When a page was not seen, or was still loading after 10 seconds, it keeps nothing new for that screen and ends with exit code 2; `dfw status --screens` then labels the older numbers as from an earlier run. [How a comparison works](guide/design.md#reasons-and-checks), [how versions work](guide/versions.md#approved-versions-and-git).

## What the locks protect, and what they do not

| | |
|---|---|
| **Refused** | The agent's file tools cannot write to an approved design, its lock and change log, dfw's own records, the project's Claude Code settings or git's store. No setting in `.dfw/config.json` opens an approved design; `dfw reopen` and `dfw pause` do |
| **Asked** | In Claude Code you are asked before the agent runs a command that records your decision (`dfw approve`, `dfw reopen`, `dfw pause` and others). In Copilot, and when Claude Code runs without questions, dfw refuses it and you run it in a terminal. The shell forms of the next row get past this question too |
| **Only caught early** | Shell commands. dfw refuses the usual ways to write a file, but it does not see scripts, `python -c`, `git checkout <branch>`, `git reset`, formatters and more. **This is a guard rail, not a protection against a determined agent.** Real enforcement needs the sandbox of your operating system |
| **Not protected** | OpenCode, Codex and Cursor: MCP cannot block their own writes, so the gates are advice there. App code: dfw never refuses it |

[The whole list](guide/locks.md) of what the gate reads and what gets past it.

## Before you work on it with others

- **Everybody on one project leaves 0.6 together.** 0.6 does not know the new names in `.dfw/state.json`, goes on refusing code, and can lose an approved version.
- **If the design is to live in another folder (`paths.design` or `paths.docs`), every machine needs 0.9.0 first.** An older dfw stops in its commands, but **its hook does not protect the design there: the agent can change or delete the approved design.** Once a version was approved in the new place, this stays so, also when you move the folder back. [How to move it](guide/versions.md#the-design-in-another-folder).
- **Commit after each approval.** The lock copies nothing: git holds the versions. A squash merge or an amended commit can lose one. [What git keeps](guide/versions.md#approved-versions-and-git).
- **Update** by running the install line again (updating only the plugin `dfw` through your AI tool leaves the other skills as they are), then `dfw doctor` in a terminal: it says so when your AI tool still runs another version. At its end the install removes the programs of older versions from `~/.config/dfw/bin/` and names them; restart OpenCode, Codex or Cursor afterwards when they use dfw's MCP server. If you once installed with `--source ...#v...`, the plugin stays on that version, but its commands and hooks then run the newest program and say so: `dfw install` names this near its end, with the command that leaves it for each AI tool. A project with a dfw of its own needs `--scope project` again. [How to update](guide/install.md#update-and-remove).

## The guide

| Page | What it answers |
|---|---|
| [Installing](guide/install.md) | Windows, every option, what is needed, removing dfw, another marketplace, limits |
| [How a design is made](guide/design.md) | Design system, pages, several apps, the checks, tickets, the stack, why HTML |
| [The Studio](guide/studio.md) | Every shortcut, comments, the running app, Penpot |
| [Places, versions and git](guide/versions.md) | Another folder, another repository, versions, merges, settings, `dfw status --json` |
| [What the locks protect](guide/locks.md) | What is refused, what is asked, what gets past |
| [Working on dfw itself](guide/development.md) | Build, test, release, the skills from outside |

## Commands

Useful commands (`dfw help` for all, with every flag; `-h`, `--help` or `dfw help <command>` only print help and never run the command). A command works on the project of the current folder (the nearest folder with `.dfw/state.json`); `DFW_PROJECT_DIR`, else Claude Code's `CLAUDE_PROJECT_DIR`, names another one, for `dfw init` as for every other command and hook.

| Area | Commands |
|---|---|
| Workflow | `dfw init [--mode <m>] [--canvas studio\|penpot] [--from <file>]`, `dfw status [--screens\|--app <name>]`, `dfw mode <m> --reason`, `dfw phase`, `dfw approve <gate> --note`, `dfw reopen [--screens <ids>] [--shared] [--catch-up] --reason`, `dfw decide`, `dfw decisions`, `dfw pause`, `dfw resume`, `dfw version` |
| Design system | `dfw style match\|list\|show\|apply`, `dfw system init\|inventory\|ref\|options\|choose\|audit\|list`, `dfw palette build`, `dfw type scale`, `dfw icons search\|add`, `dfw fonts check`, `dfw build`, `dfw tokens build\|extract` |
| Screens | `dfw idea add\|list\|choose\|drop\|open`, `dfw blueprint`, `dfw screen add <id> --page <p> [--after <s>]`, `dfw screen link <id> --ticket <t>`, `dfw screen mark <id> --status <s>`, `dfw layout check`, `dfw lint`, `dfw check`, `dfw shoot --page <id> --states`, `dfw verify --screens <id>\|--app <name> --url <address> [--session <file>] [--steps <file>]`, `dfw diff`, `dfw verify-snapshot`, `dfw handoff [--screens <ids>\|--app <name>]` |
| Review | `dfw studio start\|stop\|status`, `dfw comments list\|wait\|ack\|fixed\|reply`, `dfw review start --url <u>`, `dfw inspector setup` |
| Stack and setup | `dfw stack detect\|set`, `dfw lang`, `dfw config get\|set`, `dfw doctor`, `dfw setup --browser\|--a11y\|--binary`, `dfw telemetry`, `dfw mcp` |
| Install and other tools | `dfw install`, `dfw uninstall` ([options](guide/install.md#options-of-dfw-install)), `dfw migrate` (a project of 0.6), `dfw penpot export\|plugin\|import`; `dfw hook <name>` is for the plugin, not for you |

## Project files created by dfw

```
PRODUCT.md, DESIGN.md        canonical product and design docs (also read by Impeccable and Hallmark)
design/                      design.json manifest (pages, sections, screens), tokens/ (DTCG), system/ (brief.json,
                             style.json, component masters, icons, head.html), styles/, screens/, assets/,
                             approval.lock.json, tracking.json (tickets, marks and comparisons of each screen),
                             CHANGELOG.md, handoff/vN.md, handoff/screens/<id>.md
.dfw/                        state.json, config.json, decisions.jsonl, stack.json, reviews/rv_*.json (feedback
                             contract), written.json (generated files you edited), shots/ (screenshots), penpot/ (exports);
                             link.json is the only file in a code repository of its own: it leads to the design
```

**What of `.dfw/` goes into git.** `dfw init` writes `.dfw/.gitignore` with the files that belong to one machine: the local config, records and logs of running servers, screenshots, checks, built pages, the undo journal, the layout cache and lock files. Commit the rest: the state, `config.json`, the decisions, the stack, the comments and `written.json` (it tells dfw which generated files you edited, also in a clone). A project that already has a `.dfw/.gitignore` keeps its own; these are the lines of today, to add by hand (and `git rm --cached <file>` for one that git already tracks): `config.local.json`, `studio.json`, `studio.log`, `review.json`, `review.log`, `presence.json`, `shots/`, `checks/`, `layout-cache.json`, `layout-cache.lock`, `build/`, `edits/`, `reviews/.lock`, `reviews/.listening.json`, `reviews/.delivered.json`, `penpot/.lock`, `penpot/.export.lock`, `*.tmp`. `history` in `state.json` holds the last 10 events and those dfw still needs, so that branches conflict less; the whole story is in `design/CHANGELOG.md` and `dfw decisions`.

A design in [another folder](guide/versions.md#the-design-in-another-folder), code in [another repository](guide/versions.md#code-in-another-repository), and [approved versions in git](guide/versions.md#approved-versions-and-git) have their own page.

## Telemetry and privacy

dfw can send anonymous usage counts to help decide what to improve. It is off in every build until you run `dfw telemetry on`.

- **Off until you turn it on.** Until then dfw records nothing, writes nothing and sends nothing. `dfw telemetry on` prints what is sent and turns it on for your user on this machine; it needs a collector address. A binary you build yourself, and any fork, has none (`dfw telemetry status` says so); release binaries may carry one: the release workflow compiles it in from the repository's build secrets (`DFW_OTLP_ENDPOINT`, `DFW_OTLP_HEADERS`), so the address is not in the source.
- **What is sent:** a random install id, the dfw version, OS and CPU type, the host (Claude Code, Copilot...), command and hook names, a duration range, the exit code, the workflow mode and phase, approved gate ids, and check names with finding counts. Every text field is a name from a list built into the binary.
- **Never sent:** project names, paths, file names or contents, comments, design tokens, URLs, usernames, environment variables.
- **When:** after `dfw telemetry on`, each command and hook records. Events wait in `~/.config/dfw/telemetry/spool.jsonl` (at most 1 MB) and are sent at most once a minute, in the background, with a 3 second timeout.
- **See and control it:** `dfw telemetry show` prints what is waiting to be sent; `dfw telemetry off` turns it off and deletes the install id; `DO_NOT_TRACK=1` or `DFW_TELEMETRY=off` turn it off for a session, and it is always off when `CI` is set. `dfw telemetry endpoint <url>` sends to your own collector instead (it does not turn telemetry on).
- **If you used 0.6 or older:** a release build turned telemetry on by itself after a printed notice. From 0.7.0 that no longer counts: it is off, and the install id and the events still waiting are deleted unsent. If you ran `dfw telemetry on` yourself, it stays on.

The Studio and the review proxy listen on 127.0.0.1 only, and no other part of dfw calls home. The downloads it makes are the release binary, Chrome only when none is installed, axe-core, the Impeccable engine, each from a fixed host and verified before use. Two more requests go out only for what you use: the web fonts a design links (Google Fonts, kept in `~/.config/dfw/cache/fonts`; `dfw fonts check` sends a family name to the same service), and Lighthouse through `npx` when you run `dfw check --lighthouse`.

## Known limitations

The limits that belong to one subject are on its page: [install, Windows and `dfw doctor`](guide/install.md#limits), [the locks](guide/locks.md), [the Studio](guide/studio.md#what-you-can-move-and-resize), [Penpot](guide/studio.md#penpot), [settings](guide/versions.md#settings), [the comparison with the running app](guide/design.md#reasons-and-checks). The rest is about Impeccable, a tool that dfw uses:

- Impeccable is not fully offline. dfw itself runs only `impeccable detect` (no network call observed) and, once, the engine download from GitHub (sha256 pinned in this repo; dfw verifies the binary again before every run). Telemetry and the update check are off, `concept-seed` takes its ideas from files that come with dfw, and the commands for an Impeccable account (`login`, `setup`, `health`, `critiques`, `loop connect` and others) do not start. The other calls below happen only when the Impeccable skill, or a user, runs more of it. "Observed" means seen at runtime in the network audit of engine 0.1.23 (2026-11-16); "read" means taken from the skill text or the engine's strings and not exercised.
  - Observed: `impeccable.style/api/commands` from `impeccable help`; no variable turns it off. Neither dfw nor the skill text runs `help`.
  - Observed, and off under dfw: `impeccable.style/api/version` (update check in `context`) and `impeccable.style/api/chosen` (choice ping after `concept-seed`).
  - Read: `api.openai.com` from `generate-image`, with your own OpenAI key. The command first prints the whole request and sends it only when it is run again with the code printed there; the agent has to ask you before that, but this is a step for the agent, not a lock. It does not start on Windows.
  - Read: `fonts.googleapis.com` from the pages the engine builds for its own screenshots (`comp-*`, `component-review`).
  - Read: `api.impeccable.style` from `logout`, for somebody who signed in before; the skill bundle from `impeccable.style` on `impeccable install`/`update`.
  - Local only: `live` commands and the overlay step of `critique` open a server on `localhost`; `detect <url>` (`dfw check --url`) loads your own dev server.
- The Impeccable engine is a closed binary that runs with your user's rights, not in a sandbox. dfw runs it only from `~/.impeccable/bin/<version>/` and only when its sha256 matches `engine-checksums.txt`. To run an engine you built yourself (`IMPECCABLE_BIN`, `~/.impeccable/bin/impeccable`, or `impeccable` on `PATH`), opt in for your user: `dfw config set impeccable.allowUnverifiedEngine true --global`. A project config cannot grant this.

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

The copies of `impeccable`, `hallmark` and `ui-ux-pro-max` are adapted, so that they follow the rules of dfw instead of their own where the two differ:

- `impeccable`: `init`, `teach`, `document`, `extract` and `craft` are not available, and `shape` ends with a brief. dfw writes the product and design documents and the tokens, and new screens go through `/dfw`.
- `hallmark`: it locks no design system and writes no `design.md`.
- `ui-ux-pro-max`: it does not pick a stack by itself and saves no design system of its own.

Every change is listed: [impeccable](plugins/impeccable/MODIFICATIONS.md), [hallmark](plugins/hallmark/MODIFICATIONS.md), [ui-ux-pro-max](plugins/ui-ux-pro-max/MODIFICATIONS.md). To use one of them without dfw, install the original.

Also used, pinned and unmodified:

| Item | Source | Use |
|---|---|---|
| Knowledge | [vercel-labs/web-interface-guidelines](https://github.com/vercel-labs/web-interface-guidelines) (MIT) | `references/web-interface-guidelines.md` (interactions), `-visual.md` (concepts and review) and `-performance.md` (verify), split by phase |
| Tool | [axe-core](https://github.com/dequelabs/axe-core) 4.14.0 (MPL-2.0) | Downloaded once by `dfw setup --a11y` with its npm integrity hash checked; injected into rendered screens by `dfw check` |
| Code | [pixelmatch](https://github.com/mapbox/pixelmatch) 8.0.0 (ISC) | Ported into the binary for `dfw diff` (`native/src/browser/pixeldiff.rs`); its licence is in `core/assets/vendor/LICENSE-pixelmatch` |
| Data | [Lucide](https://github.com/lucide-icons/lucide) icons (ISC) | The icon set of `dfw icons`, embedded in the binary (`core/assets/icons/`) |
| Tool, optional | [Lighthouse](https://github.com/GoogleChrome/lighthouse) 13.6.0 (Apache-2.0) | `dfw check --url <u> --lighthouse` at G4 only, through npx, error reporting off |

Vendored plugins are built from pinned commits (`registry/skills.lock.json`) with declarative overlays (`overlays/`); upstream files are never edited by hand. Each plugin an overlay changed lists every changed file and the reason in `plugins/<plugin>/MODIFICATIONS.md`, and each changed Markdown file ends with a comment line that points at it. Only the skills the dfw workflow names are shipped. See `THIRD_PARTY_NOTICES.md`.

## Repository layout

```
core/                     agent-agnostic workflow core (files the binary embeds, and the plugin launcher)
  bin/dfw, bin/dfw.cmd    plugin launchers: run the installed native binary
  studio/                 local Design Studio browser code (plain HTML/CSS/JS; overlay/ and live/ are bundled by esbuild) and the Penpot plugin
  schemas/                JSON Schemas: state, status output, config, design manifest, feedback contract, approval lock, tracking, verify steps
  templates/              PRODUCT.md, DESIGN.md, design/ workspace, handoff, screen skeleton
  kits/base/              starter kit: 24 read-only reference components + presets (crisp, soft, industrial)
  kits/styles/            12 generated style guides (OKLCH palettes, rationale, personality axes)
  assets/icons/           Lucide icon bundle (ISC, pinned tag)
  workflow/               SKILL.md, agents, phase guides, precedence + conflict policies, stack guides (host placeholders rendered at build)
  manifest.json           name, version, dependencies: source of every host's plugin manifest
native/                   the dfw binary (Rust): CLI, hooks, gates, design tools, Studio server, review proxy, MCP
                          server, browser driver, Penpot bridge (module map: guide/development.md)
adapters/core-copy.json   core files of plugins/dfw: shared ones once at its root, host text per host
adapters/claude-code/     Claude Code packaging: hooks + assemble.json -> plugins/dfw/hosts/claude + .claude-plugin/plugin.json
adapters/copilot/         GitHub Copilot packaging: hooks + assemble.json -> plugins/dfw/hosts/copilot + plugin.json
plugins/                  GENERATED marketplace plugins (dfw, one folder for both hosts, and the vendored skills); do not edit by hand
.claude-plugin/, .github/plugin/  GENERATED marketplaces for Claude Code and GitHub Copilot
registry/                 vendored skill registry, lock (pinned commits), xref and size limits, conflict-lint rules and their baseline
overlays/                 declarative adaptations applied to vendored skills at build time
scripts/                  build, validate, the checks (check.mjs), the npx installer, the demo GIF (demo-gif.mjs), the films (films/), skill update management, presets, style guides, icon vendoring, CI helper
tests/                    golden tests of the binary (tests/golden), unit tests of the scripts and browser code,
                          a browser end-to-end test of the studio, the user-flow smoke test (tests/smoke, with
                          its fakes in tests/support), the check benchmark, fixtures
guide/                    the pages this README links
media/                    the pictures of this README
```

Other AI coding agents can be supported by adding an adapter under `adapters/` (see `adapters/README.md`); `core/` stays shared.

## Development

```bash
npm ci && npm run check   # every check of a change, in CI's order
cd native && cargo build  # the debug binary, native/target/debug/dfw
```

It needs Rust and Node.js 22+. [Working on dfw itself](guide/development.md) has every command, how the skills from outside are kept up to date, and how a release is made. The films and the GIF are made with `scripts/films/` and `scripts/demo-gif.mjs`, from an invented bakery.
