// @ts-check
// Fake host CLIs (`claude`, `copilot`) and the machine's own tools the doctor reports, for tests
// that run install, uninstall or doctor (testing.md T8: never a real host CLI). Used by
// tests/golden/browser.golden.mjs, tests/smoke/user-flow.test.mjs and the release workflow's Linux
// containers.
//
// Every fake appends the whole call to $FAKE_LOG ("<name> <args>"), the log the golden recordings
// read. The Windows fakes (`claude.cmd`, `copilot.cmd`, the shape npm installs them in) also write
// one argument per line to $FAKE_ARGS when it is set, a call ending with an empty line, so a test
// can see where cmd.exe split the arguments.
//
// From a workflow step (no test runner; the release workflow's Linux containers, which have no
// Node.js):
//   node tests/support/fake-hosts.mjs <fakebin dir>
// writes the sh fakes into <fakebin dir>.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** The host CLIs dfw install, uninstall and doctor start. */
export const HOST_CLIS = ['claude', 'copilot'];

/** Beside $FAKE_LOG: what the fake claude answers to `plugin list --json`. */
export const CLAUDE_ROWS = 'claude-rows.json';

/** A fake host CLI as an sh script (Linux, macOS; the golden recordings were made with it). */
export const FAKE_CLI = `#!/bin/sh
name=$(basename "$0")
echo "$name $*" >> "$FAKE_LOG"
if [ "$*" = "--version" ]; then
  [ "$FAKE_MISSING" = "$name" ] && exit 127
  echo "9.9.9 (fake $name)"
  echo "second line"
  exit 0
fi
if [ "$*" = "plugin marketplace list --json" ]; then
  [ -n "$FAKE_NO_JSON" ] && { echo "unknown option --json" >&2; exit 1; }
  printf '%s\\n' "$FAKE_LIST"
  exit 0
fi
if [ "$name $*" = "claude plugin list --json" ] && [ -f "\${FAKE_LOG%/*}/${CLAUDE_ROWS}" ]; then
  cat "\${FAKE_LOG%/*}/${CLAUDE_ROWS}"
  exit 0
fi
if [ "$*" = "plugin list --json" ] && [ -n "$FAKE_PLUGINS" ]; then
  printf '%s\\n' "$FAKE_PLUGINS"
  exit 0
fi
if [ "$*" = "plugin marketplace list" ]; then
  printf '%s\\n' "$FAKE_LIST"
  exit 0
fi
if [ -n "$FAKE_FAIL" ]; then
  case "$*" in *"$FAKE_FAIL"*) echo "boom: $*" >&2; exit 1 ;; esac
fi
echo "done: $*"
`;

/**
 * A fake host CLI as a Windows command shim. It answers the same calls as FAKE_CLI that install,
 * uninstall and doctor make (FAKE_FAIL, FAKE_NO_JSON and FAKE_MISSING are not needed there). CRLF
 * line ends: cmd.exe breaks labels and calls on LF.
 */
export const FAKE_CMD = [
  '@echo off',
  'setlocal EnableExtensions DisableDelayedExpansion',
  '>>"%FAKE_LOG%" echo(%~n0 %*',
  'if defined FAKE_ARGS call :args %*',
  'if "%~1"=="--version" if "%~2"=="" goto version',
  'if "%~1 %~2 %~3 %~4"=="plugin marketplace list --json" if "%~5"=="" goto list',
  'if "%~1 %~2 %~3"=="plugin marketplace list" if "%~4"=="" goto list',
  'if "%~1 %~2 %~3"=="plugin list --json" if "%~4"=="" if defined FAKE_PLUGINS goto plugins',
  'echo done: %*',
  'exit /b 0',
  ':version',
  'echo 9.9.9 (fake %~n0)',
  'echo second line',
  'exit /b 0',
  ':list',
  'echo(%FAKE_LIST%',
  'exit /b 0',
  ':plugins',
  'echo(%FAKE_PLUGINS%',
  'exit /b 0',
  ':args',
  '>>"%FAKE_ARGS%" echo(%~n0',
  ':next',
  'if "%~1"=="" goto end',
  '>>"%FAKE_ARGS%" echo(%~1',
  'shift',
  'goto next',
  ':end',
  '>>"%FAKE_ARGS%" echo(',
  'exit /b 0',
  '',
].join('\r\n');

/**
 * The machine's own tools the doctor reports, made the same on every machine: python3 prints the
 * version the recording was made with, and the browser is a file named by DFW_BROWSER (the doctor
 * only looks for it), so neither the runner's Python nor where its Chrome lives reaches the output.
 */
export const FAKE_PYTHON = '#!/bin/sh\necho "Python 3.9.6"\n';
const FAKE_PYTHON_CMD = '@echo off\r\necho Python 3.9.6\r\n';
/** The file DFW_BROWSER names in `bin`. */
export const FAKE_BROWSER = 'chrome';

/**
 * Writes the fake host CLIs, python3 and the browser file into `bin`: sh scripts, or `.cmd` shims
 * when `windows` is true.
 * @param {string} bin
 * @param {{ windows?: boolean }} [opts]
 */
export function writeFakes(bin, { windows = false } = {}) {
  fs.mkdirSync(bin, { recursive: true });
  for (const cli of HOST_CLIS) {
    if (windows) fs.writeFileSync(path.join(bin, `${cli}.cmd`), FAKE_CMD);
    else fs.writeFileSync(path.join(bin, cli), FAKE_CLI, { mode: 0o755 });
  }
  if (windows) fs.writeFileSync(path.join(bin, 'python3.cmd'), FAKE_PYTHON_CMD);
  else fs.writeFileSync(path.join(bin, 'python3'), FAKE_PYTHON, { mode: 0o755 });
  fs.writeFileSync(path.join(bin, FAKE_BROWSER), '');
}

/**
 * Throws when a real host CLI could be started from one of `dirs` (any extension Windows runs).
 * @param {string[]} dirs
 */
export function refuseRealHosts(dirs) {
  for (const dir of dirs)
    for (const cli of HOST_CLIS)
      for (const ext of ['', '.cmd', '.exe', '.bat', '.ps1'])
        if (fs.existsSync(path.join(dir, cli + ext))) throw new Error(`a real ${cli} in ${dir} could be started: refusing to run`);
}

/**
 * The calls one `.cmd` fake received, from the FAKE_ARGS log: one array of arguments per call.
 * @param {string} text the FAKE_ARGS file
 * @param {string} cli `claude` or `copilot`
 */
export function callsOf(text, cli) {
  /** @type {string[][]} */
  const calls = [];
  for (const block of text.replaceAll('\r\n', '\n').split('\n\n')) {
    const [name, ...args] = block.split('\n').filter((l, i, all) => i < all.length - 1 || l !== '');
    if (name === cli) calls.push(args);
  }
  return calls;
}

const self = fileURLToPath(import.meta.url);
if (process.argv[1] && path.resolve(process.argv[1]) === self) {
  const [bin] = process.argv.slice(2);
  if (!bin) {
    console.error('usage: node tests/support/fake-hosts.mjs <fakebin dir>');
    process.exit(2);
  }
  writeFakes(bin);
}
