// The vendored skills' build and update tooling: the staged build, MODIFICATIONS.md and the closing
// line, the conflict lint against its baseline, the named-part and size checks, validation's exit
// status, and skills.mjs apply, rollback, propose and baseline. Every test builds from a small git
// repository it makes in its own temporary folder: no network, nothing written in this repository.
// One file, over 800 lines (testing.md T14): every test here shares the two fixtures below (a
// marketplace root with a local upstream, and a root of built-looking plugin folders), and the
// tests of build, apply, rollback, propose and the baseline read the same state from both sides.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync, spawnSync } from 'node:child_process';
import {
  buildPlugin,
  buildAll,
  writeMarketplace,
  noticesText,
  loadRegistry,
  loadLock,
  listFiles,
  stagingDir,
  CLOSING_LINE,
  MODIFICATIONS,
} from '../../scripts/lib/build.mjs';
import {
  conflictLint,
  conflictBaselineCheck,
  readyEntries,
  unnamedCheck,
  sizeCheck,
  vendoredChecks,
  candidateFindings,
  leftoverCheck,
  readBaseline,
  marketplaceVersionCheck,
  CONFLICT_BASELINE,
} from '../../scripts/lib/checks.mjs';
import { applyOverlay } from '../../scripts/lib/overlay.mjs';
import { fetchAt } from '../../scripts/lib/git.mjs';
import {
  applySkill,
  rollbackSkill,
  proposeCandidate,
  renderReport,
  baselineAdd,
  baselinePrune,
  dropCommands,
  dropFirstPinCommands,
} from '../../scripts/skills.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const tmp = (name) => fs.mkdtempSync(path.join(os.tmpdir(), `dfw-vendored-${name}-`));
const write = (file, text) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
};
const json = (file, data) => write(file, JSON.stringify(data, null, 2) + '\n');
const read = (file) => fs.readFileSync(file, 'utf8');
const git = (cwd, ...args) =>
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'commit.gpgsign=false', ...args], {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  }).trim();

/** Every file under `dir` with its bytes, to compare a folder before and after. */
const snapshot = (dir) => new Map(listFiles(dir).map((f) => [f, fs.readFileSync(path.join(dir, f)).toString('base64')]));
const same = (a, b) => assert.deepEqual([...a].sort(), [...b].sort());

const SKILL_A = '---\nname: demo\ndescription: Upstream description.\n---\n\n# Demo\nKeep this line.\nThe last sentence has no newline.';
const SKILL_B = SKILL_A.replace('Keep this line.', 'Keep that line.');

/**
 * A marketplace root in a temporary folder with one vendored skill `demo`, and a local git
 * repository as its upstream with two commits: A, and B (one sentence reworded, one file added).
 * `pattern` is the text the overlay's replace op looks for.
 */
function fixture({ pattern = 'Keep this line\\.', rules, maxBytes = 5000, extraSkills = [] } = {}) {
  const dir = tmp('root');
  const upstream = path.join(dir, 'upstream');
  write(path.join(upstream, 'skills/demo/SKILL.md'), SKILL_A);
  write(path.join(upstream, 'skills/demo/ref.md'), 'Reference text.\n');
  write(path.join(upstream, 'LICENSE'), 'MIT\n');
  git(upstream, 'init', '-q');
  git(upstream, 'add', '.');
  git(upstream, 'commit', '-q', '-m', 'a');
  const shaA = git(upstream, 'rev-parse', 'HEAD');
  write(path.join(upstream, 'skills/demo/SKILL.md'), SKILL_B);
  // B also brings a line the conflict lint flags (owns-design-md).
  write(path.join(upstream, 'skills/demo/only-in-b.md'), 'Then write DESIGN.md at the project root.\n');
  git(upstream, 'add', '.');
  git(upstream, 'commit', '-q', '-m', 'b');
  const shaB = git(upstream, 'rev-parse', 'HEAD');

  const root = path.join(dir, 'repo');
  const skill = {
    id: 'demo',
    plugin: 'demo',
    repo: upstream,
    track: 'main',
    license: 'MIT',
    author: 'T',
    homepage: 'https://example.invalid',
    description: 'Demo skill.',
    include: [{ from: 'skills/demo', to: 'skills/demo' }],
    licenseFiles: ['LICENSE'],
  };
  json(path.join(root, 'registry/skills.json'), {
    marketplace: { name: 'demo-market', owner: { name: 't' }, description: 'd' },
    local: [
      {
        plugin: 'dfw',
        adapter: 'claude-code',
        host: 'claude',
        marketplace: '.claude-plugin/marketplace.json',
        category: 'design',
        description: 'd',
      },
      {
        plugin: 'dfw',
        adapter: 'copilot',
        host: 'copilot',
        marketplace: '.github/plugin/marketplace.json',
        category: 'design',
        description: 'd',
      },
    ],
    skills: [skill, ...extraSkills],
  });
  json(path.join(root, 'registry/skills.lock.json'), { skills: {} });
  json(path.join(root, 'registry/stack-lint.json'), {
    rules: rules || JSON.parse(read(path.join(REPO, 'registry/stack-lint.json'))).rules,
  });
  json(path.join(root, 'registry/xref.json'), {
    requiredFiles: {},
    maxBytes: { demo: { 'skills/demo/SKILL.md': { bytes: maxBytes, source: 'the test' } } },
  });
  json(path.join(root, 'overlays/demo.json'), {
    ops: [
      { op: 'description', file: 'skills/demo/SKILL.md', value: 'Narrow description.', why: 'dfw routes it.' },
      {
        op: 'replace',
        file: 'skills/demo/SKILL.md',
        pattern,
        flags: '',
        with: 'Kept by dfw.',
        min: 1,
        why: 'The line said `hooks on`; `node <skill-dir>/x` too.',
      },
    ],
  });
  json(path.join(root, 'adapters/claude-code/assemble.json'), { plugin: 'dfw', name: 'dfw' });
  json(path.join(root, 'adapters/copilot/assemble.json'), { plugin: 'dfw', name: 'dfw' });
  json(path.join(root, 'core/manifest.json'), { name: 'dfw', version: '0.0.1' });
  write(path.join(root, 'native/licenses/musl-1.2.5-COPYRIGHT'), 'musl\n');
  // The dfw plugin's text names the skill, as the "named" check wants.
  write(path.join(root, 'plugins/dfw/hosts/claude/skills/dfw/SKILL.md'), 'Delegate to `demo:demo`.\n');
  const cache = path.join(dir, 'cache');
  const pin = (sha) => {
    buildPlugin(skill, sha, { outRoot: path.join(root, 'plugins'), root, cache });
    json(path.join(root, 'registry/skills.lock.json'), { skills: { demo: { repo: upstream, sha, lockedAt: '2020-01-01' } } });
    buildAll({ only: ['demo'], root, cache });
  };
  /** The four files a pin move rewrites, as text (null when absent). */
  const pinFiles = () =>
    ['registry/skills.lock.json', '.claude-plugin/marketplace.json', '.github/plugin/marketplace.json', 'THIRD_PARTY_NOTICES.md'].map(
      (f) => (fs.existsSync(path.join(root, f)) ? read(path.join(root, f)) : null),
    );
  const plugin = path.join(root, 'plugins/demo');
  return {
    dir,
    root,
    upstream,
    shaA,
    shaB,
    skill,
    cache,
    pin,
    pinFiles,
    plugin,
    cleanup: () => fs.rmSync(dir, { recursive: true, force: true }),
  };
}

const ok = () => ({ ok: true, out: '' });
const failing = () => ({ ok: false, out: 'ERROR the validation said no' });

test('overlay: a failed op leaves the previous plugin folder untouched and no other folder in plugins', () => {
  const f = fixture();
  try {
    f.pin(f.shaA);
    const before = snapshot(f.plugin);
    const folders = fs.readdirSync(path.join(f.root, 'plugins')).sort();
    // At B the sentence the replace op is tied to has other words.
    assert.throws(
      () => buildPlugin(f.skill, f.shaB, { outRoot: path.join(f.root, 'plugins'), root: f.root, cache: f.cache }),
      /overlay op #2 \(replace skills\/demo\/SKILL\.md\): pattern .* matched 0 time\(s\), expected >= 1/,
    );
    same(snapshot(f.plugin), before);
    assert.deepEqual(fs.readdirSync(path.join(f.root, 'plugins')).sort(), folders);
    assert.deepEqual(fs.readdirSync(stagingDir(path.join(f.root, 'plugins'), f.root)), [], 'no staging folder is left');
  } finally {
    f.cleanup();
  }
});

