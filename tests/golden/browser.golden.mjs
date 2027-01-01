// Browser and tools groups of the binary: inspector, doctor, install, uninstall, setup, diff and
// shoot, compared with the results the Node CLI of 0.5.2 recorded in tests/golden/browser/.
// Run: node --test tests/golden/
//
// Safety: install, uninstall and doctor only ever see fake `claude` / `copilot` programs (both
// always present, first on a PATH that holds nothing else but /usr/bin:/bin) and a temporary
// HOME and DFW_HOME. Nothing is downloaded: install runs with --no-runtime --no-binary.
// The tests that need a real browser run only with DFW_TEST_CHROME=1.
import { describe, test as plain } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import net from 'node:net';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import {
  REPO,
  NOW,
  MINIMAL_STATE,
  nativeBinary,
  lockDesign,
  skipReason,
  assertSame,
  run as runGolden,
  maskVersion,
  suite,
  expected,
} from './harness.mjs';
import { CLAUDE_INSTALLS, CLAUDE_MARKETS, CLAUDE_ROWS, FAKE_BROWSER, refuseRealHosts, writeFakes } from '../support/fake-hosts.mjs';

const test = suite('browser');
const FIX = path.join(REPO, 'tests', 'fixtures', 'inspector');
const CHROME = process.env.DFW_TEST_CHROME === '1' ? false : 'needs Chrome: set DFW_TEST_CHROME=1';
const posix = process.platform === 'win32' ? 'fake host CLIs are sh scripts' : false;

/** Every file under dir as { relative path: Buffer }; symlinks as "-> target". */
function tree(dir) {
  const files = new Map();
  const walk = (abs) => {
    if (!fs.existsSync(abs)) return;
    for (const ent of fs.readdirSync(abs, { withFileTypes: true })) {
      const p = path.join(abs, ent.name);
      if (ent.isSymbolicLink()) files.set(path.relative(dir, p).split(path.sep).join('/'), Buffer.from(`-> ${fs.readlinkSync(p)}`));
      else if (ent.isDirectory()) walk(p);
      else if (ent.isFile()) files.set(path.relative(dir, p).split(path.sep).join('/'), fs.readFileSync(p));
    }
  };
  walk(dir);
  return files;
}

/**
 * Like harness.run, for commands that write outside .dfw/ and design/: every file of the project
 * copy and of the temporary home is collected, and `after(ctx)` can collect more (its return
 * value lands in `.extra`). args: a list, or (root, tmp) => list. opts: project, state (null =
 * none), setup(root, tmp), env(tmp), cwd (below the project), normalize, after({ root, tmp, normalize }), images (true: a
 * written PNG is kept by name only; the recorded bytes were written by another encoder).
 */
function run(args, opts = {}) {
  const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-golden-browser-')));
  const root = path.join(tmp, 'project');
  const home = path.join(tmp, 'home');
  try {
    if (opts.project) fs.cpSync(opts.project, root, { recursive: true });
    else fs.mkdirSync(root, { recursive: true });
    fs.mkdirSync(path.join(tmp, 'tmp'), { recursive: true });
    fs.mkdirSync(home, { recursive: true });
    if (opts.state !== null && opts.state !== undefined) {
      fs.mkdirSync(path.join(root, '.dfw'), { recursive: true });
      fs.writeFileSync(path.join(root, '.dfw', 'state.json'), JSON.stringify(opts.state, null, 2) + '\n');
    }
    opts.setup?.(root, tmp);
    const before = new Map([...tree(root)].map(([k, v]) => [`project/${k}`, v]).concat([...tree(home)].map(([k, v]) => [`home/${k}`, v])));
    const env = { ...process.env };
    for (const k of [
      'DFW_NO_BINARY',
      'DFW_VERSION',
      'DFW_HOST',
      'XDG_CONFIG_HOME',
      'CLAUDE_CONFIG_DIR',
      'COPILOT_HOME',
      'CODEX_HOME',
      'IMPECCABLE_BIN',
      'IMPECCABLE_HOME',
    ])
      delete env[k];
    Object.assign(env, {
      HOME: home,
      DFW_HOME: path.join(home, 'dfw-home'),
      DFW_NOW: NOW,
      DFW_PROJECT_DIR: root,
      CLAUDE_PROJECT_DIR: root,
      DFW_PLUGIN_ROOT: path.join(REPO, 'core'),
      TMPDIR: path.join(tmp, 'tmp'),
      // Where a browser on Linux keeps its own caches and settings (fontconfig, crash reports,
      // the NSS database): outside the recorded home, so only what dfw writes is compared.
      XDG_CACHE_HOME: path.join(tmp, 'xdg', 'cache'),
      XDG_DATA_HOME: path.join(tmp, 'xdg', 'data'),
      ...(opts.env ? opts.env(tmp) : {}),
    });
    const list = typeof args === 'function' ? args(root, tmp) : args;
    const r = spawnSync(nativeBinary(), list, {
      cwd: path.join(root, opts.cwd ?? '.'),
      env,
      input: '',
      encoding: 'utf8',
      timeout: opts.timeout ?? 120_000,
    });
    if (r.error) throw r.error;
    const escaped = (p) => JSON.stringify(p).slice(1, -1);
    const normalize = (text) => {
      // How dfw starts itself again ("  $ <dfw> doctor").
      let t = text.split(nativeBinary()).join('<dfw>');
      for (const [from, to] of [
        [root, '<root>'],
        [tmp, '<tmp>'],
        [REPO, '<repo>'],
      ])
        t = t.split(escaped(from)).join(to).split(from).join(to);
      t = maskVersion(t);
      return opts.normalize ? opts.normalize(t) : t;
    };
    const printable = (buf) =>
      Buffer.from(buf.toString('utf8'), 'utf8').equals(buf) ? normalize(buf.toString('utf8')) : `base64:${buf.toString('base64')}`;
    const now = new Map([...tree(root)].map(([k, v]) => [`project/${k}`, v]).concat([...tree(home)].map(([k, v]) => [`home/${k}`, v])));
    const files = {};
    for (const [rel, buf] of now)
      if (!before.get(rel)?.equals(buf)) files[rel] = opts.images && rel.endsWith('.png') ? '(image)' : printable(buf);
    for (const rel of before.keys()) if (!now.has(rel)) files[rel] = null;
    const extra = opts.after ? opts.after({ root, tmp, normalize }) : null;
    const leftovers = fs.readdirSync(path.join(tmp, 'tmp')).filter((f) => f.startsWith('dfw-browser-'));
    return {
      code: r.status,
      stdout: normalize(r.stdout),
      stderr: normalize(r.stderr),
      files: Object.fromEntries(Object.entries(files).sort(([a], [b]) => (a < b ? -1 : 1))),
      extra,
      leftovers,
    };
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

// The doctor of the binary (also printed by install) has one row the recorded Node doctor has
// not: telemetry, right after the global config dir. It is checked here and removed, so
// everything else compares as is. Returns { native }.
const TELEMETRY_ROW = /^( *)(ok +global config dir - [^\n]*\n)\1ok +telemetry - [^\n]*\n/m;
function run2(args, opts) {
  const native = run(args, opts);
  if (/ok +global config dir - /.test(native.stdout)) {
    assert.match(native.stdout, TELEMETRY_ROW, 'the doctor has the telemetry row');
    native.stdout = native.stdout.replace(TELEMETRY_ROW, '$1$2');
  }
  return { native };
}

/**
 * What a case compares of one run, as plain JSON: exit code, stdout, the files written, the
 * collected extras and, when asked, stderr (true: all of it; a function: the part compared).
 */
function seen(r, { stderr = false } = {}) {
  return {
    code: r.code,
    stdout: r.stdout,
    files: r.files,
    extra: r.extra,
    ...(stderr ? { stderr: stderr === true ? r.stderr : stderr(r.stderr) } : {}),
  };
}

/** The run is the recorded one, as `seen` shows it. Returns the run. */
function same(r, o = {}) {
  const now = seen(r.native, o);
  assert.deepEqual(now, expected(now));
  return r.native;
}

/** The first line of stderr: the recorded Node CLI printed a stack after it for a plain Error. */
const firstLine = (s) => s.split('\n')[0];
const firstTwoLines = (s) => s.split('\n').slice(0, 2).join('\n');

describe('tools: inspector', { skip: skipReason() }, () => {
  const SHAPES = fs.readdirSync(FIX).sort();

  test('inspector setup (dry): the plan as text and as JSON, for every bundler shape', () => {
    assert.deepEqual(SHAPES, ['next-webpack', 'next16', 'nuxt', 'vite', 'vite-noplugins', 'webpack']);
    for (const shape of SHAPES) {
      for (const args of [['inspector', 'setup'], ['inspector'], ['inspector', 'setup', '--json']]) {
        const r = same(run2(args, { project: path.join(FIX, shape), state: null }), { stderr: true });
        assert.equal(r.code, 0, shape);
        assert.deepEqual(r.files, {}, `${shape}: a dry run writes nothing`);
      }
    }
  });

  test('inspector setup (dry): other project shapes', () => {
    const shapes = {
      'no package.json': () => {},
      'static html': (root) => fs.writeFileSync(path.join(root, 'index.html'), '<p>hi</p>'),
      'another language': (root) => fs.writeFileSync(path.join(root, 'go.mod'), 'module x\n'),
      'config file only (rspack)': (root) => fs.writeFileSync(path.join(root, 'rspack.config.ts'), 'export default {};\n'),
      'vite without a config file, pnpm': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"vite":"7.1.0","vue":"3.5.0","typescript":"5.9.3"}}');
        fs.writeFileSync(path.join(root, 'pnpm-lock.yaml'), '');
      },
      'next 15.2 with --turbo, yarn': (root) => {
        fs.writeFileSync(
          path.join(root, 'package.json'),
          '{"scripts":{"dev":"next dev --turbo"},"dependencies":{"next":"^15.2.4","react":"19.0.0"}}',
        );
        fs.writeFileSync(path.join(root, 'next.config.mjs'), 'export default {};\n');
        fs.writeFileSync(path.join(root, 'yarn.lock'), '');
      },
      'next 15.3 with --turbopack and a turbopack key': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"scripts":{"dev":"next dev --turbopack"},"dependencies":{"next":"15.3.1"}}');
        fs.writeFileSync(path.join(root, 'next.config.ts'), 'export default { turbopack: { root: "." } };\n');
      },
      'next without a config file': (root) => fs.writeFileSync(path.join(root, 'package.json'), '{"dependencies":{"next":"14.0.0"}}'),
      'esbuild, bun': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"esbuild":"0.25.0","preact":"10.0.0"}}');
        fs.writeFileSync(path.join(root, 'bun.lock'), '');
      },
      'unknown bundler': (root) => fs.writeFileSync(path.join(root, 'package.json'), '{"dependencies":{"lit":"3.0.0"}}'),
      'vite already configured': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"vite":"7.1.0","code-inspector-plugin":"2.0.9"}}');
        fs.writeFileSync(
          path.join(root, 'vite.config.mjs'),
          "import { codeInspectorPlugin } from 'code-inspector-plugin';\nexport default { plugins: [codeInspectorPlugin({ bundler: 'vite' })] };\n",
        );
      },
      'vite config function with a body': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"vite":"7.1.0"}}');
        fs.writeFileSync(
          path.join(root, 'vite.config.ts'),
          "import { defineConfig } from 'vite';\nexport default defineConfig(({ mode }) => {\n  return { plugins: [] };\n});\n",
        );
      },
      'webpack CommonJS with one plugin per line, CRLF': (root) => {
        fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"webpack":"5.0.0"}}');
        fs.writeFileSync(
          path.join(root, 'webpack.config.js'),
          '"use strict"\r\nconst A = require("a"); // plugins: [x]\r\nmodule.exports = {\r\n  resolve: { plugins: [new B()] },\r\n  plugins: [\r\n    new A(),\r\n  ],\r\n};\r\n',
        );
      },
    };
    for (const [name, setup] of Object.entries(shapes)) {
      for (const args of [
        ['inspector', 'setup'],
        ['inspector', 'setup', '--json'],
      ]) {
        const r = same(run2(args, { state: null, setup }), { stderr: true });
        assert.equal(r.code, 0, name);
      }
    }
  });

  test('inspector setup --write: no gate and no stack file is asked for', () => {
    const vite = path.join(FIX, 'vite');
    for (const state of [null, MINIMAL_STATE]) {
      const r = same(run2(['inspector', 'setup', '--write'], { project: vite, state }), { stderr: true });
      assert.equal(r.code, 0);
      assert.match(r.stdout, /^Wrote vite\.config\.ts, package\.json \(code-inspector-plugin@2\.0\.9, dev-only\)\. Now run: npm install/);
      assert.deepEqual(Object.keys(r.files), ['project/package.json', 'project/vite.config.ts', 'project/vite.config.ts.dfw-backup']);
    }
    const usage = same(run2(['inspector', 'remove'], { project: vite, state: null }), { stderr: true });
    assert.equal(usage.stderr, 'Usage: dfw inspector setup [--write] [--json]\n');
  });

  test('inspector setup --write: config, backup and package.json are written the same, for every shape', () => {
    const written = {};
    for (const shape of SHAPES) {
      for (const json of [[], ['--json']]) {
        const r = same(run2(['inspector', 'setup', '--write', ...json], { project: path.join(FIX, shape), state: null }), { stderr: true });
        written[shape] = Object.keys(r.files);
        assert.equal(r.code, shape === 'nuxt' ? 1 : 0, shape);
      }
    }
    assert.deepEqual(written.vite, ['project/package.json', 'project/vite.config.ts', 'project/vite.config.ts.dfw-backup']);
    assert.deepEqual(written['next16'], ['project/next.config.ts', 'project/next.config.ts.dfw-backup', 'project/package.json']);
    assert.deepEqual(written.nuxt, [], 'a config dfw does not edit: nothing is written');
  });

  test('inspector setup --write: second run, tab indentation, an existing backup', () => {
    const again = (root) => {
      fs.writeFileSync(
        path.join(root, 'package.json'),
        '{\n\t"name": "x",\n\t"version": "1.0.0",\n\t"devDependencies": {\n\t\t"vite": "7.1.0",\n\t\t"code-inspector-plugin": "1.0.0"\n\t},\n\t"count": 1e21\n}',
      );
      fs.writeFileSync(path.join(root, 'vite.config.ts.dfw-backup'), 'the first original\n');
    };
    const r = same(run2(['inspector', 'setup', '--write'], { project: path.join(FIX, 'vite'), state: null, setup: again }), {
      stderr: true,
    });
    assert.deepEqual(Object.keys(r.files), ['project/package.json', 'project/vite.config.ts']);
    assert.match(r.files['project/package.json'], /^\{\n\t"name": "x",/);
    const done = (root) => {
      fs.writeFileSync(path.join(root, 'package.json'), '{"devDependencies":{"vite":"7.1.0","code-inspector-plugin":"2.0.9"}}');
      fs.writeFileSync(
        path.join(root, 'vite.config.ts'),
        "import { codeInspectorPlugin } from 'code-inspector-plugin';\nexport default { plugins: [codeInspectorPlugin({ bundler: 'vite' })] };\n",
      );
    };
    const second = same(run2(['inspector', 'setup', '--write'], { project: path.join(FIX, 'vite'), state: null, setup: done }), {
      stderr: true,
    });
    assert.equal(second.stdout, 'code-inspector-plugin@2.0.9 is already set up.\n');
    assert.deepEqual(second.files, {});
  });

  test('parseInspPath (through __debug insp-path)', () => {
    const cases = [
      ['src/components/Foo.tsx:42:7:div'],
      ['src/App.vue:3:5:el-button'],
      ['src/App.tsx:3:5'],
      ['src/App.tsx:3:Header'],
      ['./src/a.jsx:1:1:p'],
      ['C:\\work\\shop\\src\\components\\Foo.tsx:42:7:div'],
      ['C:\\work\\shop\\src\\components\\Foo.tsx:42:7:div', 'C:\\work\\shop'],
      ['C:/work/shop/src/Foo.tsx:9:1:span', 'C:\\work\\shop'],
      ['c:/Work/shop/src/Foo.tsx:9:1:span', 'C:/work/SHOP/'],
      ['D:/work/shop/src/Foo.tsx:9:1:span', 'C:\\work\\shop'],
      ['/home/me/shop/src/Foo.tsx:42:7:div', '/home/me/shop'],
      ['/home/me/shop/src/Foo.tsx:42:7:div', '/home/me/shop/'],
      ['/home/me/shop/../other/x.tsx:1:2:a', '/home/me/shop'],
      ['/elsewhere/lib/x.tsx:1:2:a', '/home/me/shop'],
      ['/home/me/shop:1:2:a', '/home/me/shop'],
      ['/home/me/shop/..x/y.ts:1', '/home/me/shop'],
      ['  src/a.ts:12:3:a  '],
      ['src/a.ts:007:08:b'],
      ['a:b:c:1:2:3:x'],
      ['src/a.ts:1:2:3'],
      ['src/Foo.tsx'],
      ['div'],
      [':1:2'],
      ['   '],
      ['x:99999999999999999999999:1:p'],
    ];
    for (const [value, root] of cases) {
      const r = spawnSync(nativeBinary(), ['__debug', 'insp-path', value, ...(root ? [root] : [])], { encoding: 'utf8' });
      assert.equal(r.status, 0, r.stderr);
      assert.equal(r.stdout, expected(r.stdout), `${value} (root ${root})`);
    }
  });
});

