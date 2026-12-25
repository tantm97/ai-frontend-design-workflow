// The steps of `npm run check` (scripts/check.mjs), in CI's order. A module of its own so the unit
// tests can see which steps a host gets.
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
export const NATIVE = path.join(REPO, 'native');
const WIN32 = 'win32';

/**
 * The Windows target the macOS and Linux hosts lint for. CI's windows-latest clippy refused code the
 * other hosts accept: helpers and imports used only by `#[cfg(unix)]` tests are dead on Windows
 * (#21, #39, #59, #63). The GNU target needs no Windows SDK; clippy never links.
 */
export const WINDOWS_TARGET = 'x86_64-pc-windows-gnu';
/**
 * The C library of the Linux release binaries: they are static musl builds. Their tests run on it
 * on Linux only, with musl-tools' compiler for ring's C code (`apt-get install musl-tools`).
 */
export const MUSL_TARGET = 'x86_64-unknown-linux-musl';
export const MUSL_CC = 'musl-gcc';
const LINUX = 'linux';
/** The check of the crates; its version and hash are in .github/workflows (dependencies-release.md DR11). */
export const CARGO_DENY = 'cargo-deny';
/** Builds the C code of the dependencies for the Windows clippy: nothing (clippy never links). */
export const NO_OP_CC = path.join(REPO, 'scripts', 'lib', 'no-op-cc.mjs');
/** The cc crate's per-target compiler and archiver variables (`-` in the target becomes `_`). */
const ccVar = (tool, target) => `${tool}_${target.replaceAll('-', '_')}`;
const STRESS_RUNS = 5;
/**
 * The line tests/e2e/studio.e2e.mjs prints when it skips itself (no Playwright) and exits 0 outside
 * CI. The check then reports that step as not run, never as passed (testing.md T7, errors.md E8).
 */
export const SKIP_LINE = /^SKIP: (.+)$/m;

/**
 * @typedef {{ name: string, cmd: string, args: string[], cwd?: string, env?: Record<string, string>,
 *   chrome?: boolean, target?: string, skip?: RegExp, optional?: boolean, compiler?: string,
 *   program?: string, only?: string }} Step
 * @param {{ platform?: string, stress?: boolean, threads?: number }} [opts]
 * @returns {Step[]}
 */
