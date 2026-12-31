// @ts-check
// One user's path with the real dfw binary, through the entry points the hosts and users use:
// install.sh (Git Bash on Windows) against a local fake release, the hand-off to `dfw install` with
// fake host CLIs (`.cmd` shims on Windows), doctor, init, every hook of each host run through the
// exact command line of its generated hooks.json, the launchers with cmd.exe metacharacters, the
// Studio, lint, uninstall, and a second pass with the default homes. Every folder holds a space and
// a non-ASCII character. Runs on Linux, macOS and Windows (.github/workflows/validate.yml, job
// native) and against each release binary (release-binaries.yml).
//
// Binary: DFW_SMOKE_BIN, else native/target/debug/dfw(.exe). Missing: fails under CI or
// DFW_REQUIRE_BIN=1, else skips with the reason.
//
// Shell strings: the hook steps hand bash, PowerShell or cmd.exe one command line, the host's own
// text from hooks.json (or, for cmd.exe, a fixed line). That is what is under test; paths reach a
// line only through environment variables (the Known exception for tests/smoke under
// process-and-io.md P1 and javascript.md J7, J11). Every program is still started with an argument
// array, through run() below.
import { describe, test, after } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { assetName, writeFakeCurl, writeRelease } from '../support/fake-release.mjs';
import { callsOf } from '../support/fake-hosts.mjs';
import { WINDOWS, smokeEnv, systemTools } from '../support/smoke-env.mjs';

const SELF = fileURLToPath(import.meta.url);
const REPO = path.resolve(path.dirname(SELF), '..', '..');
const EXE = WINDOWS ? '.exe' : '';
const BIN = path.resolve(process.env.DFW_SMOKE_BIN || path.join(REPO, 'native', 'target', 'debug', `dfw${EXE}`));
const NO_BIN = `no dfw binary at ${BIN}: build it (cd native && cargo build) or set DFW_SMOKE_BIN`;
if (!fs.existsSync(BIN) && (process.env.CI || process.env.DFW_REQUIRE_BIN === '1')) throw new Error(NO_BIN);
const skip = fs.existsSync(BIN) ? false : NO_BIN;

const PLUGIN_SRC = path.join(REPO, 'plugins', 'dfw');
const VERSION = JSON.parse(fs.readFileSync(path.join(PLUGIN_SRC, 'plugin.json'), 'utf8')).version;
const HOOKS = path.join(REPO, 'tests', 'fixtures', 'hooks');
/** The Studio's health route (studio::paths::PING; core/studio/shared/paths.js has no entry). */
const PING = '/__dfw/api/ping';
const DEADLINE_MS = 10_000;
const SPAWN_MS = 60_000;
const MARKET_PLUGIN = 'dfw@dfw-marketplace';
/** The launcher's line when no binary is installed and a hook runs (core/bin/dfw, dfw.cmd). */
const HOOK_SKIPPED = /dfw: hook skipped, the dfw binary is not installed/;

/**
 * Starts a program with an argument array and a deadline; the only spawn of this file.
 * @param {string} file
 * @param {string[]} args
 * @param {{ env: Record<string, string>, cwd?: string, input?: string, timeoutMs?: number, verbatim?: boolean }} opts
 */
function run(file, args, { env, cwd, input, timeoutMs = SPAWN_MS, verbatim = false }) {
  const r = spawnSync(file, args, {
    env,
    cwd,
    input: input ?? '',
    encoding: 'utf8',
    timeout: timeoutMs,
    windowsVerbatimArguments: verbatim,
  });
  if (r.error) throw r.error;
  return { code: r.status, stdout: r.stdout, stderr: r.stderr };
}

