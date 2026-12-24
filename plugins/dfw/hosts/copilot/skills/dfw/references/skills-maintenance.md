# Skill maintenance (external skills)

External skills are vendored, commit-pinned copies built from the dfw-marketplace repository. The repository path is in the global config (`dfw config get marketplaceRepo`; set it with `dfw setup --marketplace-repo <path>`). Work happens there, delegated to the `skill-steward` agent.

| Request | Command (run in the marketplace repo) |
|---|---|
| Status | `node scripts/skills.mjs status` |
| Check upstream for updates | `node scripts/skills.mjs check` |
| Prepare an update (no changes applied) | `node scripts/skills.mjs propose <id> [--to <sha>]` -> report in `reports/proposals/` |
| Apply after the user approves | `node scripts/skills.mjs apply <id> --to <sha>` (the commit of the approved proposal report; builds, updates the lock, validates, logs history; a failure leaves everything as it was) |
| Roll back | `node scripts/skills.mjs rollback <id> [--to <sha>]` |
| History | `node scripts/skills.mjs history [id]` |
| Record known conflict-lint lines | `node scripts/skills.mjs baseline` (adds entries without a reason to `registry/conflict-baseline.json`; a person writes each `why`) |
| Remove baseline entries that match nothing | `node scripts/skills.mjs baseline --prune <plugin>` (only when the previous pin is no longer a rollback point) |
| Validate everything | `npm run validate` |

## Rules
1. Never apply an update without the user's approval. Present the proposal report: changed descriptions (trigger scope), added/removed files, **new or changed executable code and hooks (security-relevant)**, broken references used by dfw, new stack-imposing or conflicting instructions, size change.
2. A proposal with blocking issues is not applied. Blocking: broken references, an overlay op that no longer applies, new hooks, a new line of a kind the conflict lint checks (settings, hooks, paid services, telemetry, writing DESIGN.md or PRODUCT.md, installing a dependency, a ruled-out Impeccable command or its new-work flow, stack detection or `--persist` in UI UX Pro Max), a skill or agent that the dfw workflow text does not name, a file over its recorded size limit. Fix it and the pin in one change, locally: edit `overlays/<id>.json`, or add the entry the report prints to `registry/conflict-baseline.json` with a reason the user gave, run `propose` again until it is not blocked, then `apply`, and commit the overlay or baseline together with the lock and the rebuilt plugin. An op for text that exists only at the new pin cannot be committed first: at the old pin it matches nothing and the build stops.
3. After applying: commit in the marketplace repo (ask before committing/pushing), then the user runs `dfw install` (updates the marketplace and plugins for every installed host) and restarts GitHub Copilot.
4. Rollback restores the previous lock entry and rebuilds; commit it the same way. After an update that changed an overlay, or after a `baseline --prune`, the old pin may no longer build or validate: revert the commit of the update instead (lock, overlays and baseline together), then `npm run build`.
5. Do not edit vendored files under `plugins/<vendored>/` by hand; change `overlays/<id>.json` and rebuild. `plugins/dfw` is generated too: edit `core/` or `adapters/<host>/`.
6. An update that was stopped (Ctrl-C, a killed process) before it changed the lock left the old pin. If it was stopped while the plugin folder was being replaced, `plugins/<plugin>` can be missing or hold the new pin: `npm run build` restores it from the lock. When the overlay is already edited for the new pin, that build stops on the overlay op: run the same `apply` again, or drop the update with the commands below. One stopped after the lock changed left the new pin in place, not validated and not in the history. Finish it with the same `apply <id> --to <sha>` (it validates and records it, or undoes it), or drop it with these two commands, which keep your overlay and baseline edits: `git checkout -- registry/skills.lock.json plugins/<plugin> .claude-plugin/marketplace.json .github/plugin/marketplace.json THIRD_PARTY_NOTICES.md`, then `git clean -fd -- plugins/<plugin>`. For the first pin of a new skill, whose folder was never committed, the first command cannot name `plugins/<plugin>`: run `git checkout -- registry/skills.lock.json .claude-plugin/marketplace.json .github/plugin/marketplace.json THIRD_PARTY_NOTICES.md`, then `git clean -fd -- plugins/<plugin>`; your new entry in `registry/skills.json` is kept. `rollback <id> --to <old sha>` works only when the overlays fit the old pin: put the old overlay back first.
