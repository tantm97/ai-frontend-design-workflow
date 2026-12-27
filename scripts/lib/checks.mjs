// Compatibility checks for built plugins: cross-references used by dfw,
// "no upstream hooks" invariant, and conflict lint of upstream instructions.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { REPO_ROOT, RETIRED_PLUGINS, MODIFICATIONS, loadRegistry, readJson, listFiles, releaseRepo, rootDefaults } from './build.mjs';
import { split, topLevelKeys } from './frontmatter.mjs';
import { releaseTargets } from '../crate-licenses.mjs';

/** Skills and agents a plugin directory provides, where its Claude Code manifest says they are. */
export function provided(pluginDir) {
  const pj = fs.existsSync(path.join(pluginDir, '.claude-plugin', 'plugin.json'))
    ? readJson(path.join(pluginDir, '.claude-plugin', 'plugin.json'))
    : {};
  const skillsRoot = path.join(pluginDir, pj.skills || 'skills');
  const skills = fs.existsSync(skillsRoot)
    ? fs.readdirSync(skillsRoot).filter((d) => fs.existsSync(path.join(skillsRoot, d, 'SKILL.md')))
    : [];
  // `agents`: a folder, or a list of .md files (the dfw plugin lists its files one by one).
  const agentsDir = path.join(pluginDir, typeof pj.agents === 'string' ? pj.agents : 'agents');
  const files = Array.isArray(pj.agents)
    ? pj.agents.map((f) => path.join(pluginDir, f)).filter((f) => fs.existsSync(f))
    : fs.existsSync(agentsDir)
      ? fs.readdirSync(agentsDir).map((f) => path.join(agentsDir, f))
      : [];
  const agents = files
    .filter((f) => f.endsWith('.md'))
    .map((f) => {
      const m = fs.readFileSync(f, 'utf8').match(/^name:\s*(\S+)/m);
      return m ? m[1] : path.basename(f).replace(/\.md$/, '');
    });
  return { skills, agents };
}

/** A `plugin:name` reference in dfw's text (word-bounded: `a:b-c` does not name `a:b`). */
const XREF = /\b([a-z][a-z0-9-]+):([a-z][a-z0-9-]+)\b/g;

function dfwTextFiles(pluginsRoot) {
  const dfw = path.join(pluginsRoot, 'dfw');
  return listFiles(dfw)
    .filter((r) => /\.(md|mjs|json)$/.test(r) && !r.startsWith('templates/'))
    .map((r) => ({ rel: `plugins/dfw/${r}`, text: fs.readFileSync(path.join(dfw, r), 'utf8') }));
}

/**
 * Cross-reference check: every `plugin:skill` named by dfw must exist, and every
 * file listed in registry/xref.json must exist in the built plugin.
 */
export function xrefCheck({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT, overrides = {} } = {}) {
  const registry = readJson(path.join(root, 'registry', 'skills.json'));
  const names = new Set([...registry.skills.map((s) => s.plugin), 'dfw']);
  const dirOf = (plugin) => overrides[plugin] || path.join(pluginsRoot, plugin);
  const errors = [];
  const cache = {};
  const prov = (p) => (cache[p] ||= provided(dirOf(p)));
  for (const { rel, text } of dfwTextFiles(pluginsRoot)) {
    for (const m of text.matchAll(XREF)) {
      const [, plugin, item] = m;
      if (!names.has(plugin)) continue;
      const p = prov(plugin);
      if (!p.skills.includes(item) && !p.agents.includes(item)) {
        errors.push(
          `${rel}: references ${plugin}:${item}, which ${plugin} does not provide (skills: ${p.skills.join(', ') || 'none'}; agents: ${p.agents.join(', ') || 'none'}).`,
        );
      }
    }
  }
  const xref = readJson(path.join(root, 'registry', 'xref.json'));
  for (const [plugin, files] of Object.entries(xref.requiredFiles)) {
    for (const f of files) {
      if (!fs.existsSync(path.join(dirOf(plugin), f))) errors.push(`registry/xref.json: ${plugin}/${f} is required by dfw but missing.`);
    }
  }
  // Reference-mode skills: every references/*.md named in its SKILL.md must exist.
  for (const s of registry.skills.filter((x) => x.mode === 'reference')) {
    const skillMd = path.join(dirOf(s.plugin), 'skills', s.plugin, 'SKILL.md');
    if (!fs.existsSync(skillMd)) continue;
    for (const m of fs.readFileSync(skillMd, 'utf8').matchAll(/`((?:references|scripts)\/[\w./-]+)`/g)) {
      if (!fs.existsSync(path.join(path.dirname(skillMd), m[1]))) errors.push(`${s.plugin}/SKILL.md names ${m[1]}, which is missing.`);
    }
  }
  return errors;
}

