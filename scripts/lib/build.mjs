// Build vendored plugins from registry/skills.json + registry/skills.lock.json + overlays/.
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { fetchAt } from './git.mjs';
import { loadOverlay, applyOverlay } from './overlay.mjs';
import { renderText, getHost } from './host.mjs';

export const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const CACHE = path.join(REPO_ROOT, '.cache', 'upstream');
/** The notices file at the repo root, written by `npm run build` (writeNotices). */
export const NOTICES = 'THIRD_PARTY_NOTICES.md';

export function readJson(f) {
  return JSON.parse(fs.readFileSync(f, 'utf8'));
}
export function writeJson(f, data) {
  fs.mkdirSync(path.dirname(f), { recursive: true });
  fs.writeFileSync(f, JSON.stringify(data, null, 2) + '\n');
}
/** The repository named in the source files of the launchers; the build puts the manifest's in its place. */
const SOURCE_REPO = 'tantm97/ai-frontend-design-workflow';
/**
 * install.sh with the text of core/bin/fetch.sh between its two marks: it is fetched alone (curl | sh)
 * and cannot read a second file, and the launcher's "dfw setup --binary" makes the same checks.
 */
export function installerText(root = REPO_ROOT) {
  const text = fs.readFileSync(path.join(root, 'install.sh'), 'utf8');
  const fetch = fs.readFileSync(path.join(root, 'core', 'bin', 'fetch.sh'), 'utf8');
  const marks = /^(# >>> core\/bin\/fetch\.sh .*\n)[\s\S]*?^(# <<< core\/bin\/fetch\.sh)$/m;
  if (!marks.test(text)) throw new Error('install.sh: the marks around the text of core/bin/fetch.sh are missing');
  return text.replace(marks, (_, open, close) => `${open}${fetch}${close}`);
}
/** `owner/repo` of the releases: `repository` of core/manifest.json. */
export function releaseRepo(root = REPO_ROOT) {
  const { repository } = readJson(path.join(root, 'core', 'manifest.json'));
  const m = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)$/.exec(repository);
  if (!m) throw new Error(`core/manifest.json: repository must be https://github.com/<owner>/<repo> (got ${repository})`);
  return m[1];
}
export function loadRegistry(root = REPO_ROOT) {
  return readJson(path.join(root, 'registry', 'skills.json'));
}
export function loadLock(root = REPO_ROOT) {
  return readJson(path.join(root, 'registry', 'skills.lock.json'));
}

// Runtime artifacts that tools create next to vendored scripts; never part of a build.
const IGNORED = new Set(['__pycache__', '.DS_Store', 'node_modules']);

function listFiles(dir, base = dir) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (IGNORED.has(e.name) || e.name.endsWith('.pyc')) continue;
    const abs = path.join(dir, e.name);
    if (e.isDirectory()) out.push(...listFiles(abs, base));
    else if (e.isFile()) out.push(path.relative(base, abs).split(path.sep).join('/'));
  }
  return out.sort();
}
export { listFiles };

function copyEntry(src, dest, exclude = []) {
  const st = fs.statSync(src);
  if (st.isFile()) {
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.copyFileSync(src, dest);
    fs.chmodSync(dest, st.mode);
    return;
  }
  for (const rel of listFiles(src)) {
    if (exclude.some((x) => rel === x || rel.startsWith(`${x}/`))) continue;
    const to = path.join(dest, rel);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.copyFileSync(path.join(src, rel), to);
    fs.chmodSync(to, fs.statSync(path.join(src, rel)).mode);
  }
}

/** Where a build into the repository's plugins/ keeps its temporary folders: ignored by git, same volume. */
export const STAGING = path.join('.cache', 'staging');

/** The last line of every Markdown file an overlay op changed (the changes are in MODIFICATIONS.md). */
export const CLOSING_LINE = '<!-- dfw-marketplace: this file differs from upstream; see MODIFICATIONS.md at the plugin root. -->';
/** Written at the root of every vendored plugin that has at least one overlay op. */
export const MODIFICATIONS = 'MODIFICATIONS.md';

/** The folder for staging and replaced copies of plugins built into `outRoot`. */
export function stagingDir(outRoot, root = REPO_ROOT) {
  // A killed build must leave nothing inside the repository's plugins/ (the upstream bot stages that folder).
  return path.resolve(outRoot) === path.resolve(root, 'plugins') ? path.join(root, STAGING) : path.join(outRoot, '.staging');
}

