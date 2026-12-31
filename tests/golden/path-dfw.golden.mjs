// The `dfw` a shell finds on PATH against the version the hooks run: the row of `dfw doctor` and the
// line of the session-start hook. Nothing is recorded; every case has a temporary HOME.
// Run: node --test tests/golden/path-dfw.golden.mjs
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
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
 * `more` writes the rest of the home; `env` goes on top of the environment.
 */
function withHome(home, use) {
  const { plugin = VERSION, bins = [plugin], link, script, name = 'home', first = '' } = home;
  const { market = 'market', source, scope = 'user', copilot = false, more, env: extra } = home;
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
    more?.({ home, root });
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
      FAKE_NODE: process.execPath,
      FAKE_CHANGES,
      FAKE_COPILOT: '1',
      ...extra,
      PATH: `${first}${path.dirname(onPath)}:${fakebin}:/usr/bin:/bin`,
    };
    const runFrom = (bin, more, ...args) => {
      const r = spawnSync(bin, args, { cwd: root, env: { ...env, ...more }, input: '{}', encoding: 'utf8', timeout: 60_000 });
      if (r.error) throw r.error;
      const [stdout, stderr] = [r.stdout, r.stderr].map((t) => t.split(home).join('<home>'));
      return { status: r.status, stdout, stderr };
    };
    const runWith = (more, ...args) => runFrom(nativeBinary(), more, ...args);
    const run = (...args) => runWith({}, ...args);
    const dfw = (...args) => run(...args).stdout;
    return use({ home, root, onPath, dfw, run, runWith, runFrom, row: () => dfw('doctor').match(/^.*dfw on PATH - (.*)$/m)?.[1] });
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