/** Vendored plugins must not ship hooks (plugin hooks.json or SKILL.md frontmatter hooks). */
export function hooksCheck({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT, only } = {}) {
  const registry = readJson(path.join(root, 'registry', 'skills.json'));
  const errors = [];
  for (const s of registry.skills) {
    if (only && !only.includes(s.plugin)) continue;
    const dir = path.join(pluginsRoot, s.plugin);
    if (!fs.existsSync(dir)) continue;
    if (fs.existsSync(path.join(dir, 'hooks'))) errors.push(`${s.plugin}: ships a hooks/ directory (hooks must be stripped).`);
    const pj = path.join(dir, '.claude-plugin', 'plugin.json');
    if (fs.existsSync(pj) && readJson(pj).hooks) errors.push(`${s.plugin}: plugin.json declares hooks.`);
    for (const rel of listFiles(dir).filter((r) => r.endsWith('SKILL.md') || r.startsWith('agents/'))) {
      const text = fs.readFileSync(path.join(dir, rel), 'utf8');
      if (split(text).has && topLevelKeys(text).includes('hooks')) errors.push(`${s.plugin}/${rel}: frontmatter declares hooks.`);
    }
  }
  return errors;
}

/** The checks a proposal runs on a built candidate; named when a half-built one is not checked. */
export const CONTENT_CHECKS = 'hooks, leftovers, cross references, named parts, size, conflict lint';

/** The conflict-lint rules, and the hits recorded as known (registry/conflict-baseline.json). */
export const STACK_LINT = path.join('registry', 'stack-lint.json');
export const CONFLICT_BASELINE = path.join('registry', 'conflict-baseline.json');
/** A rule without a level is strict: a new hit is an error until someone decides otherwise. */
const levelOf = (rule) => (rule.level === 'warn' ? 'warn' : 'error');
const sha256 = (text) => createHash('sha256').update(text).digest('hex');
const blank = (v) => typeof v !== 'string' || !v.trim();
/** What matches one baseline entry: the rule, the place and the whole line, never the line number. */
const hitKey = (h) => [h.rule, h.plugin, h.file, h.sha256].join('\n');

/** The line as a reader sees it in a report or in the baseline: whole when short, else the text around the match. */
function excerpt(line, at, length) {
  if (line.length <= 300) return line;
  const from = Math.max(0, at - 120);
  const to = Math.min(line.length, at + length + 120);
  return `${from > 0 ? '…' : ''}${line.slice(from, to)}${to < line.length ? '…' : ''}`;
}

/**
 * Lint upstream instruction text for stack-imposing or risky instructions. One hit per rule and
 * line: the rule, the place, the matched words, the text around them and the hash of the whole
 * trimmed line. A rule with `plugins` reads only those plugins. MODIFICATIONS.md is dfw's own file.
 */
export function conflictLint({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT, only } = {}) {
  const rules = readJson(path.join(root, STACK_LINT)).rules.map((r) => ({ ...r, re: new RegExp(r.pattern, r.flags || 'i') }));
  const registry = readJson(path.join(root, 'registry', 'skills.json'));
  const hits = [];
  for (const s of registry.skills) {
    if (only && !only.includes(s.plugin)) continue;
    const dir = path.join(pluginsRoot, s.plugin);
    const mine = rules.filter((r) => !r.plugins || r.plugins.includes(s.plugin));
    for (const rel of listFiles(dir).filter((r) => r.endsWith('.md') && r !== MODIFICATIONS)) {
      const lines = fs.readFileSync(path.join(dir, rel), 'utf8').split('\n');
      lines.forEach((raw, i) => {
        const line = raw.trim();
        for (const r of mine) {
          const m = r.re.exec(line);
          if (!m) continue;
          hits.push({
            rule: r.id,
            level: levelOf(r),
            plugin: s.plugin,
            file: rel,
            line: i + 1,
            match: m[0],
            text: excerpt(line, m.index, m[0].length),
            sha256: sha256(line),
            note: r.note,
          });
        }
      });
    }
  }
  return hits;
}

/** The baseline file of `root` (no file: no known hits). */
export function readBaseline(root = REPO_ROOT) {
  const file = path.join(root, CONFLICT_BASELINE);
  if (!fs.existsSync(file)) return { hits: [] };
  // People write this file by hand: a slip names the file, not only a position.
  let baseline;
  try {
    baseline = readJson(file);
  } catch (e) {
    throw new Error(`${CONFLICT_BASELINE} is not valid JSON (${e.message}); fix it by hand, then run the command again.`, { cause: e });
  }
  if (!Array.isArray(baseline?.hits))
    throw new Error(`${CONFLICT_BASELINE} needs a "hits" list; fix it by hand, then run the command again.`);
  return baseline;
}

