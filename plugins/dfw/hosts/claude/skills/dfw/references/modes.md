# Modes

| Mode | Init | Path | Notes |
|---|---|---|---|
| design | `dfw init --mode design` (the default; `--from <file>` in any mode when the requirements are already in a document) | discovery -> direction (G1) -> system (DS) -> concepts/review (G2) -> handoff -> done | Full design workflow. A stack or component library the user names that limits the design: record it with `dfw stack set` and note the limits in PRODUCT.md; the phase stays. |
| existing-project | `dfw init --mode existing-project` | discovery (inspect the codebase, `dfw stack detect --write`) -> direction (G1; may be "keep current identity") -> system (DS: extract the existing look into tokens + component masters) -> concepts/review (G2) -> handoff -> done | Design with the existing components and conventions in mind. Extract the current look into DESIGN.md + tokens before proposing changes. |
| ui-refinement | `dfw init --mode ui-refinement` | discovery-lite inside the concepts phase, where `dfw init` starts this mode (what is wrong, for whom; screenshots of the live UI) -> concepts (G1 and DS waived: the current identity is the direction; design system step below) -> review (G2) -> handoff -> done | Recreate only the affected screens in `design/` (from the live app, `dfw shoot --url`), redesign them, review, approve. |
| quick-change | `dfw init --mode quick-change` (or, while the design is a draft, `dfw mode quick-change --reason "<why>"`) | concepts (one screen or component; G1 and DS waived, design system step below) -> G2 (the before/after, and every token or master that changed) -> handoff -> done | For small, reversible changes. In the handoff (`dfw handoff`) fill only what the change touches. If the change turns out to affect the identity or several screens, tell the user and switch to ui-refinement. |
| review-only | `dfw init --mode review-only` | audit | `dfw init` creates `.dfw/`, `PRODUCT.md`, `DESIGN.md` and `design/`; after that dfw writes only under `.dfw/`, and the only other files are the records Impeccable `critique`/`audit` save under `.impeccable/`. Output: a review report (Must/Should/Nice) with evidence. |
| skill maintenance | no project needed | `references/skills-maintenance.md` | Works in the dfw-marketplace repository. |

Checking an app is no mode: once G2 is approved, in every mode but `review-only`, `dfw phase verify` compares a running app with the design (G4), from `concepts` or `done`, whoever wrote the app and whenever. A design that came from elsewhere (images, a Figma export, another repo) is first imported as screens in `design/` and gets G2.

Review canvas: design, existing-project and ui-refinement have a review loop, so `dfw init` gets `--canvas studio|penpot` from the one question in `references/penpot.md` > "Review canvas" (default `studio`). The other modes do not ask: they use the Studio unless the user asks for Penpot (`--canvas penpot`, or later `dfw config set review.canvas penpot`, works in every mode).

Switching mode later, when the user asked for it: `dfw mode <mode> --reason "<why>"`. The user confirms it, and it is recorded in the decisions with the reason and the gates the new mode waives.

## A new request in a project that already has a workflow

`dfw init` is only for a project with no workflow; here it refuses. Read `dfw status`, then:

| `dfw status` shows | The request | Do |
|---|---|---|
| design `approved (locked)`, any mode except `review-only` | changes the design | Say the approved design must be reopened and ask the user. After a yes: `dfw reopen --screens <id> --reason "<request>"` for a change to known screens, `dfw reopen --reason "<request>"` for a new screen or a new look. Through dfw's MCP tool the user runs it: give them the command from the refusal. The mode stays. |
| design `draft` | fits the current mode | Keep working. Work that starts in another phase: `dfw phase <phase>` first (one more component after DS: `dfw phase system`, then `dfw phase concepts`). |
| design `approved (locked)`, any mode except `review-only` | compare a running app with the design, the design stays | `dfw phase verify` (`references/phase-verify.md`). The G4 on record is the earlier round's: the user accepts this round, `dfw approve G4 --note "<this round>"`, then `dfw phase done`. |

- **What a reopen does.** A new draft version; the phase back to `concepts` (from `verify` or `done`), but with `--screens` the phase stays; G2 and G4 open again; G1 and DS kept. Redo only the screens the request touches, then review and G2.
- **Small work: `quick` and `refine` on open screens.** With an approved design they name a way of working, whatever the mode is; the mode stays. After the user's yes:

  | The request | Open | Then |
  |---|---|---|
  | `quick`: one screen, small, no new look | `dfw reopen --screens <id> --reason "<request>"` | Change it; show before and after with every token and master that changed; G2. |
  | `refine`: the look or layout of the screens it names | `dfw reopen --screens <id>,<id> --reason "<request>"` | Say what is wrong and for whom; redesign, critique, the review loop; G2. |
  | the change is in the app already | the same command with `--catch-up` | `references/phase-review.md` > "The app was changed first". |

  Add `--shared` when a token or a master has to change. A new screen or a new look needs the whole design (no `--screens`). When it turns out to need more screens, say so, ask, and run the same command with them.
- **App code.** Writing it needs no dfw command and no gate. When the user asks for code, point at the handoff of the approved design (`dfw handoff`; for one or a few screens run `dfw handoff --screens <id>[,<id>...]`, for one app of several `--app <name>`, and read those files), let the project's own process lead, and offer `dfw phase verify` for when the app runs. Asked which library to use: `emil-design-eng:pick-ui-library` as the single support skill; the user decides, and `dfw stack set` records it.
- **Tickets and progress of a screen.** Given a ticket, a requirement or a change for a screen: `dfw screen link <id> --ticket <t>`. When the app has it: `dfw screen mark <id> --status implemented --route <route>`. Both work while the design is locked; `dfw status --screens` shows them.
- **Recording a stack.** Only the framework is known: `dfw stack set <name>` (a name with a space in quotes); it replaces the whole record. With more: `dfw stack set --json '{"kind":"javascript","framework":{"name":"React"},"styling":[{"name":"Tailwind CSS"}],"uiLibraries":[{"name":"Radix UI"}],"dependencies":[{"name":"<package>","purpose":"<why>","license":"MIT","dev":true}],"packageManager":"npm","notes":"<text>"}'`. `framework.name` is required, the rest optional; the three lists take objects with a `name`, or plain names. A handoff that is already written: run `dfw handoff` again, it updates the stack line and leaves the rest.
- **Not covered here:** leaving `review-only`, changing the mode (`dfw mode` changes the mode and the waived gates, never the phase), and anything else: ask the user which way to go before you run a command.

## Design system step when DS is waived

The project has an approved system when `dfw status` shows `DS=approved` or `design/approval.lock.json` exists, or `design/approved/` holds a version (dfw 0.6 and earlier). Nothing else counts: not the template tokens of `dfw init`, the motif of `dfw system init`, or the masters of a direction nobody picked.

- **Approved system:** reuse it; a missing piece is a new master or variant first. Show every changed token or master in the G2 question (before/after) and name it in the G2 note.
- **None, `ui-refinement`:** build a reduced system before any screen. Take the values from the live UI (`dfw tokens extract --url <u>` writes a seed to `design/system/extracted.tokens.json`; the user reviews it in the G2 question, not before), or from the codebase's styles when the app cannot be run, and write them into `design/tokens/tokens.json`. Then design the `app-shell` and only the masters the affected screens use, listed in `design/system/inventory.json` (`references/phase-system.md` steps 4 and 5). In the G2 question say where the tokens came from and give the Design System page link (`<studio>?page=system`); name the tokens and components in the G2 note.
- **None, `quick-change`:** stop before any token, master or screen. Tell the user there is no approved design system to change, offer `ui-refinement`, and wait for the answer.
