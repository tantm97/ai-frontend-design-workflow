# Places, versions and git

[Back to the README](../README.md). This page is for the person who keeps a design in git with others: where the files are, how a version is approved, opened again and found again, and what happens in a merge.

## The design in another folder

`paths` in `.dfw/config.json` says where the design folder is, and where PRODUCT.md and DESIGN.md are:

```
dfw config set paths.design ui/design    any folder below the project; the default is design
dfw config set paths.docs docs           . (the default), docs or .agents/context
```

The two documents stay together, in one of these three folders, because Impeccable looks for them nowhere else. Set the places before `dfw init`, or later while the design is a draft: move the files yourself (`mkdir ui`, then `git mv design ui/design`), then run the command; it moves nothing and refuses while the old folder still has the design, or while the Studio runs. A locked design does not move: `dfw reopen` first. An approval records where the design was, so the write gate protects that place even when a merge or a hand edit changes the config; the commands then stop and print the way back. Approved versions stay readable from their old place. A name with accents needs each letter and its accent as one character; the command says so when it is not. Wherever this page says `design/`, read your folder.

Everybody on such a project needs dfw 0.9.0 or later. An older dfw stops in its commands and says that it is too old, but **its hook does not protect the design at another place**. Once a version was approved there, this stays so, also when you move the folder back. `.dfw/` itself always stays at the root of the project.

## Code in another repository

Put a `.dfw/link.json` in the code repository, with the path to the design project relative to the folder that holds `.dfw`, written with `/`:

```json
{ "schema": 1, "design": "../shop-design" }
```

`dfw status`, `dfw handoff` and `dfw verify` then work on that design project, from any folder of the code repository, and name it on stderr. They write nothing into the code repository. Every other command, and every hook, leaves the link alone: to work on the design, run the command in its project or with `--root`.

## Approved versions and git

`dfw approve G2` writes the lock and the change log and copies nothing, so commit `design/`, `.dfw/` and the product docs after each approval; the command prints the line to run. `dfw reopen` checks that the approved version is in a commit of the branch and refuses otherwise. `--accept-lost` opens it anyway and records that the version was given up. `dfw reopen --screens <id>[,<id>] --reason <why>` opens only the files that belong to these screens alone: the rest stays locked, the phase stays, and `dfw approve G2` refuses when anything else changed since the last approval. `--shared` also opens tokens, styles, components, PRODUCT.md and DESIGN.md and names the other screens that use the components, but not `design/assets/`: a new picture goes into the folder of the opened screen, and changing one that others may show needs the whole design. Run it again to open more; without `--screens` and `--shared` it opens everything. An older dfw treats such a design as locked.

When a small fix was made in the app first, `dfw reopen --screens <id> --catch-up --reason <why>` opens the same files and records that the design of these screens follows the app. dfw draws nothing: the agent draws the screens again after pictures of the app. It approves nothing either. The question before `dfw approve G2` names these screens and says that the drawn pages become the approved design, not the app; dfw does not compare the two. The change log then says "Caught up with the implementation" for each of them of which a file, a component, a token or a style changed. `dfw status --json` lists them under `design.catchUp` until the approval.

- **Variants that were not chosen.** `dfw approve G2` lists the other variants of the screens with an `approvedVariant` and the direction explorations (`_` screens). With `--prune` it deletes them before it locks the design, and only when the last commit has each of them and `design/design.json` as they are, so git can give them back. A file stays when a comment on it is not closed, when it is not in `design/screens/`, or when a file that stays, the manifest or one of the product docs has its file name (`b.html`, in whatever folder) or cannot be read as text; the output says why. Three things are not seen: a link that a script puts together from pieces (git has the file); a file you save in the very moment before the deletion; and text that a clean filter of git leaves out of the commit. The last two are then lost, so save nothing in `design/` while the command runs, and do not use `--prune` with such a filter.
- **Formatters.** A formatter that rewrites `design/` when you commit changes the approved files: `dfw verify-snapshot` then reports them and `reopen` does not find the version. Format before you approve, or keep `design/` out of the formatter.
- **Links.** An approval covers only files that are in the design itself: `dfw approve G2` refuses a symbolic link in `design/`, or in the place of `design/` itself or of one of the two product docs. Put a copy there. When `design/` is made a link after the approval, the write gate protects the folder it leads to as well. When that folder lies outside the project, a write to it from a session in another project is not seen. In a design that was approved with a link, `dfw verify-snapshot`, `dfw check` and `dfw handoff` report the link; `dfw reopen`, replace it and approve again.
- **Merging.** Two branches that both approved a version conflict in the lock. Keep either side, then `dfw reopen` and approve the merged design; it gets a free number. `design/CHANGELOG.md merge=union` in `.gitattributes` keeps the entries of both sides.
- **An earlier version.** `dfw verify-snapshot v1` looks for v1 in the commits and prints a folder with its files (in `.dfw/cache/`, which git ignores and you may delete), also when the project was in another folder of the repository then; `dfw handoff v1` writes its handoff. `dfw doctor` lists the versions that cannot be read back.
- **Squash merges and amended commits.** A squash merge keeps only the last approved version in the history of the target branch, and `git commit --amend` drops what the commit had before. The versions that are gone keep their entry in the change log only. If every version must stay, merge without squashing, or tag the commits that hold them.
- **Projects of dfw 0.6** go on without a command of their own: dfw reads the lock in the old copy, the next approval writes the new one, and the old `design/approved/vN/` folders stay until you remove them: `dfw migrate` prints the `git rm` command for those git can give back, and deletes nothing. Everybody on a project upgrades together: dfw 0.6 does not stop at the new lock, and 0.7 cannot make it. On a project approved with 0.7.0, 0.6 reopens the design without looking whether the approved version is committed, so an uncommitted one can be lost for good, and its handoff is written without a check.

## Settings

Configuration layers: plugin defaults < `~/.config/dfw/config.json` < `.dfw/config.json` < `.dfw/config.local.json`; explicit decisions in `.dfw/decisions.jsonl` take precedence when the orchestrator applies rules.

`gate.*` settings and what they cannot do are in [What the locks protect](locks.md).

Schemas: `plugins/dfw/schemas/`.

`env` in a project's `.dfw/config.json` or `.dfw/config.local.json` is limited to `NO_COLOR`, `FORCE_COLOR`, `TZ`, `LANG` and `LC_ALL`; other keys are ignored with a warning, so an opened repository cannot switch telemetry back on or choose what dfw runs. Set anything else in the global config (`dfw config set env.<NAME> <value> --global`).

## For other tools

`dfw status --json` says where a design stands: `phase`, `mode`, `active`, `gates`, `design` (the version in work, the last approved one, what is open for changes) and `next`; with `--screens` also every screen with its links and marks. `schemas/status.schema.json` says which keys stay as they are; build on these, not on `.dfw/state.json`.
