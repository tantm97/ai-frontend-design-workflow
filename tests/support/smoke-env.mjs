// @ts-check
// The environment of every program tests/smoke/user-flow.test.mjs starts: nothing of the user's
// (testing.md T8, T9). PATH holds only the fakes and the system folders the shells need; every home
// a user-global file could be read from or written to is a folder of the test; nothing of the
// session that runs the tests (its project, host, plugin root) reaches dfw; telemetry is off.
import fs from 'node:fs';
import path from 'node:path';
import { refuseRealHosts, writeFakes, FAKE_BROWSER } from './fake-hosts.mjs';
import { DFW_HOME, HOMES, SESSION } from './homes.mjs';

export const WINDOWS = process.platform === 'win32';

/** The folder of `exe` on PATH, or null. */
function onPath(/** @type {string} */ exe) {
  for (const dir of (process.env.PATH || '').split(path.delimiter)) if (dir && fs.existsSync(path.join(dir, exe))) return dir;
  return null;
}

/**
 * The shells the hosts run hook lines with, and the system folders they need on PATH. On Windows:
 * Git's usr\bin (bash.exe, sh.exe and the tools install.sh calls; on PATH in a CI step with `shell:
 * bash`), System32 (cmd.exe), Windows PowerShell, and pwsh when it is installed.
 */
export function systemTools() {
  if (!WINDOWS) return { dirs: ['/usr/bin', '/bin'], bash: '/bin/bash', sh: '/bin/sh', powershell: null, pwsh: null, cmd: null };
  const root = process.env.SystemRoot || process.env.SYSTEMROOT || 'C:\\Windows';
  const system32 = path.join(root, 'System32');
  const gitBin = (process.env.PATH || '')
    .split(path.delimiter)
    .find((d) => d && ['sh.exe', 'bash.exe', 'uname.exe'].every((f) => fs.existsSync(path.join(d, f))));
  if (!gitBin) throw new Error('no Git Bash on PATH (sh.exe, bash.exe and uname.exe in one folder): run from Git Bash');
  const ps = path.join(system32, 'WindowsPowerShell', 'v1.0');
  const pwshDir = onPath('pwsh.exe');
  const dirs = [gitBin, system32, ps, ...(pwshDir ? [pwshDir] : [])];
  return {
    dirs,
    bash: path.join(gitBin, 'bash.exe'),
    sh: path.join(gitBin, 'sh.exe'),
    powershell: path.join(ps, 'powershell.exe'),
    pwsh: pwshDir ? path.join(pwshDir, 'pwsh.exe') : null,
    cmd: path.join(system32, 'cmd.exe'),
  };
}

/** Variables the hosts or the user may set that would let dfw run something else, or elsewhere. */
const CLEARED = [
  ...SESSION,
  'DFW_BIN',
  'DFW_PLUGIN_ROOT',
  'DFW_NO_BINARY',
  'DFW_VERSION',
  'PLUGIN_ROOT',
  'CLAUDE_PLUGIN_ROOT',
  'IMPECCABLE_BIN',
  'IMPECCABLE_HOME',
];

/**
 * The environment for one pass of the smoke test, rooted at `root`: the user home is
 * `<root>/home`, dfw's home `<root>/dfw home ü`, the fakes in `<root>/fakebin`, and the fake host
 * CLIs log to `<root>/calls.log` (and `<root>/args.log` on Windows). Every moved home folder is
 * created (on Windows, PowerShell does not start with a missing USERPROFILE). `extra` is applied
 * last; a key whose value is undefined is removed.
 * @param {string} root
 * @param {Record<string, string | undefined>} [extra]
 */
export function smokeEnv(root, extra = {}) {
  const tools = systemTools();
  refuseRealHosts(tools.dirs);
  const fakebin = path.join(root, 'fakebin');
  if (!fs.existsSync(fakebin)) writeFakes(fakebin, { windows: WINDOWS });
  /** @type {Record<string, string | undefined>} */
  const env = { ...process.env };
  for (const name of CLEARED) delete env[name];
  // Windows spells it Path; one PATH only.
  for (const k of Object.keys(env)) if (k.toUpperCase() === 'PATH') delete env[k];
  env.PATH = [fakebin, ...tools.dirs].join(path.delimiter);
  const userHome = path.join(root, 'home');
  for (const [name, sub] of HOMES) {
    const dir = path.join(userHome, sub);
    fs.mkdirSync(dir, { recursive: true });
    env[name] = dir;
  }
  env[DFW_HOME] = path.join(root, 'dfw home ü');
  fs.mkdirSync(env[DFW_HOME], { recursive: true });
  Object.assign(env, {
    DFW_TELEMETRY: 'off',
    DO_NOT_TRACK: '1',
    DFW_BROWSER: path.join(fakebin, FAKE_BROWSER),
    CHROME_PATH: '',
    FAKE_LOG: path.join(root, 'calls.log'),
    FAKE_LIST: '[]',
    ...(WINDOWS ? { FAKE_ARGS: path.join(root, 'args.log') } : {}),
  });
  for (const [k, v] of Object.entries(extra)) {
    if (v === undefined) delete env[k];
    else env[k] = v;
  }
  return /** @type {Record<string, string>} */ (env);
}
