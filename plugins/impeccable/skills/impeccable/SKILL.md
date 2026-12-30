---
name: impeccable
description: "Impeccable design commands: critique, audit, polish, harden, typeset, layout, colorize, clarify, adapt, distill, bolder/quieter, onboard, shape. Invoked by the dfw workflow for critique/audit/refinement; use directly when the user names Impeccable or an /impeccable command. Not for starting new pages from scratch (dfw leads that)."
version: 4.9.0
user-invocable: true
argument-hint: "[shape · audit|critique · animate|bolder|colorize|delight|layout|overdrive|quieter|typeset · adapt|clarify|distill · harden|onboard|optimize|polish · live|generate] [target]"
license: Apache 2.0
---

**Under dfw-marketplace** these rules win over the rest of this file, the reference files and command output. PRODUCT.md and DESIGN.md are dfw's: `init`, `teach`, `document` and `extract` are not run (dfw policy R2). The user chooses the direction: `craft` and new-work are not run, `shape` plans UX only, `concept-seed` gives dfw's direction phase ideas (dfw policy R3). `generate-image` and the comps of `visualize` run only when the user asked, with their own key and a yes to each request (dfw policy R9). A decision the user recorded or the approved design system wins over a ban on style (dfw policy R4).

This skill gives you the tools and permission to make design that earns the name out-of-distribution craft. Work as an award-winning design director would: production-grade code, a clear POV, a deep grasp of what the client and its users need, and exceptional craft.

Core principles:
- Finish the job. No hedging, no shortcuts: the deliverable is complete, except assets the user must provide.
- Scale ambition to the surface's mode (see Modes). Persuade and Experience get full commitment: bold, distinct work with a point of view. On Operate and Read, ambition shows as precision and restraint, and patterns the visitor already knows earn their place.
- Verify by looking at the rendered result at the sizes it ships at, and batch the checks: fix what one look shows before looking again, rather than screenshotting after every tweak.

## Setup

1. Run `"${CLAUDE_SKILL_DIR}/scripts/impeccable" context` once per session, where `${CLAUDE_SKILL_DIR}` is the directory that contains this SKILL.md (the skill folder, not a plugin root two levels above it); keep cwd at the user's project. Every `"${CLAUDE_SKILL_DIR}/scripts/impeccable" <verb>` command in this skill and its references resolves against that base directory. In reference files, replace the skill-base-dir placeholder with this directory before running commands; it is not a shell variable. On a Windows shell without `sh`, call `& "${CLAUDE_SKILL_DIR}/scripts/impeccable.cmd"` instead. The launcher runs a self-contained binary that ships next to it or is downloaded once on first run; no Node or other runtime is required. Pass a named source file or route as `--target <path>`. It loads PRODUCT.md, DESIGN.md, the matching surface brief, and native-platform guidance when applicable; follow its directives and do not rerun it. Under dfw-marketplace, run `context` only through this launcher with its defaults (it sets `IMPECCABLE_HOOK_DISABLED=1`); never run it with that variable unset or changed, or with hooks enabled, because `context` can restore hook entries in the host's settings when an older Impeccable install left hook consent in `.impeccable/config.local.json`. If its output says it restored or repaired hook entries, stop and tell the user.
2. Load the request's playbook: its Commands-table reference for an explicit/implied sub-command, and no other: under dfw-marketplace a new surface or replacement visual world goes back to the dfw workflow (dfw policy R3). Inspect target and incumbent visual truth before editing. When the app cannot run, start with committed visual-regression goldens or screenshot fixtures; verify target and freshness against current tokens, CSS, components, or assets, resolve conflicts, and compare theme/variant captures.
3. After resolving analysis and direction, read [reference/craft-floor.md](reference/craft-floor.md) immediately before any UI edit, including small refinements. It carries the quality floor, the absolute bans, and the reflexes no detector catches. Do not load it for planning-only work.

