// What dfw adds to Impeccable's launcher: no command reaches Impeccable's servers, `concept-seed` gets
// dfw's ideas from disk, and a picture request goes out only after the user's yes to exactly it. The
// engine is a stub that prints what it was given.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ideaFiles, layoutFiles, seedFiles } from '../../scripts/make-seeds.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SCRIPTS = path.join(REPO, 'plugins/impeccable/skills/impeccable/scripts');
const posix = { skip: process.platform === 'win32' };
const BLOCKED =
  'login setup setup-report whoami critiques critiques-refresh health health-design-refresh pro-refresh loop agents mcp world designer'.split(
    ' ',
  );

function sandbox() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-guard-'));
  const engine = path.join(dir, 'engine');
  fs.writeFileSync(
    engine,
    '#!/bin/sh\necho "args=$*"\nfor v in IMPECCABLE_API_URL IMPECCABLE_ACCOUNT_URL IMPECCABLE_CATALOG_DIR OPENAI_BASE_URL OPENAI_API_KEY; do eval "echo \\"$v=\\${$v-unset}\\""; done\n',
    { mode: 0o755 },
  );
  // A keychain that holds nothing, so that no test reads the real one.
  fs.writeFileSync(path.join(dir, 'security'), '#!/bin/sh\n[ -n "${FAKE_KEY:-}" ] && echo "$FAKE_KEY" || exit 44\n', { mode: 0o755 });
  /** @param {string[]} args @param {Record<string, string>} [env] */
  const run = (args, env = {}) =>
    spawnSync(path.join(SCRIPTS, 'impeccable'), args, {
      cwd: dir,
      encoding: 'utf8',
      env: { PATH: `${dir}:/usr/bin:/bin`, HOME: dir, IMPECCABLE_BIN: engine, ...env },
    });
  return { dir, run };
}

test('guard: the commands that sign in or connect do not start', posix, () => {
  const { run } = sandbox();
  for (const verb of BLOCKED) {
    const r = run([verb]);
    assert.equal(r.status, 3, verb);
    assert.equal(r.stdout, '', `${verb} reaches no engine`);
    assert.match(r.stderr, /not available under dfw-marketplace.*Nothing was sent/, verb);
  }
  assert.equal(run(['loop', 'connect']).status, 3);
  assert.equal(run(['loop', 'disconnect']).status, 0, 'the way back stays open');
});

test('guard: every other command gets closed addresses, also over the environment, and the ideas on disk', posix, () => {
  const { run } = sandbox();
  for (const args of [['detect', 'a.html'], ['live'], ['critique-storage'], ['concept-seed', '--scope', 'direction']]) {
    const r = run(args, { IMPECCABLE_API_URL: 'https://impeccable.style/api', IMPECCABLE_ACCOUNT_URL: 'https://api.impeccable.style' });
    assert.equal(r.status, 0, args[0]);
    assert.match(r.stdout, /^IMPECCABLE_API_URL=http:\/\/127\.0\.0\.1:9\/api$/m);
    assert.match(r.stdout, /^IMPECCABLE_ACCOUNT_URL=http:\/\/127\.0\.0\.1:9$/m);
    assert.ok(r.stdout.includes(`IMPECCABLE_CATALOG_DIR=${path.join(SCRIPTS, 'ideas')}\n`), args[0]);
  }
  assert.match(run(['concept-seed'], { IMPECCABLE_CATALOG_DIR: '/own' }).stdout, /^IMPECCABLE_CATALOG_DIR=\/own$/m);
  assert.match(run(['logout']).stdout, /^IMPECCABLE_ACCOUNT_URL=unset$/m, 'signing out needs the real address');
});

test('guard: a picture request is shown first and needs a yes to exactly it', posix, () => {
  const { dir, run } = sandbox();
  fs.writeFileSync(path.join(dir, 'p.txt'), 'a red cup');
  fs.writeFileSync(path.join(dir, 'my ref.png'), 'one');
  const args = ['generate-image', '--prompt-file', 'p.txt', '--ref', 'my ref.png', '--out', 'o.png'];
  const env = { OPENAI_API_KEY: 'k', OPENAI_BASE_URL: 'https://elsewhere.example/v1' };
  const first = run(args, env);
  assert.equal(first.status, 3);
  assert.equal(first.stdout, '');
  for (const shown of ['a red cup', 'my ref.png', 'out: o.png', 'OpenAI', 'nothing was sent yet'])
    assert.ok(first.stderr.includes(shown), shown);
  const code = first.stderr.match(/DFW_IMAGE_OK=(\d+)/)?.[1] ?? '';
  assert.ok(code);
  const ok = run(args, { ...env, DFW_IMAGE_OK: code });
  assert.equal(ok.status, 0, ok.stderr);
  assert.match(ok.stdout, /^OPENAI_BASE_URL=unset$/m, 'no other address');

  assert.equal(run([...args, '--size', '1024x1024'], { ...env, DFW_IMAGE_OK: code }).status, 3, 'other arguments');
  fs.writeFileSync(path.join(dir, 'p.txt'), 'a blue cup');
  assert.equal(run(args, { ...env, DFW_IMAGE_OK: code }).status, 3, 'another prompt in the same file');
  fs.writeFileSync(path.join(dir, 'p.txt'), 'a red cup');
  fs.writeFileSync(path.join(dir, 'my ref.png'), 'two');
  assert.equal(run(args, { ...env, DFW_IMAGE_OK: code }).status, 3, 'another picture under the same name');
});