/** Folders an earlier, killed build or update left for this plugin (`<plugin>.build-*`, `.old-*`, `.replaced-*`). */
function leftovers(dir, plugin) {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir).filter((n) => ['build', 'old', 'replaced'].some((k) => n.startsWith(`${plugin}.${k}-`)));
}

/** The text of MODIFICATIONS.md: the upstream commit and one line per overlay op (file, kind, reason). */
function modificationsText(skill, sha, log) {
  const one = (t) => String(t).replace(/\s+/g, ' ').trim();
  return [
    '# Modifications by dfw-marketplace',
    '',
    `This plugin is a copy of https://github.com/${skill.repo} at commit \`${sha}\`, adapted at build time by the ops of \`overlays/${skill.id}.json\` in the dfw-marketplace repository. Every upstream file not listed here is as upstream published it. Each changed Markdown file ends with a comment line that points at this file. \`.claude-plugin/plugin.json\`, \`UPSTREAM.json\` and this file are written by the build and are not upstream files.`,
    '',
    ...log.flatMap((e) => e.files.map((f) => `- \`${f}\`: ${e.kind}. ${one(e.why)}`)),
    '',
  ].join('\n');
}

/** Append the closing comment line to every Markdown file an op changed and that still exists. */
function closeChangedFiles(dir, log) {
  const changed = new Set(log.filter((e) => e.op !== 'delete').flatMap((e) => e.files));
  for (const rel of [...changed].sort()) {
    const file = path.join(dir, rel);
    if (!rel.endsWith('.md') || !fs.existsSync(file)) continue;
    const text = fs.readFileSync(file, 'utf8');
    fs.writeFileSync(file, `${text}${text.endsWith('\n') ? '' : '\n'}${CLOSING_LINE}\n`);
  }
}

/**
 * The version of a vendored plugin: the upstream commit, then a digest of every file the plugin
 * ships. A host updates an installed plugin only when its version changed, and an overlay changes the
 * files at the same upstream commit. The digest reads names and bytes in one order, so it is the same
 * on every machine; `manifest` is plugin.json without a version. The hyphen keeps the pre-release one
 * identifier with a letter or hyphen in it: semver refuses a number with a leading zero.
 */
function vendoredVersion(dir, sha, manifest) {
  const hash = createHash('sha256');
  const add = (name, bytes) => hash.update(`${name}\0${bytes.length}\0`).update(bytes);
  for (const rel of listFiles(dir)) add(rel, fs.readFileSync(path.join(dir, rel)));
  add(PLUGIN_JSON, Buffer.from(JSON.stringify(manifest)));
  return `0.0.0-${sha.slice(0, 7)}-${hash.digest('hex').slice(0, 8)}`;
}

/** Where Claude Code and Copilot read the manifest of a vendored plugin. */
const PLUGIN_JSON = '.claude-plugin/plugin.json';

/** Copy the included upstream files into `dest`, apply the overlay, write the manifest and the notes. */
function assemblePlugin(skill, sha, dest, { root, cache }) {
  const src = fetchAt(skill.repo, sha, cache, [...skill.include.map((i) => i.from), ...(skill.licenseFiles || [])]);
  // All sources first, then the copies: a half-copied candidate would list files as removed that upstream still has.
  for (const inc of skill.include)
    if (!fs.existsSync(path.join(src, inc.from)))
      throw new Error(
        `${skill.id}: "${inc.from}" does not exist upstream at ${sha.slice(0, 7)}. Upstream layout changed; update registry/skills.json.`,
      );
  for (const lf of skill.licenseFiles || [])
    if (!fs.existsSync(path.join(src, lf))) throw new Error(`${skill.id}: license file "${lf}" missing upstream.`);
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  for (const inc of skill.include) copyEntry(path.join(src, inc.from), path.join(dest, inc.to), inc.exclude || []);
  for (const lf of skill.licenseFiles || []) fs.copyFileSync(path.join(src, lf), path.join(dest, path.basename(lf)));
  const log = applyOverlay(dest, loadOverlay(root, skill.id), root);
  closeChangedFiles(dest, log);
  if (log.length) fs.writeFileSync(path.join(dest, MODIFICATIONS), modificationsText(skill, sha, log));
  const manifest = {
    name: skill.plugin,
    description: skill.description,
    author: { name: skill.author },
    license: skill.license,
    homepage: skill.homepage,
    repository: `https://github.com/${skill.repo}`,
  };
  if (skill.skillsPath) manifest.skills = skill.skillsPath;
  const upstream = {
    id: skill.id,
    repo: skill.repo,
    sha,
    track: skill.track,
    include: skill.include,
    overlay: log.map((e) => ({ op: e.op, file: e.file, why: e.why })),
    mode: skill.mode || 'plugin',
  };
  writeJson(path.join(dest, 'UPSTREAM.json'), upstream);
  // Last: the version names everything else in the folder.
  const { name, ...rest } = manifest;
  writeJson(path.join(dest, PLUGIN_JSON), { name, version: vendoredVersion(dest, sha, manifest), ...rest });
  return upstream;
}

