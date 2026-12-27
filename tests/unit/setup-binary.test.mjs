// "dfw setup --binary" through the sh launcher when the plugin is there and the dfw binary is not:
// the download with its failures, the question before it, and the notice at the start of a session.
// A fake curl serves a fake release; nothing is downloaded. On Windows tests/smoke/user-flow.test.mjs
// runs the same through dfw.cmd and Git Bash.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createServer as createHttp } from 'node:http';
import { createServer as createHttps } from 'node:https';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { installerText } from '../../scripts/lib/build.mjs';
import { assetName, writeFakeCurl, writeRelease } from '../support/fake-release.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const posix = { skip: process.platform === 'win32' ? 'covered by the smoke test on Windows' : false };
const VERSION = '9.9.9';
const SETUP = ['setup', '--binary'];
const SESSION_START = ['hook', 'session-start'];
const PRE_TOOL_USE = ['hook', 'pre-tool-use'];
const COPILOT = ['--host', 'copilot'];
const program = (/** @type {string} */ v) => Buffer.from(`#!/bin/sh\necho "fake ${v} args=$*"\ncat\n`);
const asset = (/** @type {string} */ version) =>
  assetName({ version, os: process.platform, arch: process.arch === 'arm64' ? 'arm64' : 'x64' });

/** An installed plugin of VERSION without a binary, its release, and a home of its own. */
function fixture() {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-setup-')));
  const [plugin, release, fakebin, home, project] = ['my plugin', 'release', 'fakebin', 'home', 'project'].map((p) => path.join(root, p));
  for (const d of [path.join(plugin, 'bin'), home, path.join(project, 'src')]) fs.mkdirSync(d, { recursive: true });
  for (const f of ['dfw', 'fetch.sh']) fs.copyFileSync(path.join(REPO, 'core', 'bin', f), path.join(plugin, 'bin', f));
  fs.writeFileSync(path.join(plugin, 'plugin.json'), `{\n  "version": "${VERSION}"\n}\n`);
  writeRelease(release, asset(VERSION), program(VERSION));
  writeFakeCurl(fakebin, release);
  const bins = path.join(home, '.config', 'dfw', 'bin');
  const env = { PATH: `${fakebin}:/usr/bin:/bin`, HOME: home };
  const args = (/** @type {string[]} */ rest) => [path.join(plugin, 'bin', 'dfw'), ...rest];
  return {
    root,
    release,
    bins,
    project,
    dest: path.join(bins, VERSION, 'dfw'),
    command: `"${path.join(plugin, 'bin', 'dfw')}" setup --binary`,
    curl: (/** @type {string} */ body) => fs.writeFileSync(path.join(fakebin, 'curl'), `#!/bin/sh\n${body}\n`, { mode: 0o755 }),
    install: (/** @type {string} */ v) => {
      fs.mkdirSync(path.join(bins, v), { recursive: true });
      fs.writeFileSync(path.join(bins, v, 'dfw'), program(v), { mode: 0o755 });
    },
    run: (/** @type {string[]} */ rest, { input = '', cwd = project, extra = {} } = {}) =>
      spawnSync('/bin/sh', args(rest), { encoding: 'utf8', input, cwd, env: { ...env, ...extra } }),
    start: (/** @type {string[]} */ rest) => spawn('/bin/sh', args(rest), { cwd: project, env, detached: true, stdio: 'ignore' }),
  };
}
/** Every file under `dir`. */
const files = (/** @type {string} */ dir) =>
  fs.existsSync(dir) ? fs.readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()) : [];
const ended = (/** @type {import('node:child_process').ChildProcess} */ child) => new Promise((resolve) => child.on('exit', resolve));

