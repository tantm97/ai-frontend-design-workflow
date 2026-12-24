#!/usr/bin/env node
// External skill version management.
//   status                      pinned commits
//   check [--json]              compare pins with upstream (no changes)
//   propose <id> [--to <sha>]   build the candidate in isolation and write a compatibility/security report
//   apply <id> [--to <sha>] [--force]   apply a reviewed, non-blocking proposal (updates the lock, rebuilds, validates)
//   rollback <id> [--to <sha>]  restore the previous (or given) pin and rebuild
//   history [id]                update history
//   baseline                    add an entry without a reason for every new conflict-lint line of an error rule
//   baseline --prune <plugin>   remove that plugin's baseline entries that match nothing
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { randomBytes } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import {
  REPO_ROOT,
  CACHE,
  STAGING,
  CLOSING_LINE,
  MODIFICATIONS,
  NOTICES,
  readJson,
  writeJson,
  loadRegistry,
  loadLock,
  buildPlugin,
  listFiles,
  writeMarketplace,
  writeNotices,
} from './lib/build.mjs';
import { resolveRef, commitCount } from './lib/git.mjs';
import { candidateFindings, conflictLint, readBaseline, executableFiles, CONFLICT_BASELINE, CONTENT_CHECKS } from './lib/checks.mjs';
import { getKey } from './lib/frontmatter.mjs';
import { pluginUpdateSteps } from './lib/host.mjs';

const today = () => new Date().toISOString().slice(0, 10);
const short = (sha) => (sha ? sha.slice(0, 7) : 'none');
const lockFile = (root) => path.join(root, 'registry', 'skills.lock.json');
const historyFile = (root) => path.join(root, 'registry', 'history.jsonl');
const reportsDir = (root) => path.join(root, 'reports', 'proposals');

function skillById(id, root = REPO_ROOT) {
  const s = loadRegistry(root).skills.find((x) => x.id === id);
  if (!s)
    throw new Error(
      `Unknown skill "${id}". Known: ${loadRegistry(root)
        .skills.map((x) => x.id)
        .join(', ')}`,
    );
  return s;
}

function history(root = REPO_ROOT) {
  if (!fs.existsSync(historyFile(root))) return [];
  return fs
    .readFileSync(historyFile(root), 'utf8')
    .split('\n')
    .filter(Boolean)
    .map((l) => JSON.parse(l));
}

function appendHistory(root, entry) {
  fs.appendFileSync(historyFile(root), JSON.stringify({ at: new Date().toISOString(), ...entry }) + '\n');
}

function descriptions(dir) {
  const out = new Map();
  for (const rel of listFiles(dir).filter((r) => r.endsWith('SKILL.md'))) {
    out.set(rel, getKey(fs.readFileSync(path.join(dir, rel), 'utf8'), 'description') || '');
  }
  return out;
}

function cmdStatus() {
  const lock = loadLock();
  const rows = loadRegistry().skills.map(
    (s) =>
      `${s.id.padEnd(17)} ${s.repo.padEnd(38)} ${lock.skills[s.id]?.sha.slice(0, 12) || 'UNLOCKED'}  ${lock.skills[s.id]?.lockedAt || ''}${s.mode === 'reference' ? '  (reference mode)' : ''}`,
  );
  console.log(rows.join('\n'));
}

function cmdCheck(json) {
  const lock = loadLock();
  const out = [];
  for (const s of loadRegistry().skills) {
    const pinned = lock.skills[s.id]?.sha;
    let latest;
    try {
      latest = resolveRef(s.repo, s.track || 'HEAD');
    } catch (e) {
      out.push({ id: s.id, error: e.message });
      continue;
    }
    const behind = pinned === latest ? 0 : commitCount(s.repo, pinned, latest);
    out.push({ id: s.id, repo: s.repo, track: s.track, pinned, latest, upToDate: pinned === latest, commits: behind });
  }
  if (json) console.log(JSON.stringify(out, null, 2));
  else {
    for (const r of out) {
      if (r.error) console.log(`${r.id}: ERROR ${r.error}`);
      else
        console.log(
          `${r.id.padEnd(17)} ${r.upToDate ? 'up to date' : `update available ${r.pinned.slice(0, 7)} -> ${r.latest.slice(0, 7)}${r.commits != null ? ` (${r.commits} commits)` : ''}`}`,
        );
    }
    const n = out.filter((r) => r.upToDate === false).length;
    console.log(n ? `\n${n} update(s) available. Next: node scripts/skills.mjs propose <id>` : '\nAll pinned skills are current.');
  }
  return out;
}