/** Hits grouped by baseline key, with the number of equal lines and the first place. */
function groupHits(hits) {
  const groups = new Map();
  for (const h of hits) {
    const g = groups.get(hitKey(h));
    if (g) g.copies += 1;
    else groups.set(hitKey(h), { hit: h, copies: 1 });
  }
  return groups;
}

const entryName = (e) => `${e.rule} ${e.plugin}/${e.file} "${String(e.text ?? '').slice(0, 80)}"`;
const allowed = (e) => (Number.isInteger(e.count) && e.count > 0 ? e.count : 1);

/**
 * Compare lint hits with the baseline. A hit without an entry (or one more copy than its entry's
 * count) is an error for a rule of level error and a warning otherwise. An entry needs a reason;
 * `pending` names the change that will adapt a line that contradicts a ruling. An entry that
 * matches nothing is a warning. `plugins` limits the entries to those plugins (a proposal judges
 * one candidate).
 */
export function conflictBaselineCheck(hits, baseline, { plugins } = {}) {
  const errors = [];
  const warnings = [];
  const entries = (baseline.hits || []).filter((e) => !plugins || plugins.includes(e.plugin));
  const byKey = new Map();
  for (const e of entries) {
    const name = entryName(e);
    if (byKey.has(hitKey(e)))
      errors.push(
        `conflict-lint baseline: two entries for one line (${entryName(byKey.get(hitKey(e)))} and ${name}); keep one and set its count.`,
      );
    else byKey.set(hitKey(e), e);
    if (blank(e.why)) errors.push(`conflict-lint baseline: ${name} has no reason; write its "why" in ${CONFLICT_BASELINE}.`);
    if (e.pending !== undefined && blank(e.pending))
      errors.push(`conflict-lint baseline: ${name} has an empty "pending"; name the change or issue that will adapt the line.`);
    if (e.count !== undefined && !(Number.isInteger(e.count) && e.count > 0))
      errors.push(`conflict-lint baseline: ${name} has count ${JSON.stringify(e.count)}; it must be a whole number of 1 or more.`);
  }
  const groups = groupHits(hits);
  const fresh = [];
  for (const [key, g] of groups) {
    const have = byKey.has(key) ? allowed(byKey.get(key)) : 0;
    if (g.copies <= have) continue;
    const h = g.hit;
    fresh.push({ ...h, copies: g.copies, recorded: have, pending: byKey.get(key)?.pending });
    const more = have ? ` (${g.copies} copies, the baseline records ${have})` : g.copies > 1 ? ` (${g.copies} copies)` : '';
    const text = `conflict-lint ${h.rule}: ${h.plugin}/${h.file}:${h.line}${more} matched "${h.match}" in "${h.text}" (${h.note})`;
    if (h.level === 'error')
      errors.push(
        `${text} Fix: an overlay op in overlays/ that rewrites the line, or an entry with a reason in ${CONFLICT_BASELINE} (node scripts/skills.mjs baseline adds it without the reason).`,
      );
    else warnings.push(text);
  }
  const known = new Map();
  const pending = new Map();
  for (const [key, e] of byKey) {
    const copies = groups.get(key)?.copies || 0;
    if (copies < allowed(e)) {
      const part = copies ? ` (${copies} of ${allowed(e)} copies)` : '';
      warnings.push(
        `conflict-lint baseline: ${e.rule} ${e.plugin}/${e.file} is not found at this pin (no longer, or not yet)${part}. Keep it while the previous pin of ${e.plugin} may be rolled back to, or while its update is being prepared; then node scripts/skills.mjs baseline --prune ${e.plugin}`,
      );
    }
    if (!copies) continue;
    known.set(e.rule, (known.get(e.rule) || 0) + Math.min(copies, allowed(e)));
    if (!blank(e.pending)) pending.set(e.pending.trim(), (pending.get(e.pending.trim()) || 0) + 1);
  }
  for (const [target, n] of pending)
    warnings.push(`conflict-lint baseline: ${n} pending entr(ies) contradict a ruling and wait for ${target}`);
  return { errors, warnings, known, pending, fresh };
}

/**
 * The baseline entries a maintainer has to add or replace for these new hits: one per key, no
 * reason. One more copy of a pending line keeps its `pending`: it still contradicts the ruling.
 */
export function readyEntries(fresh) {
  return fresh.map((h) => ({
    replaces: h.recorded > 0,
    entry: {
      rule: h.rule,
      plugin: h.plugin,
      file: h.file,
      text: h.text,
      match: h.match,
      sha256: h.sha256,
      ...(h.copies > 1 ? { count: h.copies } : {}),
      why: '',
      ...(h.pending === undefined ? {} : { pending: h.pending }),
    },
  }));
}