const tools = systemTools();
const base = path.join(fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-smoke-'))), 'dfw smoke ü');
const ROOT = path.join(base, 'pass1');
const PLUGIN = path.join(base, 'plugins dir ü', 'dfw');
const PROJECT = path.join(base, 'my project ü');
/** @type {Record<string, string>} */
let ENV = {};
/** @type {{ port: number, pid: number, env: Record<string, string> } | null} */
let studio = null;

/** `dfw <args>` through the plugin launcher: dfw.cmd from cmd.exe on Windows, bin/dfw elsewhere. */
function dfw(/** @type {string} */ line, { env = ENV, cwd = PROJECT, plugin = PLUGIN, input = '' } = {}) {
  if (WINDOWS) {
    const launcher = path.join(plugin, 'bin', 'dfw.cmd');
    const e = { ...env, DFW_SMOKE_LAUNCHER: launcher };
    const r = run(/** @type {string} */ (tools.cmd), ['/d', '/s', '/c', `""%DFW_SMOKE_LAUNCHER%" ${line}"`], {
      env: e,
      cwd,
      input,
      verbatim: true,
    });
    // cmd.exe says only "The system cannot find the path specified."; name what it could not find.
    if (r.code !== 0 && !fs.existsSync(launcher)) r.stderr += `(smoke: the launcher ${launcher} does not exist)\n`;
    if (r.code !== 0 && !fs.existsSync(cwd)) r.stderr += `(smoke: the working folder ${cwd} does not exist)\n`;
    return r;
  }
  return run(path.join(plugin, 'bin', 'dfw'), line.split(' '), { env, cwd, input });
}

/** `dfw <args>` through the sh launcher (Git Bash on Windows), the launcher path from the env. */
function dfwSh(/** @type {string} */ line, { env = ENV, cwd = PROJECT, plugin = PLUGIN, input = '' } = {}) {
  const e = { ...env, DFW_SMOKE_LAUNCHER: path.join(plugin, 'bin', 'dfw') };
  return run(tools.sh, ['-c', `"$DFW_SMOKE_LAUNCHER" ${line}`], { env: e, cwd, input });
}

/** A payload template of tests/fixtures/hooks with {{PROJECT}} filled into every string. */
function payload(/** @type {string} */ name, project = PROJECT) {
  const text = fs.readFileSync(path.join(HOOKS, `${name}.json`), 'utf8');
  if (name === 'broken') return text;
  /** @param {unknown} v @returns {unknown} */
  const fill = (v) => {
    if (typeof v === 'string') return v.replaceAll('{{PROJECT}}', project);
    if (Array.isArray(v)) return v.map(fill);
    if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, fill(x)]));
    return v;
  };
  return JSON.stringify(fill(JSON.parse(text)));
}

/** Locks the project's design as `dfw approve G2` does, or opens it again: only the fields the write gate reads. */
function lockDesign(/** @type {boolean} */ locked, project = PROJECT) {
  const file = path.join(project, '.dfw', 'state.json');
  const state = JSON.parse(fs.readFileSync(file, 'utf8'));
  state.design.locked = locked;
  fs.writeFileSync(file, JSON.stringify(state, null, 2));
}

/** The hooks.json of a host from a plugin folder. */
function hooksOf(/** @type {'claude' | 'copilot'} */ host, plugin = PLUGIN) {
  return JSON.parse(fs.readFileSync(path.join(plugin, 'hosts', host, 'hooks.json'), 'utf8')).hooks;
}

/** Claude Code's command line for `event`, and its timeout in ms. */
function claudeLine(/** @type {string} */ event, plugin = PLUGIN) {
  const h = hooksOf('claude', plugin)[event][0].hooks[0];
  return { line: /** @type {string} */ (h.command), timeoutMs: h.timeout * 1000 };
}

/** Copilot's command line for `event` in `shell` (the literal `bash` or `powershell` key). */
function copilotLine(/** @type {string} */ event, /** @type {'bash' | 'powershell'} */ shell, plugin = PLUGIN) {
  const h = hooksOf('copilot', plugin)[event][0];
  return { line: /** @type {string} */ (h[shell]), timeoutMs: h.timeoutSec * 1000 };
}

/**
 * Runs Claude Code's hook line for `event` as Claude Code does: under bash (Git Bash on Windows),
 * CLAUDE_PLUGIN_ROOT in the platform's own form, the payload on stdin, the project as cwd.
 */
function claudeHook(/** @type {string} */ event, /** @type {string} */ input, { env = ENV, plugin = PLUGIN, project = PROJECT } = {}) {
  const { line, timeoutMs } = claudeLine(event, plugin);
  const e = { ...env, CLAUDE_PLUGIN_ROOT: plugin, CLAUDE_PROJECT_DIR: project };
  return run(tools.bash, ['-c', line], { env: e, cwd: project, input, timeoutMs });
}

/**
 * Runs Copilot's hook line for `event`: its `bash` entry on Linux and macOS; on Windows its
 * `powershell` entry under `shell` (Windows PowerShell or pwsh). How Copilot itself starts the
 * powershell entry (executable, -Command, profile) is assumed from the hooks file's shape: not
 * verified against Copilot.
 */