/** A Markdown file without the closing comment line a finished build appends (and the newline before it). */
function withoutClosing(buf) {
  const text = buf.toString('utf8');
  const tail = `${CLOSING_LINE}\n`;
  return (text.endsWith(tail) ? text.slice(0, -tail.length) : text).replace(/\n$/, '');
}

/** True when the two files differ in more than the closing comment line. */
function differs(a, b, rel) {
  if (a.equals(b)) return false;
  return !rel.endsWith('.md') || withoutClosing(a) !== withoutClosing(b);
}

/**
 * Build the candidate of `skill` at `sha` into `tmp` and judge it against the current plugin.
 * Returns the proposal report (without the upstream commit count, which needs `gh`). A candidate
 * whose build failed is half built: its files are still compared, its content is not checked.
 */
export function proposeCandidate({ skill, sha, root = REPO_ROOT, tmp, cache = CACHE }) {
  const from = loadLock(root).skills[skill.id]?.sha;
  const report = { id: skill.id, plugin: skill.plugin, repo: skill.repo, from, to: sha, createdAt: new Date().toISOString() };
  report.blocking = [];
  report.warnings = [];
  const current = path.join(root, 'plugins', skill.plugin);
  const cand = path.join(tmp, skill.plugin);
  try {
    // In place, not staged: when an op fails, the files copied so far are what the maintainer reads to fix its anchor.
    buildPlugin(skill, sha, { outRoot: tmp, root, cache, staged: false });
  } catch (e) {
    report.blocking.push(`Build/overlay failed: ${e.message}`);
    // Later ops did not run and no manifest was written: a check on this folder reports what is not there.
    report.notVerified = `content checks: not verified, the build is incomplete (${CONTENT_CHECKS})`;
  }
  if (!fs.existsSync(cand)) {
    // The commit could not be fetched, or an included path is gone upstream: there is no candidate to compare either.
    report.notCompared = 'not compared: the build stopped before it copied a file';
    return report;
  }
  // File-level diff (ignoring generated metadata).
  const ignore = new Set(['UPSTREAM.json', '.claude-plugin/plugin.json', MODIFICATIONS]);
  const a = new Set(listFiles(current).filter((f) => !ignore.has(f)));
  const b = new Set(listFiles(cand).filter((f) => !ignore.has(f)));
  report.added = [...b].filter((f) => !a.has(f));
  report.removed = [...a].filter((f) => !b.has(f));
  report.changed = [...a].filter(
    (f) => b.has(f) && differs(fs.readFileSync(path.join(current, f)), fs.readFileSync(path.join(cand, f)), f),
  );
  // Trigger scope: description changes.
  const da = descriptions(current);
  const db = descriptions(cand);
  report.descriptionChanges = [...new Set([...da.keys(), ...db.keys()])]
    .filter((k) => da.get(k) !== db.get(k))
    .map((k) => ({ file: k, before: da.get(k) ?? null, after: db.get(k) ?? null }));
  // Security-relevant: executable code.
  const ea = new Set(executableFiles(current));
  const eb = executableFiles(cand);
  report.executables = {
    added: eb.filter((f) => !ea.has(f)),
    changed: eb.filter((f) => ea.has(f) && report.changed.includes(f)),
    removed: [...ea].filter((f) => !eb.includes(f)),
  };
  if (report.executables.added.length || report.executables.changed.length) {
    report.warnings.push(
      `Executable code added/changed (${report.executables.added.length + report.executables.changed.length} file(s)). Review before applying.`,
    );
  }
  if (report.notVerified) return report;
  const found = candidateFindings({ skill, pluginsRoot: tmp, root });
  report.blocking.push(...found.blocking);
  report.warnings.push(...found.warnings);
  report.newConflictHits = found.newConflictHits;
  report.readyEntries = found.ready;
  // Size of loaded instructions.
  const size = (dir) =>
    listFiles(dir)
      .filter((f) => f.endsWith('SKILL.md'))
      .reduce((n, f) => n + fs.statSync(path.join(dir, f)).size, 0);
  report.skillMdBytes = { before: size(current), after: size(cand) };
  if (report.skillMdBytes.after > report.skillMdBytes.before * 1.3)
    report.warnings.push(
      `SKILL.md text grew ${Math.round((report.skillMdBytes.after / report.skillMdBytes.before - 1) * 100)}% (context cost).`,
    );
  return report;
}