/** `plugin:name` pairs the dfw plugin's text names (the pattern of xrefCheck). */
function namedParts(pluginsRoot) {
  const named = new Set();
  for (const { text } of dfwTextFiles(pluginsRoot)) for (const m of text.matchAll(XREF)) named.add(`${m[1]}:${m[2]}`);
  return named;
}

/**
 * A vendored plugin ships only skills and agents the dfw workflow text names as `<plugin>:<name>`.
 * `overrides` gives another folder for a plugin (a candidate); `dfwRoot` holds the built dfw plugin.
 */
export function unnamedCheck({
  pluginsRoot = path.join(REPO_ROOT, 'plugins'),
  root = REPO_ROOT,
  only,
  overrides = {},
  dfwRoot = pluginsRoot,
} = {}) {
  const registry = readJson(path.join(root, 'registry', 'skills.json'));
  const named = namedParts(dfwRoot);
  const errors = [];
  for (const s of registry.skills) {
    if (only && !only.includes(s.plugin)) continue;
    const dir = overrides[s.plugin] || path.join(pluginsRoot, s.plugin);
    if (!fs.existsSync(dir)) continue;
    const p = provided(dir);
    for (const [kind, names] of [
      ['skill', p.skills],
      ['agent', p.agents],
    ])
      for (const name of names)
        if (!named.has(`${s.plugin}:${name}`))
          errors.push(
            `${s.plugin}: ships the ${kind} "${name}", which no dfw workflow text names as ${s.plugin}:${name}. Name a use for it in core/workflow, or stop including it (registry/skills.json).`,
          );
  }
  return errors;
}

/**
 * A vendored file with a recorded size limit (registry/xref.json `maxBytes`) stays at or under it.
 * A limit that cannot be checked (no such plugin, no such file, no number) is an error, not a pass.
 */
export function sizeCheck({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT, only, overrides = {} } = {}) {
  const limits = readJson(path.join(root, 'registry', 'xref.json')).maxBytes || {};
  const vendored = new Set(readJson(path.join(root, 'registry', 'skills.json')).skills.map((s) => s.plugin));
  const errors = [];
  for (const [plugin, files] of Object.entries(limits)) {
    if (only && !only.includes(plugin)) continue;
    if (!vendored.has(plugin)) {
      errors.push(`registry/xref.json maxBytes: "${plugin}" is not a vendored plugin; its size limits were not checked.`);
      continue;
    }
    const dir = overrides[plugin] || path.join(pluginsRoot, plugin);
    if (!fs.existsSync(dir)) continue; // vendoredChecks reports a plugin that is not built
    for (const [rel, limit] of Object.entries(files)) {
      const file = path.join(dir, rel);
      if (!(Number.isInteger(limit?.bytes) && limit.bytes > 0)) {
        errors.push(`registry/xref.json maxBytes: ${plugin}/${rel} needs "bytes", a whole number of 1 or more; its size was not checked.`);
        continue;
      }
      if (!fs.existsSync(file)) {
        errors.push(`registry/xref.json maxBytes: ${plugin}/${rel} does not exist; its size was not checked.`);
        continue;
      }
      const size = fs.statSync(file).size;
      if (size > limit.bytes)
        errors.push(`${plugin}/${rel} is ${size} bytes; the limit is ${limit.bytes} (${limit.source}). Shorten the text dfw adds to it.`);
    }
  }
  return errors;
}

/**
 * The checks on the built vendored plugins that compare with recorded data: the conflict lint
 * against its baseline, the named parts, the size limits. validate.mjs adds `errors` to the list
 * that sets its exit status.
 */
export function vendoredChecks({ root = REPO_ROOT, pluginsRoot = path.join(root, 'plugins') } = {}) {
  const registry = readJson(path.join(root, 'registry', 'skills.json'));
  const errors = registry.skills
    .filter((s) => !fs.existsSync(path.join(pluginsRoot, s.plugin)))
    .map((s) => `${s.plugin}: not built under ${pluginsRoot} (run npm run build); its checks did not run.`);
  errors.push(...unnamedCheck({ pluginsRoot, root }), ...sizeCheck({ pluginsRoot, root }));
  let baseline;
  try {
    baseline = readBaseline(root);
  } catch (e) {
    // Without the baseline every known line would read as new: one error says why the lint did not run.
    errors.push(`conflict-lint: not verified, ${e.message}`);
    return { errors, warnings: [], summary: 'conflict-lint: not verified' };
  }
  const lint = conflictBaselineCheck(conflictLint({ pluginsRoot, root }), baseline);
  errors.push(...lint.errors);
  const total = [...lint.known.values()].reduce((a, b) => a + b, 0);
  const perRule = [...lint.known].map(([rule, n]) => `${rule} ${n}`).join(', ');
  const summary = `conflict-lint: ${total} known hit(s) in ${CONFLICT_BASELINE}${perRule ? ` (${perRule})` : ''}`;
  return { errors, warnings: lint.warnings, summary };
}