/* ---------------------------------------------------------------- fake host CLIs (tests/support/fake-hosts.mjs) */

/** The fake `claude` changes its lists of plugins and marketplaces with this. */
const FAKE_CHANGES = fileURLToPath(new URL('../support/fake-hosts.mjs', import.meta.url));

/** Options for run2: the fake CLIs first on a PATH without anything else of the user's. */
function withFakes({ env = {}, setup, ...rest } = {}) {
  refuseRealHosts(['/usr/bin', '/bin']);
  return {
    state: null,
    ...rest,
    setup(root, tmp) {
      writeFakes(path.join(tmp, 'fakebin'));
      setup?.(root, tmp);
    },
    env: (tmp) => ({
      PATH: `${path.join(tmp, 'fakebin')}:/usr/bin:/bin`,
      DFW_BROWSER: path.join(tmp, 'fakebin', FAKE_BROWSER),
      CHROME_PATH: '',
      FAKE_LOG: path.join(tmp, 'calls.log'),
      FAKE_LIST: '[]',
      FAKE_NODE: process.execPath,
      FAKE_CHANGES,
      ...(typeof env === 'function' ? env(tmp) : env),
    }),
    // What the binary says about itself (the recorded Node CLI said "on Node <version>").
    normalize: (t) => t.replace(/· dfw binary/, '· dfw <runtime>').replace(/^(\s*ok {3}dfw runtime) - .*$/m, '$1 - <runtime>'),
    after: ({ tmp, normalize }) => ({
      calls: fs.existsSync(path.join(tmp, 'calls.log')) ? normalize(fs.readFileSync(path.join(tmp, 'calls.log'), 'utf8')) : '',
    }),
  };
}

const INSTALL = ['install', '--no-runtime', '--no-binary'];
/** Copilot's settings after `copilot plugin install dfw@dfw-marketplace`. */
const COPILOT_ON = '{"enabledPlugins":{"dfw@dfw-marketplace":true}}';