function cmdPropose(id, to) {
  const s = skillById(id);
  const from = loadLock().skills[id]?.sha;
  const sha = to || resolveRef(s.repo, s.track || 'HEAD');
  if (from === sha) {
    console.log(`${id} is already pinned to ${sha.slice(0, 7)}.`);
    return;
  }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), `dfw-propose-${id}-`));
  let report;
  try {
    report = proposeCandidate({ skill: s, sha, tmp });
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  report.commits = from ? commitCount(s.repo, from, sha) : null;
  fs.mkdirSync(reportsDir(REPO_ROOT), { recursive: true });
  const base = path.join(reportsDir(REPO_ROOT), `${today()}-${id}-${sha.slice(0, 7)}`);
  writeJson(`${base}.json`, report);
  fs.writeFileSync(`${base}.md`, renderReport(report));
  console.log(renderReport(report));
  console.log(`\nReport: ${path.relative(REPO_ROOT, base)}.md`);
  console.log(
    report.blocking.length
      ? 'BLOCKED: fix overlays/registry first (see above).'
      : `Ready for user review. Apply after approval: node scripts/skills.mjs apply ${id} --to ${sha}`,
  );
  if (report.blocking.length) process.exitCode = 2;
}

/** The proposal report as Markdown. */
export function renderReport(r) {
  const list = (a, n = 30) =>
    a?.length
      ? a
          .slice(0, n)
          .map((x) => `- ${x}`)
          .join('\n') + (a.length > n ? `\n- ... ${a.length - n} more` : '')
      : '- none';
  // Without a candidate "none" would read as "nothing changed".
  const diff = (a, n) => (r.notCompared ? `- ${r.notCompared}` : list(a, n));
  const count = (a) => (r.notCompared ? '?' : (a?.length ?? 0));
  // Every ready entry is printed: the maintainer pastes them, so a cut list would need a second round.
  const ready = (r.readyEntries || [])
    .map(
      (e) =>
        `${e.replaces ? `Replace the entry this line already has in ${CONFLICT_BASELINE} (its count grew) with:` : `Add to ${CONFLICT_BASELINE}:`}\n\n\`\`\`json\n${JSON.stringify(e.entry, null, 2)}\n\`\`\``,
    )
    .join('\n\n');
  return `# Update proposal: ${r.id}

- Upstream: https://github.com/${r.repo}
- Pinned: \`${r.from?.slice(0, 12) || 'none'}\` -> proposed \`${r.to.slice(0, 12)}\`${r.commits != null ? ` (${r.commits} upstream commits)` : ''}
- Compare: https://github.com/${r.repo}/compare/${r.from}...${r.to}

## Verdict
${r.blocking.length ? `**BLOCKED** (${r.blocking.length})\n${list(r.blocking)}` : '**No blocking issues.** Apply only after the user approves.'}

## Warnings
${list(r.warnings)}

## Trigger scope (SKILL.md descriptions)
${r.descriptionChanges?.length ? r.descriptionChanges.map((d) => `- \`${d.file}\`\n  - before: ${d.before}\n  - after: ${d.after}`).join('\n') : `- ${r.notCompared || 'unchanged (after overlays)'}`}

## Executable code (security-relevant)
### Added
${diff(r.executables?.added)}
### Changed
${diff(r.executables?.changed)}
### Removed
${diff(r.executables?.removed)}