/**
 * What a proposal decides about a built candidate plugin (`pluginsRoot/<plugin>`): blocking issues
 * and warnings from the hooks, leftover, cross-reference, named-part, size and conflict-lint
 * checks, with the baseline entries of that plugin only. Not for a half-built candidate.
 */
export function candidateFindings({ skill, pluginsRoot, root = REPO_ROOT, dfwRoot = path.join(root, 'plugins') }) {
  const only = [skill.plugin];
  const overrides = { [skill.plugin]: path.join(pluginsRoot, skill.plugin) };
  const lint = conflictBaselineCheck(conflictLint({ pluginsRoot, root, only }), readBaseline(root), { plugins: only });
  const hard = lint.fresh.filter((h) => h.level === 'error');
  const blocking = [
    ...hooksCheck({ pluginsRoot, root, only }),
    ...leftoverCheck({ pluginsRoot, only }),
    ...xrefCheck({ pluginsRoot: dfwRoot, root, overrides }),
    ...unnamedCheck({ pluginsRoot, root, only, overrides, dfwRoot }),
    ...sizeCheck({ pluginsRoot, root, only, overrides }),
    ...lint.errors.filter((e) => e.startsWith('conflict-lint baseline:')),
    ...hard.map(
      (h) =>
        `New conflict-lint line [${h.rule}] ${h.file}:${h.line} matched "${h.match}" (${h.note}). Add an overlay op or a baseline entry with a reason.`,
    ),
  ];
  const soft = lint.fresh.filter((h) => h.level !== 'error');
  const warnings = soft.length ? [`${soft.length} new conflict-lint line(s) of a warning rule; check against policies/conflicts.md.`] : [];
  return { blocking, warnings, newConflictHits: lint.fresh, ready: readyEntries(hard) };
}

export function executableFiles(dir) {
  return listFiles(dir).filter((r) => {
    if (/\.(sh|mjs|cjs|js|py|ts|cmd|ps1|rb)$/.test(r)) return true;
    try {
      const st = fs.statSync(path.join(dir, r));
      if (st.mode & 0o111) return true;
      const head = fs.readFileSync(path.join(dir, r)).subarray(0, 2).toString();
      return head === '#!';
    } catch {
      return false;
    }
  });
}

/**
 * Built plugins must not ship an unresolved `<skill-dir>` placeholder (pasted into a shell it is a
 * redirect, not a path), an upstream hook installer script (it writes into the host's settings), or
 * Impeccable text that tells the model how to turn its hooks on (`hooks on` writes host settings).
 */
const IMPECCABLE_HOOKS_ON = /\bhooks\s+on\b|scripts\/impeccable(\.cmd)?"?\s+hooks\b/;

export function leftoverCheck({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), only } = {}) {
  const errors = [];
  if (!fs.existsSync(pluginsRoot)) return errors;
  for (const plugin of fs.readdirSync(pluginsRoot).sort()) {
    if (only && !only.includes(plugin)) continue;
    const dir = path.join(pluginsRoot, plugin);
    if (!fs.statSync(dir).isDirectory()) continue;
    for (const rel of listFiles(dir)) {
      if (/(^|\/)install-hooks?\.[cm]?js$/.test(rel))
        errors.push(`${plugin}/${rel}: upstream hook installer shipped (delete it in overlays/).`);
      // UPSTREAM.json and MODIFICATIONS.md quote the overlays' own "why" texts.
      if (!/\.(md|txt|json)$/.test(rel) || rel === 'UPSTREAM.json' || rel === MODIFICATIONS) continue;
      const lines = fs.readFileSync(path.join(dir, rel), 'utf8').split('\n');
      const i = lines.findIndex((l) => l.includes('<skill-dir>'));
      if (i >= 0) errors.push(`${plugin}/${rel}:${i + 1}: unresolved <skill-dir> placeholder (add a replace op in overlays/).`);
      if (plugin !== 'impeccable') continue;
      // A line written by a dfw overlay names dfw and forbids the command; any other mention is upstream's how-to.
      const h = lines.findIndex((l) => IMPECCABLE_HOOKS_ON.test(l) && !/\bdfw\b/.test(l));
      if (h >= 0)
        errors.push(
          `${plugin}/${rel}:${h + 1}: instructions to enable Impeccable hooks shipped (replace them in overlays/impeccable.json).`,
        );
    }
  }
  return errors;
}

