#!/usr/bin/env node
// Build vendored plugins from the lock (the lock is the INPUT; builds are reproducible).
//   node scripts/build.mjs            the release version (from native/Cargo.toml, lib/version.mjs), the
//                                     Studio's injected bundles (build-overlay.mjs), then every
//                                     plugin + marketplace.json + notices, and the part of
//                                     install.sh that comes from core/bin/fetch.sh
//   node scripts/build.mjs --only id  rebuild one plugin
//   node scripts/build.mjs --check    rebuild into a temp dir and fail if committed plugins, the
//                                     committed bundles, THIRD_PARTY_NOTICES.md or a version differ
import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';
import { buildAll, REPO_ROOT, NOTICES, loadLock, loadRegistry, installerText, listFiles, noticesText, strayPlugins } from './lib/build.mjs';
import { syncVersions, versionMismatch } from './lib/version.mjs';

const args = process.argv.slice(2);
const only = args.includes('--only') ? args[args.indexOf('--only') + 1].split(',') : undefined;

const INSTALLER = path.join(REPO_ROOT, 'install.sh');

/** core/studio/overlay.js and live.js from their modules (the binary embeds them, so first). */
function overlay(check) {
  const r = spawnSync(process.execPath, [path.join(REPO_ROOT, 'scripts', 'build-overlay.mjs'), ...(check ? ['--check'] : [])], {
    stdio: 'inherit',
  });
  if (r.status !== 0) throw new Error(check ? 'the Studio bundles are stale (npm run build:overlay)' : 'build-overlay failed');
}

try {
  // First: the plugin manifests take their version from core/manifest.json.
  if (!only && !args.includes('--check')) for (const file of syncVersions(REPO_ROOT)) console.log(`version written: ${file}`);
  if (!only) overlay(args.includes('--check'));
  if (args.includes('--check')) {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-build-check-'));
    buildAll({ only, outRoot: tmp });
    const diffs = [];
    const targets = [
      ...(only ? [] : [...new Set((loadRegistry().local || []).map((l) => l.plugin))].map((plugin) => ({ plugin }))),
      ...loadRegistry().skills.filter((s) => !only || only.includes(s.id)),
    ];
    // A folder in plugins/ that a clean build does not make (a retired plugins/dfw-copilot, a
    // plugin dropped from the registry) would still be committed and listed by nobody.
    if (!only)
      diffs.push(
        ...strayPlugins(
          path.join(REPO_ROOT, 'plugins'),
          targets.map((t) => t.plugin),
        ),
      );
    for (const s of targets) {
      const a = path.join(REPO_ROOT, 'plugins', s.plugin);
      const b = path.join(tmp, s.plugin);
      const fa = new Set(listFiles(a));
      const fb = new Set(listFiles(b));
      for (const f of fb) if (!fa.has(f)) diffs.push(`${s.plugin}/${f}: missing in committed copy`);
      for (const f of fa) if (!fb.has(f)) diffs.push(`${s.plugin}/${f}: not produced by the build (hand edit?)`);
      for (const f of fa)
        if (fb.has(f) && !fs.readFileSync(path.join(a, f)).equals(fs.readFileSync(path.join(b, f))))
          diffs.push(`${s.plugin}/${f}: content differs from a clean build`);
    }
    fs.rmSync(tmp, { recursive: true, force: true });
    if (!only) {
      const versions = versionMismatch(REPO_ROOT);
      if (versions) diffs.push(versions);
      if (fs.readFileSync(INSTALLER, 'utf8') !== installerText())
        diffs.push('install.sh: its part from core/bin/fetch.sh differs (npm run build)');
      const notices = path.join(REPO_ROOT, NOTICES);
      const committed = fs.existsSync(notices) ? fs.readFileSync(notices, 'utf8') : null;
      if (committed !== noticesText(loadRegistry(), loadLock()))
        diffs.push(`${NOTICES}: ${committed === null ? 'missing' : 'content differs from a clean build'} (npm run build)`);
    }
    if (diffs.length) {
      console.error(`Build check failed (${diffs.length}):\n${diffs.slice(0, 50).join('\n')}`);
      process.exit(1);
    }
    console.log(`Build check: committed plugins and ${NOTICES} match a clean build from the lock.`);
  } else {
    if (!only) fs.writeFileSync(INSTALLER, installerText());
    const res = buildAll({ only });
    if (!only) console.log('assembled dfw (core + adapters/claude-code + adapters/copilot)');
    for (const r of res) console.log(`built ${r.id} @ ${r.sha.slice(0, 7)} (${r.overlay.length} overlay op(s))`);
  }
} catch (e) {
  console.error(`build failed: ${e.message}`);
  process.exit(1);
}