## Files
### Added (${count(r.added)})
${diff(r.added, 20)}
### Removed (${count(r.removed)})
${diff(r.removed, 20)}
### Changed (${count(r.changed)})
${diff(r.changed, 20)}

## New conflict-lint hits
${
  r.notVerified
    ? `- ${r.notVerified}`
    : r.newConflictHits?.length
      ? r.newConflictHits
          .slice(0, 20)
          .map((h) => `- [${h.rule}, ${h.level}] ${h.file}:${h.line} matched "${h.match}" in "${h.text}" (${h.note})`)
          .join('\n') +
        (r.newConflictHits.length > 20 ? `\n- ... ${r.newConflictHits.length - 20} more (every one has its entry below)` : '')
      : '- none'
}

## Baseline entries to write (each needs its reason in "why")
${ready || (r.notVerified ? '- not known: the conflict lint did not run' : '- none')}

## Instruction size
- SKILL.md bytes: ${r.skillMdBytes?.before ?? '?'} -> ${r.skillMdBytes?.after ?? '?'}
`;
}

/** The full validation of the repository (a test passes its own). */
function validateRepo() {
  const r = spawnSync(process.execPath, [path.join(REPO_ROOT, 'scripts', 'validate.mjs')], { encoding: 'utf8' });
  return { ok: r.status === 0, out: (r.stdout + r.stderr).trim() };
}

/** The files a pin move rewrites besides the plugin folder: the lock, each marketplace, the notices. */
function pinFiles(root) {
  const markets = (loadRegistry(root).local || []).map((l) => l.marketplace || path.join('.claude-plugin', 'marketplace.json'));
  return [...new Set([path.join('registry', 'skills.lock.json'), ...markets, NOTICES])].map((rel) => path.join(root, rel));
}

/** What a stopped or failed update leaves, and the two commands that drop it without touching overlays or the baseline. */
export function dropCommands(plugin) {
  return [
    `git checkout -- registry/skills.lock.json plugins/${plugin} .claude-plugin/marketplace.json .github/plugin/marketplace.json ${NOTICES}`,
    `git clean -fd -- plugins/${plugin}`,
  ];
}

/** The same for the first pin of a new plugin: its folder was never committed, so checkout cannot name it. */
export function dropFirstPinCommands(plugin) {
  return [
    `git checkout -- registry/skills.lock.json .claude-plugin/marketplace.json .github/plugin/marketplace.json ${NOTICES}`,
    `git clean -fd -- plugins/${plugin}`,
  ];
}

/**
 * Move the pin of `skill` to `to`: build the plugin staged from that commit, and only after the
 * new folder is in place write the lock, the marketplaces and the notices, then validate. Any
 * throw after the swap, and a failed validation when `undoInvalid`, is undone from the kept
 * folder and the bytes read first: no second build. Returns `{ from, validation }`.
 */
function movePin({ skill, to, root, cache, validate, undoInvalid }) {
  const from = loadLock(root).skills[skill.id]?.sha;
  const files = pinFiles(root).map((f) => ({ f, bytes: fs.existsSync(f) ? fs.readFileSync(f) : null }));
  const dest = path.join(root, 'plugins', skill.plugin);
  const had = fs.existsSync(dest);
  const keptAt = path.join(root, STAGING, `${skill.plugin}.replaced-${randomBytes(4).toString('hex')}`);
  let swapped = false;
  const undo = () => {
    if (swapped) {
      fs.rmSync(dest, { recursive: true, force: true });
      if (had) fs.renameSync(keptAt, dest);
    }
    // The bytes as they were (lockedAt included), not a rewritten entry.
    for (const { f, bytes } of files) {
      if (bytes === null) fs.rmSync(f, { force: true });
      else fs.writeFileSync(f, bytes);
    }
  };
  let validation;
  try {
    buildPlugin(skill, to, { outRoot: path.join(root, 'plugins'), root, cache, keepReplacedAt: keptAt });
    swapped = true;
    const lock = loadLock(root);
    lock.skills = { ...lock.skills, [skill.id]: { repo: skill.repo, sha: to, lockedAt: today() } };
    writeJson(lockFile(root), lock);
    const registry = loadRegistry(root);
    writeMarketplace(registry, lock, { root });
    writeNotices(registry, lock, { root });
    validation = validate();
  } catch (e) {
    undo();
    throw e;
  }
  if (!validation.ok && undoInvalid) undo();
  else fs.rmSync(keptAt, { recursive: true, force: true });
  return { from, validation };
}

/**
 * Apply a reviewed proposal: move the pin, validate, record it. A failure at any step leaves the
 * lock, the plugin folder, the marketplaces and the notices as they were before the call.
 */
export function applySkill(id, { to, force = false, root = REPO_ROOT, cache = CACHE, validate = validateRepo } = {}) {
  const s = skillById(id, root);
  if (!to) throw new Error('apply needs --to <sha> (from the proposal report the user approved).');
  const reports = fs.existsSync(reportsDir(root))
    ? fs
        .readdirSync(reportsDir(root))
        .filter((f) => f.endsWith(`-${id}-${to.slice(0, 7)}.json`))
        .sort()
    : [];
  if (!reports.length && !force)
    throw new Error(`No proposal report for ${id} @ ${to.slice(0, 7)}. Run propose first and get the user's approval.`);
  const report = reports.length ? readJson(path.join(reportsDir(root), reports.at(-1))) : null;
  if (report?.blocking.length && !force)
    throw new Error(`The proposal for ${id} @ ${to.slice(0, 7)} has blocking issues; fix them and propose again.`);
  const before = loadLock(root).skills[id]?.sha;
  // The same commit as the lock: an update that was stopped after the lock changed is finished (or undone) here.
  const unfinished =
    before === to
      ? `\n${id} was already at ${short(to)} in the lock before this run (an update stopped before it was recorded) and is still there, not validated. To drop it: ${dropCommands(s.plugin).join(' && ')} (overlay and baseline edits are kept); when plugins/${s.plugin} was never committed (the first pin of a new skill): ${dropFirstPinCommands(s.plugin).join(' && ')}; or node scripts/skills.mjs rollback ${id} --to <old sha> once the overlays fit that pin.`
      : '';
  const kept = before ? `the lock is still at ${short(before)}` : `${id} has no lock entry and no plugin folder`;
  let moved;
  try {
    moved = movePin({ skill: s, to, root, cache, validate, undoInvalid: true });
  } catch (e) {
    throw new Error(`Build failed; nothing was changed (${kept}): ${e.message}${unfinished}`, { cause: e });
  }
  if (!moved.validation.ok) throw new Error(`Validation failed; nothing was changed (${kept}).\n${moved.validation.out}${unfinished}`);
  appendHistory(root, {
    action: 'apply',
    id,
    plugin: s.plugin,
    from: moved.from,
    to,
    report: report ? `reports/proposals/${reports.at(-1).replace(/\.json$/, '.md')}` : null,
    forced: force || undefined,
  });
  return [
    `Applied ${id}: ${short(moved.from)} -> ${to.slice(0, 7)}. Validation passed.`,
    "Next: commit (with the user's approval), then load the marketplace in each host:",
    ...pluginUpdateSteps(loadRegistry(root).marketplace.name, s.plugin).map((step) => `  ${step}`),
  ].join('\n');
}