test('version: it changes when a shipped file changes, only then, and is the same in the manifest and both marketplaces', () => {
  const f = fixture();
  try {
    const overlayFile = path.join(f.root, 'overlays/demo.json');
    const upstreamVersion = `0.0.0-${f.shaA.slice(0, 7)}`;
    /** The version a build gives the plugin; the marketplaces, written after it, must say the same. */
    const build = () => {
      f.pin(f.shaA);
      writeMarketplace(loadRegistry(f.root), loadLock(f.root), { root: f.root });
      const { version } = JSON.parse(read(path.join(f.plugin, '.claude-plugin/plugin.json')));
      for (const file of ['.claude-plugin/marketplace.json', '.github/plugin/marketplace.json'])
        assert.equal(JSON.parse(read(path.join(f.root, file))).plugins.find((p) => p.name === 'demo').version, version, file);
      assert.deepEqual(marketplaceVersionCheck(f.root), []);
      return version;
    };
    const editOverlay = (change) => {
      const overlay = JSON.parse(read(overlayFile));
      change(overlay.ops[1]);
      json(overlayFile, overlay);
    };
    const first = build();
    // One pre-release identifier with a hyphen: never a number, so a digest of digits with a leading zero is valid too.
    assert.match(first, /^0\.0\.0-[0-9a-f]{7}-[0-9a-f]{8}$/);
    assert.ok(first.startsWith(`${upstreamVersion}-`), 'it still names the upstream commit, and sorts after the version without a digest');

    assert.equal(build(), first, 'the same input');
    const file = path.join(f.plugin, 'skills/demo/SKILL.md');
    fs.utimesSync(file, 1, 1);
    assert.equal(build(), first, 'no time, no folder and no earlier build in it');
    editOverlay((op) => (op.flags = 'g'));
    assert.equal(build(), first, 'an overlay written in another way that ships the same files');

    editOverlay((op) => (op.with = 'Kept by dfw, in other words.'));
    const second = build();
    assert.notEqual(second, first, 'an overlay that changes a file, at the same upstream commit');
    assert.ok(second.startsWith(`${upstreamVersion}-`));
    editOverlay((op) => (op.with = 'Kept by dfw.'));
    assert.equal(build(), first, 'the files as they were have the version they had');

    // A marketplace entry left at another version tells the hosts that there is nothing to update.
    const market = path.join(f.root, '.github/plugin/marketplace.json');
    fs.writeFileSync(market, read(market).replace(first, upstreamVersion));
    assert.match(marketplaceVersionCheck(f.root).join('\n'), /\.github.plugin.marketplace\.json: demo version .* plugins\/demo says /);
  } finally {
    f.cleanup();
  }
});

test('version: the committed plugins and marketplaces agree', () => assert.deepEqual(marketplaceVersionCheck(), []));

test('overlay: `count` is exact, `min` a lower bound, and one of them is enough', () => {
  const dir = tmp('count');
  try {
    const file = path.join(dir, 'a.md');
    const apply = (text, op) => {
      write(file, text);
      applyOverlay(dir, { ops: [{ op: 'replace', file: 'a.md', pattern: 'Old line\\.', with: 'New line.', why: 'x', ...op }] }, dir);
      return read(file);
    };
    assert.equal(apply('Old line.', { count: 1, flags: '' }), 'New line.');
    // Upstream says it a second time: the first place alone would be rewritten.
    assert.throws(() => apply('Old line. Old line.', { count: 1, flags: '' }), /matched 2 time\(s\), expected 1\. Review the patch/);
    assert.throws(() => apply('Old line. Old line.', { flags: '' }), /matched 2 time\(s\), expected 1\./, 'exact by default');
    assert.throws(() => apply('Old line.', { count: 2, flags: 'g' }), /matched 1 time\(s\), expected 2\./);
    assert.equal(apply('Old line. Old line.', { count: 2, flags: 'g' }), 'New line. New line.');
    assert.equal(apply('Old line. Old line.', { min: 1, flags: 'g' }), 'New line. New line.');
    assert.throws(() => apply('Old line. Old line.', { count: 2, flags: '' }), /needs the flag g/);
    assert.throws(() => apply('Old line.', { count: 1, min: 1 }), /count or min, not both/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('build: a staging folder left by a killed run is removed by the next build of that plugin', () => {
  const f = fixture();
  try {
    const staging = stagingDir(path.join(f.root, 'plugins'), f.root);
    for (const name of ['demo.build-dead', 'demo.old-dead', 'demo.replaced-dead', 'demolition.build-keep'])
      write(path.join(staging, name, 'x'), 'x');
    f.pin(f.shaA);
    assert.deepEqual(fs.readdirSync(staging), ['demolition.build-keep'], "another plugin's folder is not touched");
  } finally {
    f.cleanup();
  }
});

test('build: an adapted plugin gets MODIFICATIONS.md and a closing line on each changed Markdown file; a plugin without ops gets neither; a why that quotes "hooks on" or <skill-dir> trips no check', () => {
  const f = fixture();
  try {
    f.pin(f.shaA);
    const skillMd = read(path.join(f.plugin, 'skills/demo/SKILL.md'));
    // The upstream file ends without a newline: the comment is still a line of its own, and the last one.
    assert.ok(skillMd.endsWith(`The last sentence has no newline.\n${CLOSING_LINE}\n`), skillMd.slice(-160));
    assert.equal(Buffer.byteLength(`${CLOSING_LINE}\n`), 100);
    assert.equal(read(path.join(f.plugin, 'skills/demo/ref.md')), 'Reference text.\n', 'a file no op changed is the upstream file');
    const notes = read(path.join(f.plugin, MODIFICATIONS));
    assert.ok(notes.includes(f.upstream) && notes.includes(f.shaA), 'names the upstream and the commit');
    assert.match(notes, /- `skills\/demo\/SKILL\.md`: description replaced\. dfw routes it\./);
    assert.match(notes, /- `skills\/demo\/SKILL\.md`: text replaced\. The line said `hooks on`/);
    // The notes quote the overlay's reasons; the checks that read vendored text skip the file.
    assert.deepEqual(leftoverCheck({ pluginsRoot: path.join(f.root, 'plugins'), only: ['demo'] }), []);
    assert.deepEqual(
      conflictLint({ pluginsRoot: path.join(f.root, 'plugins'), root: f.root }).filter((h) => h.file === MODIFICATIONS),
      [],
    );
    // UPSTREAM.json keeps its shape: one { op, file, why } per op.
    assert.deepEqual(Object.keys(JSON.parse(read(path.join(f.plugin, 'UPSTREAM.json'))).overlay[0]), ['op', 'file', 'why']);

    json(path.join(f.root, 'overlays/demo.json'), { ops: [] });
    f.pin(f.shaA);
    assert.ok(!fs.existsSync(path.join(f.plugin, MODIFICATIONS)));
    assert.equal(read(path.join(f.plugin, 'skills/demo/SKILL.md')), SKILL_A);
  } finally {
    f.cleanup();
  }
});

test('overlays: every replace op on a file that is not Markdown says "dfw-marketplace overlay" or "dfw overlay" in its text', () => {
  let seen = 0;
  for (const name of fs.readdirSync(path.join(REPO, 'overlays')).filter((x) => x.endsWith('.json'))) {
    for (const op of JSON.parse(read(path.join(REPO, 'overlays', name))).ops) {
      if (op.op !== 'replace' || op.file.endsWith('.md')) continue;
      seen += 1;
      assert.match(op.with, /dfw-marketplace overlay|dfw overlay/, `${name}: the op on ${op.file} must mark its change in the file`);
    }
  }
  assert.ok(seen >= 4, `${seen} op(s) on files that are not Markdown`);
});

test('notices: the first paragraph says adapted and names MODIFICATIONS.md', () => {
  const first = noticesText(loadRegistry(), loadLock()).split('\n')[2];
  assert.match(first, /adapted at build time/);
  assert.match(first, /MODIFICATIONS\.md/);
  assert.doesNotMatch(first, /unmodified/);
});

test('skills: importing scripts/skills.mjs runs no command; run through a symlinked folder it still runs its command', () => {
  const dir = tmp('link');
  try {
    const imported = spawnSync(
      process.execPath,
      ['--input-type=module', '-e', `await import(${JSON.stringify(path.join(REPO, 'scripts/skills.mjs'))})`],
      {
        encoding: 'utf8',
      },
    );
    assert.equal(imported.status, 0, imported.stderr);
    assert.equal(imported.stdout, '', 'an import prints nothing (no usage text, no command)');
    const link = path.join(dir, 'repo-link');
    fs.symlinkSync(REPO, link, 'dir');
    const run = spawnSync(process.execPath, [path.join(link, 'scripts', 'skills.mjs'), 'status'], { encoding: 'utf8' });
    assert.equal(run.status, 0, run.stderr);
    assert.match(run.stdout, /^impeccable\s+pbakaus\/impeccable/m);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('apply: a failure after the new build puts the plugin folder, the lock, both marketplace files and the notices back byte for byte and reports the first failure', () => {
  // 1. Validation fails after the new pin was built; the overlay no longer fits the old pin, so a second build would throw.
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    json(path.join(f.root, 'overlays/demo.json'), {
      ops: [
        {
          op: 'replace',
          file: 'skills/demo/SKILL.md',
          pattern: 'Keep that line\\.',
          flags: '',
          with: 'Kept by dfw.',
          min: 1,
          why: 'B only.',
        },
      ],
    });
    const plugin = snapshot(f.plugin);
    const files = f.pinFiles();
    assert.ok(files.every((x) => x !== null));
    assert.throws(
      () => applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: failing }),
      (e) =>
        /^Validation failed; nothing was changed \(the lock is still at/.test(e.message) &&
        e.message.includes('ERROR the validation said no'),
    );
    same(snapshot(f.plugin), plugin);
    assert.deepEqual(f.pinFiles(), files, 'the lock (lockedAt included), the marketplace and the notices are the bytes of before');
    assert.ok(!fs.existsSync(path.join(f.root, 'registry/history.jsonl')), 'nothing is recorded');
    assert.deepEqual(fs.readdirSync(stagingDir(path.join(f.root, 'plugins'), f.root)), []);
  } finally {
    f.cleanup();
  }

  // 2. A step after the swap throws: another skill of the registry has no lock entry, so the marketplace cannot be written.
  const g = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    g.pin(g.shaA);
    const registry = JSON.parse(read(path.join(g.root, 'registry/skills.json')));
    registry.skills.push({ ...g.skill, id: 'unlocked', plugin: 'unlocked' });
    json(path.join(g.root, 'registry/skills.json'), registry);
    const plugin = snapshot(g.plugin);
    const files = g.pinFiles();
    assert.throws(
      () => applySkill('demo', { to: g.shaB, force: true, root: g.root, cache: g.cache, validate: ok }),
      /Build failed; nothing was changed .*No lock entry for unlocked/,
    );
    same(snapshot(g.plugin), plugin);
    assert.deepEqual(g.pinFiles(), files);
  } finally {
    g.cleanup();
  }

  // 3. The first pin of a new skill: no previous folder, so the undo removes the new one, and the message is the validation's.
  const h = fixture();
  try {
    const files = h.pinFiles();
    assert.throws(
      () => applySkill('demo', { to: h.shaA, force: true, root: h.root, cache: h.cache, validate: failing }),
      (e) =>
        e.message.startsWith('Validation failed; nothing was changed (demo has no lock entry and no plugin folder)') &&
        !/TypeError/.test(e.message),
    );
    assert.ok(!fs.existsSync(h.plugin), 'the new plugin folder is gone');
    assert.deepEqual(h.pinFiles(), files);
    assert.deepEqual(JSON.parse(read(path.join(h.root, 'registry/skills.lock.json'))).skills, {});
  } finally {
    h.cleanup();
  }
});

test('apply: a build that fails leaves the plugin folder, the lock and the three files as they were', () => {
  const f = fixture();
  try {
    f.pin(f.shaA);
    const plugin = snapshot(f.plugin);
    const files = f.pinFiles();
    // An op that cannot match at B.
    assert.throws(
      () => applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok }),
      /Build failed; nothing was changed/,
    );
    same(snapshot(f.plugin), plugin);
    assert.deepEqual(f.pinFiles(), files);
    // An upstream commit that cannot be fetched.
    assert.throws(
      () => applySkill('demo', { to: 'f'.repeat(40), force: true, root: f.root, cache: f.cache, validate: ok }),
      /Build failed; nothing was changed/,
    );
    same(snapshot(f.plugin), plugin);
    assert.deepEqual(f.pinFiles(), files);
  } finally {
    f.cleanup();
  }
});

test('apply: run again for the pin the lock already holds, it validates and records an update that was stopped during validation, or undoes it and names the way back', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaB); // what a run stopped during validation leaves: lock and plugin at B, no history
    const files = f.pinFiles();
    assert.throws(
      () => applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: failing }),
      (e) =>
        e.message.includes('was already at') &&
        e.message.includes(dropCommands('demo')[0]) &&
        e.message.includes(dropCommands('demo')[1]) &&
        e.message.includes('rollback demo --to'),
    );
    assert.deepEqual(f.pinFiles(), files, 'undone to the state before this second run');
    const text = applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok });
    assert.match(text, /^Applied demo: .* Validation passed\./);
    const entries = read(path.join(f.root, 'registry/history.jsonl'))
      .trim()
      .split('\n')
      .map((l) => JSON.parse(l));
    assert.deepEqual(
      entries.map((e) => [e.action, e.from, e.to]),
      [['apply', f.shaB, f.shaB]],
    );
  } finally {
    f.cleanup();
  }
});