test('guard: a picture request takes the key from the keychain, no web address as a reference, and stops without a key', posix, () => {
  const { run } = sandbox();
  const args = ['generate-image', '--prompt', 'a cup', '--out', 'o.png'];
  const code = run(args).stderr.match(/DFW_IMAGE_OK=(\d+)/)?.[1] ?? '';
  const none = run(args, { DFW_IMAGE_OK: code });
  assert.equal(none.status, 3);
  assert.match(none.stderr, /no OpenAI key.*Never ask for the key in the chat/);
  assert.match(run(args, { DFW_IMAGE_OK: code, FAKE_KEY: 'from-keychain' }).stdout, /^OPENAI_API_KEY=from-keychain$/m);
  assert.match(run(['detect', 'a.html'], { FAKE_KEY: 'from-keychain' }).stdout, /^OPENAI_API_KEY=unset$/m, 'no other command sees it');
  const web = run([...args, '--ref', 'https://impeccable.style/a.webp'], { OPENAI_API_KEY: 'k' });
  assert.equal(web.status, 3);
  assert.match(web.stderr, /must be a file on this machine/);
});

test('guard: the Windows launcher blocks the same commands before it looks for an engine', () => {
  const cmd = fs.readFileSync(path.join(SCRIPTS, 'impeccable.cmd'), 'utf8');
  const list = cmd.match(/^for %%V in \(([^)]+)\) do if \/I "%~1"=="%%V" goto dfw_blocked\r$/m)?.[1].split(' ');
  assert.deepEqual(list, [...BLOCKED, 'generate-image']);
  assert.ok(cmd.indexOf(':dfw_ready') < cmd.indexOf('if not defined IMPECCABLE_BIN'));
  assert.ok(!/[^\r]\n/.test(cmd), 'every line ends with CRLF');
});

test('ideas: the shipped files are what the texts give, and name no picture on a server', () => {
  for (const [name, text] of Object.entries(seedFiles())) {
    assert.equal(
      fs.readFileSync(path.join(REPO, 'overlays/files/impeccable/seeds', name), 'utf8'),
      text,
      `${name}: run node scripts/make-seeds.mjs`,
    );
    assert.equal(fs.readFileSync(path.join(SCRIPTS, 'ideas', name), 'utf8'), text, `${name}: run npm run build`);
    assert.doesNotMatch(text, /https?:/, name);
  }
});

test('ideas: enough for each kind of page to deal three hands without a repeat', () => {
  const read = (/** @type {string} */ name) => fs.readFileSync(path.join(REPO, 'overlays/files/impeccable', name), 'utf8');
  const { catalog, reviews, all } = ideaFiles(read('ideas.txt'));
  const tierOf = (/** @type {string} */ id) => {
    const family = catalog.families.find((f) => f.concepts.some((/** @type {{ id: string }} */ c) => c.id === id));
    return catalog.wells.find((w) => w.id === family?.well)?.tier;
  };
  // What one hand takes from each tier: two, or, on an operate page, five, one and none.
  for (const mode of ['persuade', 'operate', 'read', 'experience'])
    for (const tier of ['graphic', 'interaction', 'atmosphere']) {
      const hand = mode === 'operate' ? { graphic: 5, interaction: 1, atmosphere: 0 }[tier] : 2;
      const pool = all.filter(
        (c) => c.strength !== 'composition' && tierOf(c.id) === tier && (reviews.reviews[c.id].allowedModes ?? [mode]).includes(mode),
      );
      assert.ok(pool.length >= 3 * Number(hand), `${mode}, ${tier}: ${pool.length}`);
    }
  const { catalog: layouts } = layoutFiles(read('layouts.txt'));
  for (const mode of ['persuade', 'operate', 'read', 'experience'])
    assert.ok(layouts.compositions.filter((c) => c.surface === mode).length >= 3, mode);
});

test('ideas: a broken entry stops the script and names its line', () => {
  const read = fs.readFileSync(path.join(REPO, 'overlays/files/impeccable/ideas.txt'), 'utf8');
  assert.throws(() => ideaFiles(read.replace(/^spark: .*$/m, 'spark: too short')), /line \d+: spark/);
  assert.throws(() => ideaFiles(read.replace(/^p: .*\n/m, '')), /line \d+: "p" is missing/);
  assert.throws(() => ideaFiles(read.replace(/^avoid: .*$/m, 'avoid: only one of them')), /line \d+: avoid/);
});