/**
 * Restore the previous (or given) pin. A build that throws leaves everything as it was. A rollback
 * that builds and then fails validation stays: it is an emergency step, and the output says why.
 * Returns `{ ok, text }`.
 */
export function rollbackSkill(id, { to, root = REPO_ROOT, cache = CACHE, validate = validateRepo } = {}) {
  const s = skillById(id, root);
  const current = loadLock(root).skills[id]?.sha;
  let target = to;
  if (!target) {
    // An entry with the same commit twice (an update finished by a second apply) names no previous pin.
    const prev = history(root)
      .filter((h) => h.id === id && ['apply', 'rollback'].includes(h.action) && h.to === current && h.from && h.from !== h.to)
      .at(-1);
    if (!prev) throw new Error(`No previous pin recorded for ${id}; pass --to <sha>.`);
    target = prev.from;
  }
  let moved;
  try {
    moved = movePin({ skill: s, to: target, root, cache, validate, undoInvalid: false });
  } catch (e) {
    throw new Error(
      `Rollback failed; nothing was changed (${id} is still at ${short(current)}): ${e.message}\nThe overlays or the baseline of the update may no longer fit ${short(target)}: revert the commit of the update (lock, overlays and baseline together), then run npm run build.`,
      { cause: e },
    );
  }
  const v = moved.validation;
  appendHistory(root, { action: 'rollback', id, plugin: s.plugin, from: current, to: target, validation: v.ok ? 'passed' : 'failed' });
  const head = `Rolled back ${id}: ${short(current)} -> ${target.slice(0, 7)}. Validation ${v.ok ? 'passed' : 'FAILED'}.`;
  if (v.ok) return { ok: true, text: head };
  return {
    ok: false,
    text: `${head}\n${v.out}\n${id} stays at ${target.slice(0, 7)}. If validation fails on lines whose baseline entries were pruned, restore ${CONFLICT_BASELINE} from the commit before the update, or revert that commit (lock, overlays and baseline together).`,
  };
}