test('apply: a successful update writes only under plugins and registry, the marketplace files and the notices, and leaves the baseline alone', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    json(path.join(f.root, CONFLICT_BASELINE), { hits: [] });
    git(f.root, 'init', '-q');
    write(path.join(f.root, '.gitignore'), '.cache/\n');
    git(f.root, 'add', '.');
    git(f.root, 'commit', '-q', '-m', 'base');
    applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok });
    // Untrimmed: the first line of the porcelain output starts with a space.
    const changed = execFileSync('git', ['status', '--porcelain', '--untracked-files=all'], { cwd: f.root, encoding: 'utf8' })
      .split('\n')
      .filter(Boolean)
      .map((l) => l.slice(3));
    // The list the upstream bot commits (scripts/ci-upstream.mjs APPLY_PATHS).
    const allowed = (p) =>
      p.startsWith('plugins/') ||
      p.startsWith('registry/') ||
      ['.claude-plugin/marketplace.json', '.github/plugin/marketplace.json', 'THIRD_PARTY_NOTICES.md'].includes(p);
    assert.deepEqual(
      changed.filter((p) => !allowed(p)),
      [],
    );
    assert.ok(changed.includes(`plugins/demo/${MODIFICATIONS}`), changed.join(', '));
    assert.ok(changed.includes('plugins/demo/skills/demo/only-in-b.md'));
    assert.ok(!changed.includes(CONFLICT_BASELINE), 'apply never edits the baseline');
    assert.equal(JSON.parse(read(path.join(f.root, 'registry/skills.lock.json'))).skills.demo.sha, f.shaB);
  } finally {
    f.cleanup();
  }
});

test('rollback: a build that throws restores the lock byte for byte and says to revert the update commit; a throw after the swap also restores the plugin folder; a rollback that builds and fails validation keeps the previous pin and exits 1', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok });
    // The update needed an overlay that fits B only; the old pin no longer builds.
    json(path.join(f.root, 'overlays/demo.json'), {
      ops: [
        {
          op: 'replace',
          file: 'skills/demo/SKILL.md',
          pattern: 'Keep that line\\.',
          flags: '',
          with: 'Kept by dfw.',
          min: 1,
          why: 'B only.',
        },
      ],
    });
    const plugin = snapshot(f.plugin);
    const files = f.pinFiles();
    assert.throws(
      () => rollbackSkill('demo', { root: f.root, cache: f.cache, validate: ok }),
      (e) =>
        /^Rollback failed; nothing was changed/.test(e.message) &&
        /revert the commit of the update \(lock, overlays and baseline together\)/.test(e.message),
    );
    same(snapshot(f.plugin), plugin);
    assert.deepEqual(f.pinFiles(), files);

    // A throw after the old pin's folder is in place: the folder goes back too.
    json(path.join(f.root, 'overlays/demo.json'), { ops: [] });
    const registry = JSON.parse(read(path.join(f.root, 'registry/skills.json')));
    json(path.join(f.root, 'registry/skills.json'), {
      ...registry,
      skills: [...registry.skills, { ...f.skill, id: 'unlocked', plugin: 'unlocked' }],
    });
    assert.throws(() => rollbackSkill('demo', { root: f.root, cache: f.cache, validate: ok }), /No lock entry for unlocked/);
    same(snapshot(f.plugin), plugin);
    assert.deepEqual(f.pinFiles(), files);
    json(path.join(f.root, 'registry/skills.json'), registry);

    // It builds, validation fails: the rollback stays, says so, and the caller exits 1.
    const r = rollbackSkill('demo', { root: f.root, cache: f.cache, validate: failing });
    assert.equal(r.ok, false);
    assert.match(r.text, /Validation FAILED\./);
    assert.match(r.text, /ERROR the validation said no/);
    assert.equal(JSON.parse(read(path.join(f.root, 'registry/skills.lock.json'))).skills.demo.sha, f.shaA);
    const last = JSON.parse(read(path.join(f.root, 'registry/history.jsonl')).trim().split('\n').at(-1));
    assert.deepEqual([last.action, last.to, last.validation], ['rollback', f.shaA, 'failed']);
  } finally {
    f.cleanup();
  }
});

test('rollback: a history whose only entry has the same commit twice gives "No previous pin recorded", not a rollback to the same commit', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaB);
    applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok }); // finishes a stopped update: from B to B
    assert.throws(
      () => rollbackSkill('demo', { root: f.root, cache: f.cache, validate: ok }),
      /Error: No previous pin recorded for demo; pass --to <sha>\.$/,
    );
    const r = rollbackSkill('demo', { to: f.shaA, root: f.root, cache: f.cache, validate: ok });
    assert.equal(r.ok, true);
    assert.equal(JSON.parse(read(path.join(f.root, 'registry/skills.lock.json'))).skills.demo.sha, f.shaA);
  } finally {
    f.cleanup();
  }
});

/** A root with built-looking plugin folders (no build): `files` maps a plugin-relative path to its text. */
function lintRoot(files, { baseline, rules, maxBytes = {} } = {}) {
  const root = tmp('lint');
  const plugins = [...new Set(Object.keys(files).map((p) => p.split('/')[0]))].filter((p) => p !== 'dfw');
  json(path.join(root, 'registry/skills.json'), { skills: plugins.map((p) => ({ id: p, plugin: p })) });
  json(path.join(root, 'registry/stack-lint.json'), {
    rules: rules || JSON.parse(read(path.join(REPO, 'registry/stack-lint.json'))).rules,
  });
  json(path.join(root, 'registry/xref.json'), { requiredFiles: {}, maxBytes });
  if (baseline) json(path.join(root, CONFLICT_BASELINE), baseline);
  for (const [rel, text] of Object.entries(files)) write(path.join(root, 'plugins', rel), text);
  return root;
}
const lintOf = (root) => conflictLint({ pluginsRoot: path.join(root, 'plugins'), root });
/** A baseline entry for a hit, with a reason. */
const entryOf = (h, extra = {}) => ({
  rule: h.rule,
  plugin: h.plugin,
  file: h.file,
  text: h.text,
  match: h.match,
  sha256: h.sha256,
  why: 'A reason.',
  ...extra,
});