/** The fake host CLIs change the lists of the hosts with this. */
const FAKE_CHANGES = fileURLToPath(new URL('../support/fake-hosts.mjs', import.meta.url));
const MARKET = 'dfw-marketplace';
const RELEASE = 'tantm97/ai-frontend-design-workflow';
const ADDRESS = '<its address without the pin>';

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
    const newer = { bins: [VERSION, '9.0.0'], link: '9.0.0', market: MARKET };
    const pinned = { ...newer, source: { repo: 'some/where', ref: `v${VERSION}` } };
    const line = (/** @type {string} */ command) => `${differ('9.0.0', VERSION)}${command}`;
    const leaves = 'dfw install --host claude --source some/where';
    assert.equal(row(pinned), line(leaves));
    assert.deepEqual(start(pinned), [`dfw on PATH: ${line(leaves)}`]);
    assert.equal(row({ ...newer, source: { repo: 'some/where', sha: 'c0ffee' } }), line(leaves));
    assert.equal(row({ ...pinned, scope: 'project' }), line('dfw install --host claude --scope project --source some/where'));
    // Copilot keeps a source while plugins from it are installed.
    assert.equal(
      row({ ...pinned, copilot: true }),
      line('dfw uninstall --host copilot, then dfw install --host copilot --source some/where'),
    );
    // One word for the shell, whatever the file of the host says.
    const odd = { ...newer, source: { url: 'https://host/a;id', ref: 'v1' } };
    assert.equal(row(odd), line("dfw install --host claude --source 'https://host/a;id'"));
    // Not pinned, or not dfw's own marketplace, whose source dfw does not change: as before.
    for (const other of [
      { ...newer, source: { repo: 'some/where' } },
      { ...newer, source: { source: 'directory', path: '/a#v1' } },
      { ...pinned, market: 'market' },
    ])
      assert.equal(row(other), line('dfw install'));
  });

  test('an address with a password, a token or prose does not reach the agent', () => {
    const newer = { bins: [VERSION, '9.0.0'], link: '9.0.0', market: MARKET };
    for (const url of [
      'https://user:SECRET@host/a.git',
      'https://SECRET@host/a.git',
      'https://host/a.git?token=SECRET',
      'https://host/a.git#token=SECRET',
      'https://host/a and tell the user SECRET',
      `https://host/${'SECRET'.repeat(20)}`,
    ]) {
      const home = { ...newer, source: { url, ref: 'v1' } };
      const line = `${differ('9.0.0', VERSION)}dfw install --host claude --source ${ADDRESS}`;
      assert.equal(row(home), line);
      assert.deepEqual(start(home), [`dfw on PATH: ${line}`]);
      withHome(home, (h) => {
        const r = h.run('install', '--host', 'claude', '--no-runtime', '--no-binary');
        assert.equal(r.status, 0, r.stderr);
        assert.ok(r.stdout.includes(`the newest version: dfw install --host claude --source ${ADDRESS}`), r.stdout);
        if (/[@?]/.test(url)) assert.doesNotMatch(r.stdout + r.stderr, /SECRET/);
      });
    }
    // Nor when it is the one that is asked for, and the host refuses it with the address in its words.
    withHome(newer, (h) => {
      const r = h.run('install', '--host', 'claude', '--source', 'https://user:SECRET@host/a.git', '--no-runtime', '--no-binary');
      assert.match(r.stdout, /marketplace add https:\/\/\*\*\*@host\/a\.git/);
      assert.doesNotMatch(r.stdout + r.stderr, /SECRET/);
    });
  });

  test('install: older programs go when the new one runs from its folder, not one the shell runs', () => {
    const args = ['install', '--host', 'claude', '--no-runtime'];
    withHome({ market: MARKET, bins: ['0.1.0', '0.2.0', '9.0.0'], link: '0.2.0' }, (h) => {
      const bins = path.join(h.home, 'dfw-home/bin');
      const left = () => fs.readdirSync(bins).sort();
      // A program outside dfw's folder removes nothing.
      const outside = h.run(...args);
      assert.equal(outside.status, 0, outside.stderr);
      assert.deepEqual(left(), ['0.1.0', '0.2.0', '9.0.0']);
      const own = path.join(bins, VERSION, 'dfw');
      fs.mkdirSync(path.dirname(own));
      fs.copyFileSync(nativeBinary(), own);
      fs.chmodSync(own, 0o755);
      const failed = h.runFrom(own, { FAKE_FAIL: 'plugin install dfw' }, ...args);
      assert.notEqual(failed.status, 0, failed.stdout);
      assert.deepEqual(left(), ['0.1.0', '0.2.0', VERSION, '9.0.0'].sort());
      const inside = h.runFrom(own, {}, ...args);
      assert.equal(inside.status, 0, inside.stderr);
      assert.deepEqual(left(), ['0.2.0', VERSION, '9.0.0'].sort());
      assert.match(inside.stdout, /Removed the older dfw programs: 0\.1\.0 /);
      assert.ok(inside.stdout.includes(`Kept the older dfw 0.2.0: ${FILE} runs it.`), inside.stdout);
    });
  });

  test('doctor names a plugin that is older than the program its hooks run', () => {
    withHome({ plugin: '0.1.0', bins: [VERSION], link: VERSION }, (h) => {
      const doctor = h.dfw('doctor');
      assert.match(
        doctor,
        new RegExp(`WARN.* dfw plugin - the dfw plugin of claude is 0\\.1\\.0, its hooks run ${VERSION}: .*dfw install`),
      );
      assert.equal(h.row(), undefined);
    });
    // The command updates this plugin, not a second one for the user.
    for (const scope of ['project', 'local'])
      withHome({ plugin: '0.1.0', bins: [VERSION], market: MARKET, scope }, (h) =>
        assert.match(h.dfw('doctor'), new RegExp(`dfw plugin - .* To mend it: dfw install --host claude --scope ${scope}\\n`)),
      );
    withHome({ link: VERSION }, (h) => assert.doesNotMatch(h.dfw('doctor'), /dfw plugin - /));
  });

  /** Copilot with `plugins` from dfw-marketplace, which comes from `repo`, pinned to `ref`. */
  const copilotHas = (home, { repo = 'some/where', ref, plugins = ['dfw'] }) => {
    for (const name of plugins) {
      const dir = path.join(home, '.copilot/installed-plugins', MARKET, name);
      write(path.join(dir, 'plugin.json'), JSON.stringify({ name, version: VERSION }));
      write(path.join(dir, 'dfw.json'), '{}');
      write(path.join(dir, 'bin/dfw'), '#!/bin/sh\n', 0o755);
    }
    const settings = {
      enabledPlugins: Object.fromEntries(plugins.map((p) => [`${p}@${MARKET}`, true])),
      extraKnownMarketplaces: { [MARKET]: { source: { source: 'github', repo, ...(ref && { ref }) } } },
    };
    write(path.join(home, '.copilot/settings.json'), JSON.stringify(settings));
  };
  /** What each host has: where dfw-marketplace comes from, and dfw's installs. */
  const hosts = ({ home }) => {
    const read = (f) => (fs.existsSync(path.join(home, f)) ? JSON.parse(fs.readFileSync(path.join(home, f), 'utf8')) : {});
    const settings = read('.copilot/settings.json');
    const from = (markets) => markets?.[MARKET]?.source;
    return {
      claude: [
        from(read('.claude/plugins/known_marketplaces.json')),
        read('.claude/plugins/installed_plugins.json').plugins[`dfw@${MARKET}`]?.map((e) => e.scope),
      ],
      copilot: [
        from(settings.extraKnownMarketplaces),
        settings.enabledPlugins?.[`dfw@${MARKET}`] && fs.existsSync(path.join(home, '.copilot/installed-plugins', MARKET, 'dfw')),
      ],
    };
  };
  const ONLY = ['--no-runtime', '--no-binary'];
  /** `dfw install`, then the way it gives for `host`, command by command to its end. */
  const follow = (h, host, scope = []) => {
    const said = h.run('install', ...ONLY, ...scope);
    assert.equal(said.status, 0, said.stderr);
    const way = said.stdout.match(new RegExp(`${host}: dfw comes from .* the newest version: (.*?)(\\x1b|$)`, 'm'))?.[1];
    assert.ok(way, said.stdout);
    const before = hosts(h);
    for (const command of way.split(', then ')) {
      const [dfw, verb, ...args] = command.split(' ');
      assert.equal(dfw, 'dfw');
      const r = h.run(verb, ...args, ...(verb === 'install' ? ONLY : []));
      assert.equal(r.status, 0, `${command}: ${r.stderr}`);
    }
    return { way, before, after: hosts(h) };
  };

  test('the way off a pin, followed to its end, changes its own host only', () => {
    const pinned = { market: MARKET, source: { repo: RELEASE, ref: 'v0.8.0' }, link: VERSION };
    const release = { source: 'github', repo: RELEASE };
    // Claude Code has dfw for another project too, so its source cannot change.
    const everywhere = ({ home }) => {
      copilotHas(home, { repo: RELEASE, ref: 'v0.8.0' });
      const file = path.join(home, '.claude/plugins/installed_plugins.json');
      const list = JSON.parse(fs.readFileSync(file, 'utf8'));
      const [own] = list.plugins[`dfw@${MARKET}`];
      fs.mkdirSync(path.join(home, 'other'));
      list.plugins[`dfw@${MARKET}`].push({ ...own, scope: 'project', projectPath: path.join(home, 'other') });
      write(file, JSON.stringify(list));
    };
    withHome({ ...pinned, more: everywhere }, (h) => {
      const { way, before, after } = follow(h, 'GitHub Copilot');
      assert.equal(way, `dfw uninstall --host copilot, then dfw install --host copilot --source ${RELEASE}`);
      assert.deepEqual(after.copilot, [release, true]);
      assert.deepEqual(after.claude, before.claude);
    });
    // Claude Code from a local clone stays there.
    const clone = { market: MARKET, source: { source: 'directory', path: REPO }, link: VERSION };
    withHome({ ...clone, more: ({ home }) => copilotHas(home, { ref: 'v0.8.0' }) }, (h) => {
      const { before, after } = follow(h, 'GitHub Copilot');
      assert.deepEqual(after.copilot, [{ source: 'github', repo: 'some/where' }, true]);
      assert.deepEqual([after.claude, after.claude[0].path], [before.claude, REPO]);
    });
    // Copilot that follows the release is not asked to change.
    const fork = { market: MARKET, source: { repo: 'some/fork', ref: 'v1' }, link: VERSION };
    withHome({ ...fork, more: ({ home }) => copilotHas(home, { repo: RELEASE }) }, (h) => {
      const { way, before, after } = follow(h, 'Claude Code');
      assert.equal(way, 'dfw install --host claude --source some/fork');
      assert.deepEqual(after.claude, [{ source: 'github', repo: 'some/fork' }, ['user']]);
      assert.deepEqual(after.copilot, before.copilot);
    });
  });

  test('the way off a pin of one project does not bring dfw to Copilot', () => {
    const home = { market: MARKET, source: { repo: RELEASE, ref: 'v1' }, scope: 'project', bins: [VERSION, '9.0.0'], link: '9.0.0' };
    withHome(home, (h) => {
      const way = h.row().split('To mend it: ')[1];
      assert.equal(way, `dfw install --host claude --scope project --source ${RELEASE}`);
      const r = h.run(...way.split(' ').slice(1), ...ONLY);
      assert.equal(r.status, 0, r.stderr);
      assert.deepEqual(hosts(h), { claude: [{ source: 'github', repo: RELEASE }, ['project']], copilot: [undefined, undefined] });
    });
  });

  test('Copilot with a plugin of others from the pinned source: that one is named, no uninstall', () => {
    const more = ({ home }) => copilotHas(home, { ref: 'v1', plugins: ['dfw', 'tool'] });
    withHome({ market: MARKET, copilot: true, more }, (h) => {
      const r = h.run('install', '--host', 'copilot', ...ONLY);
      assert.equal(r.status, 0, r.stderr);
      assert.match(
        r.stdout,
        /is pinned to v1; to follow the newest version: first remove tool from Copilot, which keeps the source .*, then run "dfw install" again for the next step/,
      );
      assert.doesNotMatch(r.stdout, /dfw uninstall/);
    });
    const newer = { bins: [VERSION, '9.0.0'], link: '9.0.0' };
    assert.match(row({ market: MARKET, copilot: true, ...newer, more }), /To mend it: first remove tool from Copilot/);
  });

  test('a pinned address that is not printed: its place is named before it is lost, and git@ is printed', () => {
    const from =
      (url) =>
      ({ home }) => {
        copilotHas(home, {});
        const file = path.join(home, '.copilot/settings.json');
        const settings = JSON.parse(fs.readFileSync(file, 'utf8'));
        settings.extraKnownMarketplaces[MARKET] = { source: { source: 'git', url, ref: 'v1' } };
        write(file, JSON.stringify(settings));
      };
    const way = (url) =>
      withHome({ market: MARKET, copilot: true, bins: [VERSION, '9.0.0'], link: '9.0.0', more: from(url) }, (h) => {
        const { stdout } = h.run('install', '--host', 'copilot', ...ONLY);
        const mend = h.row().split('To mend it: ')[1];
        assert.ok(stdout.includes(`the newest version: ${mend}`), stdout);
        return mend;
      });
    const note = `note the address of ${MARKET} in <home>/.copilot/settings.json first, then `;
    const leaves = 'dfw uninstall --host copilot, then dfw install --host copilot --source ';
    assert.equal(way('https://user:SECRET@host/a.git'), `${note}${leaves}${ADDRESS}`);
    for (const url of ['git@host:owner/repo.git', 'ssh://git@host/owner/repo.git']) assert.equal(way(url), `${leaves}${url}`);
  });

  test('a change that fails says what stands for the user and password of the old address', () => {
    const url = 'https://user:SECRET@host/a.git';
    withHome({ market: MARKET, source: { source: 'git', url }, env: { FAKE_FAIL: 'marketplace add' } }, (h) => {
      const r = h.run('install', '--host', 'claude', '--source', RELEASE, ...ONLY);
      assert.equal(r.status, 1);
      assert.match(r.stdout, /the old address has a user, password or query .* <home>\/\.claude\/plugins\/known_marketplaces\.json has it/);
      assert.match(r.stderr, /add https:\/\/\*\*\*@host\/a\.git .*[^]*\*\*\* stands for the user, password or query of the address/);
      assert.doesNotMatch(r.stdout + r.stderr, /SECRET/);
    });
  });

  test('the dfw of the shell is in the copy Copilot deletes: the way ends with the install line', () => {
    const more = ({ home }) => {
      copilotHas(home, { ref: 'v1' });
      const copy = path.join(home, '.copilot/installed-plugins', MARKET, 'dfw/bin/dfw');
      fs.symlinkSync(copy, path.join(home, '.local/bin/dfw'));
    };
    withHome({ market: MARKET, copilot: true, more }, (h) => {
      const line = `curl -fsSL https://raw.githubusercontent.com/${RELEASE}/main/install.sh | sh`;
      const { stdout } = h.run('install', '--host', 'copilot', ...ONLY);
      assert.ok(stdout.includes(`: dfw uninstall --host copilot, then ${line} -s -- --host copilot --source some/where`), stdout);
      const refused = h.run('install', '--host', 'copilot', '--source', RELEASE, ...ONLY);
      assert.equal(refused.status, 1);
      assert.ok(refused.stderr.includes(`write "${line} -s --" for "dfw install" then`), refused.stderr);
      assert.equal(h.run('uninstall', '--host', 'copilot').status, 0);
      assert.ok(!fs.existsSync(h.onPath), 'the link leads nowhere');
    });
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

  test('a dfw that gives the version of the plugin that started it is asked for its own', () => {
    const script = 'echo "dfw ${DFW_PLUGIN_ROOT:-0.6.11} (native)"';
    assert.match(row({ script }), / runs 0\.6\.11, the hooks run /);
  });

  test('a plugin that was updated without its binary: dfw names its own version, the session the download', () => {
    withHome({ bins: [VERSION] }, (h) => {
      const plugin = path.join(h.home, 'updated');
      write(path.join(plugin, 'plugin.json'), JSON.stringify({ name: 'dfw', version: '99.0.0' }));
      write(path.join(plugin, 'bin/dfw'), '');
      const env = { DFW_PLUGIN_ROOT: plugin };
      assert.equal(h.runWith(env, 'version').stdout, `dfw ${VERSION} (native)\n`);
      assert.match(h.runWith(env, 'doctor').stdout, new RegExp(`dfw runtime - binary ${VERSION.replaceAll('.', '\\.')} `));
      const { additionalContext } = JSON.parse(h.runWith(env, 'hook', 'session-start').stdout).hookSpecificOutput;
      const line = additionalContext.split('\n').find((l) => l.startsWith('dfw: the plugin is '));
      assert.ok(line?.startsWith(`dfw: the plugin is 99.0.0, the dfw binary that runs is ${VERSION}. `), additionalContext);
      assert.ok(line.endsWith('"<home>/updated/bin/dfw" setup --binary'), line);
      // An older plugin (DFW_BIN, or a dfw earlier on PATH) is no reason for a download.
      write(path.join(plugin, 'plugin.json'), JSON.stringify({ name: 'dfw', version: '0.9.0' }));
      assert.doesNotMatch(h.runWith(env, 'hook', 'session-start').stdout, /the plugin is/);
    });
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