test('setup --binary: downloads the plugin version, checks it, puts it in place and changes nothing else', posix, () => {
  const { root, dest, run } = fixture();
  assert.equal(run(['status']).status, 127);
  const r = run(SETUP);
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /^› dfw 9\.9\.9 for /);
  assert.match(r.stdout, /dfw works now; nothing else was changed/);
  assert.match(run(['status']).stdout, /^fake 9\.9\.9 args=status/);
  const home = files(path.join(root, 'home')).map((e) => path.join(e.parentPath, e.name));
  assert.deepEqual(home, [dest], 'one file in the whole home');
});

test('setup --binary: no other command and no hook downloads', posix, () => {
  const { bins, root, curl, run } = fixture();
  curl(`echo asked >> "${root}/asked"; exit 6`);
  for (const args of [[], ['status'], ['setup', '--browser'], ['setup', '--binary', 'x'], SESSION_START, PRE_TOOL_USE, ['hook', 'stop']])
    run(args);
  assert.equal(fs.existsSync(path.join(root, 'asked')), false);
  assert.deepEqual(files(bins), []);
});

test('setup --binary: every failure says why and leaves nothing', posix, () => {
  const cases = [
    { says: /checksum mismatch for .*; nothing installed/, spoil: (f) => fs.appendFileSync(path.join(f.release, asset(VERSION)), 'x') },
    {
      says: /could not read https:.*; nothing installed\n.*Could not resolve host/,
      spoil: (f) => f.curl('echo "curl: (6) Could not resolve host: github.com" >&2; exit 6'),
    },
    {
      says: /has no binary for .*; nothing installed/,
      spoil: (f) => fs.writeFileSync(path.join(f.release, 'SHA256SUMS'), `${'0'.repeat(64)}  other\n`),
    },
    {
      says: /has no binary for .*; nothing installed/,
      spoil: (f) => fs.writeFileSync(path.join(f.release, 'SHA256SUMS'), `${'0'.repeat(64)}  ${asset(VERSION).replaceAll('.', '-')}\n`),
    },
    {
      says: /lists dfw-9\.9\.9-.* more than once; nothing installed/,
      spoil: (f) => fs.appendFileSync(path.join(f.release, 'SHA256SUMS'), `${'0'.repeat(64)}  ${asset(VERSION)}\n`),
    },
    { says: /did not finish; nothing installed/, spoil: (f) => fs.rmSync(path.join(f.release, asset(VERSION))) },
    { says: /"\.\.\/x" is not a version/, spoil: () => {}, extra: { DFW_VERSION: '../x' } },
  ];
  for (const { says, spoil, extra } of cases) {
    const f = fixture();
    spoil(f);
    const r = f.run(SETUP, { extra });
    assert.equal(r.status, 1, String(says));
    assert.match(r.stderr, says);
    assert.equal(fs.existsSync(path.dirname(f.dest)), false, `${says}: no folder of the version`);
  }
});

test('setup --binary: a folder where the program belongs is named and stays', posix, () => {
  const f = fixture();
  fs.mkdirSync(f.dest, { recursive: true });
  const r = f.run(SETUP);
  assert.equal(r.status, 1);
  assert.ok(r.stderr.includes(`${f.dest} is a folder`), r.stderr);
  assert.ok(fs.statSync(f.dest).isDirectory());
  assert.deepEqual(files(f.bins), []);
});