test('checks: a new conflict-lint hit of level error is an error, of level warn a warning; a moved line is known; a changed tail is new; one more copy of a known line is new; an empty or blank why is refused, also on an entry that matches nothing; an empty pending is refused; two entries with one key are refused; a count that is not a positive whole number is refused; pending entries are counted with their targets and no line is printed when there are none; a stale entry is a warning; the text of a hit shows the matched words of a long line', () => {
  const long = `${'A sentence that goes on. '.repeat(24)}It ends by naming TOGETHER_API_KEY as the switch.`;
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': ['Intro.', 'Then write DESIGN.md at the project root.', 'Always use Tailwind for styling.', long].join(
      '\n',
    ),
  });
  try {
    const hits = lintOf(root);
    const design = hits.find((h) => h.rule === 'owns-design-md');
    const stack = hits.find((h) => h.rule === 'imposes-stack');
    const paid = hits.find((h) => h.rule === 'paid-api');
    assert.deepEqual([design.level, stack.level, paid.level], ['error', 'warn', 'error']);

    // The match is 580 characters into the line: the entry and the error still show it.
    assert.ok(long.indexOf('TOGETHER_API_KEY') > 560);
    assert.equal(paid.match, 'TOGETHER_API_KEY');
    assert.ok(paid.text.includes('TOGETHER_API_KEY') && paid.text.startsWith('…') && paid.text.length < 320, paid.text);

    // Nothing recorded: the error rules fail, the warning rule warns.
    let r = conflictBaselineCheck(hits, { hits: [] });
    assert.equal(r.errors.length, 2);
    const err = r.errors.find((e) => e.startsWith('conflict-lint owns-design-md:'));
    assert.ok(err, r.errors.join('\n'));
    for (const part of [
      'demo/skills/demo/SKILL.md:2',
      'Then write DESIGN.md at the project root.',
      '(policy R2)',
      'an overlay op',
      'an entry with a reason',
    ])
      assert.ok(err.includes(part), `${part} in: ${err}`);
    assert.ok(r.errors.some((e) => e.includes('matched "TOGETHER_API_KEY"')));
    assert.deepEqual(r.warnings, [r.warnings.find((w) => w.startsWith('conflict-lint imposes-stack: demo/skills/demo/SKILL.md:3'))]);

    // Everything recorded with a reason: clean, counted per rule, and no word about pending.
    const base = { hits: [entryOf(design), entryOf(paid)] };
    r = conflictBaselineCheck(hits, base);
    assert.deepEqual(r.errors, []);
    assert.deepEqual(
      [...r.known],
      [
        ['owns-design-md', 1],
        ['paid-api', 1],
      ],
    );
    assert.ok(!r.warnings.some((w) => w.includes('pending')));

    // The same text on another line number is the same hit.
    const moved = hits.map((h) => (h === design ? { ...h, line: 131 } : h));
    assert.deepEqual(conflictBaselineCheck(moved, base).errors, []);

    // A change in the tail of the long line (after character 200) is a new hit, and the old entry is stale.
    const root2 = lintRoot({ 'demo/skills/demo/SKILL.md': `Then write DESIGN.md at the project root.\n${long} Or OPENAI_API_KEY.` });
    r = conflictBaselineCheck(lintOf(root2), base);
    assert.equal(r.errors.filter((e) => e.startsWith('conflict-lint paid-api:')).length, 1);
    assert.ok(
      r.warnings.some((w) =>
        w.startsWith('conflict-lint baseline: paid-api demo/skills/demo/SKILL.md is not found at this pin (no longer, or not yet)'),
      ),
    );
    assert.ok(r.warnings.some((w) => w.endsWith('node scripts/skills.mjs baseline --prune demo')));
    fs.rmSync(root2, { recursive: true, force: true });

    // One more copy of a recorded line, in another section of the file.
    const root3 = lintRoot({
      'demo/skills/demo/SKILL.md': `Then write DESIGN.md at the project root.\n\n## Later\nThen write DESIGN.md at the project root.\n${long}`,
    });
    r = conflictBaselineCheck(lintOf(root3), base);
    assert.equal(r.errors.length, 1);
    assert.match(r.errors[0], /conflict-lint owns-design-md: .* \(2 copies, the baseline records 1\)/);
    assert.deepEqual(conflictBaselineCheck(lintOf(root3), { hits: [entryOf(design, { count: 2 }), entryOf(paid)] }).errors, []);
    fs.rmSync(root3, { recursive: true, force: true });

    // Entries are checked like any other input.
    const refused = (entries, pattern) => {
      const out = conflictBaselineCheck(hits, { hits: entries });
      assert.ok(
        out.errors.some((e) => pattern.test(e)),
        `${pattern} in: ${out.errors.join(' | ')}`,
      );
    };
    refused([entryOf(design, { why: '' }), entryOf(paid)], /has no reason/);
    refused([entryOf(design, { why: '   ' }), entryOf(paid)], /has no reason/);
    refused([entryOf(design), entryOf(paid), entryOf({ ...design, sha256: 'gone' }, { why: '' })], /has no reason/); // matches nothing
    refused([entryOf(design, { pending: '' }), entryOf(paid)], /empty "pending"/);
    refused([entryOf(design, { pending: '  ' }), entryOf(paid)], /empty "pending"/);
    refused([entryOf(design), entryOf(design), entryOf(paid)], /two entries for one line/);
    for (const count of ['x', 0, 1.5]) refused([entryOf(design, { count }), entryOf(paid)], /must be a whole number of 1 or more/);

    // Pending entries are counted out loud, by target; they do not change the result.
    r = conflictBaselineCheck(hits, { hits: [entryOf(design, { pending: 'some-change' }), entryOf(paid, { pending: 'some-change' })] });
    assert.deepEqual(r.errors, []);
    assert.ok(r.warnings.includes('conflict-lint baseline: 2 pending entr(ies) contradict a ruling and wait for some-change'));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('checks: the four new rules find a slash command, a command-table row, an arrow, "through init", "aliases init", a link to new-work, a detected stack, "**Stack**: detect" and --persist, each only in its plugins', () => {
  // One line per form, copied from the built text of the pinned commits.
  const impeccable = [
    '- Existing coherent interface without DESIGN.md: `/impeccable document` if the user wants the incumbent system recorded.',
    '| `init` | Build | Capture durable product context in PRODUCT.md | [reference/init.md](reference/init.md) |',
    '| `extract [target]` | Build | Pull reusable tokens and components into design system | [reference/extract.md](reference/extract.md) |',
    '| `craft [feature]` | Build | Deprecated alias for an ordinary new-work request | [reference/craft.md](reference/craft.md) |',
    '- `setup.hasDesign` false while `setup.hasCode` true → `document` (capture the visual system).',
    '- **Otherwise:** Missing PRODUCT.md routes a new surface or replacement world through init, then new-work;',
    '- `teach` aliases `init`. `craft` is a deprecated alias.',
    'If a new identity is required, use [new-work.md](new-work.md).',
    'or [reference/new-work.md](reference/new-work.md) for a new surface.',
  ];
  const uiux = [
    '- **Stack**: detect from the project — check `package.json` deps.',
    '- Pass the detected stack explicitly for implementation-specific guidance',
    '**User request:** "Make an AI search homepage." (stack detected as Next.js from `package.json`)',
    'To save the design system for retrieval across sessions, add `--persist` and pass `--output-dir`.',
  ];
  const all = [...impeccable, ...uiux].join('\n');
  const root = lintRoot({ 'impeccable/skills/impeccable/SKILL.md': all, 'ui-ux-pro-max/SKILL.md': all, 'hallmark/SKILL.md': all });
  try {
    const added = ['offers-owned-command', 'routes-to-new-work', 'detects-stack', 'persists-design-system'];
    const hits = lintOf(root).filter((h) => added.includes(h.rule));
    const lines = (plugin, rule) => hits.filter((h) => h.plugin === plugin && h.rule === rule).map((h) => h.line);
    assert.deepEqual(lines('impeccable', 'offers-owned-command'), [1, 2, 3, 4, 5, 6, 7]);
    assert.deepEqual(lines('impeccable', 'routes-to-new-work'), [8, 9]);
    assert.deepEqual(lines('ui-ux-pro-max', 'detects-stack'), [10, 11, 12]);
    assert.deepEqual(lines('ui-ux-pro-max', 'persists-design-system'), [13]);
    assert.deepEqual(
      hits.filter((h) => h.plugin === 'hallmark'),
      [],
      'a rule with plugins reads only those plugins',
    );
    assert.equal(hits.length, 13);
    assert.ok(hits.every((h) => h.level === 'error'));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('checks: a vendored skill or agent that dfw’s text does not name is an error; a longer name does not count for a shorter one', () => {
  const skill = (name) => `---\nname: ${name}\ndescription: d\n---\n`;
  const root = lintRoot({
    'motion/skills/animate/SKILL.md': skill('animate'),
    'motion/skills/improve-animations/SKILL.md': skill('improve-animations'),
    'impeccable/skills/impeccable/SKILL.md': skill('impeccable'),
    'impeccable/agents/impeccable-documenter.md': '---\nname: impeccable-documenter\n---\n',
    // Names motion:animate and the agent, but never impeccable:impeccable itself.
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `motion:animate`. Hand DESIGN.md to impeccable:impeccable-documenter.\n',
  });
  try {
    const errors = unnamedCheck({ pluginsRoot: path.join(root, 'plugins'), root });
    assert.equal(errors.length, 2, errors.join('\n'));
    const motion = errors.find((e) => e.startsWith('motion: ships the skill "improve-animations"'));
    assert.ok(
      motion.includes('motion:improve-animations') && motion.includes('Name a use for it') && motion.includes('stop including it'),
      motion,
    );
    assert.ok(
      errors.some((e) => e.startsWith('impeccable: ships the skill "impeccable"')),
      'impeccable:impeccable-documenter does not name impeccable:impeccable',
    );
    // An agent nobody names.
    fs.writeFileSync(
      path.join(root, 'plugins/dfw/hosts/claude/skills/dfw/SKILL.md'),
      'Use `motion:animate`, motion:improve-animations and impeccable:impeccable.\n',
    );
    assert.deepEqual(unnamedCheck({ pluginsRoot: path.join(root, 'plugins'), root }), [
      'impeccable: ships the agent "impeccable-documenter", which no dfw workflow text names as impeccable:impeccable-documenter. Name a use for it in core/workflow, or stop including it (registry/skills.json).',
    ]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('checks: a file over its maxBytes is an error', () => {
  const limit = { 'skills/demo/SKILL.md': { bytes: 19000, source: 'the upstream checker' } };
  const root = lintRoot({ 'demo/skills/demo/SKILL.md': 'x'.repeat(19000) }, { maxBytes: { demo: limit } });
  try {
    assert.deepEqual(sizeCheck({ pluginsRoot: path.join(root, 'plugins'), root }), []);
    fs.writeFileSync(path.join(root, 'plugins/demo/skills/demo/SKILL.md'), 'x'.repeat(19001));
    assert.deepEqual(sizeCheck({ pluginsRoot: path.join(root, 'plugins'), root }), [
      'demo/skills/demo/SKILL.md is 19001 bytes; the limit is 19000 (the upstream checker). Shorten the text dfw adds to it.',
    ]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('validate: a new hit of an error rule, an unnamed skill and an oversized file each end in exit status 1 with their error line; a clean tree ends in 0 with the summary; --vendored without a path is refused; a root with a plugin that is not built fails', () => {
  const run = (...args) => spawnSync(process.execPath, [path.join(REPO, 'scripts/validate.mjs'), ...args], { encoding: 'utf8' });
  const skillMd = '---\nname: demo\ndescription: d\n---\nThen write DESIGN.md at the project root.\n';
  const root = lintRoot(
    { 'demo/skills/demo/SKILL.md': skillMd, 'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`.\n' },
    { maxBytes: { demo: { 'skills/demo/SKILL.md': { bytes: 200, source: 'the test' } } } },
  );
  try {
    // A new line of an error rule: this is the bug the change fixes (it used to be a warning, exit 0).
    let r = run('--vendored', root);
    assert.equal(r.status, 1, r.stdout);
    assert.match(r.stdout, /^ERROR conflict-lint owns-design-md: demo\/skills\/demo\/SKILL\.md:5 /m);

    // Recorded with a reason, one of them pending: status 0, the summary and the pending line.
    const hit = lintOf(root)[0];
    json(path.join(root, CONFLICT_BASELINE), { hits: [entryOf(hit, { pending: 'some-change', why: 'Contradicts R2.' })] });
    r = run('--vendored', root);
    assert.equal(r.status, 0, r.stdout);
    assert.match(r.stdout, /^conflict-lint: 1 known hit\(s\) in registry\/conflict-baseline\.json \(owns-design-md 1\)$/m);
    assert.match(r.stdout, /^warn {2}conflict-lint baseline: 1 pending entr\(ies\) contradict a ruling and wait for some-change$/m);
    json(path.join(root, CONFLICT_BASELINE), { hits: [entryOf(hit)] });
    r = run('--vendored', root);
    assert.equal(r.status, 0, r.stdout);
    assert.doesNotMatch(r.stdout, /pending/);

    // A skill the dfw text does not name.
    fs.writeFileSync(path.join(root, 'plugins/dfw/hosts/claude/skills/dfw/SKILL.md'), 'Nothing named.\n');
    r = run('--vendored', root);
    assert.equal(r.status, 1, r.stdout);
    assert.match(r.stdout, /^ERROR demo: ships the skill "demo", which no dfw workflow text names as demo:demo\./m);
    fs.writeFileSync(path.join(root, 'plugins/dfw/hosts/claude/skills/dfw/SKILL.md'), 'Use `demo:demo`.\n');

    // A file over its limit.
    fs.writeFileSync(path.join(root, 'plugins/demo/skills/demo/SKILL.md'), `${skillMd}${'x'.repeat(200)}\n`);
    r = run('--vendored', root);
    assert.equal(r.status, 1, r.stdout);
    assert.match(r.stdout, /^ERROR demo\/skills\/demo\/SKILL\.md is \d+ bytes; the limit is 200 \(the test\)\./m);

    // The mode needs its folder, and a folder with nothing built is not a pass.
    r = run('--vendored');
    assert.equal(r.status, 2);
    assert.match(r.stderr, /--vendored needs a folder/);
    assert.equal(run('--vendored', '--other').status, 2);
    fs.rmSync(path.join(root, 'plugins/demo'), { recursive: true });
    r = run('--vendored', root);
    assert.equal(r.status, 1, r.stdout);
    assert.match(r.stdout, /^ERROR demo: not built under /m);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('propose: a candidate with a new line of an error rule, a skill dfw does not name or a file over its limit is blocking; entries of other plugins are not reported', () => {
  const skill = (name, body = '') => `---\nname: ${name}\ndescription: d\n---\n${body}`;
  const root = lintRoot(
    {
      'demo/skills/demo/SKILL.md': skill('demo'),
      'other/skills/other/SKILL.md': skill('other'),
      'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo` and `other:other`.\n',
    },
    {
      maxBytes: { demo: { 'skills/demo/SKILL.md': { bytes: 400, source: 'the test' } } },
      // An entry of another plugin that matches nothing: not this candidate's business.
      baseline: {
        hits: [
          { rule: 'paid-api', plugin: 'other', file: 'skills/other/SKILL.md', text: 't', match: 'm', sha256: 'none', why: 'A reason.' },
        ],
      },
    },
  );
  const cand = tmp('cand');
  const demo = { id: 'demo', plugin: 'demo' };
  const judge = () => candidateFindings({ skill: demo, pluginsRoot: cand, root });
  try {
    write(path.join(cand, 'demo/skills/demo/SKILL.md'), skill('demo'));
    assert.deepEqual(judge(), { blocking: [], warnings: [], newConflictHits: [], ready: [] });

    // A new line that names a paid key, twice, and a new line of a warning rule.
    write(
      path.join(cand, 'demo/skills/demo/SKILL.md'),
      skill('demo', 'Set OPENAI_API_KEY first.\n\nSet OPENAI_API_KEY first.\nAlways use Tailwind for styling.\n'),
    );
    let found = judge();
    assert.equal(found.blocking.length, 1, found.blocking.join('\n'));
    assert.match(
      found.blocking[0],
      /^New conflict-lint line \[paid-api\] skills\/demo\/SKILL\.md:5 matched "OPENAI_API_KEY" \(.*policy R9\)/,
    );
    assert.deepEqual(found.warnings, ['1 new conflict-lint line(s) of a warning rule; check against policies/conflicts.md.']);
    // Two equal new lines are one ready entry with count 2 and no reason.
    assert.equal(found.ready.length, 1);
    assert.deepEqual(
      [found.ready[0].replaces, found.ready[0].entry.count, found.ready[0].entry.why, found.ready[0].entry.match],
      [false, 2, '', 'OPENAI_API_KEY'],
    );
    assert.ok(!found.blocking.some((b) => b.includes('other')), 'entries of other plugins are not reported');

    // The maintainer writes the reason into the ready entry: the next proposal is not blocked by that line.
    json(path.join(root, CONFLICT_BASELINE), { hits: [{ ...found.ready[0].entry, why: 'The user sets the key.' }] });
    assert.deepEqual(judge().blocking, []);
    // One more copy of a line that has an entry: the report says to replace that entry, with the new count.
    json(path.join(root, CONFLICT_BASELINE), { hits: [{ ...found.ready[0].entry, count: 1, why: 'The user sets the key.' }] });
    found = judge();
    assert.equal(found.blocking.length, 1);
    assert.deepEqual([found.ready[0].replaces, found.ready[0].entry.count], [true, 2]);
    assert.match(
      renderReport({ id: 'demo', repo: 'r', to: 'f'.repeat(40), blocking: found.blocking, warnings: [], readyEntries: found.ready }),
      /Replace the entry this line already has/,
    );

    // A skill dfw does not name, and a file over its limit.
    write(path.join(cand, 'demo/skills/demo/SKILL.md'), skill('demo', 'x'.repeat(400)));
    write(path.join(cand, 'demo/skills/extra/SKILL.md'), skill('extra'));
    found = judge();
    assert.ok(
      found.blocking.some((b) => b.startsWith('demo: ships the skill "extra"')),
      found.blocking.join('\n'),
    );
    assert.ok(found.blocking.some((b) => /^demo\/skills\/demo\/SKILL\.md is \d+ bytes; the limit is 400/.test(b)));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
    fs.rmSync(cand, { recursive: true, force: true });
  }
});

test('propose: a candidate whose op fails is blocking, its report still lists the changed files, says the content checks are not verified and offers no baseline entries; more than 20 new hits all get a ready entry', () => {
  // The skill's folder comes from its manifest (as UI UX Pro Max's does), which a failed build never writes.
  const f = fixture();
  try {
    const registry = JSON.parse(read(path.join(f.root, 'registry/skills.json')));
    const skill = { ...f.skill, skillsPath: './deep/skills/', include: [{ from: 'skills/demo', to: 'deep/skills/demo' }] };
    json(path.join(f.root, 'registry/skills.json'), { ...registry, skills: [skill] });
    const overlay = (pattern) =>
      json(path.join(f.root, 'overlays/demo.json'), {
        ops: [{ op: 'replace', file: 'deep/skills/demo/SKILL.md', pattern, flags: '', with: 'Kept by dfw.', min: 1, why: 'w' }],
      });
    overlay('Keep this line\\.');
    buildPlugin(skill, f.shaA, { outRoot: path.join(f.root, 'plugins'), root: f.root, cache: f.cache });
    json(path.join(f.root, 'registry/skills.lock.json'), { skills: { demo: { repo: f.upstream, sha: f.shaA, lockedAt: '2020-01-01' } } });

    const out = tmp('cand');
    const report = proposeCandidate({ skill, sha: f.shaB, root: f.root, tmp: out, cache: f.cache });
    fs.rmSync(out, { recursive: true, force: true });
    assert.deepEqual(report.blocking.length, 1, report.blocking.join('\n'));
    assert.match(report.blocking[0], /^Build\/overlay failed: overlay op #1 \(replace deep\/skills\/demo\/SKILL\.md\)/);
    // The file diff is still there, and SKILL.md is listed because its text changed, not for its missing closing line.
    assert.deepEqual(report.added, ['deep/skills/demo/only-in-b.md']);
    assert.deepEqual(report.changed, ['deep/skills/demo/SKILL.md']);
    assert.equal(
      report.notVerified,
      'content checks: not verified, the build is incomplete (hooks, leftovers, cross references, named parts, size, conflict lint)',
    );
    assert.equal(report.newConflictHits, undefined);
    assert.equal(report.readyEntries, undefined);
    const text = renderReport(report);
    assert.match(text, /content checks: not verified, the build is incomplete/);
    assert.doesNotMatch(text, /does not provide/);
    assert.doesNotMatch(text, /```json/);
    assert.equal(report.commits, undefined, 'the commit count needs gh; cmdPropose adds it');

    // A candidate that differs only by the closing line the unfinished build did not write is not "changed".
    overlay('Keep that line\\.'); // fits B, so the current plugin (built at A with the old overlay) has the closing line
    const upstream2 = path.join(f.dir, 'same');
    write(
      path.join(upstream2, 'skills/demo/SKILL.md'),
      read(path.join(f.plugin, 'deep/skills/demo/SKILL.md')).replace(`\n${CLOSING_LINE}\n`, ''),
    );
    write(path.join(upstream2, 'skills/demo/ref.md'), 'Reference text.\n');
    write(path.join(upstream2, 'LICENSE'), 'MIT\n');
    git(upstream2, 'init', '-q');
    git(upstream2, 'add', '.');
    git(upstream2, 'commit', '-q', '-m', 'same');
    const out2 = tmp('cand');
    const again = proposeCandidate({
      skill: { ...skill, repo: upstream2 },
      sha: git(upstream2, 'rev-parse', 'HEAD'),
      root: f.root,
      tmp: out2,
      cache: f.cache,
    });
    fs.rmSync(out2, { recursive: true, force: true });
    assert.match(again.blocking[0], /^Build\/overlay failed/);
    assert.deepEqual(again.changed, [], 'only the closing line differs');

    // 25 new hits: the hit list is cut at 20, the ready entries are not.
    const fresh = Array.from({ length: 25 }, (_, i) => ({
      rule: 'paid-api',
      level: 'error',
      plugin: 'demo',
      file: 'a.md',
      line: i + 1,
      match: 'OPENAI_API_KEY',
      text: `line ${i}`,
      sha256: `h${i}`,
      note: 'n',
      copies: 1,
      recorded: 0,
    }));
    const many = renderReport({
      id: 'demo',
      repo: 'r',
      to: 'f'.repeat(40),
      blocking: ['x'],
      warnings: [],
      newConflictHits: fresh,
      readyEntries: readyEntries(fresh),
    });
    assert.equal(many.match(/```json/g).length, 25);
    assert.match(many, /\.\.\. 5 more \(every one has its entry below\)/);
  } finally {
    f.cleanup();
  }
});

test('skills baseline: adds entries without a reason and validation still fails; a new warn-level line gets no entry; one more copy raises the count and empties the reason; prune needs a plugin id and lowers a count; a rollback before a prune still validates; a blocked candidate passes after its ready entry got a reason', () => {
  const line = 'Then write DESIGN.md at the project root.';
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': `---\nname: demo\ndescription: d\n---\n${line}\nAlways use Tailwind for styling.\n`,
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`.\n',
  });
  const pluginsRoot = path.join(root, 'plugins');
  const file = path.join(pluginsRoot, 'demo/skills/demo/SKILL.md');
  try {
    // The helper adds the entry, without a reason: validation keeps failing until a person wrote one.
    let touched = baselineAdd({ root });
    assert.deepEqual(
      touched.map((e) => [e.rule, e.why, e.match]),
      [['owns-design-md', '', 'write DESIGN.md']],
      'the warning rule (imposes-stack) gets no entry: it never fails validation',
    );
    assert.ok(vendoredChecks({ root }).errors.some((e) => /has no reason/.test(e)));
    assert.deepEqual(baselineAdd({ root }), [], 'nothing new the second time');

    const withReason = () => {
      const b = readBaseline(root);
      json(path.join(root, CONFLICT_BASELINE), { ...b, hits: b.hits.map((e) => ({ ...e, why: e.why || 'Written by a person.' })) });
    };
    withReason();
    assert.deepEqual(vendoredChecks({ root }).errors, []);

    // One more copy: the count goes up and the reason is emptied, so validation fails again.
    fs.appendFileSync(file, `\n## Later\n${line}\n`);
    touched = baselineAdd({ root });
    assert.deepEqual(
      touched.map((e) => [e.count, e.why]),
      [[2, '']],
    );
    assert.ok(vendoredChecks({ root }).errors.some((e) => /has no reason/.test(e)));
    withReason();

    // An "update" removes one copy. Nobody prunes: a rollback to the two copies still validates.
    const two = read(file);
    fs.writeFileSync(file, two.replace(`\n## Later\n${line}\n`, ''));
    let v = vendoredChecks({ root });
    assert.deepEqual(v.errors, []);
    assert.ok(v.warnings.some((w) => /is not found at this pin \(no longer, or not yet\) \(1 of 2 copies\)/.test(w)));
    fs.writeFileSync(file, two);
    assert.deepEqual(vendoredChecks({ root }).errors, [], 'the rollback validates: the entry was kept');
    fs.writeFileSync(file, two.replace(`\n## Later\n${line}\n`, ''));

    // Prune names its plugin; it lowers the count and keeps the reason, and removes what matches nothing.
    assert.throws(() => baselinePrune({ root }), /baseline --prune needs a plugin/);
    assert.throws(() => baselinePrune({ plugin: '--force', root }), /baseline --prune needs a plugin/);
    assert.deepEqual(readBaseline(root).hits[0].count, 2, 'a refused prune changes nothing');
    let pruned = baselinePrune({ plugin: 'demo', root });
    assert.deepEqual([pruned.removed.length, pruned.lowered.length], [0, 1]);
    assert.deepEqual([readBaseline(root).hits[0].count, readBaseline(root).hits[0].why], [undefined, 'Written by a person.']);
    fs.writeFileSync(file, '---\nname: demo\ndescription: d\n---\nNothing left.\n');
    assert.throws(() => baselinePrune({ plugin: 'other', root }), /"other" is not a vendored plugin/);
    assert.equal(readBaseline(root).hits.length, 1, 'a name that is no plugin removes nothing');
    pruned = baselinePrune({ plugin: 'demo', root });
    assert.deepEqual([pruned.removed.length, readBaseline(root).hits.length], [1, 0]);

    // The command line: without a plugin it changes nothing and fails.
    const cli = spawnSync(process.execPath, [path.join(REPO, 'scripts/skills.mjs'), 'baseline', '--prune'], { encoding: 'utf8' });
    assert.equal(cli.status, 1);
    assert.match(cli.stderr, /baseline --prune needs a plugin/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('checks: the repo has no conflict-lint hit outside the baseline, no unnamed skill or agent and no file over its limit', () => {
  const v = vendoredChecks();
  assert.deepEqual(v.errors, []);
  assert.match(v.summary, /^conflict-lint: \d+ known hit\(s\) in registry\/conflict-baseline\.json \(/);
  // No assertion on stale entries: after an update they are a warning the maintainer keeps on
  // purpose (a rollback must still validate), so this test and CI stay green with them.
  assert.ok(fs.statSync(path.join(REPO, 'plugins/hallmark/skills/hallmark/SKILL.md')).size <= 19000);
});

test('texts: Impeccable ships no agents and the motion plugin exactly three skills', () => {
  assert.ok(!fs.existsSync(path.join(REPO, 'plugins/impeccable/agents')));
  for (const kept of ['SKILL.md', 'scripts/impeccable', 'reference/degraded/documenter.md', 'reference/critique.md'])
    assert.ok(fs.existsSync(path.join(REPO, 'plugins/impeccable/skills/impeccable', kept)), kept);
  assert.deepEqual(fs.readdirSync(path.join(REPO, 'plugins/emil-design-eng/skills')).sort(), [
    'animate',
    'pick-ui-library',
    'review-animations',
  ]);
  // Every vendored plugin has at least one overlay op today, so each lists its changes.
  for (const s of loadRegistry().skills) assert.ok(fs.existsSync(path.join(REPO, 'plugins', s.plugin, MODIFICATIONS)), s.plugin);
  const skillMd = read(path.join(REPO, 'plugins/impeccable/skills/impeccable/SKILL.md'));
  assert.ok(skillMd.endsWith(`\n${CLOSING_LINE}\n`));
  assert.ok(
    !read(path.join(REPO, 'plugins/impeccable/skills/impeccable/reference/harden.md')).includes(CLOSING_LINE),
    'a file no op changed has no closing line',
  );
});

test('texts: the maintenance guide and the steward name skills.mjs baseline; the steward says what it may write, returns a baseline entry to the main assistant instead of writing its reason, records no gate and does not talk to the user; the guide’s drop commands do not name registry or overlays as a whole', () => {
  const guide = read(path.join(REPO, 'core/workflow/references/skills-maintenance.md'));
  const steward = read(path.join(REPO, 'core/workflow/agents/skill-steward.md'));
  for (const text of [guide, steward]) assert.match(text, /skills\.mjs[^\n]*baseline/);
  assert.match(guide, /node scripts\/skills\.mjs baseline --prune <plugin>/);
  // W7: the write boundary, no gate, no talking to the user.
  assert.match(steward, /You may write only: /);
  assert.match(steward, /`npm run build`/);
  assert.match(steward, /You never record a dfw gate, and you never talk to the user directly/);
  assert.match(steward, /Never write one yourself/);
  assert.match(steward, /return the entry and its line to the main assistant/);
  // The two commands that drop a stopped update are the ones the script prints, and they keep overlay and baseline edits.
  const [checkout, clean] = dropCommands('<plugin>');
  assert.ok(guide.includes(checkout) && guide.includes(clean), 'the guide gives the commands scripts/skills.mjs prints');
  const paths = checkout.replace('git checkout -- ', '').split(' ');
  assert.deepEqual(paths, [
    'registry/skills.lock.json',
    'plugins/<plugin>',
    '.claude-plugin/marketplace.json',
    '.github/plugin/marketplace.json',
    'THIRD_PARTY_NOTICES.md',
  ]);
  assert.ok(!paths.includes('registry') && !paths.includes('plugins') && !paths.some((p) => p.startsWith('overlays')));
  assert.match(guide, /keep your overlay and baseline edits/);
  assert.match(guide, /put the old overlay back first/);
  // The built host texts carry the same sentences (plugins/ is generated from core/).
  for (const host of ['claude', 'copilot']) {
    const built = listFiles(path.join(REPO, 'plugins/dfw/hosts', host)).filter((f) => /skill-steward/.test(f));
    assert.equal(built.length, 1, host);
    assert.match(read(path.join(REPO, 'plugins/dfw/hosts', host, built[0])), /you never talk to the user directly/);
  }
});

test('propose: a built candidate with a new line of an error rule or a file over its limit is blocked in the report itself, and is not once the line has its entry with a reason', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    const propose = () => {
      const out = tmp('cand');
      try {
        return proposeCandidate({ skill: f.skill, sha: f.shaB, root: f.root, tmp: out, cache: f.cache });
      } finally {
        fs.rmSync(out, { recursive: true, force: true });
      }
    };
    // B brings "Then write DESIGN.md ...": the report is blocked, so `propose` exits 2 and the bot opens an issue.
    let report = propose();
    assert.equal(report.blocking.length, 1, report.blocking.join('\n'));
    assert.match(report.blocking[0], /^New conflict-lint line \[owns-design-md\] skills\/demo\/only-in-b\.md:1 /);
    assert.equal(report.readyEntries.length, 1);
    assert.equal(report.notVerified, undefined);
    // MODIFICATIONS.md names the commit, so it always differs: it is not listed. SKILL.md is the same after the overlay.
    assert.deepEqual([report.added, report.removed, report.changed], [['skills/demo/only-in-b.md'], [], []]);
    assert.match(renderReport(report), /\*\*BLOCKED\*\* \(1\)/);
    // The maintainer writes the reason into the entry the report printed: the next proposal is ready.
    json(path.join(f.root, CONFLICT_BASELINE), { hits: [{ ...report.readyEntries[0].entry, why: 'The user accepts this line.' }] });
    report = propose();
    assert.deepEqual(report.blocking, []);
    assert.match(renderReport(report), /\*\*No blocking issues\.\*\*/);
    // A file over its recorded limit blocks too.
    const xref = JSON.parse(read(path.join(f.root, 'registry/xref.json')));
    json(path.join(f.root, 'registry/xref.json'), {
      ...xref,
      maxBytes: { demo: { 'skills/demo/SKILL.md': { bytes: 10, source: 'the test' } } },
    });
    report = propose();
    assert.equal(report.blocking.length, 1);
    assert.match(report.blocking[0], /^demo\/skills\/demo\/SKILL\.md is \d+ bytes; the limit is 10 \(the test\)/);
  } finally {
    f.cleanup();
  }
});

test('skills baseline: prune keeps the entry of a warning rule whose line is still there, and neither command changes the baseline for a plugin that is not built or not in the registry', () => {
  const root = lintRoot({
    'demo/skills/demo/SKILL.md':
      '---\nname: demo\ndescription: d\n---\nAlways use Tailwind for styling.\nThen write DESIGN.md at the project root.\n',
  });
  try {
    const hits = lintOf(root);
    const entries = hits.map((h) => entryOf(h));
    assert.deepEqual(entries.map((e) => e.rule).sort(), ['imposes-stack', 'owns-design-md']);
    json(path.join(root, CONFLICT_BASELINE), { hits: entries });
    // Both lines are still built: nothing is pruned, the warning rule's answered entry included.
    assert.deepEqual(baselinePrune({ plugin: 'demo', root }), { removed: [], lowered: [] });
    assert.equal(readBaseline(root).hits.length, 2);
    // A name that is no vendored plugin.
    assert.throws(() => baselinePrune({ plugin: 'nope', root }), /"nope" is not a vendored plugin/);
    // The plugin folder is missing (a build stopped between its two renames): its lines are not "gone".
    fs.renameSync(path.join(root, 'plugins/demo'), path.join(root, 'plugins-demo-aside'));
    assert.throws(() => baselinePrune({ plugin: 'demo', root }), /demo: not built under .*the baseline was not changed/);
    assert.throws(() => baselineAdd({ root }), /demo: not built under/);
    assert.equal(readBaseline(root).hits.length, 2, 'every reason is still there');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('texts: for the first pin of a new skill the guide and the script give drop commands that do not name the uncommitted plugin folder to git checkout', () => {
  const guide = read(path.join(REPO, 'core/workflow/references/skills-maintenance.md'));
  const [checkout, clean] = dropFirstPinCommands('<plugin>');
  assert.ok(guide.includes(checkout) && guide.includes(clean));
  assert.ok(!checkout.includes('plugins/'), 'git checkout fails on a path that was never committed');
  assert.equal(clean, 'git clean -fd -- plugins/<plugin>');
  // A stop while the folder was being replaced is named too, with its repair.
  assert.match(guide, /`plugins\/<plugin>` can be missing or hold the new pin: `npm run build` restores it from the lock/);
});

/** Run `body` with fs.renameSync replaced by `rename(real, from, to)` (the scripts share this fs object). */
function withRename(rename, body) {
  const real = fs.renameSync;
  fs.renameSync = (from, to) => rename(real, from, to);
  try {
    return body();
  } finally {
    fs.renameSync = real;
  }
}

test('apply: until the new plugin folder is in place the lock still holds the old pin, so a stop before that leaves it', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    const files = f.pinFiles();
    const during = [];
    withRename(
      (real, from, to) => {
        during.push(f.pinFiles());
        real(from, to);
      },
      () => applySkill('demo', { to: f.shaB, force: true, root: f.root, cache: f.cache, validate: ok }),
    );
    assert.equal(during.length, 2, 'the swap is two renames');
    for (const seen of during) assert.deepEqual(seen, files, 'the lock, the marketplaces and the notices are the old ones');
    assert.equal(JSON.parse(read(path.join(f.root, 'registry/skills.lock.json'))).skills.demo.sha, f.shaB);
  } finally {
    f.cleanup();
  }
});

test('build: when the second rename of the swap fails, the old plugin folder is put back', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    const before = snapshot(f.plugin);
    let n = 0;
    withRename(
      (real, from, to) => {
        n += 1;
        if (n === 2) throw new Error('EPERM: the folder is open in another process');
        real(from, to);
      },
      () =>
        assert.throws(() => buildPlugin(f.skill, f.shaB, { outRoot: path.join(f.root, 'plugins'), root: f.root, cache: f.cache }), /EPERM/),
    );
    assert.equal(n, 3, 'the third rename is the way back');
    same(snapshot(f.plugin), before);
    assert.deepEqual(fs.readdirSync(stagingDir(path.join(f.root, 'plugins'), f.root)), []);
  } finally {
    f.cleanup();
  }
});

test('propose: an upstream commit that cannot be fetched is blocking, and the report says nothing was compared or checked instead of "none" and "unchanged"', () => {
  const f = fixture();
  const out = tmp('cand');
  try {
    f.pin(f.shaA);
    const report = proposeCandidate({ skill: f.skill, sha: 'f'.repeat(40), root: f.root, tmp: out, cache: f.cache });
    assert.equal(report.blocking.length, 1);
    assert.match(report.blocking[0], /^Build\/overlay failed: /);
    assert.match(report.notVerified, /^content checks: not verified, the build is incomplete/);
    const text = renderReport(report);
    const after = text.slice(text.indexOf('## Trigger scope'));
    assert.doesNotMatch(after, /- none|unchanged|\(0\)/);
    assert.match(after, /not compared: the build stopped before it copied a file/);
    assert.match(after, /content checks: not verified/);
  } finally {
    fs.rmSync(out, { recursive: true, force: true });
    f.cleanup();
  }
});

test('propose: one more copy of a pending line gives its entry with the new count and its pending kept, as the baseline command does', () => {
  const line = 'Then write DESIGN.md at the project root.';
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': `---\nname: demo\ndescription: d\n---\n${line}\n${line}\n`,
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`.\n',
  });
  try {
    json(path.join(root, CONFLICT_BASELINE), {
      hits: [entryOf(lintOf(root)[0], { pending: 'some-change', why: 'Contradicts R2.' })],
    });
    const { ready } = candidateFindings({ skill: { id: 'demo', plugin: 'demo' }, pluginsRoot: path.join(root, 'plugins'), root });
    assert.equal(ready.length, 1);
    assert.deepEqual([ready[0].replaces, ready[0].entry.count, ready[0].entry.why, ready[0].entry.pending], [true, 2, '', 'some-change']);
    assert.deepEqual(baselineAdd({ root })[0], ready[0].entry, 'both ways give the same entry');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('propose: a candidate with upstream hooks, an unresolved <skill-dir> or a missing skill dfw names is blocking', () => {
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': '---\nname: demo\ndescription: d\n---\n',
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`, then `demo:gone`.\n',
  });
  const cand = tmp('cand');
  try {
    write(path.join(cand, 'demo/skills/demo/SKILL.md'), '---\nname: demo\ndescription: d\n---\nRun `node <skill-dir>/x`.\n');
    json(path.join(cand, 'demo/hooks/hooks.json'), {});
    const { blocking } = candidateFindings({ skill: { id: 'demo', plugin: 'demo' }, pluginsRoot: cand, root });
    for (const part of [/ships a hooks\/ directory/, /unresolved <skill-dir> placeholder/, /references demo:gone/])
      assert.ok(
        blocking.some((b) => part.test(b)),
        `${part} in: ${blocking.join(' | ')}`,
      );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
    fs.rmSync(cand, { recursive: true, force: true });
  }
});

test('checks: a size limit that cannot be checked is an error: a plugin that is not vendored, a file that does not exist, a limit that is no number', () => {
  const limit = { bytes: 19, source: 'the test' };
  const errors = (maxBytes) => {
    const root = lintRoot({ 'demo/skills/demo/SKILL.md': 'x'.repeat(50) }, { maxBytes });
    try {
      return sizeCheck({ pluginsRoot: path.join(root, 'plugins'), root });
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  };
  assert.match(errors({ dmeo: { 'skills/demo/SKILL.md': limit } }).join(), /"dmeo" is not a vendored plugin/);
  assert.match(errors({ demo: { 'skills/demo/SKILLS.md': limit } }).join(), /SKILLS\.md does not exist; its size was not checked/);
  for (const bytes of [undefined, '19', 0]) assert.match(errors({ demo: { 'skills/demo/SKILL.md': { bytes } } }).join(), /needs "bytes"/);
});

test('validate: the full validation runs the vendored checks too', () => {
  const bin = tmp('bin');
  try {
    const r = spawnSync(process.execPath, [path.join(REPO, 'scripts/validate.mjs')], {
      encoding: 'utf8',
      // A stand-in for the host's CLI: `claude plugin validate` is not what this test looks at.
      env: { ...process.env, PATH: withFake(bin, 'claude', 0) },
    });
    assert.match(r.stdout, /^conflict-lint: \d+ known hit\(s\) in registry\/conflict-baseline\.json \(/m, r.stdout + r.stderr);
  } finally {
    fs.rmSync(bin, { recursive: true, force: true });
  }
});

/** A PATH whose first folder `bin` holds a program `name` that only exits with `status`. */
function withFake(bin, name, status) {
  write(path.join(bin, name), `#!/bin/sh\nexit ${status}\n`);
  fs.chmodSync(path.join(bin, name), 0o755);
  return `${bin}${path.delimiter}${process.env.PATH}`;
}

test('propose: an included path that is gone upstream is blocking, and no file that upstream still has is listed as removed', () => {
  const f = fixture();
  const out = tmp('cand');
  try {
    f.pin(f.shaA);
    const skill = { ...f.skill, include: [...f.skill.include, { from: 'skills/moved', to: 'skills/moved' }] };
    const report = proposeCandidate({ skill, sha: f.shaA, root: f.root, tmp: out, cache: f.cache });
    assert.match(report.blocking.join(), /"skills\/moved" does not exist upstream/);
    assert.equal(report.removed, undefined);
    assert.match(report.notCompared, /^not compared/);
  } finally {
    fs.rmSync(out, { recursive: true, force: true });
    f.cleanup();
  }
});

test('checks: a baseline file that is not valid JSON, or has no "hits" list, is one error that names the file', () => {
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': '---\nname: demo\ndescription: d\n---\nThen write DESIGN.md at the project root.\n',
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`.\n',
  });
  try {
    for (const text of ['{ "hits": [ { "why": "a "quoted" word" } ] }', '{ "hits": {} }', 'null']) {
      write(path.join(root, CONFLICT_BASELINE), text);
      const { errors } = vendoredChecks({ root });
      assert.equal(errors.length, 1, errors.join('\n'));
      assert.ok(errors[0].startsWith('conflict-lint: not verified, ') && errors[0].includes(CONFLICT_BASELINE), errors[0]);
      assert.throws(
        () => baselineAdd({ root }),
        (e) => e.message.includes(CONFLICT_BASELINE),
      );
      assert.equal(read(path.join(root, CONFLICT_BASELINE)), text, 'the file is left for its author');
    }
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('skills baseline: one more copy of a recorded line of a warning rule keeps its reason, so validation still passes', () => {
  const line = 'Always use Tailwind for styling.';
  const root = lintRoot({
    'demo/skills/demo/SKILL.md': `---\nname: demo\ndescription: d\n---\n${line}\n${line}\n`,
    'dfw/hosts/claude/skills/dfw/SKILL.md': 'Use `demo:demo`.\n',
  });
  try {
    json(path.join(root, CONFLICT_BASELINE), { hits: [entryOf(lintOf(root)[0])] });
    assert.deepEqual(vendoredChecks({ root }).errors, []);
    assert.deepEqual(baselineAdd({ root }), []);
    assert.deepEqual(vendoredChecks({ root }).errors, []);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('skills: the command line exits 2 for a blocked proposal and 1 for a rollback that does not validate', () => {
  const f = fixture({ pattern: 'Keep (this|that) line\\.' });
  try {
    f.pin(f.shaA);
    // The scripts find their repository from their own place, so a copy in the fixture works on the fixture.
    fs.cpSync(path.join(REPO, 'scripts'), path.join(f.root, 'scripts'), { recursive: true });
    // `propose` asks gh for the commit count; this one answers nothing (no network).
    const PATH = withFake(path.join(f.dir, 'bin'), 'gh', 1);
    const run = (...args) =>
      spawnSync(process.execPath, [path.join(f.root, 'scripts/skills.mjs'), ...args], {
        cwd: f.root,
        encoding: 'utf8',
        env: { ...process.env, PATH },
      });
    let r = run('propose', 'demo', '--to', f.shaB);
    assert.equal(r.status, 2, r.stdout + r.stderr);
    assert.match(r.stdout, /BLOCKED: fix overlays\/registry first/);
    // The fixture is not a whole repository, so its validation fails: the rollback stays and says so.
    r = run('rollback', 'demo', '--to', f.shaB);
    assert.equal(r.status, 1, r.stdout + r.stderr);
    assert.match(r.stdout, /Rolled back demo: .* Validation FAILED\./);
    assert.equal(JSON.parse(read(path.join(f.root, 'registry/skills.lock.json'))).skills.demo.sha, f.shaB);
  } finally {
    f.cleanup();
  }
});

test('version: upstream files are read with their own line ends, whatever git is set to', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-eol-'));
  const upstream = path.join(dir, 'up');
  const before = process.env.GIT_CONFIG_GLOBAL;
  t.after(() => {
    if (before === undefined) delete process.env.GIT_CONFIG_GLOBAL;
    else process.env.GIT_CONFIG_GLOBAL = before;
    fs.rmSync(dir, { recursive: true, force: true });
  });
  const config = path.join(dir, 'gitconfig');
  fs.writeFileSync(
    config,
    '[user]\n  name = t\n  email = t@example.invalid\n[uploadpack]\n  allowAnySHA1InWant = true\n  allowFilter = true\n',
  );
  process.env.GIT_CONFIG_GLOBAL = config;
  const git = (...args) => execFileSync('git', args, { cwd: upstream, encoding: 'utf8' }).trim();
  fs.mkdirSync(upstream);
  git('init', '-q');
  const files = { '.gitattributes': 'auto.md text=auto\n', 'a.md': 'one\ntwo\n', 'auto.md': 'one\ntwo\n' };
  for (const [name, text] of Object.entries(files)) fs.writeFileSync(path.join(upstream, name), text);
  git('add', ...Object.keys(files));
  git('commit', '-qm', 'one');
  // As Git for Windows is installed.
  fs.appendFileSync(config, '[core]\n  autocrlf = true\n  eol = crlf\n');
  const out = fetchAt(upstream, git('rev-parse', 'HEAD'), path.join(dir, 'cache'), ['.gitattributes', 'a.md']);
  assert.equal(fs.readFileSync(path.join(out, 'a.md'), 'utf8'), files['a.md']);
  fetchAt(upstream, git('rev-parse', 'HEAD'), path.join(dir, 'cache'), ['auto.md']);
  assert.equal(fs.readFileSync(path.join(out, 'auto.md'), 'utf8'), files['auto.md'], 'a file added to the same checkout');
});