function cmdHistory(id) {
  const h = history().filter((x) => !id || x.id === id);
  if (!h.length) return console.log('No history yet.');
  for (const e of h)
    console.log(
      `${e.at.slice(0, 16)} ${e.action.padEnd(8)} ${e.id.padEnd(17)} ${e.from?.slice(0, 7) || '-------'} -> ${e.to.slice(0, 7)}${e.report ? `  ${e.report}` : ''}`,
    );
}

const entryKey = (e) => [e.rule, e.plugin, e.file, e.sha256].join('\n');
const sortEntries = (list) =>
  list.sort((a, b) => [a.plugin, a.file, a.rule, a.text].join('\n').localeCompare([b.plugin, b.file, b.rule, b.text].join('\n')));

/**
 * Copies of each flagged line in the built plugins, by baseline key. Refuses when a plugin of the
 * registry (`only`: that one) is not built: its lines would read as gone, and its entries as stale.
 */
function builtLines(root, pluginsRoot, only) {
  const missing = loadRegistry(root)
    .skills.map((s) => s.plugin)
    .filter((p) => (!only || p === only) && !fs.existsSync(path.join(pluginsRoot, p)));
  if (missing.length)
    throw new Error(`${missing.join(', ')}: not built under ${pluginsRoot} (run npm run build first); the baseline was not changed.`);
  const lines = new Map();
  for (const h of conflictLint({ pluginsRoot, root })) {
    const g = lines.get(entryKey(h));
    if (g) g.copies += 1;
    else lines.set(entryKey(h), { hit: h, copies: 1 });
  }
  return lines;
}

/**
 * Add a baseline entry, without a reason, for every flagged line of an error rule that has none;
 * one more copy of a recorded line raises its count and empties its reason. Never writes a
 * reason, so validation keeps failing until a person did. Returns the entries added or reset.
 */
export function baselineAdd({ root = REPO_ROOT, pluginsRoot = path.join(root, 'plugins') } = {}) {
  const baseline = readBaseline(root);
  const entries = baseline.hits || [];
  const byKey = new Map(entries.map((e) => [entryKey(e), e]));
  const touched = [];
  for (const [key, g] of builtLines(root, pluginsRoot)) {
    const e = byKey.get(key);
    const h = g.hit;
    // A warning rule never fails validation; an entry without a reason for it (new or emptied) would.
    if (h.level !== 'error') continue;
    if (!e) {
      const added = { rule: h.rule, plugin: h.plugin, file: h.file, text: h.text, match: h.match, sha256: h.sha256 };
      if (g.copies > 1) added.count = g.copies;
      added.why = '';
      entries.push(added);
      touched.push(added);
    } else if (g.copies > (Number.isInteger(e.count) && e.count > 0 ? e.count : 1)) {
      e.count = g.copies;
      e.why = ''; // the reason was written for the copies that existed
      touched.push(e);
    }
  }
  if (touched.length) writeJson(path.join(root, CONFLICT_BASELINE), { ...baseline, hits: sortEntries(entries) });
  return touched;
}

