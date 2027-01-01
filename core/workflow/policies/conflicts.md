# Rulings for known conflicts between external skills (level 4)

Each ruling names the conflicting instructions and decides. R1 to R4 and R7 to R10 are also written into the installed text of the skills they overrule, where it cites them as "dfw policy R2".

Validation of `dfw-marketplace` fails on a new upstream line of the kinds its conflict lint looks for: settings, hooks, paid services, telemetry, installing a dependency, writing PRODUCT.md or DESIGN.md, and the commands, flows and options ruled out here by name. It does not find every conflicting line: re-check this file after every external skill update.

## R1. Framework and styling defaults
- Conflict: some upstream skills assume React/Tailwind/shadcn (UI UX Pro Max `ui-styling`, Anthropic `web-artifacts-builder`, Emil `prototype`). Those are not installed by dfw-marketplace. Remaining hints in installed skills (e.g. Tailwind mappings in Hallmark, stack searches in UI UX Pro Max) are inputs, not decisions.
- Ruling: design phases produce plain HTML/CSS + tokens only. Stack-specific guidance is for the implementation, and only for the stack `.dfw/stack.json` records. UI UX Pro Max does not detect a stack from the project, and gets no `--stack` for a design.

## R2. Who owns PRODUCT.md and DESIGN.md
- Conflict: Impeccable `init`/`document` writes PRODUCT.md/DESIGN.md in its format; Hallmark reads `design.md`/`DESIGN.md` as overriding everything; UI UX Pro Max `--persist` writes `design-system/<slug>/MASTER.md`.
- Ruling: dfw owns PRODUCT.md and DESIGN.md at the project root (templates from dfw). Do not run Impeccable `init`, `document` or `extract`; their pages may be read as a description of what the two files should hold. Hallmark neither writes nor refreshes a root `design.md` or `DESIGN.md` (no "lock the system"); it reads DESIGN.md as the approved system, and a decision the user recorded (level 1 or 2) ranks above it. Never use UI UX Pro Max `--persist`; translate its recommendations into DESIGN.md + tokens. Values live in `design/tokens/tokens.json` (DTCG); DESIGN.md references token names.

## R3. Direction is chosen by the user, not dealt
- Conflict: Hallmark deals themes from a catalog (`theme.mjs deal`), Impeccable deals catalog directions (`concept-seed`; `shape` hands over to that flow for visual direction), UI UX Pro Max matches styles by keyword, frontend-design reasons from the brief.
- Ruling: the design-director brief and frontend-design reasoning produce the ideas and the themes (`references/phase-direction.md`). Catalog tools are *inputs* (inspiration, data), never the decision. For marketing pages led by Hallmark, run it in custom mode with DESIGN.md/brand passed in, or let the user pick from its dealt options explicitly. Impeccable `shape` is allowed for UX planning only (job, audience, content, flow): stop before its "Resolve the design direction" phase and never run `craft` or new-work. `concept-seed` may be run in the direction phase for ideas: here it deals dfw's own list from disk and asks no server. Read its CHALLENGERS as raw material for the briefs; its assigned index, its decision page and `serve-question` are not used, and the user still picks at G1.

## R4. Eyebrows, labels and typographic tics
- Conflict: Impeccable and Hallmark ban eyebrow/kicker labels absolutely; frontend-design discourages them but lets the brief win.
- Ruling: default to no eyebrows / tracked-caps labels. A user request (level 1) or an approved design system (level 3) can bring them back; record it. The absolute bans of the two skills yield to both; correctness, accessibility and honesty are not a matter of style. The `font.eyebrow.*` tokens of every style and the eyebrow variant of the kit's `text` reference exist for that opt-in only. `dfw check` reports eyebrows as SHOULD findings (sloplint `hallmark-54` and `hallmark-67`, Impeccable `kicker-above-heading`); with the decision recorded, they are answered.

## R5. Motion amount
- Conflict: Taste references require a hero entrance, card hover lifts and 1-2 "moments"; frontend-design calls per-section entrances and hover on every card AI tells; Hallmark allows "one reveal at most"; Emil: purposeful, short, interruptible.
- Ruling: product UI follows Emil (purpose first, 150-300 ms, ease-out, interruptible, reduced-motion respected). Marketing pages: at most one orchestrated moment, decided at direction time; Taste's mandatory motion rules are ignored. Motion review: `emil-design-eng:review-animations`.