/**
 * Build one vendored plugin into outRoot/<plugin>. Returns build metadata.
 *
 * Staged (the default): the plugin is assembled in a staging folder and replaces the old folder by
 * two renames only when every overlay op applied, so a failed op leaves the old folder as it was.
 * `keepReplacedAt`: the replaced folder is renamed to this path instead of being deleted, so the
 * caller can put it back (skills.mjs apply and rollback). `staged: false` builds in place: for a
 * candidate in an empty temporary folder, whose half-built state the proposal still compares.
 */
export function buildPlugin(
  skill,
  sha,
  { outRoot = path.join(REPO_ROOT, 'plugins'), root = REPO_ROOT, staged = true, keepReplacedAt, cache = CACHE } = {},
) {
  if (skill.plugin === 'dfw') throw new Error('Refusing to build over the local dfw plugin.');
  const dest = path.join(outRoot, skill.plugin);
  if (!staged) return assemblePlugin(skill, sha, dest, { root, cache });
  const dir = stagingDir(outRoot, root);
  fs.mkdirSync(dir, { recursive: true });
  // A `finally` does not run when the process is killed: start by removing what such a run left.
  for (const n of leftovers(dir, skill.plugin)) fs.rmSync(path.join(dir, n), { recursive: true, force: true });
  const stage = fs.mkdtempSync(path.join(dir, `${skill.plugin}.build-`));
  const old = keepReplacedAt || `${stage.replace('.build-', '.old-')}`;
  try {
    const upstream = assemblePlugin(skill, sha, stage, { root, cache });
    const had = fs.existsSync(dest);
    fs.mkdirSync(outRoot, { recursive: true });
    if (had) fs.renameSync(dest, old);
    try {
      fs.renameSync(stage, dest);
    } catch (e) {
      if (had) fs.renameSync(old, dest);
      throw e;
    }
    if (!keepReplacedAt) fs.rmSync(old, { recursive: true, force: true });
    return upstream;
  } finally {
    fs.rmSync(stage, { recursive: true, force: true });
  }
}

/** Copilot (and similar hosts) custom agents: <name>.agent.md with name + description frontmatter. */
function renderAgent(text, host) {
  const m = text.match(/^---\n([\s\S]*?)\n---\n?([\s\S]*)$/);
  if (!m || host.id === 'claude') return renderText(text, host.id);
  const keep = m[1].split('\n').filter((l) => /^(name|description):/.test(l));
  return `---\n${keep.join('\n')}\n---\n${renderText(m[2], host.id)}`;
}

function renderTree(dest, kind, host) {
  const files = fs.statSync(dest).isFile() ? [dest] : listFiles(dest).map((r) => path.join(dest, r));
  for (const f of files) {
    if (!f.endsWith('.md')) continue;
    const text = fs.readFileSync(f, 'utf8');
    if (kind === 'agent') {
      fs.writeFileSync(f, renderAgent(text, host));
      if (host.id !== 'claude' && !f.endsWith('.agent.md')) fs.renameSync(f, f.replace(/\.md$/, '.agent.md'));
    } else fs.writeFileSync(f, renderText(text, host.id));
  }
}

/**
 * Locations a host reads by default at a plugin root. The one dfw folder serves every host, so none
 * may exist there: Claude Code always loads a root skills/ (and a root SKILL.md, agents/,
 * hooks/hooks.json, .mcp.json), Copilot reads skills/, agents/, hooks.json and hooks/hooks.json
 * when its manifest names nothing, and .plugin/ or .github/plugin/plugin.json would be read as a
 * Copilot manifest before the root plugin.json. Each host's text lives under hosts/<host>/.
 */
export const ROOT_DEFAULTS = ['skills', 'agents', 'hooks', 'hooks.json', 'SKILL.md', '.mcp.json', '.plugin', '.github/plugin/plugin.json'];

/** Plugin folders earlier versions generated; the build deletes them and the check reports them. */
export const RETIRED_PLUGINS = ['dfw-copilot'];

