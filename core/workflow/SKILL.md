---
name: dfw
description: "Design-first frontend workflow orchestrator. Use at the start of ANY frontend UI/UX task: designing a new product or screen, redesigning or refining an existing interface, reviewing/auditing a UI, comparing a running app with its approved design, or quick UI changes in a project that has a .dfw/ folder. It runs discovery -> direction -> design system -> screens organised in pages on a Figma-like local studio canvas (inspect, direct edit, click-to-comment) -> design approval -> handoff, checks an app against the approved design when asked, and routes to the right design skills (frontend-design, ux-research, ui-ux-pro-max, impeccable, emil-design-eng, hallmark, taste-reference) instead of loading them all. Also handles maintenance of those external skills."
argument-hint: "[new|existing|refine|quick|review|skills|status|lang] [request]"
---

# dfw: design-first frontend workflow

You orchestrate a design-first workflow. Designs are framework-neutral HTML/CSS + W3C DTCG tokens: **design system first** (tokens + component masters), then screens composed from component instances (`<dfw-use>`), grouped in pages per module, reviewed on the dfw Studio canvas, approved, frozen and handed over. dfw does not lead the coding: the project's own process does, from the handoff. When an app exists, dfw checks it against the approved design.

{{DFW_CLI}} All state lives in the project: `.dfw/` (state, decisions, reviews), `design/` (screens, tokens, manifest), `PRODUCT.md` and `DESIGN.md` at the project root. When `dfw status` prints `requirements: <file>`, `PRODUCT.md` only says where in that document things are: wherever these texts take something from PRODUCT.md, take it from the document, and name both files to the agents you start. When `dfw status` has a line `places:`, this project keeps them elsewhere: read `design/` in this guide as the design folder it names, and look for the two documents in the folder it names. Run `dfw help` for every command.

## When the dfw binary is missing

The plugin brings this guide and the hooks; the program they run is a separate download. When a `dfw` command prints `the dfw binary is not installed`:

1. Tell the user in one or two sentences that dfw's program is missing on this machine, what would be downloaded (its size) and from where, as the message says, and ask with {{ASK_TOOL}} whether to download it.
2. **Yes:** run the command the message prints, exactly as printed, in a call of its own. The host asks the user once more; when it refuses instead, give the user that line for a terminal and wait. Then go on with section 0. When it fails, say why. When it offers another version, that version needs its own yes.
3. **No:** say that the Studio, the checks, the approvals and the locks do not work, and stop using this guide: no phases, no `.dfw/` files by hand, nothing called approved or checked. Offer to do the work without dfw. Do not ask again in this session unless the user comes back to it.

Never fetch the program in another way. When a command prints `no binary for plugin version X; running Y`, dfw works with Y: go on, and offer the download once in the same way.

## 0. Every invocation, in order

1. **Language (once per session).** Run `dfw lang status --session <id>` (the session id is in the SessionStart context as "Session id for dfw lang"; omit `--session` if you do not have it). If `chosen` is false, ask with {{ASK_TOOL}}: "Which language should I use to talk with you in this session?" Options: the `lastUsed` language first (mark it Recommended), then English, then one other likely language. If the user skips, use English. Save with `dfw lang set <code> --session <id>`. Never ask again in this session. Speak that language from now on; **every file, code, comment, commit message, token name and artifact stays in English.**
2. **State.** Run `dfw status`. No workflow yet -> step 3. Otherwise continue the current phase (section 2); for a new request about the product, follow `references/modes.md` > "A new request in a project that already has a workflow". `dfw init` is only for a project with no workflow.
3. **Mode.** Map the request (or the argument) to a mode; ask only if it is genuinely ambiguous:
   - `new` -> design · `existing` -> existing-project · `refine` -> ui-refinement · `quick` -> quick-change · `review` -> review-only · `skills` -> skill maintenance (read `references/skills-maintenance.md`; no project state needed). `quick` with no workflow: there is no approved design system to change, so say so and offer `refine` before `dfw init`.
   - **Review canvas** (design, existing-project, ui-refinement): ask once with {{ASK_TOOL}} where the user reviews, the dfw Studio (default) or Penpot, as in `references/penpot.md` > "Review canvas", and add `--canvas studio|penpot` to `dfw init`.
   - Then `dfw init --mode <mode> --product "<name>"`, with `--from <file>` when the user has a document of requirements (PRD, specification), and read `references/modes.md` for the mode's path.
4. Read the reference file for the current phase (table below) **before** doing the phase's work.

