# Building pages in parallel (concepts, step 4)

Goal: independent pages built at the same time by `dfw:screen-builder` agents, with every screen rendered and checked as if you had built it.

Skills (budget): the concepts budget (`references/phase-concepts.md`). A builder's limit is in its own file; name one extra skill in its brief only when its page needs it.

Exit: every report handled; `dfw lint` and the layout check below ran over every screen the builders wrote, with no MUST left.

## Before you start the builders

The blueprints are agreed (step 2). Do this right before you start the agents:

1. **Complete the manifest.** In `design/design.json`, give every screen they will build its `variants` entries: `{"id": "a", "label": "A", "file": "screens/<id>/a.html"}`. The layout check and `dfw shoot` render only files the manifest names, and a builder may not edit it.
2. **Build every missing master** the blueprints need, the `page` master of their `layout` included (step 3).
3. **Leave the findings the entries cause.** Until the builders have written the files, the edit hook and `dfw lint` report a MUST `manifest-file-missing` for these entries. That one is expected and their files clear it: never remove the entries or write empty files. The check at the end of your turn also renders screens a builder is still writing: leave its findings on those screens to the builder.

## The brief

Start one `dfw:screen-builder` for each page you do not build yourself, all **in the same message** (background). Give each: page id, its screens + states + breakpoints, the PRODUCT.md workflow excerpt, DESIGN.md principles, `dfw system list` output, content rules (realistic Vietnamese/English data, edge cases), and "write only design/screens/<these screens>/".

## After they return

1. **A missing component:** add the master or variant in `design/system/components/` yourself, then finish that screen or send its builder back to it. Never style the piece inside the screen.
2. **An extra variant:** add its entry to the manifest, or delete its file when it offers the user no real choice.
3. **A screen "not verified":** supply what the report says is missing (the entry, the file, the browser); the next step checks it.
4. **Check every screen yourself:** `dfw lint`, then `dfw layout check --screen <every screen they wrote, comma-separated> --states`. Do not count on the checks at the end of a turn: none runs for a subagent. Fix every MUST. A `could not render` line means that file was not checked, and an id the manifest does not have is skipped without a word: copy the ids from `design.json`.
5. **Read the list of files in each report.** A file outside the builder's own screens: read it, and undo the change if it is wrong. Nothing but the report shows this.
