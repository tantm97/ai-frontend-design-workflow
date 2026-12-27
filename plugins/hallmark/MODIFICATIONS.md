# Modifications by dfw-marketplace

This plugin is a copy of https://github.com/nutlope/hallmark at commit `04977e15f3dfd6ee4b74c887dac3eb52665d6c92`, adapted at build time by the ops of `overlays/hallmark.json` in the dfw-marketplace repository. Every upstream file not listed here is as upstream published it. Each changed Markdown file ends with a comment line that points at this file. `.claude-plugin/plugin.json`, `UPSTREAM.json` and this file are written by the build and are not upstream files.

- `skills/hallmark/SKILL.md`: description replaced. Upstream fires on any new build; in dfw it leads marketing surfaces only.
- `skills/hallmark/SKILL.md`: text replaced. Installed as a plugin, the placeholder must resolve to the real skill directory.
- `skills/hallmark/scripts/install-hook.mjs`: file removed. install-hook.mjs writes a hook into Claude Code settings; upstream hooks are never installed from dfw-marketplace (dfw policy R10). lint-hook.mjs is only that hook.
- `skills/hallmark/scripts/lint-hook.mjs`: file removed. install-hook.mjs writes a hook into Claude Code settings; upstream hooks are never installed from dfw-marketplace (dfw policy R10). lint-hook.mjs is only that hook.
- `skills/hallmark/references/flow.md`: text replaced. The line told the model to run the settings-writing hook installer.
- `skills/hallmark/references/flow.md`: text replaced. Same: the harness table must not point at the removed hook installer.
- `skills/hallmark/references/comp.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/references/direction.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/references/fonts.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/references/gates.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/references/imagery.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/references/redesign.md`: text replaced. Same placeholder as in SKILL.md: left as is, `node <skill-dir>/...` is a shell redirect and fails.
- `skills/hallmark/scripts/sloplint.mjs`: text replaced. sloplint reads every --font-* custom property as a font family (the Tailwind names); dfw's tokens also write --font-size-*, --font-weight-*, --font-leading-*, --font-tracking-* and --font-eyebrow-*, so gate 37 reported '28 font families: dm sans, newsreader, jetbrains mono, 11px, 12px, ...'. A value that is a number, a length or a keyword is not a family.
- `skills/hallmark/scripts/sloplint.mjs`: text replaced. The family count of gates 1 and 37 skips the --font-* tokens that are not families (see the op on firstFamily): without it every size token counted as one more family.
- `skills/hallmark/SKILL.md`: text replaced. R2, R3, R4, R8, R9: the agent reads the rulings before the text they overrule.
- `skills/hallmark/SKILL.md`: text replaced. R2: a root DESIGN.md outranked everything, also a decision of the user.
- `skills/hallmark/SKILL.md`: text replaced. R9: a key in the environment was the signal that starts the paid comp step.
- `skills/hallmark/SKILL.md`: text replaced. R2: the page writes a root design.md.
- `skills/hallmark/SKILL.md`: text replaced. R2, R9: the run offered to write a root design.md, and the comp step started on a key alone.
- `skills/hallmark/references/design-md.md`: text replaced. R2: the page writes design.md and refreshes the Exports of an existing one.
- `skills/hallmark/references/redesign.md`: text replaced. R2: a redesign of several pages wrote a root design.md.
- `skills/hallmark/references/export-formats.md`: text replaced. R2: the page was loaded to refresh an existing design.md.
- `skills/hallmark/references/flow.md`: text replaced. R9: the comp step started on a key alone.
- `skills/hallmark/references/comp.md`: text replaced. R9: the page was loaded because a key is set.
- `skills/hallmark/references/comp.md`: text replaced. R9: a paid image could start without the user's request.
- `skills/hallmark/references/imagery.md`: text replaced. R9: a paid image could start without the user's request.
- `skills/hallmark/SKILL.md`: text replaced. R3: the agent picked the theme.
- `skills/hallmark/SKILL.md`: text replaced. R3: the agent picked the theme.
- `skills/hallmark/references/gates.md`: text replaced. R4, R8: the bans on style were absolute.
- `skills/hallmark/references/gates.md`: text replaced. R2: Hallmark writes no design.md.
- `skills/hallmark/references/redesign.md`: text replaced. R2: there is no design.md of Hallmark.
- `skills/hallmark/scripts/sloplint.mjs`: text replaced. R2: Hallmark writes no design.md.
- `skills/hallmark/scripts/theme.mjs`: text replaced. R3: the output told the agent to pick the theme.
