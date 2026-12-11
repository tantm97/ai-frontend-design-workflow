# Phase: direction (gate G1)

Goal: 2-3 genuinely different visual directions grounded in a concept, **visible on a real screen**, quickly; the user picks one (or merges). Output: DESIGN.md "Concept/Direction", the chosen style guide applied as tokens; G1 approved.

Skills (budget: base + at most 1 lead + 2 support):
- Base: `frontend-design:frontend-design` (keep for all design phases).
- Lead: none in the main thread; the `dfw:design-director` agent does the research and the direction briefs with its own skills.
- Support: `ui-ux-pro-max:ui-ux-pro-max` (palettes, font pairings, product-type data; run its search with `python3`); marketing surfaces: `hallmark:hallmark` instead (custom mode) and optionally `taste-reference:taste-reference`.

## Steps (target: directions on screen within minutes)

1. Surface: `"surface": "product"|"marketing"` in `design/design.json`.
2. **Brief first** (`references/design-system-thinking.md` §1): fill `design/system/brief.json` (use context, brand, personality 1-5 on 7 axes) from PRODUCT.md; ask the user about personality axes that are unclear (one AskUserQuestion, max 4 questions).
3. **Concept.** Find the product's metaphor in its own world (domain objects, place, culture, materials): a shop's signboard, a tool crib's label tape, a ledger, a field notebook. Write it as one sentence. Human-looking design starts here, not from a palette. Name the category default you are rejecting (from discovery's competitor notes) and why it is wrong for this brief; the test for every direction: "could this be any other product's UI?"
4. When the user names a reference site ("make it feel like X"), or the existing app has an identity to keep, `dfw tokens extract --url <u>` writes a token seed (colours by use, fonts, type sizes, radii, spacing) to `design/system/extracted.tokens.json`. Use it as evidence for the brief and the palette, never as the design system itself.
5. **Pick 3 style guides with reasons:** `dfw style match` (ranks the 12 guides against the brief and lists mismatches), `dfw style show <id>` for the candidates (it prints each guide's rationale). Choose three that differ on at least two personality axes (one closest fit, one adjacent, one bolder) and write one line each on why. Spawn `dfw:design-director` in the background with PRODUCT.md, the concept and the 3 guide ids, to sharpen each into a direction (palette names in the product's language, signature motif, type pairing) — or to propose a custom guide when none fits.
6. While it runs: `dfw system init --style <first id>` (tokens + motif + empty inventory; no components are copied). Design the few masters the key screen needs (usually `app-shell`, `text`, `button` and one or two product components), add them to `design/system/inventory.json`, then build **one** key screen (the most important workflow, primary breakpoint) from them in `design/screens/_directions/key.html` and register it in `design/design.json` `screens` (`{"id": "_directions", "title": "Directions", "variants": [{"id": "key", "label": "Key", "file": "screens/_directions/key.html"}]}`; ids starting with `_` show on the Explorations page; `dfw shoot` skips a file that is not in the manifest), real content, using the type scale (`text` display variants; headings open sections, no eyebrow labels unless the user asks for them: `policies/conflicts.md` R4) and the signature motif once. These first masters are the start of the system, so design them for the product from the start. They and the key screen are the one exception to "design system before screens": they let the user judge a direction, and are reviewed with the rest of the system at DS.
7. `dfw system options <id1> <id2> <id3>` renders the same screen in the three styles (Themes toggle in the Studio). Only when directions differ in **structure**, add a second layout variant.
8. Self-check (`references/quality-rubric.md`, one round): `dfw studio start` (`dfw shoot` renders through the running Studio), then `dfw shoot --screen _directions --themes`, look at every image, fix obvious issues.
9. Present each direction, after reading the director's briefs (wait for the agent): name, concept sentence, why it was chosen (brief axes it matches, what it trades off), named palette with its rules, typography (license, Vietnamese support when there is Vietnamese text; English-only fonts are fine for English-only products — `--fonts latin`), signature motif, density, why it fits these users. Recommend one. Ask the user to choose / combine / redirect (AskUserQuestion).
   - **The user rejects them all:** `dfw decide --level 1 --topic direction "<what was rejected and why>"`, back to step 3 with it, new guides (step 5), shown on the same key screen with `dfw system options <new ids>`, not `dfw system init` (it refuses to replace the tokens). Record no G1 until the user picks.
10. On the choice: `dfw system choose <id>` (it promotes the opt-<id> theme as compared, edits included; it stops when `design/tokens/tokens.json`, `design/system/head.html`, `design/system/style.json` or the motif master changed since dfw wrote it, and `--force` replaces those edits, so ask the user first); adapt it to the product (rename palette entries to the product's world, adjust hues, write usage rules in each token's `$description`); write DESIGN.md (Concept, Principles, Color with rules, Typography, Layout, Motifs, Motion); `dfw approve G1 --note "<direction + key choices>"`; `dfw phase system`.
   - No library guide fits? Write a project guide (same JSON shape as `dfw style show <id> --json`) to `design/system/style-source.json` and `dfw style apply design/system/style-source.json`.

## Motion budget

Set the motion budget by product type, not taste, and write it in DESIGN.md "Motion". The more users think about their own task, the less motion they tolerate.

| Product type | Budget | Allowed |
|---|---|---|
| Operational tool, dashboard, admin (used many times a day) | very low | feedback and state changes only (100-200 ms); no scroll-triggered effects |
| Docs, support | near zero | none beyond feedback; scroll-reveal breaks in-page search and anchors |
| Fintech, health, government | lowest | feedback only; motion reads as unserious |
| E-commerce | low, asymmetric | product imagery (zoom, variants) yes; cart and checkout near zero |
| Onboarding, first run | medium, time-boxed | teaching motion, skippable, never repeats |
| Marketing, brand | high | one hero moment; reveal secondary graphics once, never headline copy; above the fold readable without JS |
| Portfolio, agency | highest | experimental, still with a reduced-motion version |

Every animation does one job (feedback, state change, spatial navigation, signifier) or is a budgeted brand moment. Motion must match the spatial model: a directional slide only for hierarchical or ordered navigation (list -> detail, step 2 -> 3), never between sibling tabs; shared elements stay in place across a transition. Anything the user waits on stays under 500 ms. Always honour `prefers-reduced-motion`.

Branding choices (logo usage, brand colors/fonts) always need explicit user approval.