export function checkSteps({ platform = process.platform, stress = false, threads = os.availableParallelism() } = {}) {
  const cargo = platform === WIN32 ? 'cargo.exe' : 'cargo';
  const bin = path.join('native', 'target', 'debug', platform === WIN32 ? 'dfw.exe' : 'dfw');
  const clippy = (target) => ['clippy', '--all-targets', ...(target ? ['--target', target] : []), '--', '-D', 'warnings'];
  /** @type {Step[]} */
  const steps = [
    { name: 'npm run lint', cmd: 'npm', args: ['run', 'lint'] },
    { name: 'npm test', cmd: 'npm', args: ['test'] },
    { name: 'npm run build', cmd: 'npm', args: ['run', 'build'] },
    { name: 'build --check', cmd: 'node', args: ['scripts/build.mjs', '--check'] },
    { name: 'validate', cmd: 'node', args: ['scripts/validate.mjs'] },
    { name: 'cargo fmt --check', cmd: cargo, args: ['fmt', '--check'], cwd: NATIVE },
    { name: 'cargo build', cmd: cargo, args: ['build'], cwd: NATIVE },
    { name: 'cargo clippy', cmd: cargo, args: clippy(), cwd: NATIVE },
  ];
  if (platform !== WIN32)
    steps.push({
      name: `cargo clippy (${WINDOWS_TARGET})`,
      cmd: cargo,
      args: clippy(WINDOWS_TARGET),
      cwd: NATIVE,
      env: { [ccVar('CC', WINDOWS_TARGET)]: NO_OP_CC, [ccVar('AR', WINDOWS_TARGET)]: NO_OP_CC },
      target: WINDOWS_TARGET,
    });
  steps.push(
    { name: 'cargo test', cmd: cargo, args: ['test'], cwd: NATIVE },
    {
      name: `cargo test (${MUSL_TARGET})`,
      cmd: cargo,
      args: ['test', '--no-fail-fast', '--target', MUSL_TARGET],
      cwd: NATIVE,
      env: { [ccVar('CC', MUSL_TARGET)]: MUSL_CC },
      target: MUSL_TARGET,
      optional: true,
      compiler: MUSL_CC,
      only: LINUX,
    },
    { name: 'golden', cmd: 'node', args: ['--test', 'tests/golden/'], env: { DFW_REQUIRE_BIN: '1' } },
    // The advisories, licences and sources of the crates (native/deny.toml); it reads the advisory
    // database from the network.
    { name: 'cargo deny', cmd: CARGO_DENY, args: ['check'], cwd: NATIVE, optional: true, program: CARGO_DENY },
    // One user's path with the debug binary: install.sh, the launchers, each host's hook lines, the Studio.
    { name: 'smoke', cmd: 'node', args: ['--test', 'tests/smoke/*.test.mjs'], env: { DFW_REQUIRE_BIN: '1' } },
    {
      name: 'cargo test -- --ignored (Chrome)',
      cmd: cargo,
      args: ['test', '--', '--ignored', '--test-threads=1'],
      cwd: NATIVE,
      chrome: true,
    },
    {
      name: 'golden with Chrome',
      cmd: 'node',
      args: ['--test', '--test-concurrency=1', 'tests/golden/'],
      env: { DFW_REQUIRE_BIN: '1', DFW_TEST_CHROME: '1' },
      chrome: true,
    },
    {
      name: 'Studio e2e',
      cmd: 'node',
      args: ['tests/e2e/studio.e2e.mjs'],
      env: { DFW_BIN: bin, DFW_RUNTIME_DIR: path.join(os.homedir(), '.config', 'dfw', 'runtime') },
      chrome: true,
      skip: SKIP_LINE,
    },
  );
  if (stress) {
    const many = String(Math.max(8, threads * 4));
    for (let i = 1; i <= STRESS_RUNS; i++)
      steps.push({
        name: `cargo test stress ${i}/${STRESS_RUNS}`,
        cmd: cargo,
        args: ['test', '--lib', '--', `--test-threads=${many}`],
        cwd: NATIVE,
      });
  }
  return steps;
}

/**
 * Why a step that exited 0 did not run, from its `skip` line in stdout, or null when it ran.
 * @param {Step} step
 * @param {string} stdout
 * @returns {string | null}
 */
export function skippedBecause(step, stdout) {
  const m = step.skip ? (stdout || '').match(step.skip) : null;
  return m ? m[1].trim() : null;
}

/**
 * The last line of the check: all passed, or which steps did not run and why.
 * @param {{ name: string, reason: string }[]} notRun
 * @returns {string}
 */
export function summary(notRun) {
  const windows = 'Windows runs in CI only: wait for its native job before calling the PR ready.';
  if (!notRun.length) return `All checks passed. ${windows}`;
  const list = notRun.map((s) => `${s.name} (${s.reason})`).join(', ');
  return `Not run: ${list}. The other checks passed; these are not verified. ${windows}`;
}

/**
 * Why a step cannot run on this machine, or null when it can. A step for another platform, or an
 * optional step whose target or compiler is missing, is reported as not run, never as passed; a
 * required target that is missing is a failure (`check.mjs`).
 * @param {Step} step
 * @param {{ platform?: string, installedTargets: string[], onPath: (cmd: string) => boolean }} host
 * @returns {string | null}
 */
export function notRunReason(step, { platform = process.platform, installedTargets, onPath }) {
  if (step.only && step.only !== platform) return `${step.only === LINUX ? 'Linux' : step.only} only`;
  if (!step.optional) return null;
  if (step.target && !installedTargets.includes(step.target))
    return `the Rust target ${step.target} is not installed (rustup target add ${step.target}, in native/)`;
  if (step.program && !onPath(step.program)) return `${step.program} is not on PATH (cargo install --locked ${step.program})`;
  if (step.compiler && !onPath(step.compiler)) return `${step.compiler} is not on PATH (apt-get install musl-tools)`;
  return null;
}
