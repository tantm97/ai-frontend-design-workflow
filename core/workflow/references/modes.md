# Modes

| Mode | Init | Path | Notes |
|---|---|---|---|
| new-product | `dfw init --mode new-product` | discovery -> direction (G1) -> system (DS) -> concepts/review (G2) -> stack (G3) -> implement -> verify (G4) | Full workflow. Stack may be pulled forward if it constrains the design (e.g. mandated component library): `references/phase-stack.md` > "Doing the stack phase early". |
| existing-project | `dfw init --mode existing-project` | discovery (inspect codebase + `dfw stack detect --write`) -> direction (G1; may be "keep current identity") -> system (DS: extract the existing look into tokens + component masters) -> concepts/review (G2) -> stack (G3 = confirm existing stack) -> implement -> verify (G4) | Prefer the existing stack, components and conventions. Extract the current look into DESIGN.md + tokens before proposing changes. |
| design-only | `dfw init --mode design-only` | discovery -> direction (G1) -> system (DS) -> concepts/review (G2) -> done | No stack, no implementation. Produce the handoff (`dfw handoff`) so it can be implemented later; its component and token mapping stays TODO for whoever implements it. |
| implement-approved | an approved design already exists in this project (`design/approved/vN`); `dfw mode implement-approved --reason "<why>"` | stack (G3) -> implement -> verify (G4) | If the design came from elsewhere (images, Figma export, another repo), first import it as screens in `design/` (existing-project or design-only mode) and get G2. |
| ui-refinement | `dfw init --mode ui-refinement` | discovery-lite inside the concepts phase, where `dfw init` starts this mode (what is wrong, for whom; screenshots of the live UI) -> concepts (G1 and DS waived: the current identity is the direction; design system step below) -> review (G2) -> stack (confirm) -> implement -> verify | Recreate only the affected screens in `design/` (from the live app, `dfw shoot --url`), redesign them, review, approve. |
| quick-change | `dfw init --mode quick-change` (or `dfw mode quick-change --reason "<why>"`) | concepts (one screen or component; G1 and DS waived, design system step below) -> G2 (the before/after, and every token or master that changed) -> stack (no question when `dfw status` shows `G3=approved` and the change adds no dependency; else confirm, G3) -> implement -> verify (G4) | For small, reversible changes. In the handoff (`dfw handoff`) fill only what the change touches. If the change turns out to affect the identity or several screens, tell the user and switch to ui-refinement. |
| review-only | `dfw init --mode review-only` | audit | `dfw init` creates `.dfw/`, `PRODUCT.md`, `DESIGN.md` and `design/`; after that dfw writes only under `.dfw/`, and the only other files are the records Impeccable `critique`/`audit` save under `.impeccable/`. Output: a review report (Must/Should/Nice) with evidence. |
| skill maintenance | no project needed | `references/skills-maintenance.md` | Works in the dfw-marketplace repository. |

Review canvas: new-product, existing-project, design-only and ui-refinement have a review loop, so `dfw init` gets `--canvas studio|penpot` from the one question in `references/penpot.md` > "Review canvas" (default `studio`). The other modes do not ask: they use the Studio unless the user asks for Penpot (`--canvas penpot`, or later `dfw config set review.canvas penpot`, works in every mode).

Switching mode later, when the user asked for it: `dfw mode <mode> --reason "<why>"`. The user confirms it, and it is recorded in the decisions with the reason and the gates the new mode waives.

## A new request in a project that already has a workflow

`dfw init` is only for a project with no workflow; here it refuses. Read `dfw status`, then:

| `dfw status` shows | The request | Do |
|---|---|---|
| design `approved (locked)`, any mode except `review-only` | changes the design | Say the approved design must be reopened and ask the user. After a yes: `dfw reopen --reason "<request>"`. The mode stays. |
| design `draft` | fits the current mode | Keep working. Work that starts in another phase: `dfw phase <phase>` first (one more component after DS: `dfw phase system`, then `dfw phase concepts`). |
| design `approved (locked)` and `G3=approved`, in a mode that writes code | code only, the design stays | `dfw phase implement` (a new dependency: the stack phase first), then `dfw phase verify`. The G4 on record is the earlier round's: the user accepts this round, `dfw approve G4 --note "<this round>"`, then `dfw phase done`. |

- **What a reopen does.** A new draft version; the phase back to `concepts` (from `stack`, `implement`, `verify` or `done`); G2 and G4 open again; G1, DS and G3 kept. Redo only the screens the request touches, then review and G2.
- **After the new G2.** With `G3=approved` and a change that adds no dependency, run `dfw phase implement` without a stack question, although the `next:` line names the stack phase. In `design-only`: `dfw phase done`.
- **Not covered here:** leaving `review-only`, changing the mode (`dfw mode` changes the mode and the waived gates, never the phase), code-only work while G3 is open or in a `design-only` project, and anything else: ask the user which way to go before you run a command.

## Design system step when DS is waived

The project has an approved system when `dfw status` shows `DS=approved` or `design/approved/` holds a version. Nothing else counts: not the template tokens of `dfw init`, the motif of `dfw system init`, or the masters of a direction nobody picked.

- **Approved system:** reuse it; a missing piece is a new master or variant first. Show every changed token or master in the G2 question (before/after) and name it in the G2 note.
- **None, `ui-refinement`:** build a reduced system before any screen. Take the values from the live UI (`dfw tokens extract --url <u>` writes a seed to `design/system/extracted.tokens.json`; the user reviews it in the G2 question, not before), or from the codebase's styles when the app cannot be run, and write them into `design/tokens/tokens.json`. Then design the `app-shell` and only the masters the affected screens use, listed in `design/system/inventory.json` (`references/phase-system.md` steps 4 and 5). In the G2 question say where the tokens came from and give the Design System page link (`<studio>?page=system`); name the tokens and components in the G2 note.
- **None, `quick-change`:** stop before any token, master or screen. Tell the user there is no approved design system to change, offer `ui-refinement`, and wait for the answer.