/** Folders in plugins/ a clean build does not make (a retired plugins/dfw-copilot, a dropped plugin). */
export function strayPlugins(pluginsDir, built) {
  if (!fs.existsSync(pluginsDir)) return [];
  return fs
    .readdirSync(pluginsDir, { withFileTypes: true })
    .filter((e) => e.isDirectory() && !built.includes(e.name))
    .map((e) => `plugins/${e.name}: not part of a clean build (delete it, or run npm run build)`)
    .sort();
}

/** The default locations present at a plugin root, as error lines naming the path and the rule. */
export function rootDefaults(dir, label = path.basename(dir)) {
  return ROOT_DEFAULTS.filter((rel) => fs.existsSync(path.join(dir, rel))).map(
    (rel) =>
      `${label}/${rel}: a host reads this location by default; the dfw plugin keeps each host's skill, agents and hooks under hosts/<host>/ (adapters/core-copy.json).`,
  );
}

/** The adapters of the dfw plugin, one per host (registry/skills.json `local`), each read once. */
function dfwAdapters(root) {
  const seen = new Set();
  const out = [];
  for (const l of loadRegistry(root).local || []) {
    const adapter = l.adapter || 'claude-code';
    if (seen.has(adapter)) continue;
    seen.add(adapter);
    out.push({ adapter, spec: readJson(path.join(root, 'adapters', adapter, 'assemble.json')) });
  }
  return out;
}

/**
 * Assemble the one dfw plugin folder (plugins/dfw) for every host adapter: the shared core files
 * once at the root, then for each host its rendered skill and agents and its adapter files under
 * hosts/<host>/, and its manifest. Built in a staging folder that replaces the old one only when
 * no host default location appeared at the root.
 */
export function assembleDfw({ root = REPO_ROOT, outRoot = path.join(root, 'plugins') } = {}) {
  const adapters = dfwAdapters(root);
  const plugins = [...new Set(adapters.map((a) => a.spec.plugin))];
  if (plugins.length !== 1) throw new Error(`assemble dfw: every adapter must build the same plugin folder (got ${plugins.join(', ')})`);
  const plugin = plugins[0];
  const coreCopy = readJson(path.join(root, 'adapters', 'core-copy.json'));
  fs.mkdirSync(outRoot, { recursive: true });
  const stage = fs.mkdtempSync(path.join(outRoot, `.${plugin}-build-`));
  try {
    const copy = (c, base, host, label) => {
      const from = path.join(root, c.from);
      if (!fs.existsSync(from)) throw new Error(`assemble ${label}: ${c.from} does not exist`);
      copyEntry(from, path.join(base, c.to));
      if (c.render) renderTree(path.join(base, c.to), c.render, c.host ? getHost(c.host) : host);
    };
    for (const c of coreCopy.shared) copy(c, stage, null, 'shared');
    const repo = releaseRepo(root);
    for (const name of listFiles(path.join(stage, 'bin'))) {
      const file = path.join(stage, 'bin', name);
      fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replaceAll(SOURCE_REPO, repo));
    }
    const core = readJson(path.join(root, 'core', 'manifest.json'));
    for (const { adapter, spec } of adapters) {
      const host = getHost(spec.host || 'claude');
      const hostDir = path.join(stage, 'hosts', host.id);
      for (const c of [...coreCopy.hostText, ...spec.copy]) copy(c, hostDir, host, adapter);
      // One manifest source (core/manifest.json) rendered in each host's format and location.
      const manifest = { ...core, name: spec.name || core.name, ...(spec.manifestExtra || {}) };
      if (spec.agentFiles) {
        // Claude Code: `agents` replaces the agents/ scan and takes .md files, one entry each.
        const dir = manifest.agents.replace(/^\.\//, '');
        manifest.agents = listFiles(path.join(stage, dir))
          .filter((f) => f.endsWith('.md'))
          .map((f) => `./${path.posix.join(dir, f)}`);
      }
      if (spec.manifest !== '.claude-plugin/plugin.json') delete manifest.dependencies; // kept in dfw.json
      writeJson(path.join(stage, spec.manifest), manifest);
    }
    writeJson(path.join(stage, 'dfw.json'), { version: core.version, dependencies: core.dependencies || [] });
    const names = adapters.map((a) => getHost(a.spec.host).name).join(' and ');
    fs.writeFileSync(
      path.join(stage, 'GENERATED.md'),
      `# Generated directory\n\nThis plugin folder serves ${names}. It is assembled by \`npm run build\` from \`core/\` (\`adapters/core-copy.json\`: shared files at the root) and \`adapters/<host>/\` (each host's skill, agents and hooks under \`hosts/<host>/\`, named only by that host's manifest). Do not edit files here; edit the sources and rebuild.\n`,
    );
    const refused = rootDefaults(stage, plugin);
    if (refused.length) throw new Error(`assemble dfw: refused, nothing written:\n${refused.join('\n')}`);
    const dest = path.join(outRoot, plugin);
    fs.rmSync(dest, { recursive: true, force: true });
    fs.renameSync(stage, dest);
  } finally {
    fs.rmSync(stage, { recursive: true, force: true });
  }
  for (const old of RETIRED_PLUGINS) fs.rmSync(path.join(outRoot, old), { recursive: true, force: true });
  return { plugin, hosts: adapters.map((a) => a.spec.host) };
}

