# How a design is made

[Back to the README](../README.md). This page says how dfw gets from a requirement to screens you can approve, and what it checks on the way.

## Start

Open Claude Code or GitHub Copilot CLI in a project and ask, for example:

> /dfw Design a professional inventory management application based on these requirements, screenshots and brand assets.

When the requirements are already in a document, name it (`dfw init --from docs/prd.md`): it stays the one source, dfw copies and changes nothing of it, and you are asked only for what it does not say. When the document moves, tell dfw with `dfw config set requirements.file <path>`; `null` instead of the path takes it away again.

dfw asks your communication language once per session (artifacts stay in English), detects whether the project is new or existing, and walks the phases. Modes: `new`, `existing`, `refine`, `quick`, `review`, `skills`.

## Design system, pages and screens

- **Design system first, like Figma.** Tokens (W3C DTCG) and component masters with every variant and state come first; screens are composed from component instances (`<dfw-use>`), so changing a master updates every screen. Each product gets only the components it needs: `dfw system init` starts with an empty inventory, and a read-only starter kit (24 reference components with their states and accessibility checklist, `dfw system ref`; 3 neutral presets) is a checklist, never copied. 12 curated style guides (concept, named palette with usage rules, display type, motifs) and a curated icon set (Lucide) make the first version fast.
- **Pages and a canvas.** Screens are grouped in pages per module. The local **Design Studio** shows the Design System page and every page as an infinite canvas of frames (screen × variant × breakpoint × state/theme): pan/zoom, layers, an inspector that shows which tokens and component an element uses, direct edits written back to the source (with undo), a full-window **Present** mode and an **Interact** tool for clickable prototypes, and click-to-comment review. Pages are laid out like a pencil.dev file: a section per module with rows per breakpoint, variants, states and annotation notes. `dfw screen add` puts a new screen next to its siblings in a page and says which screens should link to it.
- **Which screens the app has.** `dfw screen link checkout --ticket SHOP-41` and `dfw screen mark checkout --status implemented` keep the tickets and the state of each screen in `design/tracking.json`, beside the locked design. `dfw status --screens` lists them (`--app admin`: those of one app) and says which were built from a design that has changed since: its page, the components it uses, the tokens, its entry in `design.json`. `dfw approve G4` names the screens that are not `verified`, and refuses only when the design on disk is not the approved one.
- **Several apps, one design system.** A page in `design/design.json` can name its app (`"app": "admin"`). `dfw status`, `dfw handoff` and `dfw verify` take `--app admin` for the screens on those pages. Tokens, components, breakpoints and approvals stay common to all apps.
- `dfw system init --style <id>` and `dfw system init --preset <name>` stop (exit 1, nothing written) when `design/tokens/tokens.json` already holds a design system; `--force` replaces the tokens (and the style's fonts and motif master). `dfw system init` without either keeps the tokens and only adds what is missing.

## Reasons and checks

- **Senior design reasoning, not taste by accident.** A design brief (use context + 7 personality axes) ranks 12 curated style guides (`dfw style match`). Palettes are generated as perceptual OKLCH ramps with roles picked by contrast targets (`dfw palette build`), type follows a modular scale (`dfw type scale`), and `dfw system audit` reviews the system like a senior designer: contrast, accent vs error/success hues, neutral temperature, hue budget, type rhythm, usage rules per colour, and a written rationale for every decision (required at the DS gate).
- **Quality loop.** Two self-critique rounds against a rubric before you see anything, 2-3 options where a real choice exists, and automated checks on the composed HTML:
  - dfw lint, with AI-default tells, interface guidelines and missing states;
  - a rendered layout check (overlaps, parts sticking out of their component, clipped text, voids), including 320px with text at 125%;
  - axe-core for rendered accessibility;
  - Impeccable and Hallmark sloplint, each finding at the screen, stylesheet or master line it comes from, once;
  - `dfw verify --screens checkout --url http://localhost:3000` compares single screens of the running app with the approved design at every breakpoint: how much differs, and three images each. It keeps the last comparison in `design/tracking.json` (never the host or the query) and marks nothing; somebody looks at the images first. It waits until the page is quiet, 10 seconds at most; when a request is still open then, it keeps nothing for that screen and ends with exit code 2. It does not sign in, and it names the states and themes it did not compare.
  - `dfw diff` for a pixel diff of any two images or folders (pixelmatch: % changed plus a diff image).

  A check that could not run is reported as NOT VERIFIED, never as passing. `npm run bench` measures the checks on seeded defects.

## Stack, skills and cost

- **No silent stack choices.** The design phase never assumes React/Tailwind/etc.; the stack is yours to name. dfw only records it (`dfw stack set <name>`, `dfw stack detect --write`) so the handoff can point at a guide for it. There are guides for React, Vue, Svelte, Angular, Flutter and plain HTML.
- **One orchestrator, curated skills.** dfw routes to at most one lead + at most two supporting skills per phase, with written precedence rules and conflict rulings.
- **Your AI coding agent is the only paid service.** Everything else is open source and local. Telemetry and update checks of bundled tools are off; dfw's own usage counts are described under [Telemetry and privacy](../README.md#telemetry-and-privacy).

## Why plain HTML/CSS as the design format

Designs are framework-neutral HTML/CSS composed from design-system components, not a proprietary canvas format. Any stack can implement them (dfw does not choose it), the browser renders them directly (Studio, screenshots, Impeccable and sloplint all read HTML), they diff cleanly in git, and HTML/CSS is what language models write best. The Studio adds the Figma/pencil.dev experience on top: pages, canvas, layers, inspector, direct edits and comments.