## R6. Fonts
- Conflict: Impeccable flags overused fonts (e.g. Inter) and Hallmark has font rules; UI UX Pro Max recommends pairings from data; the user's brand may mandate a font.
- Ruling: brand fonts (level 1) always win. Otherwise choose with frontend-design reasoning, using UI UX Pro Max data as options. Inter-like neutral grotesques are acceptable for dense product UI when chosen on purpose and recorded; avoid them as an unexamined default.

## R7. Finish reviewers
- Conflict: Impeccable (detect/critique/audit), Hallmark (`sloplint`, finish review), Taste (gate), Emil (review-animations) each want to be the final gate.
- Ruling: dfw's checks are the gate: `dfw check` runs dfw lint + Impeccable detect + Hallmark sloplint + axe on the rendered screens (+ Taste copy-lint when `checks.tasteCopyLint` is on). MUST (blocks G2): dfw lint errors (integrity, accessibility), axe critical and serious violations, Impeccable errors, and sloplint FAILs on marketing surfaces only; on product UI sloplint FAILs count as SHOULD. Taste copy-lint never blocks. Human-level review: Impeccable `critique`/`audit` always; `review-animations` when motion changed; Hallmark finish review only on marketing pages it led. UI UX Pro Max's Pre-Delivery Checklist is input to the review, never a gate. Taste's gate and any upstream hooks are never run. The external tools see each screen composed (masters expanded, stylesheets inlined), and their findings point at what a person edits: a line of `tokens.css`, `base.css` or a master's styles at that file and line (once, not once per screen), a line of a screen at its `<dfw-use>` or element; a whole-page finding that several screens give in the same words is listed once and names the others.

## R8. Copy
- Conflict: Hallmark's word budgets (~80 words/screen), Taste copy rules, ux-copy guidance, the user's own copy.
- Ruling: user-supplied copy is verbatim (level 1), and the word budget yields to it. Product UI microcopy follows `ux-research:ux-copy`. Marketing copy may use Taste copy references and Hallmark budgets as guidance; `copy: verbatim` waivers when the user's copy is longer.

## R9. Images and paid services
- Ruling: no paid APIs by default. Hallmark `imagegen` (Together AI key) and Impeccable `generate-image` and its `visualize` flow (OpenAI key) only on explicit user request with their own key; a key in the environment is not a request. `generate-image` sends to OpenAI only, and nothing before the user has seen the whole request (prompt, pictures sent along) and said yes to it: the launcher prints it with a code, and a changed request needs a new yes. No password, key, customer data or screenshot with real data goes into a request. The key stays in the environment or the macOS keychain (`dfw-openai`), never in the chat or a file of the project. Use user assets, real product screenshots, or clearly marked placeholders.

## R10. Hooks and settings
- Ruling: upstream hooks are stripped at build time (Impeccable's three hooks, Taste's Stop hook). Never run `impeccable hooks on`, `impeccable pin`, Hallmark `install-hook.mjs`, Impeccable's `login`, `loop connect` or `agents` (the launcher refuses them: they connect the user's agents to Impeccable's servers), or anything that edits `~/.claude/settings.json`; dfw provides its own check hook.

## R11. Catalog and dense data UI
- Conflict: UI UX Pro Max may recommend trend styles (glassmorphism, bento) that conflict with dense operational UI needs.
- Ruling: for data-heavy product UI, readability and density requirements (level 2) beat catalog style picks; use the catalog for palettes/type/UX guidelines, not for the overall look.

## R12. A taste rule against the approved direction
- Conflict: Impeccable's detector flags a warm cream or beige page background (`cream-palette`) on every screen, while four of the curated styles (`nature-organic`, `heritage-signboard`, `editorial-luxe`, `warm-craft`) are built on such a canvas on purpose and `dfw style match` may recommend them.
- Ruling: once G1 is approved, the direction's `color.canvas` is a decision (precedence rule 4). `dfw check` keeps the finding as a note (info) that names the colour and the decision when the page background is that token's colour; any other cream background is still a SHOULD. Reopen G1 to change the canvas.