/**
 * What does not hold between the Rust files that name the same thing twice (dependencies-release.md
 * DR6, DR11): `rust-version` is the toolchain that builds dfw, and native/deny.toml checks the crates
 * of the targets that are released.
 * @param {string} [root]
 * @returns {string[]}
 */
export function supplyChainCheck(root = REPO_ROOT) {
  const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');
  const errors = [];
  const declared = /^rust-version = "([^"]+)"$/m.exec(read('native/Cargo.toml'))?.[1];
  const channel = /^channel = "([^"]+)"$/m.exec(read('native/rust-toolchain.toml'))?.[1];
  if (!declared || declared !== channel)
    errors.push(
      `native/Cargo.toml has rust-version ${declared ?? '(none)'}, native/rust-toolchain.toml channel ${channel ?? '(none)'}: raise them together`,
    );
  const listed = /^targets = \[([^\]]*)\]/m.exec(read('native/deny.toml'))?.[1] ?? '';
  const checked = [...listed.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  const released = releaseTargets(read(`${WORKFLOWS_DIR}/release-binaries.yml`));
  if (JSON.stringify([...checked].sort()) !== JSON.stringify([...released].sort()))
    errors.push(
      `native/deny.toml checks the targets ${checked.join(', ') || '(none)'}, release-binaries.yml builds ${released.join(', ')}`,
    );
  return errors;
}

/** Component paths a manifest names (`skills`, `agents`, `hooks`), as a flat list. */
function componentPaths(manifest) {
  return ['skills', 'agents', 'hooks'].flatMap((k) => (manifest[k] === undefined ? [] : [manifest[k]].flat()));
}

/** Every hook command of a hooks file: Claude Code's `command`, Copilot's `bash` and `powershell`. */
function hookCommands(hooks) {
  const out = [];
  const walk = (v) => {
    if (Array.isArray(v)) v.forEach(walk);
    else if (v && typeof v === 'object')
      for (const [k, x] of Object.entries(v)) {
        if (['command', 'bash', 'powershell'].includes(k) && typeof x === 'string') out.push(x);
        else walk(x);
      }
  };
  walk(hooks.hooks);
  return out;
}

/**
 * The one dfw plugin folder (plugin-packaging spec): each host's skill, agents and hooks under
 * hosts/<host>/ named only by that host's manifest, nothing at a root location a host reads by
 * default, shared files once, no retired second folder, both marketplaces on ./plugins/dfw at the
 * core version. Returns error lines.
 */