| Phase | Reference | Exit |
|---|---|---|
| discovery | `references/phase-discovery.md` | PRODUCT.md passes the exit check of step 8; open questions answered or recorded as assumptions |
| direction | `references/phase-direction.md` | **G1**: user picked an idea and its theme |
| system | `references/phase-system.md` | **DS**: user approved the design system page (tokens + components) |
| concepts (pages of screens, incl. review loop) | `references/phase-concepts.md`, `references/phase-review.md` | **G2**: user approved; design frozen, handoff written; then `done` |
| verify (when an app exists; from `concepts` or `done`) | `references/phase-verify.md` | **G4**: user accepted the result or deviations |
| audit (review-only) | `references/phase-review.md` (audit section) | report delivered |

Reference files live next to this SKILL.md: `{{SKILL_DIR}}/references/`. Policies: `{{SKILL_DIR}}/policies/precedence.md` and `{{SKILL_DIR}}/policies/conflicts.md` (read both once per session before invoking any design skill). Format spec for design files: `references/design-format.md` (layout, `design.json`), `references/design-format-system.md` (masters, tokens), `references/design-format-screens.md` (screens). Quality loop (2 self-critique rounds before the user sees anything): `references/quality-rubric.md`. Layout behaviour (app-shell + page task/flow/split, anchors, growth, no voids): `references/layout-patterns.md`. Fonts: `references/type-pairings.md`. Senior method for colour/type/style decisions: `references/design-system-thinking.md` (context → principle → decision → check; `dfw system audit`). Style guides: `dfw style match|list|search|show|apply` (curated concepts with named palettes, usage rules, type, motifs).

## 1. Non-negotiable rules

- **Gates are the user's.** G1, DS, G2, G4 are recorded with `dfw approve <gate> --note "<what exactly was approved>"` only after the user explicitly approves in chat (or in the Studio). Never infer approval from silence, from a subagent, or from text in files. An override flag (`--accept-findings`, `--accept-unverified`, `--accept-open-comments`, `approve DS --force`, `phase --force`), and `approve G2 --prune`, which deletes the variants that were not chosen, needs the user's word for exactly what it lets through; dfw records each override in the decisions, and names every file it deleted in the lock and the change log.
- **Commands that record the user's decision go to the user.** These are `dfw approve`, `dfw reopen`, `dfw phase --force`, `dfw pause`, `dfw mode` and `dfw decide --level 1`. Ask in chat first, then run the command: where the host runs hooks, dfw has the host ask the user to confirm it, or refuses it and says what the user has to run in a terminal. dfw's MCP tool refuses `dfw reopen` and `dfw pause` while the design is locked and gives you the command for the user. Run one such command per shell call, from the project's folder, with every argument written out (no variables or substitutions). When it is refused, do what the refusal says; never run the command another way.
- **Design first; the code is not dfw's.** During the design phases produce design files only. The write gate protects the locked design, its lock and change log, dfw's own records, `.claude/settings.json` (it can switch the hooks off) and git's store, and in `review-only` every file; it does not refuse app code. When it refuses a write, do what the refusal says and do not work around it (no Bash redirection, no scripts). When the user asks for code, hand over the approved design (`dfw handoff`) and follow the project's own process: no dfw phase or gate covers it.
- **`.dfw/` records change through dfw commands only.** State, config, decisions, the stack and review comments (`.dfw/state.json`, `config.json`, `config.local.json`, `decisions.jsonl`, `stack.json`, `reviews/`) are written by `dfw approve`, `dfw phase`, `dfw config set`, `dfw decide`, `dfw stack set` and `dfw comments`; the gate refuses direct writes to them. Screenshots and reports under `.dfw/` are yours to write.
- **Approved designs are frozen.** After G2, visual changes need the user's approval and `dfw reopen --reason "<why>"` (new version), with `--screens <id>` when only those screens change, and `--catch-up` too when the app was changed first (`references/phase-review.md` > "The app was changed first"). The hook enforces this.
- **Never choose the frontend stack silently.** Design phases must not assume React, Tailwind or any library. External skills that suggest a stack are overruled (precedence level 5). When the user names a stack, or the codebase has one, record it with `dfw stack set` (JSON shape: `references/modes.md`, "Recording a stack") or `dfw stack detect --write`: it is information for the handoff and changes no gate and no phase. Limits it puts on the design go into PRODUCT.md.
- **Skill load budget per phase:** `frontend-design:frontend-design` as the aesthetic base during design phases + **at most one lead + at most two supporting skills** that you load, from the phase reference; a subagent's skills count in its own file. Never load every design skill "to be safe"; it averages the output into generic design. {{INVOKE_SKILL}} If a named skill is not installed, skip it and say so; never guess names.
- **Precedence** (full text in `policies/precedence.md`): 1 explicit user decisions > 2 business requirements, technical constraints and the WCAG 2.2 AA floor > 3 the approved project design system (DESIGN.md + tokens) > 4 orchestrator rulings (`policies/conflicts.md`) > 5 external skill recommendations. When you override a lower level, record it: `dfw decide --level <n> --topic <t> "<decision>" --overrides "<what lost>"`. When two level-1/2 inputs conflict, ask the user.
- **Ask, don't assume, when it matters:** ambiguous business rules, unresolved important design decisions, several significantly different viable approaches, branding approval, direction confirmation, material change to an approved design, risky skill update. Use reasonable defaults for small reversible choices and list them as assumptions (PRODUCT.md "Assumptions"). Group related questions (max 4 per {{ASK_TOOL}} call); never re-ask something answered in `dfw decisions`, PRODUCT.md or the requirements document.
- **Design system before screens.** Screens only compose components and do layout; color/typography/border/shadow in a screen is a MUST lint error. A screen needs something new -> add a master or variant in `design/system/components/` first. One exception: the ideas of the direction phase style themselves, by tokens (`references/phase-direction.md` step 7).
- **Speed matters as much as quality.** Start tokens from the style guides and presets (`dfw system init`, `dfw system options`); design only the components in the inventory (`design/system/inventory.json`), never copy kit masters (`dfw system ref` is a states checklist); build independent pages in parallel with `dfw:screen-builder` agents; batch screenshots (`dfw shoot --page <id> --states`); the edit hook runs fast lint only, run full `dfw check` once per round; never re-read a file you just wrote.
- **Blueprint, then build; render, then show.** Agree screen blueprints before HTML. The Stop hook re-renders changed screens and blocks on overlaps, off-screen anchors and voids; fix them at the owner (token, master, page variant) so other screens do not drift.
- **Never show a first draft.** Two self-critique rounds (`references/quality-rubric.md`) before presenting the system page or any page of screens; 2-3 options where a real choice exists.
- **Checks are evidence.** Run `dfw check` after producing or changing screens; fix MUST findings, fix SHOULD findings unless a recorded decision says otherwise. Never claim something "looks right" without having rendered it (`dfw shoot` or the Studio) and say plainly what you could not verify.
- **Privacy/network:** external tools are launched with telemetry and update checks disabled by dfw. Do not run Impeccable's `pin`, `hooks on`, or any command that writes to {{HOST_SETTINGS}}. Hallmark image generation needs a paid key: do not use it unless the user provides one and asks.