const openssl = spawnSync('openssl', ['version']).status === 0 && fs.existsSync('/usr/bin/curl');
test(
  'the download: curl takes https only, also after a redirect',
  { skip: posix.skip || (!openssl && 'needs openssl and curl') },
  async () => {
    const home = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-https-'));
    const [key, cert] = ['key.pem', 'cert.pem'].map((n) => path.join(home, n));
    const make = ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2', '-subj', '/CN=localhost', '-keyout', key, '-out', cert];
    assert.equal(spawnSync('openssl', make).status, 0);
    fs.writeFileSync(path.join(home, '.curlrc'), 'insecure\nnoproxy = "*"\n');
    let plain = 0;
    const http = createHttp((_, res) => {
      plain++;
      res.end('plain');
    });
    /** @type {Record<string, string>} */
    const to = {};
    const https = createHttps({ key: fs.readFileSync(key), cert: fs.readFileSync(cert) }, (req, res) => {
      const location = to[req.url ?? ''];
      if (location) res.writeHead(302, { location });
      res.end(location ? '' : 'secure');
    });
    const address = async (/** @type {import('node:net').Server} */ server) => {
      await new Promise((r) => server.listen(0, '127.0.0.1', () => r(null)));
      return `127.0.0.1:${/** @type {import('node:net').AddressInfo} */ (server.address()).port}`;
    };
    const [bare, safe] = [`http://${await address(http)}/`, `https://${await address(https)}`];
    Object.assign(to, { '/down': bare, '/same': `${safe}/file` });
    const get = async (/** @type {string} */ url) => {
      const child = spawn('/bin/sh', ['-c', '. "$1"; dfw_get "$2"', 'sh', path.join(REPO, 'core', 'bin', 'fetch.sh'), url], {
        env: { PATH: '/usr/bin:/bin', HOME: home },
      });
      let out = '';
      child.stdout.on('data', (d) => (out += d));
      return [await ended(child), out];
    };
    try {
      assert.deepEqual(await get(`${safe}/same`), [0, 'secure']);
      for (const url of [`${safe}/down`, bare]) {
        const [code, out] = await get(url);
        assert.notEqual(code, 0, url);
        assert.equal(out, '', url);
      }
      assert.equal(plain, 0, 'nothing was asked without https');
    } finally {
      http.close();
      https.close();
      fs.rmSync(home, { recursive: true });
    }
  },
);

test('setup --binary: a release without files is named, with the newest one that has them', posix, () => {
  const f = fixture();
  const older = '9.9.8';
  fs.writeFileSync(path.join(f.release, 'latest'), `{\n  "tag_name": "v${older}"\n}\n`);
  fs.rmSync(path.join(f.release, 'SHA256SUMS'));
  const none = f.run(SETUP);
  assert.equal(none.status, 1);
  assert.match(none.stderr, /release v9\.9\.9 has no files yet; nothing installed/);
  assert.doesNotMatch(none.stderr, /DFW_VERSION/, 'the newest one has none either');
  // The fake curl knows only the last part of an address: answer by version.
  f.curl(`for a; do u=$a; done
case "$u" in
  */latest) cat "${f.release}/latest" ;;
  */v${older}/*) cat "${f.release}/old/$(basename "$u")" ;;
  *) echo "curl: (22) The requested URL returned error: 404" >&2; exit 22 ;;
esac`);
  writeRelease(path.join(f.release, 'old'), asset(older), program(older));
  const r = f.run(SETUP);
  assert.equal(r.status, 1);
  assert.ok(r.stderr.includes(`DFW_VERSION=${older} ${f.command}`), r.stderr);
  assert.deepEqual(files(f.bins), []);
  // Through dfw.cmd the line is one of PowerShell; only a mark comes from there, no text.
  const cygpath = path.join(f.root, 'fakebin', 'cygpath');
  fs.writeFileSync(cygpath, '#!/bin/sh\necho "C:\\\\my plugin\\\\dfw.cmd"\n', { mode: 0o755 });
  const cmd = f.run(SETUP, { extra: { DFW_BY_CMD: '1', DFW_SETUP_LINE: 'rm -rf /' } });
  assert.ok(cmd.stderr.includes(`: $env:DFW_VERSION='${older}'; & "C:\\my plugin\\dfw.cmd" setup --binary\n`), cmd.stderr);
  assert.doesNotMatch(cmd.stderr, /rm -rf/);
  const taken = f.run(SETUP, { extra: { DFW_VERSION: older } });
  assert.equal(taken.status, 0, taken.stderr);
  const status = f.run(['status']);
  assert.match(status.stdout, /^fake 9\.9\.8 /);
  assert.ok(status.stderr.includes(f.command), status.stderr);
});

