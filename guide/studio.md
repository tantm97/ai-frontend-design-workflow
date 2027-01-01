# The Studio and other ways to review

[Back to the README](../README.md). The Studio is a page on your own machine where you look at the design, change it and comment on it.

Review loop: the agent starts the Studio (`dfw studio start`, default http://127.0.0.1:4600), writes its link in the reply (after the design system step also the Design System page, `http://127.0.0.1:4600/?page=system`) and listens for your comments. `dfw studio status` prints both links again. `start`, `status` and `stop` act only on a Studio that serves this project folder, so a copied project (with the original's `.dfw/studio.json`) starts its own.

| In the Studio | How |
|---|---|
| Move around | scroll / space-drag (H), Cmd/Ctrl-scroll, pinch or +/- to zoom, 0 to 100%, Shift+1 fit, Shift+2 zoom to selection, F fullscreen, ? lists every shortcut |
| Pages | Design System, one page per module, Explorations, or **All pages** on one canvas |
| Compare ideas | the **Idea** menu beside **Theme**: side by side (opens by itself while there is something to choose), one idea alone, or all on the canvas. **Try it** opens an idea full-window; **Choose this one** and **Ask for something else** go to the agent at once, with your words. Nothing is approved by it. Works on a phone-sized window too |
| Select | click what you see: the click takes the innermost element under the pointer that means something, inside a component and its slots too, and a hover shows its outline and name first. The icon and the words of a button count as the button, a link laid over a whole card and decoration are passed over (they are in the menu of the right click); Cmd/Ctrl/Alt-click takes the exact element. Right-click (or a long press) lists everything under the pointer. A click on the empty ground of the page ends the selection; the whole page is the first row of **Layers** |
| Move the selection | the path at the top of the inspector (`app-shell › task-list › task-item › due date`): a click on a step selects it. Keys: Esc the parent, Enter the first child (or the text, when it is editable), Tab and Shift+Tab the next and previous element beside it; past the last one Tab goes on to the inspector, before the first one Shift+Tab goes to **Layers** |
| Inspect | layers, tokens in use, component + variant, "Go to master"; for a part of a component also which component it belongs to. The outline ends at the device frame and at a list that scrolls; an element scrolled out of sight is named without one |
| Edit directly | double-click text; change variant/size/props or spacing tokens in the inspector; Cmd/Ctrl+Z undoes (the newest 200 edits are kept) |
| Rearrange and resize | select an element with a `data-dfw-id`, then drag it among its flex/grid siblings (a blue line shows where it lands; the source is moved) or into an empty flex/grid container that has a `data-dfw-id` (dashed highlight), or drag its right or bottom edge (or the handle on it): in a grid the width snaps to a column span (`span 2 / 4`), elsewhere to a `size.*` token or 25/33/50/67/75/100%, and the height to a `min-height` spacing/size token. Keyboard: Alt+arrows move, Alt+Shift+arrows step the size, Alt+Shift+0 resets it to auto (so do double-clicking a handle and the inspector's "Reset size to auto"). There is no handle where a drag could not change the size: inline text, the only column of a grid, the width of a `flex: 1` item in a row. Resizes go to a `<style data-dfw-layout>` block in the screen with selectors that outrank class-based screen rules; in a narrower breakpoint frame they go inside `@media (max-width: <frame width>px)`, so they apply there and below. If a stronger rule (id selector, inline style, `!important`) still wins, the Studio names it. Slot content of a component (e.g. an app shell) can be rearranged; elements that only exist in a master are refused with a pointer to the master. Edits are refused once the design is approved (G2) |
| Clickable preview | **P** (or double-click a frame title) for full-window Present; **I** to interact on the canvas; ← → between screens. Present hides comment pins unless you press **Pins** (Shift+C) or comment |
| Comment | **C**, click an element at any depth (or the empty ground for the whole page), write (Cmd/Ctrl+Enter), then **Send to AI** when you are done (the agent gets the drafts at once; with nobody listening they wait in a queue). Each comment shows its status (sent, received, fixed); fixed comments appear under **To verify**, where you resolve or reopen them, and so do comments the agent answered without changing the design or asked you about (**Answered · your turn**): **That settles it** resolves one, **Reply** sends it back to the agent and to **Open** |
| Breakpoints and states | top-bar menus with checkboxes and **All** (default: all shown); only checked breakpoints/states get frames |
| Screenshot | top-bar camera: pick the screens to shoot (grouped by page, all checked by default, choice remembered), at the shown breakpoints/states and theme, to PNG in `.dfw/shots/studio/<time>/`; **Screenshot** in Present (also fullscreen): the screen being shown, saved and downloaded |
| Comment pins | click a pin to read the comment and its thread, and resolve or reopen it in place. **Shift+C** (or the **Pins** chip) cycles open → all → off; resolved comments are hidden by default |

## Comments that reach the agent

Comments you leave in the Studio are drafts until you press **Send to AI**, which wakes the agent at once: it keeps a background `dfw comments wait` running while you review, and hooks on your next message and before it stops are the safety net. The Studio shows whether the agent is **Listening**, **working on your comments** or **Not listening** (then **Copy request** gives you a line to paste in the chat), each comment's live status (sent → received → working → fixed, please verify, or answered, your turn), and you answer the agent's questions with **Reply**, without the terminal. You can review in [Penpot](#penpot) instead of the Studio.

## How the Studio follows the files

The Studio updates frames and comment status when files change. It polls modification times every 250 ms (every second with `DFW_STUDIO_WATCH=poll`), so it also works where file events are unreliable (network drives, WSL, Docker bind mounts). A changed design file is patched into the frame in place (no reload, scroll position kept; a frame whose scripts changed reloads). The frames near the view are patched first, three at a time; frames far off screen or on another page catch up when they come into view. With many screens the canvas keeps at most 48 frames loaded, the ones nearest the view (the selected frame always among them); the others show a placeholder and load again when you come near. While the agent edits, the canvas shows where: a dashed box and a cursor on the element it is about to edit (announced by the pre-tool-use hook through `.dfw/presence.json`), then a solid mark on what changed, which fades after a few seconds.

## The Design System page

The page is made from your tokens and masters, so it is always what the screens use. On the left is the list of contents: it stays in view, marks where you are, and finds a component by name (in a narrow window it is a menu at the top). First come the foundations, shown by what they are: the concept, colours with their role and contrast, type at its true size, spacing, shapes, icons and assets. Then the components, by group. Each is a card:

- its name and what it is for;
- its examples, each in a frame with its variant, size and state written on it. An example that is wider than its frame is cut off there and says so, and one that shows nothing says that too;
- "Use it" and "Do not";
- **For developers**, folded: props, the tokens it uses with their values, and its file. A link to a token opens the list of tokens at its row; on paper everything is open.

The list and its links work in every tool of the Studio; everywhere else a click selects or comments, as on a screen.

## What you can move and resize

Canvas drag and resize are constrained: you can reorder elements among their flex/grid siblings and resize with snapping to grid spans and tokens, but free-form absolute positioning is intentionally not supported (designs are responsive flow layouts that become real code). Dropping into a container works only for an empty flex/grid container with a `data-dfw-id`; other layout changes (new grid templates, nested containers, a component master's own layout) go through comments or the code. Colors and typography are changed in the design system (tokens or masters), by Claude or by hand.

## Only for you, on this machine

The Studio and the `dfw review` proxy serve the local user only. A request whose `Host` is not the server's own local address (Studio: `127.0.0.1:<port>` or `localhost:<port>`; review: `localhost`, `127.0.0.1` or `[::1]`) gets 403, and so does a write (any method other than GET, HEAD or OPTIONS) whose `Origin` is another site. Without this, a web page you visit could post comments the agent reads as yours, or edit design files. Opening them through another hostname, a tunnel or a reverse proxy therefore does not work.

## Comment on the running app

Review the running app (phase verify): `dfw review start --url http://localhost:5173` opens a local proxy (loopback only; HMR passes through; printed as `http://localhost:<port>/` for a localhost app so its login cookies still apply, and a strict CSP is extended only for the injected review scripts) with a **Comment** button (or Alt/Option+C; change it with `--shortcut <combo>` or `dfw config set review.shortcut <combo>`, `off` for the button only; never while typing in a field) on the app itself. Comments go to the same inbox as Studio comments, with the route, a screenshot, and the element's `file:line:col` when the project has [code-inspector-plugin](https://github.com/zh-lx/code-inspector) (MIT, dev builds only). dfw never adds that dependency silently: `dfw inspector setup` prints the pinned devDependency and the Vite/webpack/Next config change to show you; `--write` applies it after you agreed and keeps your original config as `<config>.dfw-backup` (other bundlers, and a config written as a function with a body: printed instructions). Without it, comments carry selector + text. `dfw review start`, `status` and `stop` act only on a review proxy that serves this project folder, so a copied project (with the original's `.dfw/review.json`) starts its own.

## Penpot

Penpot is an optional bridge; dfw's HTML and DTCG tokens stay the source of truth. No Penpot account token or cloud call is used.

- **Tokens.** `dfw tokens export --format penpot` writes a file for Penpot's Tokens panel (sets `base` + `themes/<name>`, themes, aliases); `dfw tokens import <file> [--dry-run]` brings Penpot token edits back with a diff summary (refused while the design is frozen). Token names `__proto__`, `constructor` and `prototype` are refused.
- **Boards.** `dfw penpot export` renders every screen x breakpoint (`.dfw/penpot/exports/` keeps the newest 20), and the **dfw bridge** Penpot plugin (served by the Studio on 127.0.0.1; `dfw penpot plugin` prints its URL) builds one board per screen x breakpoint, with `data-dfw-id` layer names, text layers, token-linked colours and component instances. **Update boards** redraws them in place after a fix.
- **Comments.** While the plugin panel is open, a new comment thread on a board reaches the agent like a Studio comment; its ack, fix or reply comes back as a `[dfw]` reply in the thread; resolving the thread accepts the fix and replying reopens it. The panel shows the same three states as the Studio: **Listening**, **working on your comments** or **Not listening**. Layer edits and token changes come back as dfw comments (`provider: "penpot"`) and a token diff when the designer presses Send (`dfw penpot import <changes.json>` for a downloaded file); dfw never overwrites its HTML from Penpot.
- **Penpot as the review canvas.** `dfw init --canvas penpot` (or `dfw config set review.canvas penpot`; the default is `studio`) turns on **Keep boards up to date automatically** in the panel: once the design has been quiet for 10 seconds, the panel sends the designer's pending edits to dfw, then updates the boards by itself. The design system page, states and themes are still reviewed in the Studio.
- **Which Penpot.** Only the origins in the global config may drive the bridge: `penpot.origins` (default `["https://design.penpot.app"]`; a self-hosted one with `dfw config set penpot.origins '["https://penpot.example.com"]' --global`). Every write of the plugin carries a token the Studio makes when it starts.

Mapping, data flow and limits: `core/workflow/references/penpot.md` and the job files it links.

Penpot is an optional bridge, not a second source of truth: Penpot edits return as comments for the agent to apply, not as HTML. The plugin follows Penpot's documented plugin API but is tested here on fixtures and a fake of that API only (no running Penpot in CI). Live comments need the plugin panel open; replies appear under the Penpot user who has it open.
