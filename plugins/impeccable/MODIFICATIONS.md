# Modifications by dfw-marketplace

This plugin is a copy of https://github.com/pbakaus/impeccable at commit `c4cd1924c389f68d37c687d9c2bbf13f12547c41`, adapted at build time by the ops of `overlays/impeccable.json` in the dfw-marketplace repository. Every upstream file not listed here is as upstream published it. Each changed Markdown file ends with a comment line that points at this file. `.claude-plugin/plugin.json`, `UPSTREAM.json` and this file are written by the build and are not upstream files.

- `skills/impeccable/SKILL.md`: description replaced. Upstream claims design/redesign of anything; dfw routes it to its domain (critique/audit/refine).
- `skills/impeccable/SKILL.md`: text replaced. pin creates bare /<command> shortcuts outside the plugin namespace.
- `skills/impeccable/SKILL.md`: text replaced. `hooks on` writes hook entries into settings files; dfw provides a controlled check hook instead.
- `skills/impeccable/reference/hooks.md`: file written by dfw-marketplace. The upstream page is a full guide to `hooks on`, which writes hook entries into host settings (also ~/.claude/settings.json). dfw strips the hooks, so the page is replaced by a note that they must not be enabled.
- `skills/impeccable/SKILL.md`: text replaced. Upstream's hooks reference says `context` restores missing hook entries when local consent exists. The shipped text does not show that IMPECCABLE_HOOK_DISABLED=1 stops that write, so the instruction is bounded in words.
- `skills/impeccable/reference/doctor.md`: text replaced. `doctor --fix` can rewrite hook entries in host settings without asking; dfw forbids enabling or repairing Impeccable hooks.
- `skills/impeccable/scripts/impeccable`: text replaced. Applies the approved privacy defaults to every invocation, including ones the model runs from the skill text.
- `skills/impeccable/scripts/impeccable.cmd`: text replaced. Windows twin of the sh launcher defaults; after setlocal so they reach the engine process without leaking into the caller shell.