export function layoutCheck({ pluginsRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT } = {}) {
  const errors = [];
  const dir = path.join(pluginsRoot, 'dfw');
  const rel = (f) => `plugins/dfw/${f}`;
  if (!fs.existsSync(dir)) return ['plugins/dfw: not built (run npm run build)'];
  for (const old of RETIRED_PLUGINS)
    if (fs.existsSync(path.join(pluginsRoot, old)))
      errors.push(`plugins/${old}: retired (one plugins/dfw serves every host); delete it and run npm run build`);
  errors.push(...rootDefaults(dir, 'plugins/dfw'));
  const version = readJson(path.join(root, 'core', 'manifest.json')).version;
  const hosts = {
    claude: { manifest: '.claude-plugin/plugin.json', prefix: './hosts/claude/', agentExt: '.md' },
    copilot: { manifest: 'plugin.json', prefix: 'hosts/copilot/', agentExt: '.agent.md' },
  };
  for (const [id, h] of Object.entries(hosts)) {
    const file = path.join(dir, h.manifest);
    if (!fs.existsSync(file)) {
      errors.push(`${rel(h.manifest)}: missing (the ${id} manifest)`);
      continue;
    }
    const pj = readJson(file);
    if (pj.name !== 'dfw') errors.push(`${rel(h.manifest)}: name must be "dfw"`);
    if (pj.version !== version) errors.push(`${rel(h.manifest)}: version ${pj.version}, core/manifest.json says ${version}`);
    if (id === 'copilot' && pj.$schema) errors.push(`${rel(h.manifest)}: has a $schema (must stay a legacy manifest, not Agent Plugins)`);
    for (const p of componentPaths(pj)) {
      if (typeof p !== 'string' || !p.startsWith(h.prefix)) errors.push(`${rel(h.manifest)}: names ${p}, outside ${h.prefix}`);
      else if (!fs.existsSync(path.join(dir, p))) errors.push(`${rel(h.manifest)}: names ${p}, which does not exist`);
    }
    if (id === 'claude' && !Array.isArray(pj.agents))
      errors.push(`${rel(h.manifest)}: agents must list each .md file (Claude Code takes files, not a folder)`);
    const hostDir = path.join(dir, 'hosts', id);
    const files = listFiles(hostDir);
    const agents = files.filter((f) => f.startsWith('agents/'));
    if (!agents.length) errors.push(`${rel(`hosts/${id}/agents`)}: no agents`);
    for (const a of agents)
      if (!a.endsWith(h.agentExt) || (id === 'claude' && a.endsWith('.agent.md')))
        errors.push(`${rel(`hosts/${id}/${a}`)}: a ${id} agent file ends in ${h.agentExt}`);
    if (id === 'claude' && Array.isArray(pj.agents)) {
      const listed = new Set(pj.agents.map((a) => a.replace(h.prefix, '')));
      for (const a of agents) if (!listed.has(a)) errors.push(`${rel(h.manifest)}: does not list ${a} (Claude Code would not load it)`);
    }
    const hooksFile = path.join(hostDir, 'hooks.json');
    if (fs.existsSync(hooksFile)) {
      const hooks = readJson(hooksFile);
      const cmds = hookCommands(hooks);
      if (!cmds.length) errors.push(`${rel(`hosts/${id}/hooks.json`)}: no hook commands`);
      if (id === 'copilot') {
        if (hooks.version !== 1) errors.push(`${rel('hosts/copilot/hooks.json')}: version must be 1`);
        for (const c of cmds)
          if (!/--host copilot\b/.test(c))
            errors.push(`${rel('hosts/copilot/hooks.json')}: a command without --host copilot: ${c.slice(0, 80)}`);
      } else
        for (const c of cmds)
          if (/--host\b/.test(c)) errors.push(`${rel(`hosts/${id}/hooks.json`)}: a Claude Code hook with --host: ${c.slice(0, 80)}`);
    }
    for (const f of files.filter((x) => x.endsWith('.md'))) {
      const t = fs.readFileSync(path.join(hostDir, f), 'utf8');
      const left = t.match(/\{\{(SKILL_DIR|ASK_TOOL|BACKGROUND|HOST_NAME|HOST_SETTINGS|DFW_CLI|INVOKE_SKILL)\}\}/);
      if (left) errors.push(`${rel(`hosts/${id}/${f}`)}: unrendered ${left[0]}`);
      if (id !== 'claude' && /CLAUDE_SKILL_DIR|AskUserQuestion/.test(t))
        errors.push(`${rel(`hosts/${id}/${f}`)}: Claude Code-only wording in the ${id} text`);
      if (id === 'claude' && /\bask_user\b/.test(t)) errors.push(`${rel(`hosts/${id}/${f}`)}: Copilot-only wording in the claude text`);
    }
    // Shared files exist once: nothing under hosts/<id>/ repeats a root file.
    for (const f of files) {
      const twin = path.join(dir, f);
      if (fs.existsSync(twin) && fs.statSync(twin).isFile() && fs.readFileSync(twin).equals(fs.readFileSync(path.join(hostDir, f))))
        errors.push(`${rel(`hosts/${id}/${f}`)}: the same file is shared at ${rel(f)}; keep shared files once, at the root`);
    }
  }
  for (const file of [path.join('.claude-plugin', 'marketplace.json'), path.join('.github', 'plugin', 'marketplace.json')]) {
    const f = path.join(root, file);
    if (!fs.existsSync(f)) {
      errors.push(`${file}: missing`);
      continue;
    }
    const e = readJson(f).plugins.find((p) => p.name === 'dfw');
    if (!e) errors.push(`${file}: does not list dfw`);
    else {
      if (e.source !== './plugins/dfw') errors.push(`${file}: dfw source is ${e.source}, must be ./plugins/dfw`);
      if (e.version !== version) errors.push(`${file}: dfw version ${e.version}, core/manifest.json says ${version}`);
    }
  }
  return errors;
}

/**
 * A host decides from the version in the marketplace whether an installed plugin has an update, so
 * each entry has the version of the manifest in its folder.
 */
export function marketplaceVersionCheck(root = REPO_ROOT) {
  const errors = [];
  for (const file of [path.join('.claude-plugin', 'marketplace.json'), path.join('.github', 'plugin', 'marketplace.json')])
    for (const s of loadRegistry(root).skills) {
      const listed = readJson(path.join(root, file)).plugins.find((p) => p.name === s.plugin)?.version;
      const manifest = path.join(root, 'plugins', s.plugin, '.claude-plugin', 'plugin.json');
      if (!fs.existsSync(manifest)) continue; // not built: the check of the lock says so
      const built = readJson(manifest).version;
      if (listed !== built)
        errors.push(`${file}: ${s.plugin} version ${listed ?? '(not listed)'}, plugins/${s.plugin} says ${built} (npm run build)`);
    }
  return errors;
}

/**
 * install.sh is fetched alone (curl | sh), so it keeps its own copy of the release repository: the
 * same one as core/manifest.json, which the binary, the launchers and the npx installer use.
 */