/**
 * One marketplace per host format, same name ("dfw-marketplace") and same vendored skills, both
 * listing dfw from the one folder ./plugins/dfw at the core version:
 * - .claude-plugin/marketplace.json (Claude Code)
 * - .github/plugin/marketplace.json (GitHub Copilot, read before the Claude Code file)
 */
export function writeMarketplace(registry, lock, { root = REPO_ROOT } = {}) {
  const skills = registry.skills.map((s) => {
    if (!lock.skills[s.id]?.sha) throw new Error(`No lock entry for ${s.id}`);
    return {
      name: s.plugin,
      source: `./plugins/${s.plugin}`,
      description: s.description,
      // Of the built plugin: a host compares this one with what it has installed.
      version: readJson(path.join(root, 'plugins', s.plugin, PLUGIN_JSON)).version,
      category: 'design',
      license: s.license,
    };
  });
  const core = readJson(path.join(root, 'core', 'manifest.json'));
  const out = {};
  for (const l of registry.local || []) {
    const spec = readJson(path.join(root, 'adapters', l.adapter, 'assemble.json'));
    const entry = {
      name: spec.name || core.name,
      source: `./plugins/${spec.plugin}`,
      description: l.description,
      version: core.version,
      category: l.category,
    };
    const file = l.marketplace || path.join('.claude-plugin', 'marketplace.json');
    const mp = {
      name: registry.marketplace.name,
      owner: registry.marketplace.owner,
      metadata: { description: registry.marketplace.description },
      plugins: [entry, ...skills],
    };
    writeJson(path.join(root, file), mp);
    out[file] = mp;
  }
  return out[path.join('.claude-plugin', 'marketplace.json')] || Object.values(out)[0];
}

/** The Rust crates linked into the binary, from native/crate-licenses.json (scripts/crate-licenses.mjs). */
function crateNotices(root) {
  const file = path.join(root, 'native', 'crate-licenses.json');
  if (!fs.existsSync(file)) return [];
  const { crates, releaseTargets } = readJson(file);
  const linkedOn = (c) =>
    c.linked.length === releaseTargets.length
      ? 'all release targets'
      : c.linked.length
        ? c.linked.join(', ')
        : 'no release target (a test-only, build-time or other-platform crate)';
  return [
    '## Rust crates in the dfw binary',
    '',
    `Every crate of \`native/Cargo.lock\` (${crates.length}), with the licence its own manifest declares (\`cargo metadata\` for each release target: ${releaseTargets.join(', ')}). Direct dependencies are marked. Regenerate with \`node scripts/crate-licenses.mjs\`.`,
    '',
    '| Crate | Version | License | Direct | Linked on |',
    '|---|---|---|---|---|',
    ...crates.map((c) => `| ${c.name} | ${c.version} | ${c.license} | ${c.direct ? 'yes' : ''} | ${linkedOn(c)} |`),
    '',
  ];
}

