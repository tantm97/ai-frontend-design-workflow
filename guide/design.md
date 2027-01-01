# How a design is made

[Back to the README](../README.md). This page says how dfw gets from a requirement to screens you can approve, and what it checks on the way.

## Start

Open Claude Code or GitHub Copilot CLI in a project and ask, for example:

> /dfw Design a professional inventory management application based on these requirements, screenshots and brand assets.

When the requirements are already in a document, name it (`dfw init --from docs/prd.md`): it stays the one source, dfw copies and changes nothing of it, and you are asked only for what it does not say. When the document moves, tell dfw with `dfw config set requirements.file <path>`; `null` instead of the path takes it away again.

dfw speaks the language you write in and says so once per session (name another one at any time; artifacts stay in English), detects whether the project is new or existing, and walks the phases. Modes: `new`, `existing`, `refine`, `quick`, `review`, `skills`.

## Design system, pages and screens

- **Design system first, like Figma.** Tokens (W3C DTCG) and component masters with every variant and state come first; screens are composed from component instances (`<dfw-use>`), so changing a master updates every screen. Each product gets only the components it needs: `dfw system init` starts with an empty inventory, and a read-only starter kit (24 reference components with their states and accessibility checklist, `dfw system ref`; 3 neutral presets) is a checklist, never copied. 12 curated style guides (concept, named palette with usage rules, display type, motifs) and a curated icon set (Lucide) make the first version fast.
- **Pages and a canvas.** Screens are grouped in pages per module. The local **Design Studio** shows the Design System page and every page as an infinite canvas of frames (screen × variant × breakpoint × state/theme): pan/zoom, layers, an inspector that shows which tokens and component an element uses, direct edits written back to the source (with undo), a full-window **Present** mode and an **Interact** tool for clickable prototypes, and click-to-comment review. Pages are laid out like a pencil.dev file: a section per module with rows per breakpoint, variants, states and annotation notes. `dfw screen add` puts a new screen next to its siblings in a page and says which screens should link to it.
- **Which screens the app has.** `dfw screen link checkout --ticket SHOP-41` and `dfw screen mark checkout --status implemented` keep the tickets and the state of each screen in `design/tracking.json`, beside the locked design. `dfw status --screens` lists them (`--app admin`: those of one app) and says which were built from a design that has changed since: its page, the components it uses, the tokens, its entry in `design.json`. `dfw approve G4` names the screens that are not `verified`, and refuses only when the design on disk is not the approved one.
- **Several apps, one design system.** A page in `design/design.json` can name its app (`"app": "admin"`). `dfw status`, `dfw handoff` and `dfw verify` take `--app admin` for the screens on those pages. Tokens, components, breakpoints and approvals stay common to all apps.
- `dfw system init --style <id>` and `dfw system init --preset <name>` stop (exit 1, nothing written) when `design/tokens/tokens.json` already holds a design system; `--force` replaces the tokens (and the style's fonts and motif master). `dfw system init` without either keeps the tokens and only adds what is missing.

## Reasons and checks

- **Senior design reasoning, not taste by accident.** A design brief (use context + 7 personality axes) ranks 12 curated style guides (`dfw style match`). A `## Do` and a `## Don't` list in DESIGN.md replace those of the guide on the Design System page (`Dos` and `Don'ts` will do too); with only one of them the other stays the guide's, and the page says so. Palettes are generated as perceptual OKLCH ramps with roles picked by contrast targets (`dfw palette build`), type follows a modular scale (`dfw type scale`), and `dfw system audit` reviews the system like a senior designer: contrast, accent vs error/success hues, neutral temperature, hue budget, type rhythm, usage rules per colour, and a written rationale for every decision (required at the DS gate).
- **Ideas, then themes.** Before any look is chosen, the agent draws the key screen in three ways that work differently: one close to what people know, one that solves the task in another way, one bold. The Studio shows them side by side with what is special, what each costs and for whom it fits, and you choose one, combine two or ask for other ones. Then you see that idea in two or three themes (colours, type, shape). Say so when you want fewer ideas, or already have a look to keep.
  - `dfw idea add|list|choose|drop|open` keeps the ideas in `design/design.json` and records your choice as a decision. G1 is still asked in the chat. Ideas you did not choose stay on the Explorations page and are in no check. G2 does not approve them; their files are locked with the version like all others, or deleted when you approve with `--prune`. The drawing of the idea you chose stays.
- **Quality loop.** Two self-critique rounds against a rubric before you see anything, 2-3 options where a real choice exists, and automated checks on the composed HTML:
  - dfw lint, with AI-default tells, interface guidelines and missing states;
  - a rendered layout check (overlaps, parts sticking out of their component, examples that do not fit their frame on the Design System page, clipped text, voids), including 320px with text at 125%. Under a bar fixed to the bottom it looks for a button or a field that stays covered with the page scrolled to its end, and not for links or text;
  - axe-core for rendered accessibility;
  - every rendered check looks at the page at rest: dfw brings transitions and animations to their end first, so the page's own `transitionend` and `animationend` handlers run;
  - Impeccable and Hallmark sloplint, each finding at the screen, stylesheet or master line it comes from, once;
  - `dfw verify --screens checkout --url http://localhost:3000` compares single screens of the running app with the approved design at every breakpoint: how much differs, and three images each. It keeps the last comparison in `design/tracking.json` (never the host or the query) and marks nothing; somebody looks at the images first. It waits until the page is quiet, 10 seconds at most; when a request is still open then, it keeps nothing new for that screen and ends with exit code 2, as for a page it did not see. The numbers of an earlier run of that page stay, and `dfw status --screens` labels them `from an earlier run`, with both days, until the page is compared again. It names the states and themes it did not compare.
    - **A page behind a sign-in:** `--session <file>` takes a saved session in the form of Playwright's `storageState` (cookies and local storage), for example from `npx playwright open --save-storage=../session.json http://localhost:3000`. Whoever has that file is signed in: keep it outside `design/` and `.dfw/` (dfw refuses it there) and out of git (dfw warns when git tracks it). dfw gives it to the pages of the app in its own browser, never to the Studio, and never prints or stores what is in it; as in any browser, a cookie goes to every host it was set for. The session must be fresh: each page starts from the file, and nothing that the app renews is handed on, so a refresh token that works once signs in one page only (use an account or a setting of the test server without such tokens). The file has no `sessionStorage`: sign in with the app's "remember me". The pictures in `.dfw/shots/` show what that account sees; git ignores them. The form of the file, when a script writes it instead (each list may be missing):

      ```json
      {
        "cookies": [
          { "name": "sid", "value": "<value>", "domain": "localhost", "path": "/", "expires": -1, "httpOnly": true, "secure": false, "sameSite": "Lax" }
        ],
        "origins": [
          { "origin": "http://localhost:3000", "localStorage": [{ "name": "token", "value": "<value>" }] }
        ]
      }
      ```

      `domain` and `origin` are those of `--url`: `localhost` and `127.0.0.1` are two hosts.
    - **The other states:** `--steps <file>` says for a screen and a state how the app gets there, and each is compared with the drawing of that state. The images are named `<breakpoint>__<state>-app.png`, and the shares are kept beside the one of the default state. A state that was not reached (an answer nobody asked for, a step without its element) is reported and ends with exit code 2.

      The shares of the states that are not in a run stay, with the time they were compared (`statesAt`), until the design of the screen changes, the run compares another page (`--route`), or the state is tried again and not reached while the default state is. dfw does not record the session, the data or the answers a share was made with, nor what follows `?` or `#` in the route, so `/cart?id=1` and `/cart?id=2` are one page to it: when any of those has changed, compare the states again. Every run compares the default state too and puts its share in the place of the one before, so run the one with the data of the drawing last. `dfw status --screens` names the shares of an earlier run with their day, and the states of a compared or `verified` screen that have none for the design as it is.

      ```json
      {
        "schema": 1,
        "screens": {
          "orders": {
            "empty": { "answers": [{ "url": "/api/orders", "json": [] }], "steps": [{ "wait": ".no-orders" }] },
            "loading": { "answers": [{ "url": "/api/orders", "never": true }], "steps": [{ "wait": "[aria-busy=true]" }] },
            "error": { "answers": [{ "url": "/api/orders", "status": 500 }], "steps": [{ "wait": "[role=alert]" }] },
            "cancel": { "route": "/orders/42", "steps": [{ "click": "button", "text": "Cancel" }, { "wait": "dialog" }] },
            "removed": {
              "answers": [
                { "url": "/api/orders", "json": [{ "id": 1 }, { "id": 2 }] },
                { "url": "/api/orders/1", "method": "DELETE", "status": 204 },
                { "url": "/api/orders", "json": [{ "id": 2 }], "fromStep": 1 }
              ],
              "steps": [{ "click": "#order-1 .remove" }, { "wait": "[role=status]", "text": "Removed" }]
            }
          }
        }
      }
      ```

      `answers` stand in the place of the server's for the paths they name (`*` for any text, `"method"` for one method only, `"fails": true` as without a network); everything else reaches the server, so a step that saves something saves it, once for each breakpoint. The breakpoints load one by one or together, in no order to count on, and a row that a step removed for one is gone for the next: answer the request that makes the change too. When it has to reach the server, give the list as it was before as an answer with `"times": 1`, so that every breakpoint starts from the same rows. `steps` are `click`, `fill` (with `"with": "<text>"`) and `wait`, each with a CSS selector and, when needed, the `text` of the element. The state `default` is the one the screen opens in; it takes `answers` and `steps`, and no `route`. All keys: `core/schemas/verify-steps.schema.json`.
      - **A state that is not in the drawing:** `"drawn": false` beside its `answers` or `steps`, for something the app shows and the design does not have: `"offline": { "drawn": false, "answers": [{ "url": "/api/*", "fails": true }], "steps": [{ "wait": ".offline" }] }`. dfw takes a picture of the app at each breakpoint and lists the state as `not in the drawing`. There is no share, nothing is kept in `design/tracking.json`, the exit code does not change, and the screen does not count as compared by it. Without the key an unknown state is refused, as a misspelt one has to be; with it a state of the design is refused.
      - **End the steps with a `wait`** for something that only this state shows. Without one dfw knows that the request was made, not that the app has drawn the answer: an app that asks again after an error still shows its loading rows. Such a state is compared and gets the note `NO WAIT`.
      - **A list that is read again after a change** needs an answer for each time, as in `removed`: `"fromStep": 1` begins with the first step (the click that removes the row) and goes before the earlier answers from then on. It is in force from just before the click, so a list the page reads by itself at that moment gets it too: give the request that makes the change an answer as well, and `answers:` shows that it went out in that step. With one fixed answer the old list comes back, and a wrong drawing can match it. `"times": 1` counts requests instead: the answer is used up by the first one, and the next that fits follows. Count only where the number is certain, as for a list that a retry button reads again: a development build reads a list once or twice, not always the same, and an answer that is left over then shows the old list. The other way is a real test server with example data and no `answers`.
      - **Which answers went out** stands at every breakpoint: `answers: 1. /api/orders: 2 before the steps; 2. DELETE /api/orders/1: 1 in step 1; 3. /api/orders from step 1: 1 in step 1`. `1 before the steps (of 2)` is an answer with `"times": 2` that was asked for once: the next request got it too, or will.
      - **Where a click leads.** A page of another origin or an answer of 400 and above is not compared. Another path of the app is compared and named (`ENDED AT /login`), because dfw cannot know whether it is meant: a sign-in or an error page there is no match. Steps without a `click` must stay on the page. A link that opens another window or tab leaves the picture at the first page, and `OTHER WINDOW` says so.
      - **Dialogs of the browser** (`alert`, `confirm`, `prompt`) are in no picture: dfw dismisses them, and the page is not compared, also without `--steps`; the reason names the kind of dialog. The question whether to leave a page is answered with yes.
      - The page itself is never replaced by an answer, also when its address fits; when an answer fits nothing else, the reason says so. A form that is sent (`"method": "POST"`) is answered like any other request. When a step fails, the reason says where the page is by then and whether another window was opened, and the image of the app at that moment is kept and named. With `--session` no image of a state that was not reached is kept.
    - **`LITTLE TEXT`** is a warning, not a failure: the page shows much less text than the drawing, or other text. A page with its frame and without its list differs by one or two percent only, so a small share is no match then. Other sample data, another language, or an app that draws on a canvas give the warning too.
  - `dfw diff` for a pixel diff of any two images or folders (pixelmatch: % changed plus a diff image).

  A check that could not run is reported as NOT VERIFIED, never as passing. `npm run bench` measures the checks on seeded defects.

## Stack, skills and cost

- **No silent stack choices.** The design phase never assumes React/Tailwind/etc.; the stack is yours to name. dfw only records it (`dfw stack set <name>`, `dfw stack detect --write`) so the handoff can point at a guide for it. There are guides for React, Vue, Svelte, Angular, Flutter and plain HTML.
- **One orchestrator, curated skills.** dfw routes to at most one lead + at most two supporting skills per phase, with written precedence rules and conflict rulings.
- **Your AI coding agent is the only paid service.** Everything else is open source and local. Telemetry and update checks of bundled tools are off; dfw's own usage counts are described under [Telemetry and privacy](../README.md#telemetry-and-privacy).

## Why plain HTML/CSS as the design format

Designs are framework-neutral HTML/CSS composed from design-system components, not a proprietary canvas format. Any stack can implement them (dfw does not choose it), the browser renders them directly (Studio, screenshots, Impeccable and sloplint all read HTML), they diff cleanly in git, and HTML/CSS is what language models write best. The Studio adds the Figma/pencil.dev experience on top: pages, canvas, layers, inspector, direct edits and comments.