function copilotHook(
  /** @type {string} */ event,
  /** @type {string} */ input,
  { env = ENV, plugin = PLUGIN, project = PROJECT, shell = tools.powershell, pluginRoot = /** @type {string | null} */ (plugin) } = {},
) {
  /** @type {Record<string, string>} */
  const e = { ...env };
  if (pluginRoot) e.PLUGIN_ROOT = pluginRoot;
  if (!WINDOWS) {
    const { line, timeoutMs } = copilotLine(event, 'bash', plugin);
    return run(tools.bash, ['-c', line], { env: e, cwd: project, input, timeoutMs });
  }
  const { line, timeoutMs } = copilotLine(event, 'powershell', plugin);
  return run(/** @type {string} */ (shell), ['-NoProfile', '-NonInteractive', '-Command', line], {
    env: e,
    cwd: project,
    input,
    timeoutMs,
  });
}

/**
 * The message of a failed exit-code assertion on a PowerShell hook line. Windows PowerShell 5.1
 * turns a native command's stderr line into a NativeCommandError record when stderr is piped,
 * sets $? to false, and `-Command` then exits 1 although dfw exited 0. The planned fix is
 * `; exit $LASTEXITCODE` at the end of every powershell entry (tasks.md 4.1).
 */
function psExit(/** @type {{ code: number | null, stdout: string, stderr: string }} */ r, /** @type {string} */ label) {
  const cause =
    r.code === 1 && r.stderr.includes('NativeCommandError')
      ? 'Windows PowerShell 5.1 made the launcher stderr line a NativeCommandError and -Command exited 1; fix: end each powershell entry with "; exit $LASTEXITCODE" (tasks.md 4.1). '
      : '';
  return `${label}: ${cause}${r.stdout}${r.stderr}`;
}

/** The answer of a PreToolUse hook as JSON, or null when it printed nothing. */
function answer(/** @type {string} */ stdout) {
  return stdout.trim() === '' ? null : JSON.parse(stdout);
}

/** Polls `check` until it is true or the deadline passes. */
async function until(/** @type {() => Promise<boolean> | boolean} */ check, /** @type {string} */ what) {
  const end = Date.now() + DEADLINE_MS;
  while (Date.now() < end) {
    if (await check()) return;
    await new Promise((r) => setTimeout(r, 100));
  }
  assert.fail(`not within ${DEADLINE_MS} ms: ${what}`);
}

/** The HTTP status of GET http://127.0.0.1:<port><path>, or null when nothing answers. */
function status(/** @type {number} */ port, /** @type {string} */ p) {
  return new Promise((resolve) => {
    const req = http.get({ host: '127.0.0.1', port, path: p, timeout: 1000 }, (res) => {
      res.resume();
      resolve(res.statusCode ?? null);
    });
    req.on('error', () => resolve(null));
    req.on('timeout', () => {
      req.destroy();
      resolve(null);
    });
  });
}

/** Whether a process with this id runs. */
function alive(/** @type {number} */ pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return /** @type {NodeJS.ErrnoException} */ (e).code === 'EPERM';
  }
}

/** A port nothing listens on. */
function freePort() {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.once('error', reject);
    s.listen(0, '127.0.0.1', () => {
      const port = /** @type {net.AddressInfo} */ (s.address()).port;
      s.close(() => resolve(port));
    });
  });
}

/**
 * Copies the plugin folder to `to` file by file and checks the copy is there. Not fs.cpSync: on
 * Windows (Node 22 in CI) it wrote a destination whose name holds "ü" somewhere else without an
 * error, so the plugin was missing at its path and every later step failed on it.
 */
function copyPlugin(/** @type {string} */ to) {
  const copy = (/** @type {string} */ from, /** @type {string} */ dest) => {
    fs.mkdirSync(dest, { recursive: true });
    for (const ent of fs.readdirSync(from, { withFileTypes: true })) {
      const src = path.join(from, ent.name);
      const out = path.join(dest, ent.name);
      if (ent.isDirectory()) copy(src, out);
      else {
        fs.copyFileSync(src, out);
        fs.chmodSync(out, fs.statSync(src).mode);
      }
    }
  };
  copy(PLUGIN_SRC, to);
  for (const file of ['plugin.json', path.join('bin', 'dfw'), path.join('bin', 'dfw.cmd'), path.join('hosts', 'claude', 'hooks.json')])
    assert.ok(fs.existsSync(path.join(to, file)), `the plugin copy has ${file} at ${to}`);
}