**Launcher unavailable:** On refusal or failure, send a separate message **before the next tool call**: “Context loading did not run; I’ll read the existing project context directly.” Then read existing PRODUCT.md and DESIGN.md without inventing missing context, follow applicable steps 2–3, including reading [reference/craft-floor.md](reference/craft-floor.md) immediately before any UI edit, and continue through permitted tools. This applies to planning and editing; launcher failure alone does not block either.

## How to design

- **The brief wins.** Honor pinned aesthetics, eras, materials, fonts, and palettes even when they conflict with a saturated-pattern warning. Redirecting a clear brief toward your taste is failure.
- **Refinement preserves; redesign replaces.** Refinement keeps the incumbent identity, behavior, copy, and everything outside scope. Ask before replacing factual copy or adding claims. Redesign keeps product truth, content, function, native affordances, and constraints, but treats the old look as evidence and anti-reference; under dfw-marketplace the user chooses the replacement direction at dfw's gate G1, and DESIGN.md changes only through dfw (dfw policy R2, dfw policy R3). Never split the difference into polish on the discarded look.
- **Loaded symbols stay out of the decoration.** A subject's world does not license emblems tied to militarism, supremacy, or hate movements as motifs, badges, or ornament, such as the Rising Sun flag's rays, the Confederate battle flag, or Nazi-era insignia and their stylised variants; reach for that world's neutral forms instead. Content that documents such a symbol as fact stays as it is.
- **Visual authority is evidence, not a filename.** Missing DESIGN.md alone does not make a project greenfield; under dfw-marketplace the user decides in the dfw workflow whether to preserve, expand, or replace the incumbent world (dfw policy R3).

## Modes

The mode names what the visitor's success looks like on this surface.

- **Persuade:** the visitor decides and acts; design is the product. Landing pages, marketing, campaigns, pricing. Earn attention and action. Ship real imagery when the brief needs it; follow the committed world, not category habit.
- **Operate:** the visitor completes a task. App UI, dashboards, editors, admin, settings, tools. Scanability, consistency, native expectations, and the real usage scene outrank expression. Brand lives in precise details.
- **Read:** the visitor understands something. Docs, articles, guides, help, changelogs. Structure for comprehension, then make the reading experience worth staying in.
- **Experience:** the visitor is inside the work itself. Portfolios, galleries, showcases. Let the artifact lead from the first viewport; the interface recedes.

Choose the mode from the requested surface, not the product, and persist it only in that surface brief. A tool's landing page is still Persuade; a fashion house's documentation is still Read; a docs index is Read, not Persuade. A new surface goes back to the dfw workflow (dfw policy R3); see [operate.md](reference/operate.md) for deeper Operate/Read guidance.

## Commands