/** Remove the entries of `plugin` that match no built line, and lower a count to the copies left. Returns what changed. */
export function baselinePrune({ plugin, root = REPO_ROOT, pluginsRoot = path.join(root, 'plugins') } = {}) {
  if (!plugin || plugin.startsWith('--'))
    throw new Error('baseline --prune needs a plugin: node scripts/skills.mjs baseline --prune <plugin>');
  if (!loadRegistry(root).skills.some((s) => s.plugin === plugin))
    throw new Error(`baseline --prune: "${plugin}" is not a vendored plugin of registry/skills.json; nothing was changed.`);
  const baseline = readBaseline(root);
  const lines = builtLines(root, pluginsRoot, plugin);
  const removed = [];
  const lowered = [];
  const kept = [];
  for (const e of baseline.hits || []) {
    const copies = e.plugin === plugin ? lines.get(entryKey(e))?.copies || 0 : Infinity;
    if (!copies) {
      removed.push(e);
      continue;
    }
    const count = Number.isInteger(e.count) && e.count > 0 ? e.count : 1;
    if (copies < count) {
      const { count: _old, ...rest } = e;
      kept.push(copies > 1 ? { ...rest, count: copies } : rest);
      lowered.push(e);
    } else kept.push(e);
  }
  if (removed.length || lowered.length) writeJson(path.join(root, CONFLICT_BASELINE), { ...baseline, hits: kept });
  return { removed, lowered };
}

function cmdBaseline(args) {
  const name = (e) => `${e.rule} ${e.plugin}/${e.file}: "${e.match}"`;
  if (args.includes('--prune')) {
    const { removed, lowered } = baselinePrune({ plugin: args[args.indexOf('--prune') + 1] });
    for (const e of removed) console.log(`removed  ${name(e)}`);
    for (const e of lowered) console.log(`lowered  ${name(e)}`);
    console.log(`${removed.length} entr(ies) removed, ${lowered.length} count(s) lowered in ${CONFLICT_BASELINE}.`);
    return;
  }
  const touched = baselineAdd();
  for (const e of touched) console.log(`added    ${name(e)}${e.count ? ` (count ${e.count})` : ''}`);
  console.log(
    touched.length
      ? `${touched.length} entr(ies) in ${CONFLICT_BASELINE} need a reason: write each "why" by hand from its line (validation fails until then).`
      : `No new hits: ${CONFLICT_BASELINE} is unchanged.`,
  );
}

function main(args) {
  const cmd = args[0];
  const opt = (name) => (args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : undefined);
  const flag = (name) => args.includes(`--${name}`);
  switch (cmd) {
    case 'status':
      cmdStatus();
      break;
    case 'check':
      cmdCheck(flag('json'));
      break;
    case 'propose':
      cmdPropose(args[1], opt('to'));
      break;
    case 'apply':
      console.log(applySkill(args[1], { to: opt('to'), force: flag('force') }));
      break;
    case 'rollback': {
      const r = rollbackSkill(args[1], { to: opt('to') });
      console.log(r.text);
      if (!r.ok) process.exitCode = 1;
      break;
    }
    case 'history':
      cmdHistory(args[1]);
      break;
    case 'baseline':
      cmdBaseline(args.slice(1));
      break;
    default:
      console.log(
        'Usage: node scripts/skills.mjs status | check [--json] | propose <id> [--to <sha>] | apply <id> --to <sha> [--force] | rollback <id> [--to <sha>] | history [id] | baseline [--prune <plugin>]',
      );
      if (cmd) process.exitCode = 1;
  }
}

// Run as a program, also through a symlinked path (real paths on both sides), not when a test imports it.
if (process.argv[1] && fs.realpathSync(process.argv[1]) === fs.realpathSync(fileURLToPath(import.meta.url))) {
  try {
    main(process.argv.slice(2));
  } catch (e) {
    console.error(e.message);
    process.exitCode = 1;
  }
}