export function repositoryCheck(root = REPO_ROOT) {
  const want = releaseRepo(root);
  const got = /^REPO="([^"]*)"$/m.exec(fs.readFileSync(path.join(root, 'install.sh'), 'utf8'))?.[1];
  return got === want ? [] : [`install.sh: REPO is ${got ?? '(not found)'}, core/manifest.json says ${want}`];
}

/** Local tooling (AGENTS.md, G6): never tracked in this repository. Vendored plugin folders may hold `.claude/`. */
export const LOCAL_TOOLING_FILES = ['AGENTS.md', 'CLAUDE.md'];
export const LOCAL_TOOLING_DIRS = ['openspec/', 'docs/', '.claude/', '.agents/'];

/** Tracked files that are local tooling: `git ls-files` must list none of them. */
export function trackedToolingCheck(root = REPO_ROOT) {
  const tracked = execFileSync('git', ['-C', root, 'ls-files', '-z'], { encoding: 'utf8' }).split('\0').filter(Boolean);
  return tracked
    .filter((f) => LOCAL_TOOLING_FILES.includes(f) || LOCAL_TOOLING_DIRS.some((d) => f.startsWith(d)))
    .map((f) => `${f}: local tooling is tracked; remove it with git rm --cached and keep it in .git/info/exclude (G6)`);
}

/** The CI workflows: every `run:` step is a bash script with `set -eo pipefail`. */
export const WORKFLOWS_DIR = path.join('.github', 'workflows');
/** A pipe into `grep -q` (or `--quiet`): grep exits at the first match and the writer's SIGPIPE fails the step. */
const PIPE_INTO_QUIET_GREP = /\|\s*grep\s+(?:-\w*q\w*|--quiet)\b/;
const YAML_COMMENT = /^\s*#/;

/**
 * Workflow lines that pipe into `grep -q`. Under pipefail the step fails whenever the writer is still
 * writing when grep exits, so it passes or fails by timing: the macOS release builds of v0.6.0 failed
 * the host check `rustc -vV | grep -q` this way and no release was made (#22).
 */
export function workflowPipeCheck(root = REPO_ROOT) {
  const dir = path.join(root, WORKFLOWS_DIR);
  if (!fs.existsSync(dir)) return [];
  const errors = [];
  for (const name of fs
    .readdirSync(dir)
    .filter((f) => /\.ya?ml$/.test(f))
    .sort()) {
    const rel = path.join(WORKFLOWS_DIR, name);
    fs.readFileSync(path.join(dir, name), 'utf8')
      .split('\n')
      .forEach((line, i) => {
        if (YAML_COMMENT.test(line) || !PIPE_INTO_QUIET_GREP.test(line)) return;
        errors.push(
          `${rel}:${i + 1}: a pipe into grep -q fails under pipefail when grep exits first; read the output whole (out=$(cmd)), then match it with case`,
        );
      });
  }
  return errors;
}

/** The release workflow's step that refuses a dynamically linked Linux binary. */
export const STATIC_LINUX_STEP = 'Linux binary is static';
/** The `if:` that runs it on every Linux row and only there. */
const LINUX_ROWS = "if: startsWith(matrix.platform, 'linux-')";
const RELEASE_WORKFLOW = 'release-binaries.yml';

/**
 * The Linux release binaries are static musl builds, so they start on any Linux whatever its C
 * library: every target with `-linux-` ends in `-linux-musl`, and the build job has the static-link
 * step with its Linux `if:`. A gnu target came back once and the binaries needed glibc 2.39.
 */
export function staticLinuxCheck(root = REPO_ROOT) {
  const file = path.join(root, WORKFLOWS_DIR, RELEASE_WORKFLOW);
  if (!fs.existsSync(file)) return [];
  const rel = path.join(WORKFLOWS_DIR, RELEASE_WORKFLOW);
  const text = fs.readFileSync(file, 'utf8');
  const linux = releaseTargets(text).filter((t) => t.includes('-linux-'));
  const errors = linux
    .filter((t) => !t.endsWith('-linux-musl'))
    .map((t) => `${rel}: target ${t} is not static; Linux release targets end in -linux-musl`);
  if (!linux.length) errors.push(`${rel}: no Linux target found in the build matrix; the check reads "- { ..., target: <triple> }" rows`);
  const lines = text.split('\n');
  const at = lines.findIndex((l) => l.trim() === `- name: ${STATIC_LINUX_STEP}`);
  if (at < 0) errors.push(`${rel}: no step "${STATIC_LINUX_STEP}"; a dynamically linked Linux binary could be released`);
  else if (lines[at + 1]?.trim() !== LINUX_ROWS) errors.push(`${rel}: step "${STATIC_LINUX_STEP}" must be followed by ${LINUX_ROWS}`);
  return errors;
}