test('setup --binary: a killed download is no dfw, and the next run installs', posix, async () => {
  const f = fixture();
  const sums = path.join(f.release, 'SHA256SUMS');
  // Half of the file, then nothing more.
  f.curl(`for a; do u=$a; done
case "$u" in *SHA256SUMS) cat "${sums}" ;; *) printf '#!/bin/sh'; sleep 60 ;; esac`);
  const child = f.start(SETUP);
  const gone = ended(child);
  for (let i = 0; i < 100 && !files(f.bins).some((e) => fs.statSync(path.join(e.parentPath, e.name)).size); i++)
    await new Promise((r) => setTimeout(r, 50));
  assert.equal(files(f.bins).length, 1, 'half a file is there');
  process.kill(-(/** @type {number} */ (child.pid)), 'SIGKILL');
  await gone;
  assert.equal(f.run(['status']).status, 127);
  const [left] = files(f.bins).map((e) => path.join(e.parentPath, e.name));
  const old = new Date(Date.now() - 2 * 3600 * 1000);
  fs.utimesSync(left, old, old);
  f.curl(`for a; do u=$a; done; cat "${f.release}/$(basename "$u")"`);
  assert.equal(f.run(SETUP).status, 0);
  assert.match(f.run(['status']).stdout, /^fake 9\.9\.9 /);
  assert.equal(files(f.bins).length, 1, 'what the killed run left is gone');
});

test('setup --binary: two at once both succeed', posix, async () => {
  const f = fixture();
  f.curl(`for a; do u=$a; done; sleep 0.2; cat "${f.release}/$(basename "$u")"`);
  assert.deepEqual(await Promise.all([ended(f.start(SETUP)), ended(f.start(SETUP))]), [0, 0]);
  assert.match(f.run(['status']).stdout, /^fake 9\.9\.9 /);
  assert.equal(files(f.bins).length, 1);
});

const shell = (/** @type {string} */ command, /** @type {string | undefined} */ mode = 'default', tool = 'Bash') =>
  JSON.stringify({ hook_event_name: 'PreToolUse', permission_mode: mode, tool_name: tool, tool_input: { command } });

