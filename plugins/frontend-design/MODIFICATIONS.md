# Modifications by dfw-marketplace

This plugin is a copy of https://github.com/anthropics/skills at commit `2c5958ecac7cee2b583967a2c4981d0f4a75c579`, adapted at build time by the ops of `overlays/frontend-design.json` in the dfw-marketplace repository. Every upstream file not listed here is as upstream published it. Each changed Markdown file ends with a comment line that points at this file. `.claude-plugin/plugin.json`, `UPSTREAM.json` and this file are written by the build and are not upstream files.

- `skills/frontend-design/SKILL.md`: description replaced. Upstream triggers on any new UI; dfw's router decides when it loads so it does not compete with the workflow.