/** The text of THIRD_PARTY_NOTICES.md, from the registry, the lock and native/crate-licenses.json. */
export function noticesText(registry, lock, { root = REPO_ROOT } = {}) {
  const lines = [
    '# Third-party notices',
    '',
    'This repository vendors copies of the following projects at the commits listed, adapted at build time by the declarative overlays in `overlays/`. Each plugin directory contains the upstream license file(s), an `UPSTREAM.json` with the exact commit and, when at least one file was adapted, a `MODIFICATIONS.md` that lists every changed file and why; each changed Markdown file ends with a comment line that points at it.',
    '',
    '| Plugin | Upstream | Commit | License | Author |',
    '|---|---|---|---|---|',
  ];
  for (const s of registry.skills) {
    const sha = lock.skills[s.id].sha;
    lines.push(`| ${s.plugin} | https://github.com/${s.repo} | \`${sha.slice(0, 12)}\` | ${s.license} | ${s.author} |`);
  }
  lines.push(
    '',
    'The `dfw` plugin, the `dfw` binary (the Rust crate in `native/`), scripts, overlays and policies are original work under the MIT license (see LICENSE).',
    '',
    '## Code and data in the dfw binary',
    '',
    '| Item | Upstream | License | How it is used |',
    '|---|---|---|---|',
    '| pixelmatch 8.0.0 | https://github.com/mapbox/pixelmatch (Copyright (c) 2025, Mapbox) | ISC | Ported to Rust for `dfw diff` (`native/src/browser/pixeldiff.rs`); licence in `core/assets/vendor/LICENSE-pixelmatch` |',
    '| Lucide icons | https://github.com/lucide-icons/lucide (Copyright (c) Lucide Icons and Contributors) | ISC | The icon set of `dfw icons`, vendored at tag 1.64.0 in `core/assets/icons/` (licence in `LICENSE-lucide`) and embedded in the binary |',
    // The Linux binaries are static musl builds: the Rust musl targets' self-contained C runtime is
    // linked in (lib/rustlib/<target>/lib/self-contained of the toolchain in native/rust-toolchain.toml).
    "| musl libc 1.2.5 | https://musl.libc.org (Copyright © 2005-2020 Rich Felker, et al.) | MIT (some parts under other permissive notices, see musl's COPYRIGHT below) | The C library and its start files (`crt1.o`, `crti.o`, `crtn.o`), linked statically into the Linux binaries only, from the Rust musl target |",
    '| LLVM libunwind | https://github.com/llvm/llvm-project (libunwind) | Apache-2.0 WITH LLVM-exception | Stack unwinding for Rust panics, linked statically into the Linux binaries only, from the Rust musl target |',
    '| LLVM compiler-rt crtbegin.o, crtend.o | https://github.com/llvm/llvm-project (compiler-rt) | Apache-2.0 WITH LLVM-exception | Constructor and destructor start files, linked statically into the Linux binaries only, from the Rust musl target |',
    '',
    "Downloaded on the user's machine, not shipped: axe-core 4.14.0 (https://github.com/dequelabs/axe-core, MPL-2.0), fetched by `dfw setup --a11y` (or `dfw install`) from the npm registry with its integrity hash checked and injected unmodified into rendered pages by `dfw check`; Google's chrome-headless-shell (Chrome for Testing, BSD-3-Clause and its own notices), fetched only by `dfw setup --browser`, or by `dfw install` when no Chromium-based browser is found (`--no-runtime` skips it), and not on Linux systems without glibc, where it cannot run. dfw otherwise drives an already-installed Chromium-based browser.",
    '',
    ...crateNotices(root),
    '',
    ...muslCopyright(root),
  );
  return lines.join('\n');
}

/** musl's COPYRIGHT (MIT, and the permissive notices of the parts under other terms), kept in `native/licenses/`. */
export const MUSL_COPYRIGHT = path.join('native', 'licenses', 'musl-1.2.5-COPYRIGHT');

function muslCopyright(root) {
  const text = fs.readFileSync(path.join(root, MUSL_COPYRIGHT), 'utf8').trimEnd();
  return ['## musl libc 1.2.5 COPYRIGHT (Linux binaries)', '', '```text', text, '```'];
}

export function writeNotices(registry, lock, { root = REPO_ROOT } = {}) {
  fs.writeFileSync(path.join(root, NOTICES), noticesText(registry, lock, { root }));
}

export function buildAll({ only, root = REPO_ROOT, outRoot, staged, cache } = {}) {
  const registry = loadRegistry(root);
  const lock = loadLock(root);
  const results = [];
  if (!only) assembleDfw({ root, outRoot: outRoot || path.join(root, 'plugins') });
  for (const s of registry.skills) {
    if (only && !only.includes(s.id)) continue;
    const sha = lock.skills[s.id]?.sha;
    if (!sha) throw new Error(`registry has "${s.id}" but the lock has no entry for it. Run: node scripts/skills.mjs propose ${s.id}`);
    results.push(buildPlugin(s, sha, { outRoot: outRoot || path.join(root, 'plugins'), root, staged, cache }));
  }
  if (!outRoot) {
    writeMarketplace(registry, lock, { root });
    writeNotices(registry, lock, { root });
  }
  return results;
}
