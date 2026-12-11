# Modifications by dfw-marketplace

This plugin is a copy of https://github.com/emilkowalski/skills at commit `f7ce8c02d6e3c8f0d980a44c57bcc41a40254349`, adapted at build time by the ops of `overlays/emil-design-eng.json` in the dfw-marketplace repository. Every upstream file not listed here is as upstream published it. Each changed Markdown file ends with a comment line that points at this file. `.claude-plugin/plugin.json`, `UPSTREAM.json` and this file are written by the build and are not upstream files.

- `skills/review-animations/SKILL.md`: frontmatter keys removed (disable-model-invocation). The Skill tool refuses skills with disable-model-invocation, so dfw and its visual-reviewer agent could not delegate motion reviews.
- `skills/review-animations/SKILL.md`: description replaced. Unlocked for delegation but kept narrow.
- `skills/pick-ui-library/SKILL.md`: frontmatter keys removed (disable-model-invocation). dfw's stack gate may delegate library suggestions.
- `skills/pick-ui-library/SKILL.md`: description replaced. Library choices are the user's decision in dfw.
- `skills/animate/SKILL.md`: description replaced. Keep motion within the approved stack.
