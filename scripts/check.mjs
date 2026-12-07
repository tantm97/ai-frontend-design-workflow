// Every check of AGENTS.md ("The checks") in one command, in CI's order, so none is skipped
// before a push: `npm run check`. Flags:
//   --stress   run the Rust unit tests 5 more times with 4x the threads, to shake out tests that
//              lean on timing (they passed on a laptop and failed on windows-latest)
//   --no-chrome  skip the checks that need Chrome (they are reported as "not run", never passed)
// On macOS and Linux it also runs clippy for Windows (scripts/lib/check-steps.mjs WINDOWS_TARGET),
// which needs that target once: `rustup target add <target>` in native/ (it says so when missing).
// On Linux it also runs the Rust tests on the musl target (the Linux release binaries' C library);
// without that target or musl-gcc, and on other systems, it is reported as "not run" with the reason.
// Stops at the first failure and prints which check failed and how to run it alone. A step that
// skipped itself (its `skip` line in stdout, such as the Studio e2e without Playwright) is reported
// as "not run" with its reason, like --no-chrome, and the last line names every step that did not run.
import { spawnSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';
import { REPO, checkSteps, notRunReason, skippedBecause, summary } from './lib/check-steps.mjs';

const args = new Set(process.argv.slice(2));
const chrome = !args.has('--no-chrome');
const env = { ...process.env, PATH: `${path.join(os.homedir(), '.cargo', 'bin')}${path.delimiter}${process.env.PATH}` };
const steps = checkSteps({ stress: args.has('--stress') });

const run = (cmd, argv, cwd, extra) =>
  spawnSync(cmd, argv, {
    cwd: cwd || REPO,
    env: { ...env, ...extra },
    stdio: ['ignore', 'pipe', 'pipe'],
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
    shell: process.platform === 'win32',
  });
const fail = (s, text) => {
  process.stdout.write(text.split('\n').slice(-60).join('\n'));
  console.error(`\nFAILED: ${s.name}. Run it alone: ${[s.cmd, ...s.args].join(' ')}${s.cwd ? ` (in ${path.relative(REPO, s.cwd)})` : ''}`);
  process.exit(1);
};

const notRun = [];
const onPath = (cmd) => run(process.platform === 'win32' ? 'where' : 'which', [cmd]).status === 0;
for (const s of steps) {
  if (s.chrome && !chrome) {
    notRun.push({ name: s.name, reason: '--no-chrome' });
    continue;
  }
  const installedTargets = s.target ? (run('rustup', ['target', 'list', '--installed'], s.cwd).stdout || '').split('\n') : [];
  const why = notRunReason(s, { installedTargets, onPath });
  if (why) {
    notRun.push({ name: s.name, reason: why });
    continue;
  }
  if (s.target && !installedTargets.includes(s.target))
    fail(s, `The Rust target ${s.target} is not installed. Add it once: rustup target add ${s.target} (in native/)\n`);
  const started = Date.now();
  process.stdout.write(`… ${s.name}\n`);
  const r = run(s.cmd, s.args, s.cwd, s.env);
  if (r.status !== 0) fail(s, `${r.stdout || ''}${r.stderr || ''}`);
  const reason = skippedBecause(s, r.stdout);
  if (reason) {
    notRun.push({ name: s.name, reason });
    process.stdout.write(`- ${s.name}: not run (${reason})\n`);
    continue;
  }
  process.stdout.write(`✓ ${s.name} (${Math.round((Date.now() - started) / 1000)} s)\n`);
}
console.log(summary(notRun));