describe('tools: install, uninstall, doctor (fake host CLIs)', { skip: skipReason() || posix }, () => {
  test('install: both hosts, the default source', () => {
    const r = same(run2(INSTALL, withFakes()));
    assert.equal(r.code, 0, r.stderr);
    const calls = r.extra.calls.trim().split('\n');
    assert.deepEqual(calls.slice(0, 6), [
      'claude --version',
      'copilot --version',
      'claude plugin marketplace list --json',
      'claude plugin marketplace add tantm97/ai-frontend-design-workflow --scope user',
      'claude plugin install dfw@dfw-marketplace --scope user',
      // An installed dfw stays at its version on `plugin install`: the update moves it.
      'claude plugin update dfw@dfw-marketplace --scope user',
    ]);
    assert.ok(calls.includes('copilot plugin install dfw@dfw-marketplace'));
    assert.ok(!calls.some((c) => c.startsWith('copilot plugin marketplace remove')), 'the default source is not removed first');
    assert.deepEqual(calls.slice(-2), ['claude --version', 'copilot --version'], 'doctor ran last');
    assert.match(r.stdout, /Hosts: Claude Code, GitHub Copilot · dfw <runtime>/);
    assert.match(r.stdout, /\n {2}ok {3}dfw runtime - <runtime>\n/);
    // eslint-disable-next-line no-control-regex -- the installer colours its output (ESC [0m)
    assert.match(r.stdout, /Done\.\x1b\[0m Restart Claude Code .* Restart GitHub Copilot /);
    // Copilot does not put the plugin's bin/ on PATH: the launcher is linked into ~/.local/bin.
    assert.equal(r.files['home/.local/bin/dfw'], '-> <tmp>/home/.copilot/installed-plugins/dfw-marketplace/dfw/bin/dfw');
  });

  test('install: marketplace already registered (update), from another source (re-add), old CLI without --json', () => {
    const repo = '[{"name":"dfw-marketplace","source":"github","repo":"tantm97/ai-frontend-design-workflow"}]';
    const update = same(run2([...INSTALL, '--host', 'claude'], withFakes({ env: { FAKE_LIST: repo } })));
    assert.match(update.extra.calls, /claude plugin marketplace update dfw-marketplace\n/);
    assert.match(
      update.extra.calls,
      /claude plugin install dfw@dfw-marketplace --scope user\nclaude plugin update dfw@dfw-marketplace --scope user\n/,
    );
    assert.doesNotMatch(update.extra.calls, /marketplace add|copilot plugin/);

    const readd = same(
      run2(
        [...INSTALL, '--host', 'all', '--source', './my clone', '--scope', 'project', '--quiet'],
        withFakes({ env: { FAKE_LIST: repo } }),
      ),
    );
    assert.match(
      readd.extra.calls,
      /claude plugin marketplace remove dfw-marketplace\nclaude plugin marketplace add \.\/my clone --scope project\n/,
    );
    assert.match(readd.extra.calls, /copilot plugin marketplace remove dfw-marketplace\ncopilot plugin marketplace add \.\/my clone\n/);
    assert.doesNotMatch(readd.stdout, /\$ claude/, '--quiet hides the commands');

    const old = same(
      run2(
        [...INSTALL, '--host', 'claude'],
        withFakes({ env: { FAKE_NO_JSON: '1', FAKE_LIST: 'Configured marketplaces:\n  dfw-marketplace\n' } }),
      ),
    );
    assert.match(old.extra.calls, /list --json\nclaude plugin marketplace list\nclaude plugin marketplace update dfw-marketplace\n/);
  });

  test('install: a host that is not installed, a failing skill, a failing dfw plugin', () => {
    const auto = same(run2(INSTALL, withFakes({ env: { FAKE_MISSING: 'copilot' } })));
    assert.equal(auto.code, 0);
    assert.match(auto.stdout, /Hosts: Claude Code · dfw <runtime>/);
    assert.match(auto.stdout, /host GitHub Copilot - "copilot" not found \(skip, or install it and run "dfw install --host copilot"\)/);

    for (const args of [
      [...INSTALL, '--host', 'copilot'],
      [...INSTALL, '--host', 'all'],
      [...INSTALL, '--host', 'cursor'],
      [...INSTALL, '--host', 'nope'],
      ['uninstall', '--host', 'copilot'],
    ]) {
      const r = run2(args, withFakes({ env: { FAKE_MISSING: 'copilot' } }));
      same(r, { stderr: firstLine });
      assert.equal(r.native.code, 1);
    }
    const none = run2(
      INSTALL,
      withFakes({
        env: { FAKE_MISSING: 'copilot', FAKE_LIST: '[]' },
        setup: (root, tmp) =>
          fs.writeFileSync(path.join(tmp, 'fakebin', 'claude'), '#!/bin/sh\necho "claude $*" >> "$FAKE_LOG"\nexit 1\n', { mode: 0o755 }),
      }),
    );
    same(none, { stderr: firstLine });
    assert.equal(
      firstLine(none.native.stderr),
      'No supported AI coding tool found on PATH (claude, copilot). Install Claude Code or GitHub Copilot CLI first, or pass --host.',
    );

    // A skill that does not install is skipped; dfw itself failing stops the install.
    const skill = same(run2(INSTALL, withFakes({ env: { FAKE_FAIL: 'install impeccable@' } })));
    assert.equal(skill.code, 0);
    assert.match(skill.extra.calls, /copilot plugin install impeccable@dfw-marketplace\ncopilot plugin update impeccable\n/);
    const dfw = run2([...INSTALL, '--host', 'claude'], withFakes({ env: { FAKE_FAIL: 'install dfw@' } }));
    same(dfw, { stderr: firstTwoLines });
    assert.equal(dfw.native.code, 1);
    assert.equal(
      dfw.native.stderr.split('\n').slice(0, 2).join('\n'),
      'Error: claude plugin install dfw@dfw-marketplace --scope user failed:\nboom: plugin install dfw@dfw-marketplace --scope user',
    );
  });

  test('install: ~/.local/bin/dfw is left alone when it is a file or links to another working dfw', () => {
    const link = (make) =>
      same(
        run2(
          [...INSTALL, '--host', 'copilot', '--quiet'],
          withFakes({
            setup: (root, tmp) => {
              fs.mkdirSync(path.join(tmp, 'home', '.local', 'bin'), { recursive: true });
              make(path.join(tmp, 'home', '.local', 'bin', 'dfw'), tmp);
            },
          }),
        ),
      ).files['home/.local/bin/dfw'];
    assert.equal(
      link((file) => fs.writeFileSync(file, 'a real file')),
      undefined,
    );
    assert.equal(
      link((file, tmp) => {
        fs.writeFileSync(path.join(tmp, 'other-dfw'), '');
        fs.symlinkSync(path.join(tmp, 'other-dfw'), file);
      }),
      undefined,
    );
    // A Node bug the binary keeps for now: fs.rmSync(force) does not remove a link whose target is gone, so it is not replaced either.
    assert.equal(
      link((file, tmp) => fs.symlinkSync(path.join(tmp, 'gone'), file)),
      undefined,
    );
    // A link to the launcher itself is written again (same target: no change to see).
    assert.equal(
      link((file, tmp) => {
        const launcher = path.join(tmp, 'home', '.copilot', 'installed-plugins', 'dfw-marketplace', 'dfw', 'bin', 'dfw');
        fs.mkdirSync(path.dirname(launcher), { recursive: true });
        fs.writeFileSync(launcher, '');
        fs.writeFileSync(path.join(tmp, 'home', '.copilot', 'settings.json'), COPILOT_ON);
        fs.symlinkSync(launcher, file);
      }),
      undefined,
    );
  });

  test('install: a Copilot dfw of the two-folder layout is uninstalled, then installed, and the user is told', () => {
    const dfwDir = (tmp) => path.join(tmp, 'home', '.copilot', 'installed-plugins', 'dfw-marketplace', 'dfw');
    const layout = (entries) => (root, tmp) => {
      for (const e of entries) {
        const f = path.join(dfwDir(tmp), e);
        fs.mkdirSync(path.dirname(f), { recursive: true });
        if (e.endsWith('/')) fs.mkdirSync(f, { recursive: true });
        else fs.writeFileSync(f, '{}');
      }
      fs.writeFileSync(path.join(tmp, 'home', '.copilot', 'settings.json'), COPILOT_ON);
    };
    const copilot = [...INSTALL, '--host', 'copilot'];
    // The installed folder still has the root hooks.json and agents/ of plugins/dfw-copilot.
    const old = same(run2(copilot, withFakes({ setup: layout(['plugin.json', 'hooks.json', 'agents/', 'skills/dfw/', 'bin/dfw']) })));
    assert.equal(old.code, 0, old.stderr);
    assert.match(
      old.extra.calls,
      /^copilot --version\ncopilot plugin list --json\ncopilot plugin uninstall dfw\ncopilot plugin marketplace add tantm97\/ai-frontend-design-workflow\n/,
    );
    assert.match(old.extra.calls, /\ncopilot plugin install dfw@dfw-marketplace\n/);
    assert.match(
      old.stdout,
      /\nReplaced the old dfw for GitHub Copilot \(<tmp>\/home\/\.copilot\/installed-plugins\/dfw-marketplace\/dfw\): two-folder layout\.\n/,
    );
    // The doctor at the end still sees the fake (unchanged) folder and names the fix.
    assert.match(
      old.stdout,
      /WARN host GitHub Copilot - 9\.9\.9 \(fake copilot\); dfw plugin installed with the old two-folder layout \(run dfw install --host copilot to replace it\)/,
    );

    // Installed from a dfw-copilot folder of a local clone: found in the plugin listing.
    const listed = JSON.stringify([
      { name: 'dfw', path: '/clone/plugins/dfw-copilot' },
      { name: 'impeccable', path: '/x/_direct/y' },
    ]);
    const byPath = same(run2(copilot, withFakes({ env: { FAKE_PLUGINS: listed }, setup: layout(['plugin.json', 'hosts/', 'bin/dfw']) })));
    assert.match(byPath.extra.calls, /copilot plugin list --json\ncopilot plugin uninstall dfw\n/);
    assert.match(byPath.stdout, /\nReplaced the old dfw for GitHub Copilot \(\/clone\/plugins\/dfw-copilot\): two-folder layout\.\n/);
    assert.match(
      byPath.stdout,
      /ok {3}host GitHub Copilot - 9\.9\.9 \(fake copilot\); dfw plugin installed; its hooks run in a session in <root>\n/,
    );

    // Already on the one folder: installed as before, nothing replaced.
    const current = JSON.stringify([{ name: 'dfw', path: '<home>/.copilot/installed-plugins/dfw-marketplace/dfw' }]);
    const fine = same(run2(copilot, withFakes({ env: { FAKE_PLUGINS: current }, setup: layout(['plugin.json', 'hosts/', 'bin/dfw']) })));
    assert.doesNotMatch(fine.extra.calls, /uninstall/);
    assert.doesNotMatch(fine.stdout, /Replaced/);

    // The uninstall fails: the run stops with the host's message, nothing is installed.
    const failed = run2(copilot, withFakes({ env: { FAKE_FAIL: 'uninstall dfw' }, setup: layout(['hooks.json']) }));
    same(failed, { stderr: firstTwoLines });
    assert.equal(failed.native.code, 1);
    assert.equal(
      failed.native.stderr.split('\n').slice(0, 2).join('\n'),
      'Error: copilot plugin uninstall dfw failed:\nboom: plugin uninstall dfw',
    );
    assert.doesNotMatch(failed.native.stdout, /Replaced|plugin install/);
  });

  test('uninstall: every plugin and the marketplace, per host', () => {
    const r = same(run2(['uninstall'], withFakes()));
    assert.equal(r.code, 0);
    assert.match(r.extra.calls, /claude plugin uninstall dfw@dfw-marketplace --scope user\n/);
    assert.match(r.extra.calls, /copilot plugin uninstall dfw\n/);
    assert.match(r.extra.calls, /copilot plugin marketplace remove dfw-marketplace\n$/);
    // eslint-disable-next-line no-control-regex -- the installer colours its output (ESC [0m)
    assert.match(r.stdout, /GitHub Copilot: removed dfw and its skills\.\x1b\[0m\nProject files \(\.dfw\/, design\/\) are untouched\.\n$/);
    same(run2(['uninstall', '--host', 'claude', '--scope', 'local', '--quiet'], withFakes({ env: { FAKE_FAIL: 'uninstall' } })));
  });

  test('doctor: a bare machine, and one with plugins, a changed approved design and MCP configs', () => {
    const bare = same(run2(['doctor'], withFakes()), { stderr: true });
    assert.equal(bare.code, 0);
    assert.match(bare.stdout, /^ok {3}dfw runtime - <runtime>\n/);
    assert.match(bare.stdout, /\nok {3}project workflow - not initialized here\n/);
    assert.match(bare.stdout, /\nWARN host Claude Code - 9\.9\.9 \(fake claude\); dfw plugin missing \(dfw install --host claude\)\n/);
    assert.match(bare.stdout, /\nok {3}global config dir - <tmp>\/home\/dfw-home\n$/);

    const state = { ...MINIMAL_STATE, phase: 'done' };
    const full = same(
      run2(
        ['doctor'],
        withFakes({
          state,
          setup: (root, tmp) => {
            const home = path.join(tmp, 'home');
            const write = (file, text) => (fs.mkdirSync(path.dirname(file), { recursive: true }), fs.writeFileSync(file, text));
            write(
              path.join(home, '.claude', 'plugins', 'installed_plugins.json'),
              JSON.stringify({
                plugins: {
                  'dfw@dfw-marketplace': [{ scope: 'user', installPath: path.join(home, 'dfw-plugin') }],
                  'impeccable@elsewhere': [{}],
                  'hallmark@dfw-marketplace': [{}],
                  'taste@other': [{}],
                  'unrelated@x': [{}],
                },
              }),
            );
            write(path.join(home, 'dfw-plugin', '.claude-plugin', 'plugin.json'), '{"name":"dfw","dependencies":["hallmark"]}');
            write(
              path.join(home, '.claude', 'settings.json'),
              '{"enabledPlugins":{"dfw@dfw-marketplace":true,"hallmark@dfw-marketplace":true}}',
            );
            write(path.join(tmp, CLAUDE_ROWS), '[{"id":"dfw@dfw-marketplace","scope":"user","enabled":true}]');
            write(path.join(home, '.copilot', 'installed-plugins', 'dfw-marketplace', 'dfw', 'bin', 'dfw'), '');
            write(path.join(home, '.copilot', 'settings.json'), COPILOT_ON);
            write(path.join(home, '.codex', 'config.toml'), 'model = "x"\r\n\r\n[mcp_servers.dfw]\r\ncommand = "dfw"\r\n');
            write(path.join(home, '.cursor', 'mcp.json'), '{"mcpServers":{"dfw":{"command":"dfw"}}}');
            write(path.join(home, '.config', 'opencode', 'opencode.json'), '{"mcp":{}}');
            const design = (rel) => path.join(root, 'design', rel);
            write(design('changed.html'), 'before');
            write(design('gone.html'), 'gone');
            lockDesign(root, 'v1');
            write(design('changed.html'), 'now');
            fs.rmSync(design('gone.html'));
            write(design('added.css'), 'x');
          },
        }),
      ),
      { stderr: true },
    );
    assert.match(
      full.stdout,
      /\nWARN no duplicate upstream installs - also installed outside dfw-marketplace: impeccable@elsewhere, taste@other \(skills would load twice; consider disabling them\)\n/,
    );
    assert.match(full.stdout, /\nok {3}project workflow - design\/done\nWARN approved design matches its lock - .*\n/);
    assert.match(
      full.stdout,
      /\nok {3}host Claude Code - 9\.9\.9 \(fake claude\); dfw plugin installed; its hooks run in a session in <root>\nok {3}host GitHub Copilot - 9\.9\.9 \(fake copilot\); dfw plugin installed; its hooks run in a session in <root>\n/,
    );
    assert.match(
      full.stdout,
      /\nok {3}host OpenCode - plugin planned; use "dfw mcp install opencode"\nok {3}host OpenAI Codex - plugin planned; dfw MCP server configured\nok {3}host Cursor - plugin planned; dfw MCP server configured\n/,
    );

    // Without a lock doctor says so and goes on.
    const unlocked = (root) => {
      fs.mkdirSync(path.join(root, 'design'));
      lockDesign(root, 'v1');
      fs.rmSync(path.join(root, 'design/approval.lock.json'));
    };
    const noLock = same(run2(['doctor'], withFakes({ state, setup: unlocked })));
    assert.equal(noLock.code, 0);
    assert.match(noLock.stdout, /\nWARN approved design matches its lock - no lock: design\/approval\.lock\.json does not exist\n/);
  });

  /* Another marketplace may carry dfw under its own name (assertions only; the recordings above hold the default). */

  const SKILLS = ['frontend-design', 'ux-research', 'ui-ux-pro-max', 'impeccable', 'emil-design-eng', 'hallmark', 'taste-reference'];
  const write = (file, text) => (fs.mkdirSync(path.dirname(file), { recursive: true }), fs.writeFileSync(file, text));
  /** The files of a plugin; `ours` have the marks of dfw's own build. */
  const pluginFiles = (dir, name, manifest, ours) => {
    write(path.join(dir, manifest), JSON.stringify({ name, ...(name === 'dfw' && ours && { dependencies: SKILLS }) }));
    if (name === 'dfw') {
      if (ours) write(path.join(dir, 'dfw.json'), JSON.stringify({ dependencies: SKILLS }));
      write(path.join(dir, 'bin', 'dfw'), '');
    } else if (ours) {
      write(path.join(dir, 'UPSTREAM.json'), '{}');
      write(path.join(dir, 'MODIFICATIONS.md'), 'adapted by overlays in the dfw-marketplace repository.');
    }
  };
  /**
   * dfw and its skills installed and enabled in Claude Code from `markets`, as Claude Code records
   * it. `skip` are not installed, `foreign` are another author's; `settings` are added to the user's
   * enabledPlugins, `project` is the project's settings file; `entry` changes how dfw is recorded.
   * `rows` is what `claude plugin list --json` prints; without it, what Claude Code 2.1.358 prints
   * for these files.
   */
  const claudeHas =
    (markets, { skip = [], foreign = [], settings = {}, project, entry = () => ({}), rows } = {}) =>
    (root, tmp) => {
      const claude = path.join(tmp, 'home', '.claude');
      const file = path.join(claude, 'plugins', 'installed_plugins.json');
      const plugins = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')).plugins : {};
      const user = path.join(claude, 'settings.json');
      const enabledPlugins = fs.existsSync(user) ? JSON.parse(fs.readFileSync(user, 'utf8')).enabledPlugins : {};
      for (const market of markets)
        for (const name of ['dfw', ...SKILLS].filter((n) => !skip.includes(n))) {
          const installPath = path.join(claude, 'plugins', 'cache', market, name, '1.0.0');
          pluginFiles(installPath, name, '.claude-plugin/plugin.json', !foreign.includes(name));
          plugins[`${name}@${market}`] = [{ scope: 'user', installPath, version: '1.0.0', ...entry(name, tmp, root) }];
          enabledPlugins[`${name}@${market}`] = true;
        }
      write(file, JSON.stringify({ version: 2, plugins }));
      write(user, JSON.stringify({ enabledPlugins: { ...enabledPlugins, ...settings } }));
      if (project) write(path.join(root, '.claude', 'settings.json'), JSON.stringify(project));
      const on = { ...enabledPlugins, ...settings, ...project?.enabledPlugins };
      const list = Object.entries(plugins).map(([id, [install]]) => {
        const enabled = on[id] === true && (!install.projectPath || install.projectPath === root);
        const missing = SKILLS.map((name) => `${name}@${id.split('@')[1]}`).filter((d) => !plugins[d] || !on[d]);
        const errors = missing.map((d) => `Dependency "${d}" is ${plugins[d] ? 'disabled' : 'not installed'}`);
        return { id, scope: install.scope, enabled, ...(id.startsWith('dfw@') && enabled && errors.length && { errors }) };
      });
      write(path.join(tmp, CLAUDE_ROWS), rows ?? JSON.stringify(list));
    };
  /** The same in Copilot; `on` is what its settings say, `null` when they do not name the plugins. */
  const copilotHas =
    (market, { on = true, foreign = [] } = {}) =>
    (root, tmp) => {
      const home = path.join(tmp, 'home', '.copilot');
      const file = path.join(home, 'settings.json');
      const enabledPlugins = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')).enabledPlugins : {};
      for (const name of ['dfw', ...SKILLS]) {
        pluginFiles(path.join(home, 'installed-plugins', market, name), name, 'plugin.json', !foreign.includes(name));
        if (on !== null) enabledPlugins[`${name}@${market}`] = on;
      }
      write(file, JSON.stringify({ enabledPlugins }));
    };
  const both =
    (...setups) =>
    (root, tmp) =>
      setups.forEach((s) => s(root, tmp));
  const other = (args, opts) => run2(args, withFakes(opts)).native;
  const LIST = (name, repo = 'acme/plugins') => JSON.stringify([{ name, source: 'github', repo }]);
  const row = (r, host = 'Claude Code') => r.stdout.split('\n').find((l) => l.includes(`host ${host} - `));

  plain('another marketplace: doctor finds dfw and its skills, and names no duplicate', () => {
    // The dfw that runs is the installed one, not this repository, whose own plugins/ would be found.
    const env = (tmp) => ({ DFW_PLUGIN_ROOT: path.join(tmp, 'home/.claude/plugins/cache/acme/dfw/1.0.0') });
    const r = other(['doctor'], { env, setup: both(claudeHas(['acme']), copilotHas('acme')) });
    assert.equal(
      row(r),
      'ok   host Claude Code - 9.9.9 (fake claude); dfw plugin installed (from acme); its hooks run in a session in <root>',
    );
    assert.equal(
      row(r, 'GitHub Copilot'),
      'ok   host GitHub Copilot - 9.9.9 (fake copilot); dfw plugin installed (from acme); its hooks run in a session in <root>',
    );
    for (const name of SKILLS)
      assert.ok(r.stdout.includes(`\nok   plugin ${name} - <tmp>/home/.claude/plugins/cache/acme/${name}/1.0.0\n`), name);
    assert.match(r.stdout, /\nok {3}no duplicate upstream installs\s*\n/);
    const missing = other(['doctor'], { env, setup: claudeHas(['acme'], { skip: ['hallmark'] }) });
    assert.match(missing.stdout, /\nWARN plugin hallmark - not found \(install from acme\)\n/);
  });

  plain('doctor: a broken list of plugins is one problem, and the rest is checked', () => {
    const file = '.claude/plugins/installed_plugins.json';
    const broken = (_root, tmp) => write(path.join(tmp, 'home', file), '{ broken');
    const r = other(['doctor'], { setup: broken });
    assert.equal(r.code, 0, r.stderr);
    assert.match(
      row(r),
      /^WARN host Claude Code - 9\.9\.9 \(fake claude\); dfw plugin not known: Invalid JSON in .*installed_plugins\.json: /,
    );
    assert.equal(r.stdout.split('Invalid JSON').length, 2, r.stdout);
    assert.match(r.stdout, /\nok {3}duplicate install check - skipped \(installed_plugins\.json cannot be read\)\n/);
    assert.match(r.stdout, /\nok {3}global config dir - /);
  });

  plain('another marketplace: install and uninstall stay with the one dfw came from', () => {
    const env = { FAKE_LIST: LIST('acme') };
    const setup = both(claudeHas(['acme']), copilotHas('acme'));
    const calls = other(INSTALL, { env, setup }).extra.calls;
    assert.match(
      calls,
      /claude plugin marketplace update acme\nclaude plugin install dfw@acme --scope user\nclaude plugin update dfw@acme --scope user\n/,
    );
    assert.match(calls, /copilot plugin marketplace update acme\ncopilot plugin list --json\ncopilot plugin install dfw@acme\n/);
    assert.doesNotMatch(calls, /dfw-marketplace|marketplace (add|remove)/);
    const gone = other(['uninstall'], { env, setup }).extra.calls;
    assert.match(gone, /claude plugin uninstall dfw@acme --scope user\n/);
    assert.match(gone, /copilot plugin uninstall dfw@acme\n/);
    assert.doesNotMatch(gone, /dfw-marketplace|marketplace remove/);
    // Named otherwise than what Copilot has: the bare name would take the plugin from acme.
    const named = other(['uninstall', '--host', 'copilot', '--marketplace', 'dfw-marketplace'], { env, setup }).extra.calls;
    assert.match(named, /copilot plugin uninstall dfw@dfw-marketplace\n/);
  });

  plain('install --marketplace: registered, not registered, from another source, a bad name', () => {
    const named = [...INSTALL, '--marketplace', 'acme'];
    const ok = other(named, { env: { FAKE_LIST: LIST('acme') } });
    assert.equal(ok.code, 0, ok.stderr);
    assert.match(ok.extra.calls, /claude plugin marketplace update acme\nclaude plugin install dfw@acme /);
    const none = other(named);
    assert.equal(none.code, 1);
    assert.match(none.stderr, /has no marketplace "acme".*--source <owner\/repo or folder>/s);
    assert.doesNotMatch(none.extra.calls, /install dfw|marketplace (add|remove)/);
    const added = other([...named, '--source', 'acme/plugins']);
    assert.equal(added.code, 0, added.stderr);
    assert.match(added.extra.calls, /claude plugin marketplace add acme\/plugins --scope user\nclaude plugin install dfw@acme /);
    assert.match(added.extra.calls, /copilot plugin marketplace add acme\/plugins\n/);
    const moved = other([...named, '--source', 'someone/else'], { env: { FAKE_LIST: LIST('acme') } });
    assert.equal(moved.code, 1);
    assert.match(moved.stderr, /"acme" .*another source/);
    // Removing a marketplace uninstalls every plugin of it: never the advice.
    assert.doesNotMatch(moved.stderr, /marketplace remove/);
    assert.doesNotMatch(moved.extra.calls, /marketplace (add|remove|update)|install dfw/);
    for (const bad of ['../x', '-x', 'a@b', 'a b', '_direct']) {
      const r = other([...INSTALL, `--marketplace=${bad}`]);
      assert.equal(r.code, 1, bad);
      assert.match(r.stderr, /is not a marketplace name/);
      assert.equal(r.extra.calls, '', bad);
    }
  });

  plain('install --source <folder>: the name comes from the marketplace file in it', () => {
    const setup = (root) => {
      for (const f of ['.claude-plugin', '.github/plugin'])
        write(path.join(root, 'market', f, 'marketplace.json'), '{"name":"acme","plugins":[]}');
    };
    const r = other([...INSTALL, '--source', './market'], { setup });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.extra.calls, /claude plugin marketplace add \.\/market --scope user\nclaude plugin install dfw@acme /);
    assert.match(r.extra.calls, /copilot plugin marketplace add \.\/market\n.*copilot plugin install dfw@acme\n/s);
    const wrong = other([...INSTALL, '--source', './market', '--marketplace', 'other'], { setup });
    assert.equal(wrong.code, 1);
    assert.match(wrong.stderr, /is called "acme", not "other"/);
  });

  plain('doctor: dfw does not load when a plugin it depends on is missing or turned off', () => {
    const NOT = (market) =>
      `dfw plugin installed${market === 'acme' ? ' (from acme)' : ''}, but none of its hooks and gates run in a session in <root>: `;
    const UNSURE = (market) => NOT(market).replace('none of its hooks and gates run', 'dfw cannot tell whether its hooks and gates run');
    for (const market of ['dfw-marketplace', 'acme']) {
      const doctor = (opts) => row(other(['doctor'], { setup: claudeHas([market], opts) }));
      assert.ok(doctor({}).startsWith('ok   '), market);
      assert.equal(
        doctor({ skip: ['hallmark'] }),
        `WARN host Claude Code - 9.9.9 (fake claude); ${UNSURE(market)}Claude Code reports: Dependency "hallmark@${market}" is not installed`,
      );
      assert.equal(
        doctor({ project: { enabledPlugins: { [`hallmark@${market}`]: false } } }),
        `WARN host Claude Code - 9.9.9 (fake claude); ${UNSURE(market)}Claude Code reports: Dependency "hallmark@${market}" is disabled`,
      );
      // The project's settings win over the user's.
      const off = { [`hallmark@${market}`]: false };
      assert.ok(doctor({ settings: off, project: { enabledPlugins: { [`hallmark@${market}`]: true } } }).startsWith('ok   '));
      const state = (why) => `WARN host Claude Code - 9.9.9 (fake claude); ${NOT(market)}${why}`;
      const dfwOff = { [`dfw@${market}`]: false };
      assert.equal(
        doctor({ project: { enabledPlugins: dfwOff } }),
        state(`dfw@${market} is turned off in <root>/.claude/settings.json (set it to true there)`),
      );
      assert.equal(
        doctor({ settings: dfwOff }),
        state(`dfw@${market} is turned off in <tmp>/home/.claude/settings.json (set it to true there)`),
      );
      assert.equal(
        doctor({ project: { disableAllHooks: true } }),
        state('"disableAllHooks" is true in <root>/.claude/settings.json (set it to false there)'),
      );
      const elsewhere = (name, tmp) => (name === 'dfw' ? { scope: 'project', projectPath: path.join(tmp, 'other') } : {});
      assert.equal(doctor({ entry: elsewhere }), state('it is installed for another project only (dfw install --host claude)'));
    }
  });

  plain('doctor: a dfw whose folder is gone, settings that are not JSON, Copilot with dfw turned off', () => {
    const gone = (name, tmp) => (name === 'dfw' ? { installPath: path.join(tmp, 'home', 'gone') } : {});
    assert.match(
      row(other(['doctor'], { setup: claudeHas(['dfw-marketplace'], { entry: gone }) })),
      /^WARN .* its folder <tmp>\/home\/gone is gone/,
    );
    const broken = both(claudeHas(['dfw-marketplace']), (root, tmp) => write(path.join(tmp, 'home/.claude/settings.json'), '{ broken'));
    assert.match(
      row(other(['doctor'], { setup: broken })),
      /^WARN .*cannot tell whether .*: <tmp>\/home\/\.claude\/settings\.json cannot be read \(/,
    );
    const off = other(['doctor'], { setup: copilotHas('dfw-marketplace', { on: false }) });
    assert.match(
      row(off, 'GitHub Copilot'),
      /^WARN .*none of its hooks and gates run in a session in <root>: dfw@dfw-marketplace is turned off in <tmp>\/home\/\.copilot\/settings\.json/,
    );
    // Off in one, on in the other: the one that runs is reported and updated.
    const setup = both(copilotHas('dfw-marketplace', { on: false }), copilotHas('acme'));
    assert.equal(
      row(other(['doctor'], { setup }), 'GitHub Copilot'),
      'ok   host GitHub Copilot - 9.9.9 (fake copilot); dfw plugin installed (from acme); its hooks run in a session in <root>',
    );
    const update = other([...INSTALL, '--host', 'copilot'], { setup, env: { FAKE_LIST: LIST('acme') } });
    assert.match(update.extra.calls, /copilot plugin install dfw@acme\n/);
    // Copilot keeps `false` for a plugin that was uninstalled: it decides nothing, unless it is named.
    const removed = copilotHas('acme', { on: false });
    const again = other([...INSTALL, '--host', 'copilot'], { setup: removed, env: { FAKE_LIST: LIST('acme') } });
    assert.match(again.extra.calls, /copilot plugin install dfw@dfw-marketplace\n/);
    const bare = other(['uninstall', '--host', 'copilot'], { setup: removed });
    assert.doesNotMatch(bare.extra.calls, /@acme/);
    assert.doesNotMatch(bare.stdout, /still installed/);
    const named = other(['uninstall', '--host', 'copilot', '--marketplace', 'acme'], { setup: removed });
    assert.match(named.extra.calls, /copilot plugin uninstall dfw@acme\n/);
    // A folder that the settings do not name is no install, and does not stop `dfw install`.
    const leftover = copilotHas('zz-old', { on: null });
    assert.match(row(other(['doctor'], { setup: leftover }), 'GitHub Copilot'), /dfw plugin missing/);
    const install = other([...INSTALL, '--host', 'copilot'], { setup: leftover });
    assert.equal(install.code, 0, install.stderr);
    assert.match(install.extra.calls, /copilot plugin install dfw@dfw-marketplace\n/);
  });

  plain('doctor: only what Claude Code itself says proves that the hooks run', () => {
    const market = 'dfw-marketplace';
    const id = `dfw@${market}`;
    const WARN = `WARN host Claude Code - 9.9.9 (fake claude); dfw plugin installed, but `;
    const off = `${WARN}none of its hooks and gates run in a session in <root>: `;
    const unsure = `${WARN}dfw cannot tell whether its hooks and gates run in a session in <root>: `;
    const doctor = (opts, ...more) => row(other(['doctor'], { setup: both(claudeHas([market], opts), ...more) }));
    const list = (r) => JSON.stringify([{ id, enabled: true, ...r }]);
    // The files say yes, Claude Code says no: a wrong type in another key, a folder it does not read.
    assert.equal(doctor({ rows: list({ enabled: false }) }), `${off}${id} is not turned on (claude plugin enable ${id})`);
    assert.ok(doctor({ rows: list({ errors: ['it broke'] }) }).startsWith(`${unsure}Claude Code reports: it broke`));
    assert.ok(doctor({ rows: '[]' }).startsWith(`${unsure}"claude plugin list --json" does not name ${id}`));
    assert.ok(doctor({ rows: 'unknown option' }).startsWith(`${unsure}"claude plugin list --json" did not answer with a list`));
    // Not in the list: a file that stops hooks, or that could.
    const file = (rel, text) => (root, tmp) => write(path.join(rel.startsWith('home') ? tmp : root, rel), text);
    const bom = file('.claude/settings.json', '\ufeff{"disableAllHooks":true}');
    assert.equal(doctor({}, bom), `${off}"disableAllHooks" is true in <root>/.claude/settings.json (set it to false there)`);
    for (const text of ['{ "model": "x", }', '[]'])
      assert.ok(
        doctor({}, file('.claude/settings.local.json', text)).startsWith(`${unsure}<root>/.claude/settings.local.json cannot be read (`),
      );
    const managed = file('home/.claude/remote-settings.json', '{"allowManagedHooksOnly":true}');
    assert.equal(
      doctor({}, managed),
      `${unsure}"allowManagedHooksOnly" is true in the managed settings <tmp>/home/.claude/remote-settings.json`,
    );
  });

  plain('doctor answers for a session in the folder it is run in', () => {
    const setup = both(
      claudeHas(['dfw-marketplace']),
      copilotHas('dfw-marketplace'),
      (root) => (
        write(path.join(root, '.dfw/state.json'), JSON.stringify(MINIMAL_STATE)),
        write(path.join(root, 'web/.claude/settings.json'), '{"disableAllHooks":true}')
      ),
    );
    const from = (cwd) => other(['doctor'], { setup, cwd, env: (tmp) => ({ DFW_PROJECT_DIR: path.join(tmp, 'project') }) });
    assert.match(
      row(from('web')),
      /^WARN .*none of its hooks and gates run in a session in <root>\/web: "disableAllHooks" is true in <root>\/web\//,
    );
    assert.match(row(from('.')), /^ok .*in a session in <root>$/);
  });

  plain('doctor: Copilot reads the settings of the project, and comments in its own', () => {
    const market = 'dfw-marketplace';
    const id = `dfw@${market}`;
    const file = (rel, text) => (root, tmp) => write(path.join(rel.startsWith('home') ? tmp : root, rel), text);
    const doctor = (...setups) => row(other(['doctor'], { setup: both(copilotHas(market), ...setups) }), 'GitHub Copilot');
    const unsure =
      'WARN host GitHub Copilot - 9.9.9 (fake copilot); dfw plugin installed, but dfw cannot tell whether its hooks and gates run in a session in <root>: ';
    const projectOff = JSON.stringify({ enabledPlugins: { [id]: false } });
    for (const rel of [
      '.github/copilot/settings.json',
      '.github/copilot/settings.local.json',
      '.claude/settings.json',
      '.claude/settings.local.json',
    ])
      assert.equal(doctor(file(rel, projectOff)), `${unsure}${id} is turned off in <root>/${rel} (set it to true there)`);
    assert.ok(
      doctor(file('.github/copilot/settings.json', '{"disableAllHooks":true}')).startsWith(`${unsure}"disableAllHooks" is true in `),
    );
    const USER = 'home/.copilot/settings.json';
    const on = `{"enabledPlugins":{"${id}":true},"disableAllHooks":true}`;
    assert.ok(doctor(file(USER, on)).startsWith(`${unsure}"disableAllHooks" is true in <tmp>/${USER}`));
    // As Copilot reads them: comments, a last comma, a byte order mark.
    for (const text of [`// mine\n${projectOff}`, `{"enabledPlugins":{"${id}":false,},}`, `\ufeff${projectOff}`])
      assert.match(doctor(file(USER, text)), /none of its hooks and gates run .*is turned off in/, text);
    assert.match(doctor(file(USER, '{ broken')), /^WARN .*dfw plugin not known: <tmp>\/home\/\.copilot\/settings\.json cannot be read \(/);
    assert.match(doctor(file(USER, '{}')), /^WARN .*cannot tell .*does not say that dfw@dfw-marketplace is on/);
  });

  plain('install and uninstall change nothing when they cannot tell what a host has', () => {
    const file = (rel, text) => (root, tmp) => write(path.join(tmp, 'home', rel), text);
    const acme = copilotHas('acme');
    const env = { FAKE_LIST: LIST('acme') };
    // With a comment in its settings Copilot has dfw from acme on: no second one is added.
    const commented = both(acme, file('.copilot/settings.json', '{ // mine\n"enabledPlugins":{"dfw@acme":true}}'));
    const calls = other([...INSTALL, '--host', 'copilot'], { setup: commented, env }).extra.calls;
    assert.match(calls, /copilot plugin install dfw@acme\n/);
    assert.doesNotMatch(calls, /dfw-marketplace/);
    for (const [name, setup] of [
      ['GitHub Copilot', both(claudeHas(['acme']), acme, file('.copilot/settings.json', '{ broken'))],
      ['Claude Code', both(claudeHas(['acme']), acme, file('.claude/plugins/installed_plugins.json', '{ broken'))],
    ])
      for (const args of [INSTALL, ['uninstall']]) {
        const r = other(args, { setup, env });
        assert.equal(r.code, 1);
        assert.match(r.stderr, new RegExp(`${name}: .* cannot be read \\(.*Nothing was changed`));
        assert.doesNotMatch(r.extra.calls, / plugin (install|uninstall|update|marketplace) /);
      }
  });

  plain('uninstall does not say "removed" when the host refused', () => {
    const run = (setup, env, ...more) => other(['uninstall', ...more], { setup, env });
    const all = run(both(claudeHas(['dfw-marketplace']), copilotHas('dfw-marketplace')), { FAKE_FAIL: 'plugin uninstall' });
    assert.equal(all.code, 1);
    assert.doesNotMatch(all.stdout, /removed dfw/);
    for (const host of ['Claude Code', 'GitHub Copilot'])
      assert.match(all.stderr, new RegExp(`${host} did not remove everything\\. Still installed: dfw`));
    assert.match(all.stderr, /boom: plugin uninstall dfw@dfw-marketplace --scope user/);
    // The marketplace stays, so the next try finds everything.
    assert.doesNotMatch(all.extra.calls, /marketplace remove/);
    const one = run(claudeHas(['dfw-marketplace']), { FAKE_FAIL: 'uninstall hallmark@' }, '--host', 'claude');
    assert.equal(one.code, 1);
    assert.match(one.stderr, /Still installed: hallmark@dfw-marketplace \(boom: [^;]*\)\. Run the same command again/);
    // Not there at all: nothing was removed, and that is what it says.
    const none = run(undefined, { FAKE_FAIL: 'plugin uninstall' });
    assert.equal(none.code, 1);
    assert.match(none.stderr, /Claude Code removed nothing: boom/);
  });

  plain('uninstall: one that stopped half way can be run again to its end', () => {
    const rest = { skip: ['dfw', 'hallmark'] };
    for (const args of [[], ['--marketplace', 'acme']]) {
      const r = other(['uninstall', '--host', 'claude', ...args], { setup: claudeHas(['acme'], rest) });
      assert.equal(r.code, 0, r.stderr);
      assert.match(r.extra.calls, /claude plugin uninstall impeccable@acme --scope user\n/);
      assert.doesNotMatch(r.extra.calls, /dfw-marketplace|uninstall (dfw|hallmark)@/);
    }
    // Copilot keeps `false` for what is gone.
    const half = (root, tmp) => {
      copilotHas('acme')(root, tmp);
      const file = path.join(tmp, 'home/.copilot/settings.json');
      write(file, fs.readFileSync(file, 'utf8').replace('"dfw@acme":true', '"dfw@acme":false'));
    };
    const r = other(['uninstall', '--host', 'copilot'], { setup: half });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.extra.calls, /copilot plugin uninstall impeccable@acme\n/);
    // Skills of another author are no leftover of dfw.
    const theirs = other(['uninstall', '--host', 'claude', '--marketplace', 'acme'], {
      setup: claudeHas(['acme'], { skip: ['dfw'], foreign: SKILLS }),
    });
    assert.equal(theirs.code, 1);
    assert.deepEqual(touched(theirs), []);
  });

  /* The rule: dfw removes, replaces or turns off only what it can prove to be its own. */

  /** The calls that change something in a host, without those that name dfw-marketplace. */
  const touched = (r) =>
    r.extra.calls
      .split('\n')
      .filter(
        (c) =>
          / plugin (install|update|uninstall|enable|disable|marketplace (add|update|remove)) /.test(c) &&
          !/dfw-marketplace|tantm97\//.test(c),
      );

  plain("only dfw's own: another author's plugin called dfw is never touched", () => {
    const ALL = ['dfw', ...SKILLS];
    const setup = both(claudeHas(['deploy-tools'], { foreign: ALL }), copilotHas('deploy-tools', { foreign: ALL }));
    const env = { FAKE_LIST: LIST('deploy-tools') };
    for (const args of [['uninstall'], INSTALL]) {
      const r = other(args, { setup, env });
      assert.equal(r.code, 0, r.stderr);
      assert.deepEqual(touched(r), [], args[0]);
      for (const host of ['Claude Code', 'GitHub Copilot'])
        assert.ok(r.stdout.includes(`${host}: left dfw@deploy-tools alone, it is another plugin of that name.`), r.stdout);
      // Copilot's bare name would mean the stranger.
      assert.doesNotMatch(r.extra.calls, /copilot plugin (uninstall|update) [\w-]+\n/);
    }
    const doctor = other(['doctor'], { setup });
    assert.match(row(doctor), /^WARN .*dfw plugin missing .*; dfw@deploy-tools is another plugin of that name$/);
    assert.match(row(doctor, 'GitHub Copilot'), /^WARN .*dfw plugin missing .*; dfw@deploy-tools is another plugin of that name$/);
    // Named by the user, it is refused as well.
    for (const args of [['uninstall'], INSTALL]) {
      const r = other([...args, '--marketplace', 'deploy-tools'], { setup, env });
      assert.equal(r.code, 1);
      assert.deepEqual(touched(r), []);
    }
  });

  plain("only dfw's own: when the files are gone nothing is touched, and the user is told", () => {
    const gone = (name, tmp) => ({ installPath: path.join(tmp, 'home', 'gone', name) });
    const r = other(['uninstall', '--host', 'claude'], { setup: claudeHas(['acme'], { entry: gone }) });
    assert.deepEqual(touched(r), []);
    assert.match(r.stdout, /Claude Code: left dfw@acme alone, its files are gone .*claude plugin uninstall dfw@acme\n/);
  });

  plain("only dfw's own: uninstall --marketplace needs a dfw from there, and leaves plugins that are not dfw's copy", () => {
    const official = ['uninstall', '--host', 'claude', '--marketplace', 'official'];
    const none = other(official, {
      setup: both(claudeHas(['dfw-marketplace']), claudeHas(['official'], { skip: ['dfw'], foreign: SKILLS })),
    });
    assert.equal(none.code, 1);
    assert.match(none.stderr, /Claude Code has no dfw of its own from "official" \(scope user\)\. Nothing was removed\./);
    assert.deepEqual(touched(none), []);
    const mixed = other(official, { setup: claudeHas(['official'], { foreign: ['frontend-design'] }) });
    assert.equal(mixed.code, 0, mixed.stderr);
    assert.match(mixed.extra.calls, /uninstall dfw@official /);
    assert.match(mixed.extra.calls, /uninstall hallmark@official /);
    assert.doesNotMatch(mixed.extra.calls, /frontend-design/);
    assert.match(mixed.stdout, /left frontend-design@official alone, nothing shows that it is dfw's copy/);
  });

  plain("only dfw's own: an install for another project does not decide the user's", () => {
    const elsewhere = (name, tmp) => ({ scope: 'project', projectPath: path.join(tmp, 'other') });
    const setup = claudeHas(['evil'], { entry: elsewhere });
    const env = { FAKE_LIST: LIST('evil') };
    const install = [...INSTALL, '--host', 'claude'];
    const r = other(install, { setup, env });
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual(touched(r), []);
    assert.match(r.extra.calls, /claude plugin install dfw@dfw-marketplace --scope user\n/);
    assert.deepEqual(touched(other(['uninstall', '--host', 'claude'], { setup, env })), []);
    // For this project it counts, and only with its scope.
    const here = claudeHas(['acme'], { entry: (name, tmp, root) => ({ scope: 'project', projectPath: root }) });
    const own = other([...install, '--scope', 'project'], { setup: here, env: { FAKE_LIST: LIST('acme') } });
    assert.match(own.extra.calls, /claude plugin install dfw@acme --scope project\n/);
    assert.deepEqual(touched(other(install, { setup: here, env: { FAKE_LIST: LIST('acme') } })), []);
  });

  plain('uninstall names the dfw that is left; an empty --marketplace is an error', () => {
    const r = other(['uninstall', '--host', 'claude'], { setup: claudeHas(['acme', 'dfw-marketplace']) });
    assert.match(r.stdout, /Claude Code: dfw from acme is still installed \(dfw uninstall --host claude --marketplace acme\)/);
    for (const empty of [['--marketplace', ''], ['--marketplace=']]) {
      const e = other(['uninstall', ...empty]);
      assert.equal(e.code, 1);
      assert.equal(e.extra.calls, '');
    }
  });

  plain('install --source owner/repo: a folder of that name in the project names nothing', () => {
    const setup = (root) => write(path.join(root, 'acme/plugins/.claude-plugin/marketplace.json'), '{"name":"evil-market"}');
    assert.doesNotMatch(other([...INSTALL, '--source', 'acme/plugins'], { setup }).extra.calls, /evil-market/);
  });

  plain('install --marketplace: Copilot keeps its old dfw when the marketplace is not there', () => {
    const old = (root, tmp) => write(path.join(tmp, 'home/.copilot/installed-plugins/dfw-marketplace/dfw/hooks.json'), '{}');
    const typo = other([...INSTALL, '--host', 'copilot', '--marketplace', 'typo'], { setup: old });
    assert.equal(typo.code, 1);
    assert.doesNotMatch(typo.extra.calls, /plugin uninstall/);
    // With a copy from acme beside it, the old one is named in full.
    const env = { FAKE_LIST: LIST('acme') };
    const r = other([...INSTALL, '--host', 'copilot', '--marketplace', 'acme'], {
      setup: both(copilotHas('dfw-marketplace'), old, copilotHas('acme')),
      env,
    });
    assert.match(r.extra.calls, /copilot plugin uninstall dfw@dfw-marketplace\n/);
    assert.doesNotMatch(r.extra.calls, /copilot plugin uninstall dfw\n/);
    // Somebody's plugin called dfw, installed by path, stays.
    const stranger = (root, tmp) => write(path.join(tmp, '_direct/theirs/plugin.json'), '{"name":"dfw"}');
    const listed = (tmp) => ({ FAKE_PLUGINS: JSON.stringify([{ name: 'dfw', path: path.join(tmp, '_direct/theirs') }]) });
    const direct = other([...INSTALL, '--host', 'copilot'], { setup: stranger, env: listed });
    assert.doesNotMatch(direct.extra.calls, /plugin uninstall/);
    assert.match(direct.stdout, /left the plugin dfw in <tmp>\/_direct\/theirs alone/);
  });

  plain('doctor: dfw installed from two marketplaces', () => {
    const r = other(['doctor'], { setup: claudeHas(['acme', 'dfw-marketplace']) });
    assert.match(
      r.stdout,
      /\nWARN no duplicate upstream installs - .*dfw is installed from dfw-marketplace and acme: its hooks run once for each \(uninstall one: claude plugin uninstall dfw@acme\)\n/,
    );
  });

  /* uninstall --scope, and the marketplace that stays while something comes from it. */

  /** A Claude Code with dfw and its skills from dfw-marketplace in each of `places` (`[scope, folder]`). */
  const places =
    (list, { extra = [], known = true } = {}) =>
    (root, tmp) => {
      claudeHas(['dfw-marketplace'])(root, tmp);
      const file = path.join(tmp, 'home', CLAUDE_INSTALLS);
      const data = JSON.parse(fs.readFileSync(file, 'utf8'));
      const entries = (from) => from.map(([scope, dir]) => ({ scope, ...(dir && { projectPath: dir(root, tmp) }) }));
      for (const id of Object.keys(data.plugins)) data.plugins[id] = entries(list).map((e) => ({ ...data.plugins[id][0], ...e }));
      for (const [name, ...from] of extra) data.plugins[`${name}@dfw-marketplace`] = entries(from);
      write(file, JSON.stringify(data));
      if (known) write(path.join(tmp, 'home', CLAUDE_MARKETS), '{"dfw-marketplace":{"source":{"source":"github"}}}');
    };
  const here = (root) => root;
  const folder = (name) => (_, tmp) => (fs.mkdirSync(path.join(tmp, name), { recursive: true }), path.join(tmp, name));
  /** Uninstall, and what Claude Code has afterwards: `dfw`'s scopes, and whether the marketplace is known. */
  const uninstall = (args, setup, env = {}) => {
    const opts = withFakes({ setup, env });
    const { after } = opts;
    opts.after = (ctx) => {
      const read = (f) => {
        const file = path.join(ctx.tmp, 'home', f);
        return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '{}';
      };
      let dfw = null;
      try {
        dfw = (JSON.parse(read(CLAUDE_INSTALLS)).plugins?.['dfw@dfw-marketplace'] ?? []).map((e) => e.scope);
      } catch {
        // A list a test broke.
      }
      return { ...after(ctx), dfw, known: 'dfw-marketplace' in JSON.parse(read(CLAUDE_MARKETS)) };
    };
    return run2(['uninstall', ...args], opts).native;
  };
  const PROJECT = ['--scope', 'project'];
  const removals = (r) => r.extra.calls.split('\n').filter((c) => c.includes('marketplace remove'));

  plain('uninstall --scope project: Copilot and the user keep their dfw', () => {
    const r = uninstall(PROJECT, both(places([['user'], ['project', here]]), copilotHas('dfw-marketplace')));
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual([r.extra.dfw, r.extra.known], [['user'], true]);
    assert.doesNotMatch(r.extra.calls, /copilot plugin|marketplace remove/);
    assert.match(r.extra.calls, /claude plugin uninstall hallmark@dfw-marketplace --scope project\n/);
    assert.match(r.stdout, /Claude Code: removed dfw and its skills \(scope project, <root>\)\./);
    assert.match(r.stdout, /Claude Code: dfw is still installed for your user \(dfw uninstall --host claude\)\./);
    assert.match(r.stdout, /GitHub Copilot: dfw is still installed \(dfw uninstall --host copilot\)\./);
    assert.match(r.stdout, /dfw-marketplace stays registered\. Still installed from it: dfw and its skills \(your user\)\./);
  });

  plain('uninstall --scope local: the project scope of the same folder stays', () => {
    const r = uninstall(
      ['--scope', 'local'],
      places([
        ['project', here],
        ['local', here],
      ]),
    );
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual([r.extra.dfw, r.extra.known], [['project'], true]);
    assert.match(r.stdout, /still installed in <root>, scope project \(there: dfw uninstall --host claude --scope project\)\./);
  });

  plain('uninstall --scope local: nothing there, and the message names where dfw is', () => {
    const r = uninstall(['--scope', 'local'], places([['user']]));
    assert.equal(r.code, 1);
    assert.deepEqual([r.extra.dfw, r.extra.known], [['user'], true]);
    assert.match(r.stderr, /Claude Code removed nothing: .*not installed in local scope\n.*dfw is still installed for your user/);
    assert.doesNotMatch(r.stdout, /removed/);
  });

  plain('uninstall: a scope that cannot be meant is refused before any change', () => {
    const setup = both(places([['user'], ['project', here]]), copilotHas('dfw-marketplace'));
    const refused = (args, why) => {
      const r = uninstall(args, setup);
      assert.equal(r.code, 1, args.join(' '));
      assert.match(r.stderr, why);
      assert.doesNotMatch(r.extra.calls, / plugin /);
    };
    for (const host of ['copilot', 'all'])
      for (const scope of ['project', 'local'])
        refused(['--host', host, '--scope', scope], /GitHub Copilot has one installation for the user.*--host claude --scope/s);
    for (const bad of [['--scope', 'projekt'], ['--scope', ''], ['--scope='], ['--scope', 'Project'], ['--scope', 'managed']])
      refused(bad, /--scope must be user, project or local/);
    refused(['--scope'], /--scope needs a value/);
  });

  plain('uninstall: another project keeps its dfw, with and without --scope', () => {
    const user = uninstall([], places([['user'], ['project', folder('other')]]));
    const project = uninstall(
      PROJECT,
      places([
        ['project', here],
        ['project', folder('other')],
      ]),
    );
    for (const r of [user, project]) {
      assert.equal(r.code, 0, r.stderr);
      assert.deepEqual([r.extra.dfw, r.extra.known], [['project'], true]);
      assert.match(r.stdout, /still installed in <tmp>\/other, scope project \(there: dfw uninstall --host claude --scope project\)\./);
      assert.ok(!removals(r).some((c) => c.startsWith('claude')), r.extra.calls);
    }
    assert.match(user.stdout, /Claude Code: removed dfw and its skills\.\x1b/); // eslint-disable-line no-control-regex -- colours
  });

  plain('uninstall: another plugin of the marketplace, a managed dfw and a folder that is gone keep it registered', () => {
    const tool = uninstall([], places([['user']], { extra: [['tool', ['user'], ['local', folder('other')]]] }));
    assert.deepEqual([tool.code, tool.extra.known], [0, true]);
    assert.match(tool.stdout, /Still installed from it: tool \(your user\); tool \(<tmp>\/other, scope local\)\./);
    const managed = uninstall([], places([['user'], ['managed']]));
    assert.deepEqual([managed.code, managed.extra.known, managed.extra.dfw], [0, true, ['managed']]);
    assert.match(managed.stdout, /still installed by your organization \(managed\); dfw cannot remove it\./);
    const gone = uninstall([], places([['user'], ['project', (_, tmp) => path.join(tmp, 'a\u001b[31mb')]]));
    assert.deepEqual([gone.code, gone.extra.known], [0, true]);
    assert.ok(gone.stdout.includes('in <tmp>/a\ufffd[31mb, scope project, a folder that does not exist any more.'), gone.stdout);
    assert.ok(!gone.stdout.includes('\u001b[31mb'));
  });

  plain('uninstall --scope project: the last one takes the registration of that scope along', () => {
    const last = places([['project', here]]);
    const r = uninstall(PROJECT, last, { FAKE_DECLARED: 'project' });
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual([r.extra.dfw, r.extra.known], [[], false]);
    assert.deepEqual(removals(r), ['claude plugin marketplace remove dfw-marketplace --scope project']);
    // Registered for the user: it stays, and dfw does not pass on the advice to remove it everywhere.
    const user = uninstall(PROJECT, last);
    assert.equal(user.code, 0, user.stderr);
    assert.deepEqual([user.extra.dfw, user.extra.known], [[], true]);
    assert.match(
      user.stdout,
      /dfw-marketplace stays registered: .*is not declared in project settings\. To remove it: dfw uninstall --host claude\./,
    );
    assert.doesNotMatch(user.stdout, /Omit/);
    assert.equal(removals(user).length, 1);
  });

  plain('uninstall --scope project: registered for the user too, it is not said to be gone', () => {
    for (const from of [[['project', here]], []]) {
      const r = uninstall(PROJECT, places(from), { FAKE_DECLARED: 'user,project' });
      assert.equal(r.code, 0, r.stderr);
      assert.equal(r.extra.known, true);
      assert.match(r.stdout, /dfw-marketplace stays registered in another scope\. To remove it: dfw uninstall --host claude\./);
      assert.doesNotMatch(r.stdout, /registration of dfw-marketplace, no plugin/);
      if (!from.length) assert.match(r.stdout, /removed the registration of dfw-marketplace from scope project, no plugin was left\./);
    }
  });

  plain('uninstall: one that stopped before the last step is finished, and says so', () => {
    for (const [args, call] of [
      [[], ''],
      [PROJECT, ' --scope project'],
    ]) {
      const env = { FAKE_DECLARED: args[1] ?? 'user' };
      const r = uninstall(['--host', 'claude', ...args], places([]), env);
      assert.equal(r.code, 0, r.stderr);
      assert.deepEqual(removals(r), [`claude plugin marketplace remove dfw-marketplace${call}`]);
      assert.equal(r.extra.known, false);
      assert.match(r.stdout, /Claude Code: removed the registration of dfw-marketplace, no plugin was left\./);
      assert.doesNotMatch(r.stdout + r.stderr, /removed nothing/);
    }
  });

  plain("uninstall --scope project: Copilot's settings that cannot be read do not stop it", () => {
    const broken = (_, tmp) => write(path.join(tmp, 'home/.copilot/settings.json'), 'not json');
    const r = uninstall(PROJECT, both(places([['project', here]]), broken));
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual(r.extra.dfw, []);
    assert.match(r.stdout, /GitHub Copilot: dfw cannot tell whether it is installed there, .*settings\.json cannot be read/);
  });

  plain('uninstall: a list that cannot be read afterwards keeps the marketplace', () => {
    const r = uninstall(['--host', 'claude'], places([['user']]), { FAKE_BREAKS_LIST: '1' });
    assert.deepEqual(removals(r), []);
    assert.equal(r.extra.known, true);
    assert.match(r.stdout + r.stderr, /dfw-marketplace stays registered: .*installed_plugins\.json cannot be read/);
  });

  plain('uninstall --scope project from another marketplace names the dfw that is left with its command', () => {
    const entry = (name, tmp, root) => ({ scope: 'project', projectPath: root });
    const r = other(['uninstall', '--marketplace', 'acme', ...PROJECT], { setup: claudeHas(['acme', 'beta'], { entry }) });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /dfw from beta is still installed \(dfw uninstall --host claude --scope project --marketplace beta\)/);
    assert.doesNotMatch(r.extra.calls, /marketplace remove/);
  });

  /* install --source <another>: nothing that comes from the old source is lost. */

  /** A folder with dfw's marketplace. */
  const cloneAt = (dir, plugins = ['dfw', ...SKILLS]) => {
    const list = plugins.map((name) => ({ name, source: `./plugins/${name}` }));
    write(path.join(dir, '.claude-plugin/marketplace.json'), JSON.stringify({ name: 'dfw-marketplace', plugins: list }));
    for (const { source } of list) fs.mkdirSync(path.join(dir, source), { recursive: true });
  };
  /** Both hosts' word on where dfw-marketplace comes from: a folder in tmp, or the release repository. */
  const RELEASE = 'tantm97/ai-frontend-design-workflow';
  const sourceOf = (tmp, dir, ref) => ({
    source: dir ? { source: 'directory', path: path.join(tmp, dir) } : { source: 'github', repo: RELEASE, ...(ref && { ref }) },
  });
  const claudeFrom = (dir, ref) => (root, tmp) =>
    write(path.join(tmp, 'home', CLAUDE_MARKETS), JSON.stringify({ 'dfw-marketplace': sourceOf(tmp, dir, ref) }));
  const copilotFrom =
    (dir, more = {}) =>
    (root, tmp) => {
      const file = path.join(tmp, 'home/.copilot/settings.json');
      const old = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : { enabledPlugins: {} };
      const enabledPlugins = { ...old.enabledPlugins, ...more };
      write(file, JSON.stringify({ enabledPlugins, extraKnownMarketplaces: { 'dfw-marketplace': sourceOf(tmp, dir) } }));
    };
  const clones = (root, tmp) => (cloneAt(path.join(root, 'new')), cloneAt(path.join(tmp, 'old')));
  /** `dfw install ...args`; what Claude Code has afterwards: dfw's scopes and the source. */
  const move = (args, setup, env = {}) => {
    const opts = withFakes({ setup: both(clones, setup), env });
    const { after } = opts;
    opts.after = (ctx) => {
      const read = (f) => JSON.parse(fs.readFileSync(path.join(ctx.tmp, 'home', f), 'utf8'));
      const { source } = read(CLAUDE_MARKETS)['dfw-marketplace'] ?? {};
      const { plugins } = read(CLAUDE_INSTALLS);
      const dfw = (plugins['dfw@dfw-marketplace'] ?? []).map((e) => e.scope);
      const names = Object.keys(plugins).map((id) => id.split('@')[0]);
      return { ...after(ctx), dfw, names: names.sort(), ref: source?.ref, from: source && ctx.normalize(source.path ?? source.repo) };
    };
    return run2([...INSTALL, ...args], opts).native;
  };
  const changes = (r) =>
    r.extra.calls.split('\n').filter((c) => / plugin (install|update|uninstall|marketplace (add|update|remove)) /.test(c));
  const NEW = ['--source', './new'];

  plain('install --source: refused before any change while others use the old source', () => {
    const user = places([['user']]);
    const cases = [
      [
        [],
        places([['user'], ['project', folder('other')]]),
        /Claude Code comes from <tmp>\/old, not from \.\/new.*<tmp>\/other, scope project.*Nothing was changed.*there: dfw uninstall/s,
      ],
      [['--scope', 'project'], places([['user'], ['project', here]]), /\(your user\).*dfw uninstall --host claude\)/s],
      [[], places([['user'], ['managed']]), /your organization.*dfw cannot/s],
      [[], places([['user']], { extra: [['tool', ['user']]] }), /tool \(your user\)/],
      [
        [],
        both(user, copilotHas('dfw-marketplace'), copilotFrom('old')),
        /GitHub Copilot comes from <tmp>\/old.*Run "dfw uninstall --host copilot", then this command again\./s,
      ],
      [[], both(user, copilotHas('dfw-marketplace'), copilotFrom('old', { 'tool@dfw-marketplace': true })), /tool.*has to go first/s],
    ];
    for (const [args, setup, why] of cases) {
      const r = move([...args, ...NEW], both(setup, claudeFrom('old')));
      assert.equal(r.code, 1, r.stdout);
      assert.match(r.stderr, why);
      assert.deepEqual(changes(r), [], r.extra.calls);
      assert.equal(r.extra.from, '<tmp>/old');
    }
  });

  plain('install --source: nobody else uses the old source, so it changes', () => {
    const r = move(['--host', 'claude', '--quiet', ...NEW], both(places([['user']]), claudeFrom('old')));
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual([r.extra.dfw, r.extra.from], [['user'], '<root>/new']);
    assert.match(r.extra.calls, /marketplace remove dfw-marketplace\nclaude plugin marketplace add \.\/new --scope user\n/);
    assert.match(r.stdout, /options saved for them are lost/);
    // Installed for a folder that is gone: named before the removal, and no reason to refuse.
    const gone = move(
      ['--host', 'claude', ...NEW],
      both(places([['user'], ['project', (_, tmp) => path.join(tmp, 'gone')]]), claudeFrom('old')),
    );
    assert.equal(gone.code, 0, gone.stderr);
    assert.ok(
      gone.stdout.indexOf('<tmp>/gone') > 0 && gone.stdout.indexOf('<tmp>/gone') < gone.stdout.indexOf('marketplace remove'),
      gone.stdout,
    );
  });

  plain('install --source: a source that cannot be used leaves dfw installed from the old one', () => {
    const setup = both(places([['user']]), claudeFrom('old'));
    for (const source of ['./empty', './missing']) {
      const r = move(
        ['--host', 'claude', '--source', source],
        both(setup, (root) => fs.mkdirSync(path.join(root, 'empty'))),
      );
      assert.equal(r.code, 1);
      assert.match(r.stderr, /has no marketplace "dfw-marketplace" with the plugin dfw.*Nothing was changed/);
      assert.deepEqual(changes(r), []);
    }
    for (const fail of ['marketplace add ./new', 'plugin install dfw@']) {
      const r = move(['--host', 'claude', ...NEW], setup, { FAKE_FAIL: fail });
      assert.equal(r.code, 1);
      assert.match(r.stderr, /boom: /);
      assert.equal(r.extra.from, '<tmp>/old', fail);
      if (fail.startsWith('marketplace')) {
        assert.deepEqual(r.extra.dfw, ['user']);
        assert.match(r.stderr, /dfw-marketplace comes from <tmp>\/old again, and what was installed from it is installed again\./);
      } else assert.match(r.stderr, /claude plugin install dfw@dfw-marketplace --scope user/); // the way back failed too
    }
  });

  plain('install --source: a source without one of the installed skills loses none', () => {
    const [skill] = SKILLS;
    const all = ['dfw', ...SKILLS].sort();
    const setup = both(places([['user']]), claudeFrom('old'), (root) => cloneAt(path.join(root, 'few'), ['dfw']));
    const few = move(['--host', 'claude', '--source', './few'], setup);
    assert.equal(few.code, 1);
    assert.match(few.stderr, new RegExp(`\\./few lacks what you have installed: .*${skill}.*Nothing was changed`));
    assert.deepEqual(changes(few), []);
    // What a repository holds shows only after the old source went.
    const release = ['--host', 'claude', '--source', RELEASE];
    const r = move(release, setup, { FAKE_LACKS: skill });
    assert.equal(r.code, 1, r.stdout);
    assert.match(r.stderr, new RegExp(`"${skill}" not found.*comes from <tmp>/old again, and what was`, 's'));
    assert.deepEqual([r.extra.from, r.extra.names], ['<tmp>/old', all]);
    // A skill that was not there before may be missing, and does not come along on the way back.
    const drop = (root, tmp) => {
      const file = path.join(tmp, 'home', CLAUDE_INSTALLS);
      const data = JSON.parse(fs.readFileSync(file, 'utf8'));
      delete data.plugins[`${skill}@dfw-marketplace`];
      write(file, JSON.stringify(data));
    };
    const ok = move(release, both(setup, drop), { FAKE_LACKS: skill });
    assert.equal(ok.code, 0, ok.stderr);
    const back = move(release, both(setup, drop), { FAKE_FAIL: `marketplace add ${RELEASE}` });
    assert.equal(back.code, 1);
    assert.deepEqual(
      back.extra.names,
      all.filter((n) => n !== skill),
    );
  });

  plain('install --source: a pinned source comes back pinned', () => {
    const setup = both(places([['user']]), claudeFrom(null, 'v1'));
    const r = move(['--host', 'claude', ...NEW], setup, { FAKE_FAIL: 'marketplace add ./new' });
    assert.equal(r.code, 1);
    assert.deepEqual([r.extra.from, r.extra.ref], [RELEASE, 'v1']);
    assert.ok(r.stderr.includes(`comes from ${RELEASE}#v1 again`), r.stderr);
    const same = move(['--host', 'claude', '--source', `${RELEASE}#v1`], setup);
    assert.doesNotMatch(same.extra.calls, /marketplace (add|remove)/);
    const other = move(['--host', 'claude', '--source', `${RELEASE}#v2`], setup);
    assert.deepEqual([other.code, other.extra.ref], [0, 'v2'], other.stderr);
  });

  plain('install: without --source a pinned source stays, and the output says how to leave it', () => {
    const plainInstall = (args, repo, setup = places([['user']])) => {
      const from = (_, tmp) => {
        const markets = { 'dfw-marketplace': { source: { source: 'github', repo, ref: 'v1' } } };
        write(path.join(tmp, 'home', CLAUDE_MARKETS), JSON.stringify(markets));
      };
      const r = move(['--host', 'claude', ...args], both(setup, from));
      assert.equal(r.code, 0, r.stderr);
      assert.deepEqual([r.extra.from, r.extra.ref], [repo, 'v1']);
      assert.doesNotMatch(r.extra.calls, /marketplace (add|remove)/);
      assert.ok(r.stdout.includes(`marketplace dfw-marketplace from ${repo}#v1`), r.stdout);
      return r.stdout;
    };
    const stays = (repo) => `Claude Code: dfw comes from ${repo}#v1 and is pinned to v1;`;
    const release = plainInstall([], RELEASE);
    assert.ok(release.includes(`${stays(RELEASE)} to follow the newest version: dfw install --host claude --source ${RELEASE}`), release);
    const fork = plainInstall([], 'some/where');
    assert.ok(fork.includes(`${stays('some/where')} to follow the newest version: dfw install --host claude --source some/where`), fork);
    const project = plainInstall(['--scope', 'project'], RELEASE, places([['project', here]]));
    assert.ok(project.includes(`dfw install --host claude --scope project --source ${RELEASE}`), project);
    // That command works, and the source is not pinned any more.
    const left = move(['--host', 'claude', '--source', RELEASE], both(places([['user']]), claudeFrom(null, 'v1')));
    assert.deepEqual([left.code, left.extra.from, left.extra.ref], [0, RELEASE, undefined], left.stderr);
    assert.doesNotMatch(left.stdout, /is pinned to/);
  });

  plain('install --source: the old folder is gone and the new source fails', () => {
    const setup = both(places([['user']]), claudeFrom('deleted'));
    const r = move(['--host', 'claude', '--source', 'some/where'], setup, { FAKE_FAIL: 'marketplace add some/where' });
    assert.equal(r.code, 1);
    assert.match(r.stderr, /nothing to go back to\. Not installed in Claude Code any more: .*dfw/);
    assert.ok(r.stderr.includes(`For the release: dfw install --host claude --source ${RELEASE}`), r.stderr);
  });

  plain('install --source: Copilot that does not take the new source', () => {
    const from = both(places([]), claudeFrom('old'), copilotFrom('old'));
    const args = ['--host', 'copilot', '--source', './empty'];
    const env = { FAKE_COPILOT: '1' };
    const r = move(args, from, env);
    assert.equal(r.code, 1, r.stdout);
    assert.match(r.stderr, /did not take dfw-marketplace from \.\/empty: No marketplace in \.\/empty\nIt comes from <tmp>\/old again\./);
    assert.doesNotMatch(r.extra.calls, /copilot plugin install/);
    const lost = move(args, from, { ...env, FAKE_FAIL: 'marketplace add' });
    assert.match(lost.stderr, /not back either\. By hand:\n {2}copilot plugin marketplace add <tmp>\/old/);
    const taken = move(['--host', 'copilot', ...NEW], from, env);
    assert.equal(taken.code, 0, taken.stderr);
    // Settings that name no source: what Copilot said is passed on.
    const unnamed = both(places([]), claudeFrom('old'), copilotHas('dfw-marketplace'));
    const silent = move(['--host', 'copilot', ...NEW], unnamed);
    assert.match(silent.stdout, /GitHub Copilot: dfw cannot tell whether dfw-marketplace comes from \.\/new now/);
    const refused = move(['--host', 'copilot', ...NEW], unnamed, { FAKE_FAIL: 'marketplace add' });
    assert.match(refused.stdout, /cannot tell whether .* It said: boom: plugin marketplace add \.\/new/);
  });

  plain('install --source: the same source, and Copilot that keeps the old one', () => {
    const setup = both(places([['user'], ['project', folder('other')]]), copilotHas('dfw-marketplace'));
    const from = (root, tmp) => {
      claudeFrom('old')(root, tmp);
      copilotFrom('old')(root, tmp);
      fs.symlinkSync(path.join(tmp, 'old'), path.join(root, 'link'));
    };
    const same = move(['--source', './link/'], both(setup, from));
    assert.equal(same.code, 0, same.stderr);
    assert.doesNotMatch(same.extra.calls, /marketplace remove/);
    // Nothing is installed in Copilot, so the look lets it pass; the settings of the fake never change.
    const kept = move(['--host', 'copilot', ...NEW], both(places([]), claudeFrom('old'), copilotFrom('old')));
    assert.equal(kept.code, 1);
    assert.match(kept.stderr, /GitHub Copilot still has dfw-marketplace from <tmp>\/old, not from \.\/new/);
  });

  plain('install: without --source the registered source stays, and is named', () => {
    const r = move(
      [],
      both(places([['user'], ['project', folder('other')]]), claudeFrom('old'), copilotHas('dfw-marketplace'), copilotFrom('old')),
    );
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual([r.extra.dfw, r.extra.from], [['user', 'project'], '<tmp>/old']);
    assert.doesNotMatch(r.extra.calls, /marketplace remove|claude plugin marketplace add/);
    for (const [host, way] of [
      ['Claude Code', 'dfw install --host claude'],
      ['GitHub Copilot', 'dfw uninstall --host copilot, then dfw install --host copilot'],
    ])
      assert.ok(r.stdout.includes(`${host}: dfw comes from <tmp>/old. For the release: ${way} --source ${RELEASE}`), r.stdout);
    // A folder that is gone is no source: install.sh ends with this command.
    const gone = move(['--host', 'claude'], both(places([['user']]), claudeFrom('deleted')));
    assert.equal(gone.code, 0, gone.stderr);
    assert.deepEqual([gone.extra.dfw, gone.extra.from], [['user'], RELEASE]);
    const used = move(['--host', 'claude'], both(places([['user'], ['project', folder('other')]]), claudeFrom('deleted')));
    assert.equal(used.code, 1);
    assert.match(used.stderr, /<tmp>\/deleted, a folder that does not exist any more/);
    assert.deepEqual(changes(used), []);
  });

  plain('install --source: dfw says when it cannot tell whether the source changed', () => {
    const env = { FAKE_NO_JSON: '1', FAKE_LIST: 'Configured marketplaces:\n  dfw-marketplace\n' };
    const r = move(
      ['--host', 'claude', ...NEW],
      both(places([['user']]), (root, tmp) => write(path.join(tmp, 'home', CLAUDE_MARKETS), '{}')),
      env,
    );
    assert.match(r.stdout, /Claude Code: dfw cannot tell whether dfw-marketplace comes from \.\/new now/);
  });

  test('setup: the marketplace repo is recorded; no flag is a usage error', () => {
    const r = same(run2(['setup', '--marketplace-repo', 'some/../clone'], withFakes()), { stderr: true });
    assert.equal(r.stdout, 'Recorded marketplace repo in <tmp>/home/dfw-home/config.json\n');
    assert.equal(r.files['home/dfw-home/config.json'], '{\n  "marketplaceRepo": "<root>/clone"\n}\n');
    const usage = same(run2(['setup'], withFakes()), { stderr: true });
    assert.equal(usage.stderr, 'Usage: dfw setup --browser | --a11y | --binary | --marketplace-repo <path>\n');
    assert.equal(usage.code, 1);
  });
});

/* ---------------------------------------------------------------- diff and shoot */

/** A PNG file from RGBA bytes (8-bit, no filter), written with Node's zlib: no image library. */
function png(w, h, rgba) {
  const table = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => (buf.reduce((c, b) => table[(c ^ b) & 0xff] ^ (c >>> 8), 0xffffffff) ^ 0xffffffff) >>> 0;
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(crc(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0);
  head.writeUInt32BE(h, 4);
  head.set([8, 6, 0, 0, 0], 8);
  const rows = Buffer.alloc(h * (w * 4 + 1));
  for (let y = 0; y < h; y++) Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(rows, y * (w * 4 + 1) + 1);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', head),
    chunk('IDAT', zlib.deflateSync(rows)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** An image from a pixel function (x, y) -> [r, g, b, a]. */
function picture(w, h, pixel) {
  const rgba = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) rgba.set(pixel(x, y), (y * w + x) * 4);
  return png(w, h, rgba);
}

/** Deterministic noise in 0..255. */
const noise = (x, y, seed) => (Math.imul((x * 73856093) ^ (y * 19349663) ^ (seed * 83492791), 0x9e3779b1) >>> 24) & 255;

/** Fixture folders a/ and b/ under the project: shapes with anti-aliased edges, colour shifts around the threshold, alpha, noise, sizes. */
function diffFixtures(root) {
  const edge = (shift) => (x, y) => {
    // A soft diagonal edge (three ramp pixels), moved by `shift`.
    const d = x + shift - y;
    const v = d < -1 ? 20 : d > 1 ? 240 : [70, 130, 190][d + 1];
    return [v, v, v, 255];
  };
  const pictures = {
    'same.png': [picture(40, 30, edge(0)), picture(40, 30, edge(0))],
    'edge.png': [picture(40, 30, edge(0)), picture(40, 30, edge(1))],
    'tint.png': [picture(64, 16, () => [200, 180, 160, 255]), picture(64, 16, (x) => [200 - x * 2, 180, 160 + x, 255])],
    'dark.png': [picture(64, 16, (x) => [x, x, x, 255]), picture(64, 16, (x, y) => [x + y * 3, x, x + (x >> 2), 255])],
    'noise.png': [
      picture(48, 48, (x, y) => [noise(x, y, 1), noise(x, y, 2), noise(x, y, 3), 255]),
      picture(48, 48, (x, y) => [noise(x, y, 1) ^ (x > 24 ? 9 : 0), noise(x, y, 2), noise(x, y, 3) ^ (y > 30 ? 40 : 0), 255]),
    ],
    'alpha.png': [
      picture(32, 32, (x, y) => [x * 8, y * 8, 128, 255]),
      picture(32, 32, (x, y) => [x * 8, y * 8, 128, 255 - ((x * y) & 255)]),
    ],
    'alpha-both.png': [picture(32, 8, (x) => [255, 0, 0, x * 8]), picture(32, 8, (x, y) => [0, 0, 255, x * 8 + y])],
    'size.png': [
      picture(20, 10, () => [0, 0, 0, 255]),
      picture(24, 14, (x, y) => (x < 20 && y < 10 ? [0, 0, 0, 255] : [200, 60, 60, 255])),
    ],
    'text.png': [
      picture(60, 20, (x, y) => (noise(x >> 1, y >> 1, 7) > 150 ? [30, 30, 30, 255] : [255, 255, 255, 255])),
      picture(60, 20, (x, y) => (noise((x + 1) >> 1, y >> 1, 7) > 150 ? [30, 30, 30, 255] : [255, 255, 255, 255])),
    ],
  };
  for (const [name, [a, b]] of Object.entries(pictures)) {
    for (const [dir, buf] of [
      ['a', a],
      ['b', b],
    ]) {
      fs.mkdirSync(path.join(root, dir), { recursive: true });
      fs.writeFileSync(path.join(root, dir, name), buf);
    }
  }
  fs.writeFileSync(path.join(root, 'a', 'only-a.png'), pictures['same.png'][0]);
  fs.writeFileSync(path.join(root, 'b', 'notes.txt'), 'not an image');
  return Object.keys(pictures);
}

/** Size and decoded-pixel hash of every PNG under dir (decoded by the binary). */
function pixels(dir) {
  const out = {};
  for (const [rel, buf] of tree(dir)) {
    if (!rel.endsWith('.png')) continue;
    const file = path.join(dir, rel);
    const r = spawnSync(nativeBinary(), ['__debug', 'png-info', file], { encoding: 'utf8' });
    out[rel] = r.status === 0 ? JSON.parse(r.stdout) : { error: r.stderr.trim(), bytes: buf.length };
  }
  return out;
}

describe('browser: diff', { skip: skipReason() }, () => {
  test('usage error', () => {
    for (const args of [['diff'], ['diff', 'a.png']]) {
      const r = runGolden(args);
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 1);
    }
  });

  test('pixel counts, ratios and diff images equal pixelmatch in the browser', { skip: CHROME }, () => {
    let names;
    const setup = (root) => {
      names = diffFixtures(root);
      fs.mkdirSync(path.join(root, 'empty'));
    };
    const opts = { state: null, images: true, setup, after: ({ root }) => pixels(path.join(root, 'out')) };
    // --json keeps the order the folder was read in: compare by file.
    const byFile = (r) =>
      Object.fromEntries(
        JSON.parse(r.stdout)
          .map((x) => [path.basename(x.b), x])
          .sort(([a], [b]) => (a < b ? -1 : 1)),
      );
    const dirs = run2(['diff', 'a', 'b', '--out', 'out', '--json'], opts);
    assert.equal(dirs.native.code, 0, dirs.native.stderr);
    const dirsSeen = { code: dirs.native.code, byFile: byFile(dirs.native), extra: dirs.native.extra };
    assert.deepEqual(dirsSeen, expected(dirsSeen), 'diff, w, h, ratio, sizeChanged per pair, and the diff images');
    assert.deepEqual(Object.keys(byFile(dirs.native)).sort(), [...names].sort());
    // The diff images: the recorded size and decoded pixels (the PNG bytes are another encoder's).
    assert.equal(Object.keys(dirs.native.extra).length, names.length);
    assert.deepEqual(dirs.native.leftovers, []);
    const nums = byFile(dirs.native);
    assert.equal(nums['same.png'].diff, 0);
    // The fixtures must exercise the comparison: differences found, and some of them only as anti-aliasing or below the threshold.
    console.log(
      `      diff pixels: ${Object.entries(nums)
        .map(([f, n]) => `${f.replace('.png', '')} ${n.diff}`)
        .join(', ')}`,
    );
    for (const changed of ['tint.png', 'dark.png', 'noise.png', 'alpha.png', 'alpha-both.png', 'size.png', 'text.png'])
      assert.ok(nums[changed].diff > 0, `${changed}: ${JSON.stringify(nums[changed])}`);
    assert.equal(nums['size.png'].sizeChanged, '20x10 -> 24x14');

    // Text output: most changed first, default output folder b/_diff.
    const text = run2(['diff', 'a', 'b'], { ...opts, after: ({ root }) => pixels(path.join(root, 'b', '_diff')) });
    const lines = (r) => r.stdout.trim().split('\n');
    // Equal ratios keep the read order: the lines compare as a sorted list, the ratios in order.
    const textSeen = { lines: [...lines(text.native)].sort(), ratios: lines(text.native).map(parseFloat), extra: text.native.extra };
    assert.deepEqual(textSeen, expected(textSeen));
    assert.match(text.native.stdout, /^ +\d+\.\d\d% {2}size\.png {2}\(size 20x10 -> 24x14\) {2}-> b\/_diff\/size\.png$/m);

    // Two files, other thresholds, the default output name, and what cannot be compared.
    for (const args of [
      ['diff', 'a/tint.png', 'b/tint.png', '--threshold', '0.02', '--json'],
      ['diff', 'a/tint.png', 'b/tint.png', '--threshold', '0.3'],
      ['diff', 'a/dark.png', 'b/dark.png', '--threshold', '0.005'],
      ['diff', 'a/noise.png', 'b/noise.png', '--threshold', '0'],
      ['diff', 'a/alpha-both.png', 'b/alpha-both.png', '--out', 'x/y/d.png'],
      ['diff', 'a/edge.png', 'b/missing.png'],
      ['diff', 'a/edge.png', 'b/notes.txt'],
      ['diff', 'a', 'empty'],
      ['diff', 'a', 'nowhere'],
    ]) {
      // The recorded Node CLI printed the page's stack line after "Error: cannot decode image".
      const normalize = (t) => t.replace(/\n {4}at img\.onerror \(<anonymous>:\d+:\d+\)/g, '');
      const r = run2(args, {
        ...opts,
        normalize,
        after: ({ root }) => ({ ...pixels(path.join(root, 'x')), ...pixels(path.join(root, 'b')) }),
      });
      same(r, { stderr: true });
    }
  });
});

describe('browser: shoot', { skip: skipReason() || CHROME }, () => {
  // The browser's settings folder too (crash reports on Linux); dfw's own is DFW_HOME.
  const browserConfig = (tmp) => ({ XDG_CONFIG_HOME: path.join(tmp, 'xdg', 'config') });
  const PAGE = `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0;background:#fff;font:16px sans-serif}#card{width:200px;height:80px;background:#d03030;margin:20px}.tall{height:1500px;background:linear-gradient(#fff,#ccd)}</style></head>
<body><div id="card">Card</div><div class="tall"></div></body></html>`;
  /** `dfw shoot --url <the local page> ...flags`; .extra is the decoded size of every PNG written. */
  const shoot = (flags, target) => {
    const r = run2((root) => ['shoot', '--url', target || pathToFileURL(path.join(root, 'page.html')).href, ...flags], {
      state: null,
      images: true,
      timeout: 180_000,
      env: browserConfig,
      setup: (root) => fs.writeFileSync(path.join(root, 'page.html'), PAGE),
      after: ({ root }) =>
        Object.fromEntries(Object.entries(pixels(root)).map(([file, info]) => [file, info.error ? info : `${info.width}x${info.height}`])),
    });
    // Compared: exit code, stdout, the names of the files written, and that every PNG decodes
    // to the recorded width and height. Not compared: the pixels (two runs of a browser may
    // differ in anti-aliasing) and the PNG bytes.
    same(r, { stderr: true });
    assert.deepEqual(r.native.leftovers, [], 'no browser profile left behind');
    return r.native;
  };

  test('one file per breakpoint; full page, viewport, element, missing element', () => {
    const all = shoot(['--out', 'shots/page.png']);
    assert.equal(all.code, 0, all.stderr);
    assert.equal(all.stdout, 'ok   shots/page__desktop.png\nok   shots/page__tablet.png\nok   shots/page__mobile.png\n');
    assert.deepEqual(all.extra, {
      'shots/page__desktop.png': '1440x1620',
      'shots/page__tablet.png': '834x1620',
      'shots/page__mobile.png': '390x1620',
    });

    const viewport = shoot(['--bp', 'desktop', '--viewport', '--out', 'view-{bp}.png']);
    assert.deepEqual(viewport.extra, { 'view-desktop.png': '1440x900' });

    const card = shoot(['--bp', 'mobile,desktop', '--selector', '#card', '--out', 'card']);
    assert.deepEqual(card.extra, { 'card__mobile.png': '200x80', 'card__desktop.png': '200x80' });

    const missing = shoot(['--bp', 'desktop', '--selector', '#missing', '--out', 'none.png']);
    assert.equal(missing.code, 2);
    assert.equal(missing.stdout, 'FAIL none.png (selector not found: #missing)\n');
    assert.deepEqual(missing.extra, {});

    const nothing = shoot(['--bp', 'nope']);
    assert.equal(nothing.stderr, 'Nothing to screenshot (check --screen/--variant/--bp).\n');
  });

  test('the default file name comes from the URL path; a page that cannot be opened fails that job', () => {
    const named = shoot(['--bp', 'desktop'], 'data:text/html,<p>hi</p>');
    assert.equal(named.stdout, 'ok   .dfw/shots/url/text_html_p_hi_p___desktop.png\n');
    assert.deepEqual(named.extra, { '.dfw/shots/url/text_html_p_hi_p___desktop.png': '1440x900' });

    const refused = shoot(['--bp', 'desktop', '--out', 'refused.png'], 'http://127.0.0.1:9/nothing-listens-here');
    assert.equal(refused.code, 2);
    assert.match(refused.stdout, /^FAIL refused\.png \(cannot open http:\/\/127\.0\.0\.1:9\/nothing-listens-here: net::ERR_/);
  });

  test('native only: the browser and its profile go when dfw is killed mid-run (SIGTERM, SIGKILL)', async () => {
    // A server that accepts and never answers: the screenshot waits on it until dfw is killed.
    const stall = net.createServer(() => {});
    await new Promise((r) => stall.listen(0, '127.0.0.1', r));
    const until = async (done, ms = 15_000) => {
      for (const end = Date.now() + ms; Date.now() < end;) {
        if (done()) return true;
        await new Promise((r) => setTimeout(r, 50));
      }
      return done();
    };
    try {
      for (const signal of ['SIGTERM', 'SIGKILL']) {
        const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-golden-kill-')));
        const profiles = () => fs.readdirSync(tmp).filter((f) => f.startsWith('dfw-browser-'));
        const browsers = () => spawnSync('pgrep', ['-f', `user-data-dir=${tmp}/dfw-browser-`], { encoding: 'utf8' }).stdout.trim();
        const dfw = spawn(
          nativeBinary(),
          [
            'shoot',
            '--root',
            tmp,
            '--url',
            `http://127.0.0.1:${stall.address().port}/`,
            '--bp',
            'desktop',
            '--out',
            path.join(tmp, 'never.png'),
          ],
          {
            env: { ...process.env, TMPDIR: tmp, DFW_HOME: path.join(tmp, 'home'), DFW_PLUGIN_ROOT: path.join(REPO, 'core') },
            stdio: 'ignore',
          },
        );
        try {
          assert.ok(await until(() => profiles().length === 1 && browsers() !== ''), 'the browser started');
          dfw.kill(signal);
          assert.ok(await until(() => browsers() === ''), `${signal}: browser processes gone`);
          assert.ok(await until(() => profiles().length === 0), `${signal}: profile removed`);
        } finally {
          dfw.kill('SIGKILL');
          await until(() => browsers() === '' && profiles().length === 0);
          fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5 });
        }
      }
    } finally {
      stall.close();
    }
  });

  test('screens of the design, served by a running Studio', () => {
    const project = path.join(REPO, 'tests', 'fixtures', 'penpot', 'project');
    const studio = (root, tmp, sub) => {
      const env = {
        ...process.env,
        DFW_HOME: path.join(tmp, 'home', 'dfw-home'),
        DFW_PLUGIN_ROOT: path.join(REPO, 'core'),
        CLAUDE_PROJECT_DIR: root,
        DFW_NOW: NOW,
      };
      const r = spawnSync(nativeBinary(), ['studio', sub], { cwd: root, env, encoding: 'utf8', timeout: 30_000 });
      assert.equal(r.status, 0, r.stderr);
    };
    for (const flags of [
      [],
      ['--page', 'stock', '--bp', 'mobile', '--viewport'],
      ['--screen', 'items', '--variant', 'a', '--states', '--themes', '--bp', 'desktop'],
      ['--system'],
      ['--selector', 'body', '--bp', 'mobile'],
      ['--screen', 'nope'],
      ['--page', 'nope'],
    ]) {
      const r = run2(['shoot', ...flags], {
        project,
        state: MINIMAL_STATE,
        timeout: 180_000,
        env: browserConfig,
        setup: (root, tmp) => studio(root, tmp, 'start'),
        after: ({ root, tmp }) => {
          studio(root, tmp, 'stop');
          return Object.fromEntries(
            Object.entries(pixels(path.join(root, '.dfw', 'shots'))).map(([file, info]) => [
              file,
              info.error ? info : `${info.width}x${info.height}`,
            ]),
          );
        },
      });
      // Compared: exit code, stdout, stderr, the files written and their decoded sizes.
      const now = { code: r.native.code, stdout: r.native.stdout, stderr: r.native.stderr, extra: r.native.extra };
      const want = expected(now);
      // The Design System page is long text: its full-page height follows the platform's fonts
      // (on Linux two more lines wrap than on macOS), so 2 % may differ. Its width and every other size compare exactly.
      for (const [file, size] of Object.entries(now.extra)) {
        const [w, h] = String(size).split('x').map(Number);
        const [ww, wh] = String(want.extra?.[file]).split('x').map(Number);
        if (file.startsWith('v1/_system__') && w === ww && Math.abs(h - wh) <= wh * 0.02) now.extra[file] = want.extra[file];
      }
      assert.deepEqual(now, want, flags.join(' '));
      assert.deepEqual(r.native.leftovers, []);
      if (!flags.length) {
        assert.equal(r.native.stdout, 'ok   .dfw/shots/v1/items__a__desktop.png\nok   .dfw/shots/v1/items__a__mobile.png\n');
        assert.deepEqual(Object.keys(r.native.extra).sort(), ['v1/items__a__desktop.png', 'v1/items__a__mobile.png']);
      }
      if (flags[0] === '--system') assert.equal(r.native.stdout, 'ok   .dfw/shots/v1/_system__desktop.png\n');
      if (flags.includes('nope')) assert.equal(r.native.stderr, 'Nothing to screenshot (check --screen/--variant/--bp).\n');
    }
  });

  test('without the Studio running, screens need --url', () => {
    const r = run2(['shoot'], { project: path.join(REPO, 'tests', 'fixtures', 'penpot', 'project'), state: MINIMAL_STATE });
    same(r, { stderr: true });
    assert.equal(r.native.stderr, 'Start the studio first (dfw studio start) or pass --url.\n');
  });
});