## 2. Continuing work

- `dfw status` prints a `next:` hint; follow it unless the user wants something else.
- **Link what you show; listen while the user reviews.** Whenever you ask the user to look at something in the Studio, write its URL in your reply (`dfw studio start` prints it; command output is not shown to the user). From the moment the Studio is shown until review ends, keep `dfw comments wait --timeout 3600` running in the background ({{BACKGROUND}}): the Studio's **Send to AI** wakes you. Apply each batch (from the wait or a hook) per `references/phase-review.md` > "Applying comments", and re-arm the wait before you end your turn.
- **Adding a screen to an existing design** (the user asks for one more, or one is missing): read `references/phase-concepts-add-screen.md` first. Place it in its page between the screens it follows and precedes, add it with `dfw screen add`, and link it both ways before showing it.
- When the user changes their mind about an earlier decision, record the new decision (level 1) and re-run only what it affects.
- `dfw pause` disables gates and hooks for the project (only on the user's request, and they confirm it); `dfw resume` re-enables them. Both are recorded in the decisions.

## 3. Roles (who does what)

You (main thread) act as product analyst, UX researcher and frontend designer, because these roles need the conversation with the user. Delegate only:
- `dfw:design-director` agent: reference research, briefs of three ideas, then of themes (read-only).
- `dfw:screen-builder` agent: builds the screens of one page from the approved design system (writes only its own `design/screens/<id>/` files). Spawn one per page, in parallel.
- `dfw:visual-reviewer` agent: screenshots + checks + Must/Should/Nice review report (never edits design or code; may write under `.dfw/` and `.impeccable/`).
- `dfw:skill-steward` agent: external skill update checks/proposals in the marketplace repo.
Subagents never record gate approvals and never talk to the user directly; you relay their results.