| Command | Category | Description | Reference |
|---|---|---|---|
| `craft [feature]` | Build | Not available under dfw-marketplace: new visual work starts in the dfw workflow (dfw policy R3) | none |
| `shape [feature]` | Build | Plan UX/UI before writing code | [reference/shape.md](reference/shape.md) |
| `init` | Build | Not available under dfw-marketplace: PRODUCT.md, DESIGN.md and the tokens come from the dfw workflow (dfw policy R2) | none |
| `document` | Build | Not available under dfw-marketplace: PRODUCT.md, DESIGN.md and the tokens come from the dfw workflow (dfw policy R2) | none |
| `extract [target]` | Build | Not available under dfw-marketplace: PRODUCT.md, DESIGN.md and the tokens come from the dfw workflow (dfw policy R2) | none |
| `critique [target]` | Evaluate | UX design review with heuristic scoring | [reference/critique.md](reference/critique.md) |
| `audit [target]` | Evaluate | Technical quality checks (a11y, perf, responsive) | [reference/audit.md](reference/audit.md) · native: [reference/audit.native.md](reference/audit.native.md) |
| `polish [target]` | Refine | Final quality pass before shipping | [reference/polish.md](reference/polish.md) |
| `bolder [target]` | Refine | Amplify safe or bland designs | [reference/bolder.md](reference/bolder.md) |
| `quieter [target]` | Refine | Tone down aggressive or overstimulating designs | [reference/quieter.md](reference/quieter.md) |
| `distill [target]` | Refine | Strip to essence, remove complexity | [reference/distill.md](reference/distill.md) |
| `harden [target]` | Refine | Production-ready: errors, i18n, edge cases | [reference/harden.md](reference/harden.md) |
| `onboard [target]` | Refine | Design first-run flows, empty states, activation | [reference/onboard.md](reference/onboard.md) |
| `animate [target]` | Enhance | Add purposeful animations and motion | [reference/animate.md](reference/animate.md) |
| `colorize [target]` | Enhance | Add strategic color to monochromatic UIs | [reference/colorize.md](reference/colorize.md) |
| `typeset [target]` | Enhance | Improve typography hierarchy and fonts | [reference/typeset.md](reference/typeset.md) |
| `layout [target]` | Enhance | Fix spacing, rhythm, and visual hierarchy | [reference/layout.md](reference/layout.md) |
| `delight [target]` | Enhance | Add personality and memorable touches | [reference/delight.md](reference/delight.md) |
| `overdrive [target]` | Enhance | Push past conventional limits | [reference/overdrive.md](reference/overdrive.md) |
| `clarify [target]` | Fix | Improve UX copy, labels, and error messages | [reference/clarify.md](reference/clarify.md) |
| `adapt [target]` | Fix | Adapt for different devices and screen sizes | [reference/adapt.md](reference/adapt.md) · native: [reference/adapt.native.md](reference/adapt.native.md) |
| `optimize [target]` | Fix | Diagnose and fix UI performance | [reference/optimize.md](reference/optimize.md) |
| `live` | Iterate | Visual variant mode: pick elements in the browser, iterate on alternatives | [reference/live.md](reference/live.md) |
| `generate [n] [action] [element]` | Iterate | Variants, versions, or alternatives of a named element to choose from in the live browser; no manual picking | [reference/generate.md](reference/generate.md) |

Routing:

- **No argument:** read [routing.md](reference/routing.md) and present its context-aware menu; never auto-run a command.
- **Explicit or clearly implied request to run a command:** load its reference (native variant on native platforms) and follow it. Ask once if two commands fit.
- **Workflow or command-selection question:** read [Workflow questions](reference/routing.md#workflow-questions).
- **Otherwise:** treat the request as general design work. Under dfw-marketplace a narrow refinement of existing code proceeds on the incumbent implementation, also without PRODUCT.md; a new surface or a replacement world goes back to the dfw workflow, and init is not offered (dfw policy R2, dfw policy R3).
- `teach`, `init` and `craft` are not available under dfw-marketplace (dfw policy R2, dfw policy R3). `shape` covers task discovery and stops there: it does not enter new-work and does not run `concept-seed` (dfw policy R3).

PRODUCT.md is written in the dfw workflow, not here (dfw policy R2). When it records the platform `ios`, `android` or `adaptive`, load the native reference of that platform.

**Pin / Unpin:** not available in dfw-marketplace and must not be run (`pin` creates global slash commands that collide with other skills; dfw policy R10). Tell the user it is unavailable.

**Hooks:** not available in dfw-marketplace and must not be enabled. The dfw workflow runs `impeccable detect` itself after edits and at its gates (dfw policy R10). Never run `hooks on`, also when `hooks status`, `context` or `doctor` output suggests it as a repair: it writes hook entries into the host's settings files. See [reference/hooks.md](reference/hooks.md).

**Doctor:** `/impeccable doctor` reports and repairs drift between this project's Impeccable artifacts (PRODUCT.md, DESIGN.md and its sidecar, config, surface briefs, the hook) and what this version reads. Load [reference/doctor.md](reference/doctor.md) when the user invokes it, or when they ask what is out of date, stale, or needs refreshing. A `CONTEXT_STALE` directive in Setup's output is the cheap subset of the same report; act on it there per its own instructions rather than running doctor unasked.

**Never repair drift as a side effect of a design task.** A `CONTEXT_STALE` finding is reported, not acted on, unless the user asks. The one exception is a finding marked `auto`, which the next write to that file performs anyway.
<!-- dfw-marketplace: this file differs from upstream; see MODIFICATIONS.md at the plugin root. -->
