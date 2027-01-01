# Phase: direction (gate G1)

Goal: the user makes two choices, one after the other, each **on real screens in the Studio**. First the **idea**: the concept and how the screen works (structure, main interaction, where the eye goes, what makes it unlike another product). Then the **theme** of that idea: colours, type, shape. Output: DESIGN.md "Concept/Direction", the chosen style guide applied as tokens; G1 approved.

Skills (budget: base + at most 1 lead + 2 support):
- Base: `frontend-design:frontend-design` (keep for all design phases).
- Lead: none in the main thread; the `dfw:design-director` agent does the research and the direction briefs with its own skills.
- Support: `ui-ux-pro-max:ui-ux-pro-max` (palettes, font pairings, product-type data; run its search with `python3`); marketing surfaces: `hallmark:hallmark` instead (custom mode) and optionally `taste-reference:taste-reference`.

## Steps (target: ideas on screen within minutes)

1. Surface: `"surface": "product"|"marketing"` in `design/design.json`.
2. **Brief first** (`references/design-system-thinking.md` §1): fill `design/system/brief.json` (use context, brand, personality 1-5 on 7 axes) from PRODUCT.md; ask the user about personality axes that are unclear (one AskUserQuestion, max 4 questions). One of the questions is **how far the ideas may go**: close to the usual, balanced, or bold. Take the default from the brief and say why (balanced; close to the usual for a tool people work in all day or a regulated field; bold for a product that has to stand out). Skip it when the user already said it.
3. **Concept.** Find the product's metaphor in its own world (domain objects, place, culture, materials): a shop's signboard, a tool crib's label tape, a ledger, a field notebook. Write it as one sentence. Human-looking design starts here, not from a palette. Name the category default you are rejecting (from discovery's competitor notes) and why it is wrong for this brief; the test for every idea: "could this be any other product's UI?"
4. When the user names a reference site ("make it feel like X"), or the existing app has an identity to keep, `dfw tokens extract --url <u>` writes a token seed (colours by use, fonts, type sizes, radii, spacing) to `design/system/extracted.tokens.json`. Use it as evidence for the brief and the palette, never as the design system itself.
5. **Three ideas for one key screen** (the most important workflow, the same real content in each). Spawn `dfw:design-director` in the background with PRODUCT.md, the concept and how far to go; write your own while it runs, then keep the best three:
   - one **familiar** (close to what these people know), one **different** (solves the same task in another way), one **bold**. "Close to the usual" or "bold" moves all three that way; they still differ.
   - They differ in **structure and main interaction**. Test each pair: what does the user do first, and what is on the screen? The same answer with other colours is one idea and a theme (`dfw lint`: `ideas-alike`).
   - An **operational tool** gets ideas about the flow of work and density (a queue, a table worked by keyboard, a board by place), never decoration.
   - **Fewer ideas** when the user says so, already has a look or a layout to keep, or adds a screen to a design (`references/phase-concepts-add-screen.md`): one or two, or one drawing of the layout there is and straight to the themes (step 9). Say in one line that you do.
6. `dfw style match`, then `dfw system init --style <closest fit>`: one neutral starting look for all ideas, so that the user compares how they work and not their colours. Then for each idea `dfw idea add <id> --name "<name>" --sentence "<the idea>" --special "<what is unlike others>" --cost "<effort, learning, screen size>" --fits "<for whom>" --kind familiar|different|bold`, with `--recommended` on one. Write the texts for the user, short and plain, in the user's language, the costs honest. It makes the entry and the file `design/screens/_directions/<id>.html`.
7. **Draw each idea as a real screen that can be tried**: real content, the main interaction working (a little script is fine), good at desktop and phone width, colours and type by tokens only (a theme changes nothing else). These drawings are the one exception to "design system before screens": an idea there may style itself, and the masters are built for the chosen idea only. Self-check (`references/quality-rubric.md`, one round): `dfw studio start`, `dfw shoot --screen _directions`, look at every image, fix obvious issues.
8. **Present the ideas**, after reading the director's briefs (wait for the agent): the Studio opens them **side by side** (`<studio>?page=explorations`; the **Idea** switch shows one alone). In chat, for each: name, sentence, what is special, what it costs, for whom; recommend one with the reason. Start `dfw comments wait --timeout 3600` in the background (Bash `run_in_background`): **Choose this one** and "Ask for something else" arrive as comments. All of these are normal answers:
   - **One:** `dfw idea choose <id> --note "<the user's words>"`. It is recorded as a decision, the others are set aside (still on the Explorations page, in no check; G2 does not approve them, but locks their files with the version, and `--prune` deletes them; the drawing of the chosen idea stays). **It is not G1.**
   - **A combination** ("the room of A with the talk of B"): `dfw idea add` the combined one, draw it, show it; on a yes choose it.
   - **Two left:** `dfw idea drop <id>` the third; show the themes on both.
   - **Other ones, or none of them:** `dfw idea drop <ids> --note "<what was wrong>"`, back to step 3 with it, new ids. `dfw idea open <id>` brings one back.
9. **Themes on the chosen idea** (or the two left): three style guides with reasons. `dfw style match` (ranks the 12 guides against the brief and lists mismatches), `dfw style show <id>` for the candidates; choose three that differ on at least two personality axes (closest fit, adjacent, bolder), one line each on why. `dfw system options <id1> <id2> <id3>` renders the idea in all three (the **Theme** switch beside **Idea**). No guide fits: write a project guide (step 11). `dfw shoot --screen _directions --themes`, look at every image, fix obvious issues.
10. Present each theme: concept sentence, why it was chosen (brief axes it matches, what it trades off), named palette with its rules, typography (license, Vietnamese support when there is Vietnamese text; English-only fonts are fine for English-only products — `--fonts latin`), signature motif, density. Recommend one. Ask the user to choose / combine / redirect (AskUserQuestion).
   - **The user rejects them all:** `dfw decide --level 1 --topic direction "<what was rejected and why>"`, new guides (step 9) on the same idea with `dfw system options <new ids>`, not `dfw system init` (it refuses to replace the tokens). Record no G1 until the user picks.
11. On the choice: `dfw system choose <id>` (it promotes the opt-<id> theme as compared, edits included; it stops when `design/tokens/tokens.json`, `design/system/head.html`, `design/system/style.json` or the motif master changed since dfw wrote it, and `--force` replaces those edits, so ask the user first); adapt it to the product (rename palette entries to the product's world, adjust hues, write usage rules in each token's `$description`); write DESIGN.md (Concept with the idea, Principles, Color with rules, Typography, Layout, Motifs, Motion). **G1 is the user's yes to both, the idea and the theme, in their own words in chat**; a button in the Studio is not enough: `dfw approve G1 --note "<idea + theme + key choices>"`; `dfw phase system`. The system and the screens are then built for the chosen idea.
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