/** sha256 of every file under the project's design/ and .dfw/, by relative path. */
function projectHashes(project = PROJECT) {
  /** @type {Map<string, string>} */
  const out = new Map();
  const walk = (/** @type {string} */ dir) => {
    if (!fs.existsSync(dir)) return;
    for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, ent.name);
      if (ent.isDirectory()) walk(p);
      else out.set(path.relative(project, p), crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex'));
    }
  };
  walk(path.join(project, 'design'));
  walk(path.join(project, '.dfw'));
  return out;
}

/** The release binary in a fake release, and the fake curl that serves it, under `root`. */
function fakeRelease(/** @type {string} */ root) {
  const release = path.join(root, 'release');
  const arch = process.arch === 'arm64' ? 'arm64' : 'x64';
  writeRelease(release, assetName({ version: VERSION, os: process.platform, arch }), fs.readFileSync(BIN));
  writeFakeCurl(path.join(root, 'fakebin'), release);
}

/** install.sh, with the release binary served by a fake release, under sh (Git Bash on Windows). */
function installSh(/** @type {Record<string, string>} */ env, /** @type {string} */ root) {
  fakeRelease(root);
  return run(tools.sh, [path.join(REPO, 'install.sh'), '--no-runtime', '--host', 'all'], {
    env: { ...env, DFW_VERSION: VERSION },
    cwd: root,
  });
}

/** Lines of the fake host CLIs' calls log. */
function calls(root = ROOT) {
  const log = path.join(root, 'calls.log');
  return fs.existsSync(log) ? fs.readFileSync(log, 'utf8').replaceAll('\r\n', '\n').split('\n') : [];
}

/** On Windows, the argument lists one `.cmd` fake received, from its per-argument log. */
function argsOf(/** @type {string} */ cli, root = ROOT) {
  return callsOf(fs.readFileSync(path.join(root, 'args.log'), 'utf8'), cli);
}

after(async () => {
  // Stop the Studio whatever happened, wait until it is gone, only then remove the folder.
  if (studio) {
    const { port, pid, env } = studio;
    try {
      dfw('studio stop', { env });
    } catch {}
    try {
      await until(async () => (await status(port, PING)) === null && !alive(pid), 'the Studio is gone');
    } catch {}
  }
  fs.rmSync(path.dirname(base), { recursive: true, force: true });
});

