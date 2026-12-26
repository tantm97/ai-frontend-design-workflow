// The `dfw` a shell finds on PATH against the version the hooks run: the row of `dfw doctor` and the
// line of the session-start hook. Nothing is recorded; every case has a temporary HOME.
// Run: node --test tests/golden/path-dfw.golden.mjs
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { REPO, MINIMAL_STATE, nativeBinary, skipReason } from './harness.mjs';
import { writeFakes } from '../support/fake-hosts.mjs';

const VERSION = JSON.parse(fs.readFileSync(path.join(REPO, 'core', 'manifest.json'), 'utf8')).version;
const posix = process.platform === 'win32' ? 'links and sh scripts' : false;

function write(file, text, mode = 0o644) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text, { mode });
}

/**
 * A home where Claude Code has dfw `plugin`, dfw's folder has the binaries `bins`, and
 * `~/.local/bin/dfw` is a link to the binary `link`, or the sh script `script`. The marketplace
 * `market` comes from `source`, the plugin is installed for `scope`; `copilot` has it, not Claude Code.
 */
function withHome(home, use) {
  const { plugin = VERSION, bins = [plugin], link, script, name = 'home', first = '' } = home;
  const { market = 'market', source, scope = 'user', copilot = false } = home;
  const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-path-')));
  try {
    const home = path.join(tmp, name);
    const known = source && { [market]: { source: { source: 'github', ...source } } };
    const root = path.join(tmp, 'project');
    const dir = copilot
      ? path.join(home, '.copilot/installed-plugins', market, 'dfw')
      : path.join(home, '.claude/plugins/cache', market, 'dfw', plugin);
    write(path.join(dir, copilot ? 'plugin.json' : '.claude-plugin/plugin.json'), JSON.stringify({ name: 'dfw', version: plugin }));
    write(path.join(dir, 'dfw.json'), '{}');
    if (copilot) {
      write(path.join(dir, 'bin/dfw'), '#!/bin/sh\n', 0o755);
      const enabledPlugins = { [`dfw@${market}`]: true };
      write(path.join(home, '.copilot/settings.json'), JSON.stringify({ enabledPlugins, extraKnownMarketplaces: known }));
    } else {
      const entry = { scope, installPath: dir, version: plugin, ...(scope !== 'user' && { projectPath: root }) };
      write(
        path.join(home, '.claude/plugins/installed_plugins.json'),
        JSON.stringify({ version: 2, plugins: { [`dfw@${market}`]: [entry] } }),
      );
      if (known) write(path.join(home, '.claude/plugins/known_marketplaces.json'), JSON.stringify(known));
    }
    for (const v of bins) write(path.join(home, 'dfw-home/bin', v, 'dfw'), 'binary', 0o755);
    const onPath = path.join(home, '.local/bin/dfw');
    fs.mkdirSync(path.dirname(onPath), { recursive: true });
    if (link) fs.symlinkSync(path.join(home, 'dfw-home/bin', link, 'dfw'), onPath);
    if (script) write(onPath, `#!/bin/sh\n${script}\n`, 0o755);
    write(path.join(root, '.dfw/state.json'), JSON.stringify(MINIMAL_STATE));
    const fakebin = path.join(tmp, 'fakebin');
    writeFakes(fakebin);
    const env = {
      ...process.env,
      HOME: home,
      CLAUDE_CONFIG_DIR: path.join(home, '.claude'),
      COPILOT_HOME: path.join(home, '.copilot'),
      DFW_HOME: path.join(home, 'dfw-home'),
      DFW_PROJECT_DIR: root,
      DFW_PLUGIN_ROOT: path.join(REPO, 'core'),
      DFW_TELEMETRY: 'off',
      FAKE_LOG: path.join(tmp, 'calls'),
      FAKE_LIST: '[]',
      PATH: `${first}${path.dirname(onPath)}:${fakebin}:/usr/bin:/bin`,
    };
    const dfw = (...args) => {
      const r = spawnSync(nativeBinary(), args, { cwd: root, env, input: '{}', encoding: 'utf8', timeout: 60_000 });
      if (r.error) throw r.error;
      return r.stdout.split(home).join('<home>');
    };
    return use({ home, root, onPath, dfw, row: () => dfw('doctor').match(/^.*dfw on PATH - (.*)$/m)?.[1] });
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

const row = (home) => withHome(home, (h) => h.row());
const start = (home) =>
  withHome(home, (h) => {
    const context = JSON.parse(h.dfw('hook', 'session-start')).hookSpecificOutput.additionalContext;
    return context.split('\n').filter((l) => l.startsWith('dfw on PATH: '));
  });
const FILE = '<home>/.local/bin/dfw';
const differ = (is, wanted) =>
  `${FILE} runs ${is}, the hooks run ${wanted}: commands typed in a shell run another version than the hooks and may record approvals in another form. To mend it: `;

describe('the dfw on PATH against the hooks', { skip: skipReason() || posix }, () => {
  test('an older link: both versions and the command that mends it', () => {
    const older = { bins: ['0.1.0', VERSION], link: '0.1.0' };
    const line = `${differ('0.1.0', VERSION)}ln -sf '<home>/dfw-home/bin/${VERSION}/dfw' '${FILE}'`;
    assert.equal(row(older), line);
    assert.deepEqual(start(older), [`dfw on PATH: ${line}`]);
    assert.match(row({ plugin: '9.0.0', bins: ['0.1.0', '9.0.0'], link: '0.1.0' }), /the hooks run 9\.0\.0: /);
  });

  test('the command works in a home with a space, a quote, $ and a backtick', () => {
    withHome({ bins: ['0.1.0', VERSION], link: '0.1.0', name: 'it\'s $HOME `id` "x"' }, (h) => {
      const command = h.row().split('To mend it: ')[1].split('<home>').join(h.home.split("'").join("'\\''"));
      assert.equal(spawnSync('/bin/sh', ['-c', command], { encoding: 'utf8' }).stderr, '');
      assert.equal(fs.readlinkSync(h.onPath), path.join(h.home, 'dfw-home/bin', VERSION, 'dfw'));
      assert.equal(h.row(), undefined);
    });
  });

  test('a newer link: dfw install', () => {
    assert.equal(row({ bins: [VERSION, '9.0.0'], link: '9.0.0' }), `${differ('9.0.0', VERSION)}dfw install`);
  });

  test('a newer link and a plugin from a pinned source: the command that leaves the pin', () => {
    const newer = { bins: [VERSION, '9.0.0'], link: '9.0.0', market: 'dfw-marketplace' };
    const pinned = { ...newer, source: { repo: 'some/where', ref: `v${VERSION}` } };
    const line = (/** @type {string} */ command) => `${differ('9.0.0', VERSION)}${command}`;
    const leaves = 'dfw install --source some/where';
    assert.equal(row(pinned), line(leaves));
    assert.deepEqual(start(pinned), [`dfw on PATH: ${line(leaves)}`]);
    assert.equal(row({ ...newer, source: { repo: 'some/where', sha: 'c0ffee' } }), line(leaves));
    assert.equal(row({ ...pinned, scope: 'project' }), line('dfw install --scope project --source some/where'));
    // Copilot keeps a source while plugins from it are installed.
    assert.equal(row({ ...pinned, copilot: true }), line(`dfw uninstall --host copilot, then ${leaves}`));
    // One word for the shell, whatever the file of the host says.
    const odd = { ...newer, source: { url: 'https://host/a b;id', ref: 'v1' } };
    assert.equal(row(odd), line("dfw install --source 'https://host/a b;id'"));
    // Not pinned, or not dfw's own marketplace, whose source dfw does not change: as before.
    for (const other of [
      { ...newer, source: { repo: 'some/where' } },
      { ...newer, source: { source: 'directory', path: '/a#v1' } },
      { ...pinned, market: 'market' },
    ])
      assert.equal(row(other), line('dfw install'));
  });

  test('nothing to say when both run the same version', () => {
    for (const same of [{ link: VERSION }, {}]) {
      assert.equal(row(same), undefined);
      assert.deepEqual(start(same), []);
    }
    // The plugin's binary is not there: its launcher runs the newest one, as the shell does.
    assert.equal(row({ plugin: '9.0.0', bins: ['0.1.0', VERSION], link: VERSION }), undefined);
    assert.deepEqual(start({ plugin: '9.0.0', bins: ['0.1.0', VERSION], link: VERSION }), []);
  });

  test('another program: doctor asks it, the hook does not start it', () => {
    const ran = 'echo ran >> "$HOME/ran"';
    assert.match(
      row({ script: `${ran}; echo "dfw 0.4.0 (native)"` }),
      / runs 0\.4\.0, .* To mend it: remove or replace <home>\/\.local\/bin\/dfw$/,
    );
    withHome({ script: ran }, (h) => {
      assert.doesNotMatch(h.dfw('hook', 'session-start'), /dfw on PATH/);
      assert.ok(!fs.existsSync(path.join(h.home, 'ran')), 'not started');
    });
  });

  test('a program that gives no version gets a row', () => {
    for (const [script, says] of [
      ['exit 1', ''],
      ['echo hello', 'hello'],
      // Nothing of it reaches the terminal as a control character.
      ["printf 'he\\033[31mllo\\n'", 'he[31mllo'],
      // Nor one that is not seen: U+202E turns the order of the text round, U+200B has no width.
      ["printf 'he\\342\\200\\256l\\342\\200\\213lo\\n'", 'hello'],
      ['echo "dfw 0.8.0-rc.1"', 'dfw 0.8.0-rc.1'],
    ])
      assert.ok(row({ script })?.startsWith(`${FILE} gave no version (it printed "${says}") to "dfw version"`), script);
    assert.deepEqual(start({ script: 'echo hello' }), []);
  });

  test('a relative folder first on PATH: named, not started', () => {
    for (const [first, dir, shown] of [
      ['bin:', 'bin', 'bin'],
      [':', '.', ''],
    ]) {
      const home = { link: VERSION, first };
      withHome(home, (h) => {
        const inHere = path.join(h.root, dir, 'dfw');
        assert.equal(h.row(), undefined, 'no dfw in it');
        write(inHere, `#!/bin/sh\necho ran >> "$HOME/ran"\n`, 0o755);
        const line = `PATH has the relative folder "${shown}" first, and here it holds a dfw: `;
        assert.ok(h.row()?.startsWith(line), h.row());
        assert.ok(h.dfw('hook', 'session-start').includes('dfw on PATH: PATH has the relative folder'));
        assert.ok(!fs.existsSync(path.join(h.home, 'ran')), 'not started');
      });
    }
  });

  test('a program that does not end costs doctor seconds, and gets a row', () => {
    const before = Date.now();
    assert.match(row({ script: 'sleep 30' }), /did not answer in 5 seconds to "dfw version"/);
    assert.ok(Date.now() - before < 14_000);
  });
});