test('the question: a shell call that downloads is asked about, also when it is spelled in quotes', posix, () => {
  const { command, run } = fixture();
  for (const line of ['dfw setup --binary', command, 'cd /x && dfw "setup" --bin""ary', 'DFW_VERSION=1.2.3 dfw setup --binary']) {
    const r = run(PRE_TOOL_USE, { input: shell(line) });
    assert.equal(r.status, 0);
    const { hookSpecificOutput: out } = JSON.parse(r.stdout);
    assert.equal(out.hookEventName, 'PreToolUse');
    assert.equal(out.permissionDecision, 'ask', line);
    assert.match(out.permissionDecisionReason, /9\.9\.9.* from github\.com\/tantm97\/ai-frontend-design-workflow/);
  }
  for (const line of ['S=setup; dfw $S --binary', 'B=--binary; dfw setup $B'])
    assert.match(run(PRE_TOOL_USE, { input: shell(line) }).stdout, /"ask"/, line);
  for (const line of [
    '& "C:\\Users\\x y\\.claude\\plugins\\dfw\\bin\\dfw.cmd" setup --binary',
    "$env:DFW_VERSION='0.10.1'; & 'C:\\p\\DFW.CMD' `\r\n setup --binary",
  ])
    assert.match(run(PRE_TOOL_USE, { input: shell(line, 'default', 'PowerShell') }).stdout, /"ask"/, line);
  const named = run(PRE_TOOL_USE, { input: shell('dfw setup --binary'), extra: { DFW_VERSION: '1.2.3' } });
  assert.match(named.stdout, /\(version 1\.2\.3, or the one the command names/, 'the version of the environment');
  assert.doesNotMatch(named.stdout, /9\.9\.9/);
  const write = { permission_mode: 'default', tool_name: 'Write', tool_input: { content: 'dfw setup --binary' } };
  for (const input of [shell('npm test'), shell('dfw status'), JSON.stringify(write), '{ not json', ''])
    assert.equal(run(PRE_TOOL_USE, { input }).stdout, '', input);
});

test('the question: a long repeated text is answered long before the host ends the hook', posix, () => {
  const { run } = fixture();
  for (const [piece, asks] of /** @type {[string, boolean][]} */ ([
    ['dfw setup ', false],
    ['dfw --binary ', false],
    ['dfw setup --binary ', true],
  ])) {
    const start = Date.now();
    const r = run(PRE_TOOL_USE, { input: shell(piece.repeat(40_000)) });
    assert.ok(Date.now() - start < 5000, `${piece}: ${Date.now() - start} ms`);
    assert.equal(/"ask"/.test(r.stdout), asks, piece);
  }
});

test('the question: where nobody can be asked it is a refusal with the line for a terminal', posix, () => {
  const { command, run } = fixture();
  for (const mode of ['bypassPermissions', 'dontAsk', 'new'])
    assert.equal(
      JSON.parse(run(PRE_TOOL_USE, { input: shell('dfw setup --binary', mode) }).stdout).hookSpecificOutput.permissionDecision,
      'deny',
    );
  const out = JSON.parse(run([...PRE_TOOL_USE, ...COPILOT], { input: shell('dfw setup --binary') }).stdout);
  assert.equal(out.permissionDecision, 'deny');
  assert.ok(out.permissionDecisionReason.endsWith(command), out.permissionDecisionReason);
});

test('the question: asked for a binary that does not know it; every other payload reaches that one whole', posix, () => {
  const f = fixture();
  f.install('0.10.1');
  assert.match(f.run(PRE_TOOL_USE, { input: shell('dfw setup --binary') }).stdout, /"permissionDecision":"ask"/);
  const other = shell('printf "a\\nb" \\\\ $HOME `x`');
  assert.equal(f.run(PRE_TOOL_USE, { input: other }).stdout, `fake 0.10.1 args=hook pre-tool-use\n${other}`);
  // From 0.11.0 on the binary asks itself.
  f.install('0.11.0');
  assert.match(f.run(PRE_TOOL_USE, { input: shell('dfw setup --binary') }).stdout, /^fake 0\.11\.0 /);
});

test('the notice: a session in a project with a design tells the user that the locks do not work', posix, () => {
  const { command, project, run } = fixture();
  assert.equal(run(SESSION_START).stdout, '', 'no design, no word');
  const state = path.join(project, '.dfw', 'state.json');
  fs.mkdirSync(path.dirname(state));
  fs.writeFileSync(state, JSON.stringify({ schema: 1, active: true }, null, 2));
  for (const cwd of [project, path.join(project, 'src')]) {
    const r = run(SESSION_START, { cwd });
    assert.equal(r.status, 0);
    const out = JSON.parse(r.stdout);
    assert.match(out.systemMessage, /approval locks of this project's design do not work/);
    assert.ok(out.systemMessage.endsWith(command), out.systemMessage);
    assert.equal(out.hookSpecificOutput.hookEventName, 'SessionStart');
    assert.match(out.hookSpecificOutput.additionalContext, /When the dfw binary is missing/);
  }
  const copilot = JSON.parse(run([...SESSION_START, ...COPILOT]).stdout);
  assert.deepEqual(Object.keys(copilot), ['additionalContext'], 'Copilot reads nothing else');
  assert.match(copilot.additionalContext, /telling the user: .*approval locks/);
  for (const hook of ['user-prompt-submit', 'post-tool-use', 'stop']) assert.equal(run(['hook', hook]).stdout, '', hook);
  fs.writeFileSync(state, JSON.stringify({ schema: 1, active: false }, null, 2));
  assert.equal(run(SESSION_START).stdout, '', 'paused');
});

test('install.sh holds the text of core/bin/fetch.sh', () => {
  assert.equal(fs.readFileSync(path.join(REPO, 'install.sh'), 'utf8'), installerText());
});