describe('user flow smoke (install.sh, launchers, hook command lines, Studio)', { skip }, () => {
  test('every program of this file starts with a deadline (one spawn, with a timeout)', () => {
    const src = fs.readFileSync(SELF, 'utf8');
    const call = ['spawn', 'Sync('].join(''); // not written whole, so this line is not counted
    assert.equal(src.split(call).length - 1, 1, 'spawnSync is called in run() only');
    assert.match(src, /spawnSync\(file, args, \{[^}]*timeout: timeoutMs/);
  });

  test('the payload templates fill to JSON holding the project path', () => {
    for (const name of fs.readdirSync(HOOKS).filter((f) => f.endsWith('.json'))) {
      const id = name.replace(/\.json$/, '');
      const text = payload(id);
      if (id === 'broken') {
        assert.throws(() => JSON.parse(text), id);
        continue;
      }
      const v = JSON.parse(text);
      assert.equal(v.cwd, PROJECT, id);
      if (WINDOWS) assert.ok(text.includes('\\\\'), `${id} holds the backslash path`);
    }
  });

  test('setup: the plugin copied to a path with a space and ü; nothing named dfw on PATH', () => {
    fs.mkdirSync(PROJECT, { recursive: true });
    copyPlugin(PLUGIN);
    ENV = smokeEnv(ROOT);
    const r = run(tools.bash, ['-c', 'command -v dfw || echo none'], { env: ENV });
    assert.equal(r.stdout.trim(), 'none', `dfw resolves on the smoke PATH: ${r.stdout}`);
    if (WINDOWS) {
      const p = run(
        /** @type {string} */ (tools.powershell),
        ['-NoProfile', '-NonInteractive', '-Command', 'if (Get-Command dfw -ErrorAction SilentlyContinue) { "found" } else { "none" }'],
        {
          env: ENV,
        },
      );
      assert.equal(p.stdout.trim(), 'none', `dfw resolves in PowerShell: ${p.stdout}${p.stderr}`);
    }
  });

  test('install.sh installs the release binary and hands over to dfw install with the host CLIs', () => {
    const older = path.join(ENV.DFW_HOME, 'bin', '0.6.0');
    fs.mkdirSync(older, { recursive: true });
    fs.writeFileSync(path.join(older, `dfw${EXE}`), 'old');
    // Cursor's config names this one by its version.
    const served = path.join(ENV.DFW_HOME, 'bin', '0.6.1', `dfw${EXE}`);
    fs.mkdirSync(path.dirname(served), { recursive: true });
    fs.writeFileSync(served, 'old');
    const cursor = path.join(ROOT, 'home', '.cursor', 'mcp.json');
    fs.mkdirSync(path.dirname(cursor), { recursive: true });
    fs.writeFileSync(cursor, JSON.stringify({ mcpServers: { dfw: { command: served, args: ['mcp'] } } }));
    const r = installSh(ENV, ROOT);
    assert.equal(r.code, 0, `${r.stdout}\n${r.stderr}`);
    assert.match(r.stdout, /Removed the older dfw programs: 0\.6\.0 /);
    assert.match(r.stdout, /Kept the older dfw 0\.6\.1: .*mcp\.json runs it\. To let it go: dfw mcp install cursor/);
    assert.ok(fs.existsSync(served), 'the program of the MCP server stays');
    assert.equal(fs.existsSync(older), false, 'the older program is gone');
    const dest = path.join(ENV.DFW_HOME, 'bin', VERSION, `dfw${EXE}`);
    assert.ok(fs.existsSync(dest), `${dest} exists`);
    assert.match(r.stdout, /Claude Code/);
    assert.match(r.stdout, /GitHub Copilot/);
    const log = calls();
    const before = (/** @type {string} */ a, /** @type {string} */ b) => {
      const i = log.indexOf(a);
      assert.ok(i >= 0 && i < log.indexOf(b), `"${a}" before "${b}":\n${log.join('\n')}`);
    };
    before(
      'claude plugin marketplace add tantm97/ai-frontend-design-workflow --scope user',
      `claude plugin install ${MARKET_PLUGIN} --scope user`,
    );
    before('copilot plugin marketplace add tantm97/ai-frontend-design-workflow', `copilot plugin install ${MARKET_PLUGIN}`);
    if (WINDOWS) {
      // Argument boundaries through cmd.exe and the .cmd shims.
      assert.ok(
        argsOf('claude').some((a) => a.join('|') === `plugin|install|${MARKET_PLUGIN}|--scope|user`),
        JSON.stringify(argsOf('claude')),
      );
      assert.ok(
        argsOf('copilot').some((a) => a.join('|') === `plugin|install|${MARKET_PLUGIN}`),
        JSON.stringify(argsOf('copilot')),
      );
    }
    for (const launch of WINDOWS ? [dfw, dfwSh] : [dfw]) {
      const v = launch('version', { cwd: ROOT });
      assert.equal(v.code, 0, v.stderr);
      assert.equal(v.stdout.trim(), `dfw ${VERSION} (native)`);
    }
  });

  test('doctor shows the dfw runtime and both host CLIs', () => {
    const r = dfw('doctor', { cwd: ROOT });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /dfw runtime/);
    assert.match(r.stdout, /9\.9\.9 \(fake claude\)/);
    assert.match(r.stdout, /9\.9\.9 \(fake copilot\)/);
  });

  test('init in a project with a space and ü: the discovery phase', () => {
    const r = dfw('init --mode design');
    assert.equal(r.code, 0, r.stderr);
    const s = dfw('status --json');
    assert.equal(s.code, 0, s.stderr);
    assert.equal(JSON.parse(s.stdout).state.phase, 'discovery');
  });

  test('Claude Code: every hook line of its hooks.json, under bash', () => {
    const start = claudeHook('SessionStart', payload('claude-session-start'));
    assert.equal(start.code, 0, start.stderr);
    assert.match(start.stdout, /dfw: product=/);

    lockDesign(true);
    const locked = claudeHook('PreToolUse', payload('claude-pre-write-design'));
    lockDesign(false);
    assert.equal(locked.code, 0, locked.stderr);
    const deny = answer(locked.stdout);
    assert.equal(deny?.hookSpecificOutput?.permissionDecision, 'deny', locked.stdout);
    assert.match(deny.hookSpecificOutput.permissionDecisionReason, /design v1 is approved and locked/);

    const code = claudeHook('PreToolUse', payload('claude-pre-write-code'));
    assert.equal(code.code, 0, code.stderr);
    assert.doesNotMatch(code.stdout, /"deny"/);

    const design = claudeHook('PreToolUse', payload('claude-pre-write-design'));
    assert.equal(design.code, 0, design.stderr);
    assert.doesNotMatch(design.stdout, /"deny"/);

    const broken = claudeHook('PreToolUse', payload('broken'));
    assert.equal(broken.code, 0, broken.stderr);
    assert.equal(broken.stdout, '');

    fs.mkdirSync(path.join(PROJECT, 'design', 'screens'), { recursive: true });
    fs.writeFileSync(path.join(PROJECT, 'design', 'screens', 'home.html'), '<p>home</p>\n');
    for (const [event, name] of [
      ['PostToolUse', 'post-write-design'],
      ['UserPromptSubmit', 'user-prompt-submit'],
      ['Stop', 'stop'],
    ]) {
      const r = claudeHook(event, payload(name));
      assert.equal(r.code, 0, `${event}: ${r.stderr}`);
      assert.doesNotMatch(r.stdout, /"decision":\s*"block"/, event);
    }
  });

  test('Copilot: every hook line of its hooks.json (bash; Windows PowerShell and pwsh on Windows)', (t) => {
    const shells = WINDOWS ? [tools.powershell, ...(tools.pwsh ? [tools.pwsh] : [])] : [null];
    for (const shell of shells) {
      const label = shell ? path.basename(shell) : 'bash';
      // Windows: no dfw on PATH (the entry runs bin\dfw.cmd), then the copied plugin's bin on PATH
      // (the entry runs `dfw`, which is that dfw.cmd).
      const paths = WINDOWS ? [ENV.PATH, `${path.join(PLUGIN, 'bin')}${path.delimiter}${ENV.PATH}`] : [ENV.PATH];
      for (const PATH of paths) {
        const env = { ...ENV, PATH };
        const opts = { env, shell: shell ?? undefined };
        lockDesign(true);
        for (const name of ['claude-pre-write-design', 'copilot-pre-write-design']) {
          const r = copilotHook('PreToolUse', payload(name), opts);
          assert.equal(r.code, 0, psExit(r, `${label} ${name}`));
          const a = answer(r.stdout);
          if (a?.permissionDecision !== 'deny') {
            // Tells a harness or PowerShell artifact from a dfw bug: the same payload straight to dfw.
            const direct = run(BIN, ['hook', 'pre-tool-use', '--host', 'copilot'], { env, cwd: PROJECT, input: payload(name) });
            assert.fail(
              `${label} ${name}: no deny through the hook line.\n  hook line: ${r.code} ${r.stdout}${r.stderr}\n  dfw directly: ${direct.code} ${direct.stdout}${direct.stderr}`,
            );
          }
          assert.equal(a.hookSpecificOutput, undefined, `${label}: Copilot's answer is top-level`);
        }
        lockDesign(false);
        for (const name of ['claude-pre-write-design', 'copilot-pre-write-design', 'claude-pre-write-code', 'copilot-pre-write-code']) {
          const r = copilotHook('PreToolUse', payload(name), opts);
          assert.equal(r.code, 0, `${label} ${name}: ${r.stderr}`);
          assert.doesNotMatch(r.stdout, /"deny"/, `${label} ${name}`);
        }
        const broken = copilotHook('PreToolUse', payload('broken'), opts);
        assert.equal(broken.code, 0, psExit(broken, `${label} broken`));
        assert.equal(broken.stdout.trim(), '', `${label} broken`);
        for (const [event, name] of [
          ['SessionStart', 'claude-session-start'],
          ['UserPromptSubmit', 'user-prompt-submit'],
          ['PostToolUse', 'post-write-design'],
          ['Stop', 'stop'],
        ]) {
          const r = copilotHook(event, payload(name), opts);
          assert.equal(r.code, 0, psExit(r, `${label} ${event}`));
        }
      }
      if (WINDOWS)
        t.diagnostic(`${label}: Copilot's start of a powershell entry is assumed (-NoProfile -NonInteractive -Command), not verified`);
    }
  });

  test('launchers pass cmd.exe and sh metacharacters to dfw unchanged', () => {
    const texts = () => JSON.parse(dfw('decisions --json').stdout).map((/** @type {{ decision: string }} */ d) => d.decision);
    const sh = dfwSh(`decide --level 1 --topic smoke-sh --text 'a & b! 100% ^x (y) $HOME ü'`);
    assert.equal(sh.code, 0, sh.stderr);
    assert.ok(texts().includes('a & b! 100% ^x (y) $HOME ü'), JSON.stringify(texts()));
    if (!WINDOWS) return;
    const cmd = dfw('decide --level 1 --topic smoke --text "a & b! 100% ^x (y)"');
    assert.equal(cmd.code, 0, cmd.stderr);
    assert.ok(texts().includes('a & b! 100% ^x (y)'), JSON.stringify(texts()));
    const inj = dfw('decide --level 1 --topic smoke --text "x & echo INJECTED"');
    assert.equal(inj.code, 0, inj.stderr);
    assert.doesNotMatch(inj.stdout, /^INJECTED/m);
    assert.ok(texts().includes('x & echo INJECTED'), JSON.stringify(texts()));
    // Documented as unsupported: cmd.exe expands %name% before dfw sees it.
    const pct = dfw('decide --level 1 --topic smoke --text "%DFW_SMOKE_X%"', { env: { ...ENV, DFW_SMOKE_X: 'expanded' } });
    assert.equal(pct.code, 0, pct.stderr);
    assert.ok(texts().includes('expanded'), JSON.stringify(texts()));
  });

  test('no binary installed: the launchers and each host line fail open on a hook, 127 otherwise', () => {
    const root = path.join(base, 'nobin ü');
    const env = smokeEnv(root);
    const lines = (/** @type {string} */ s) => s.split(/\r?\n/).filter((l) => l.trim() !== '');
    for (const launch of WINDOWS ? [dfw, dfwSh] : [dfw]) {
      const h = launch('hook pre-tool-use', { env, cwd: root });
      assert.equal(h.code, 0, h.stderr);
      assert.equal(h.stdout, '');
      assert.equal(lines(h.stderr).length, 1, h.stderr);
      assert.match(h.stderr, HOOK_SKIPPED);
      assert.equal(launch('version', { env, cwd: root }).code, 127);
    }
    const c = claudeHook('PreToolUse', payload('claude-pre-write-code'), { env });
    assert.equal(c.code, 0, c.stderr);
    assert.equal(c.stdout, '');
    assert.equal(lines(c.stderr).length, 1, c.stderr);
    assert.match(c.stderr, HOOK_SKIPPED);
    const p = copilotHook('PreToolUse', payload('claude-pre-write-code'), { env });
    assert.equal(p.code, 0, psExit(p, 'Copilot hook line, no binary'));
    assert.equal(p.stdout.trim(), '');
    // Windows PowerShell 5.1 may wrap a native command's stderr (NativeCommandError): contains.
    assert.match(p.stderr, HOOK_SKIPPED);
    if (!WINDOWS) assert.equal(lines(p.stderr).length, 1, p.stderr);
  });

  test('no binary installed: a session says so, the download is asked about, and dfw setup --binary installs it', () => {
    const root = path.join(base, 'setup ü');
    // Git's own folder too: dfw.cmd asks git where its sh is.
    const git = WINDOWS ? [path.join(path.dirname(tools.sh), '..', '..', 'cmd')] : [];
    for (const launch of WINDOWS ? [dfw, dfwSh] : [dfw]) {
      const at = path.join(root, launch.name);
      const plain = smokeEnv(at);
      /** @type {Record<string, string>} */
      const env = { ...plain, PATH: [plain.PATH, ...git].join(path.delimiter) };
      const project = path.join(at, 'project');
      fs.mkdirSync(path.join(project, '.dfw'), { recursive: true });
      fs.writeFileSync(path.join(project, '.dfw', 'state.json'), '{\n  "active": true\n}\n');
      const where = { env, cwd: project };
      const notice = launch('hook session-start', where);
      const { systemMessage } = JSON.parse(notice.stdout);
      assert.match(systemMessage, /approval locks/, notice.stderr);
      if (WINDOWS && launch === dfw) assert.match(systemMessage, /: & "[A-Za-z]:\\.*\\bin\\dfw\.cmd" setup --binary$/);
      const call = { permission_mode: 'default', tool_name: 'Bash', tool_input: { command: 'dfw setup --binary' } };
      const ps = { ...call, tool_name: 'PowerShell', tool_input: { command: '& "C:\\a b\\dfw.cmd" setup --binary' } };
      for (const input of [call, ps].map((c) => JSON.stringify(c))) {
        const asked = launch('hook pre-tool-use', { ...where, input });
        assert.equal(JSON.parse(asked.stdout).hookSpecificOutput.permissionDecision, 'ask', asked.stderr);
      }
      fakeRelease(at);
      const r = launch('setup --binary', where);
      assert.equal(r.code, 0, `${r.stdout}\n${r.stderr}`);
      assert.ok(fs.existsSync(path.join(env.DFW_HOME, 'bin', VERSION, `dfw${EXE}`)), r.stdout);
      assert.equal(launch('version', where).stdout.trim(), `dfw ${VERSION} (native)`);
    }
  });

  test('the Studio starts, answers, says it runs and stops through the launcher', async () => {
    const port = await freePort();
    const r = dfw(`studio start --port ${port}`);
    assert.equal(r.code, 0, `${r.stdout}${r.stderr}`);
    const record = JSON.parse(fs.readFileSync(path.join(PROJECT, '.dfw', 'studio.json'), 'utf8'));
    studio = { port, pid: record.pid, env: ENV };
    await until(async () => (await status(port, PING)) === 200, `GET ${PING} answers 200`);
    const s = dfw('studio status');
    assert.match(s.stdout, new RegExp(`studio running: http://127\\.0\\.0\\.1:${port}/`));
    const stop = dfw('studio stop');
    assert.equal(stop.code, 0, stop.stderr);
    await until(async () => (await status(port, PING)) === null, 'the port refuses');
  });

  test('lint of the new project passes', () => {
    const r = dfw('lint');
    assert.equal(r.code, 0, `${r.stdout}${r.stderr}`);
  });

  test('uninstall removes dfw from both hosts and leaves the project files as they were', () => {
    const before = projectHashes();
    const r = dfw('uninstall --host all', { cwd: ROOT });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /Claude Code: removed dfw/);
    assert.match(r.stdout, /GitHub Copilot: removed dfw/);
    assert.match(r.stdout, /untouched/);
    const log = calls();
    assert.ok(log.includes(`claude plugin uninstall ${MARKET_PLUGIN} --scope user`), log.join('\n'));
    assert.ok(log.includes('copilot plugin uninstall dfw'), log.join('\n'));
    if (WINDOWS) {
      assert.ok(argsOf('claude').some((a) => a.join('|') === `plugin|uninstall|${MARKET_PLUGIN}|--scope|user`));
      assert.ok(argsOf('copilot').some((a) => a.join('|') === 'plugin|uninstall|dfw'));
    }
    assert.deepEqual(projectHashes(), before);
  });

  test('default homes: install.sh, the launchers and the Copilot entry without DFW_HOME, XDG_CONFIG_HOME or PLUGIN_ROOT', (t) => {
    const root = path.join(base, 'pass2 ü');
    /** @type {Record<string, string | undefined>} */
    const unset = { DFW_HOME: undefined, XDG_CONFIG_HOME: undefined };
    let env = smokeEnv(root, { ...unset, ...(WINDOWS ? {} : { COPILOT_HOME: undefined }) });
    const home = path.join(root, 'home');
    if (WINDOWS) {
      const h = run(/** @type {string} */ (tools.powershell), ['-NoProfile', '-NonInteractive', '-Command', '$HOME'], { env });
      if (h.stdout.trim().toLowerCase() === home.toLowerCase()) env = smokeEnv(root, { ...unset, COPILOT_HOME: undefined });
      else
        t.diagnostic(
          `PowerShell $HOME is ${h.stdout.trim()}, not USERPROFILE: COPILOT_HOME stays set; the $HOME\\.copilot default is not verified`,
        );
    }
    const r = installSh(env, root);
    assert.equal(r.code, 0, `${r.stdout}\n${r.stderr}`);
    assert.ok(fs.existsSync(path.join(home, '.config', 'dfw', 'bin', VERSION, `dfw${EXE}`)), 'installed under ~/.config/dfw');
    const plugin = path.join(home, '.copilot', 'installed-plugins', 'dfw-marketplace', 'dfw');
    copyPlugin(plugin);
    for (const launch of WINDOWS ? [dfw, dfwSh] : [dfw]) {
      const v = launch('version', { env, cwd: root, plugin });
      assert.equal(v.code, 0, v.stderr);
      assert.equal(v.stdout.trim(), `dfw ${VERSION} (native)`);
    }
    const project = path.join(root, 'project ü');
    fs.mkdirSync(project);
    assert.equal(dfw('init --mode design', { env, cwd: project, plugin }).code, 0);
    lockDesign(true, project);
    const c = copilotHook('PreToolUse', payload('claude-pre-write-design', project), { env, plugin, project, pluginRoot: null });
    assert.equal(c.code, 0, c.stderr);
    assert.equal(answer(c.stdout)?.permissionDecision, 'deny', `${c.stdout}${c.stderr}`);
  });
});
