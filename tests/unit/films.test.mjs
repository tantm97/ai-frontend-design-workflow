// The scripts that make the films and the demo GIF (scripts/films, scripts/demo-gif.mjs): what they
// leave behind when they are stopped, and which music they take.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath, pathToFileURL } from 'node:url';

const FILMS = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'scripts', 'films');
const posix = process.platform === 'win32' ? 'signals of a terminal' : false;

const runs = (/** @type {number} */ pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

/** A folder of the test, removed after it. */
function folder(/** @type {import('node:test').TestContext} */ t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-films-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test('films: a signal ends what a script started for the project, and removes the folder', { skip: posix }, async (t) => {
  const tmp = folder(t);
  // Node.js stands for dfw: a program that goes on until it is stopped, as "dfw comments wait" does.
  const script = `
    const { Project } = await import(${JSON.stringify(pathToFileURL(path.join(FILMS, 'project.mjs')).href)});
    const project = new Project();
    const agent = project.start(['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore' });
    console.log(JSON.stringify({ pid: agent.pid, temp: project.temp }));
    setInterval(() => {}, 1000);`;
  for (const [signal, code] of /** @type {const} */ ([
    ['SIGINT', 130],
    ['SIGTERM', 143],
  ])) {
    const env = { ...process.env, DFW_BIN: process.execPath, TMPDIR: tmp };
    const child = spawn(process.execPath, ['--input-type=module', '-e', script], {
      env,
      stdio: ['ignore', 'pipe', 'inherit'],
      timeout: 30_000,
      killSignal: 'SIGKILL',
    });
    const ended = once(child, 'exit');
    const said = await Promise.race([once(child.stdout, 'data'), ended.then(() => assert.fail('it ended before it began'))]);
    const { pid, temp } = JSON.parse(String(said[0]));
    try {
      child.kill(signal);
      assert.deepEqual(await ended, [code, null]);
      for (let i = 0; i < 100 && runs(pid); i++) await new Promise((done) => setTimeout(done, 50));
      assert.equal(runs(pid), false, `${signal}: the program it started still runs`);
      assert.equal(fs.existsSync(temp), false);
    } finally {
      if (runs(pid)) process.kill(pid, 'SIGKILL');
    }
  }
});

test('films: the music is compared with its checksum, also when it is there already', async (t) => {
  const { music } = await import('../../scripts/films/music.mjs');
  const file = path.join(folder(t), 'music.mp3');
  const answers = (/** @type {string} */ body) => t.mock.method(globalThis, 'fetch', async () => new Response(body));
  answers('another song');
  await assert.rejects(music(file), /is not the file that the films were made with/);
  assert.equal(fs.existsSync(file), false, 'nothing wrong is kept');
  const asked = answers('');
  fs.writeFileSync(file, 'half a song');
  await assert.rejects(music(file), (/** @type {Error} */ e) => e.message.startsWith(`${file} is not the file`));
  assert.equal(fs.readFileSync(file, 'utf8'), 'half a song', 'the file is left to the user');
  assert.equal(asked.mock.callCount(), 0);
});

test('films: what a viewer types is what the README says, and the document of the example is where the film fetches it', async () => {
  const { INSTALL } = await import('../../scripts/films/footage.mjs');
  const { DOCUMENT, prompt } = await import('../../scripts/films/scenes/start.mjs');
  const repo = path.resolve(FILMS, '..', '..');
  for (const [page, language] of /** @type {const} */ ([
    ['README.md', 0],
    ['README.vi.md', 1],
  ])) {
    const readme = fs.readFileSync(path.join(repo, page), 'utf8');
    assert.ok(readme.includes(`\n${INSTALL}\n`), `${page}: the line that installs dfw`);
    assert.ok(readme.includes(prompt({ say: (/** @type {string[]} */ ...words) => words[language] })), `${page}: the first prompt`);
  }
  const [, file] = DOCUMENT.split('/raw/main/');
  assert.ok(fs.existsSync(path.join(repo, file)), `${file} is not in the repository`);
});

test('films: an address or an option is never broken over two lines, and is still the same text', async () => {
  const { whole } = await import('../../scripts/films/kit.mjs');
  const text = 'dfw verify --screens breads --url http://localhost:3000/a-b';
  const joined = whole(text);
  assert.equal(joined.replaceAll('\u2060', ''), text);
  assert.ok(joined.includes('a-\u2060b'));
  assert.ok(joined.includes('-\u2060-\u2060url'));
});
