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

/** Below the home: the plugins and the marketplaces Claude Code has. */
export const CLAUDE_INSTALLS = '.claude/plugins/installed_plugins.json';
export const CLAUDE_MARKETS = '.claude/plugins/known_marketplaces.json';

/**
 * What Claude Code 2.1.358 does with those two files on `plugin install|uninstall <id> --scope <s>`,
 * `plugin marketplace add <source>` and `plugin marketplace remove <name> [--scope <s>]`, as tried with
 * toy plugins. An `add` of a folder needs its marketplace file; the other sources are dfw's. A test asks for it with
 * FAKE_NODE (a Node.js) and FAKE_CHANGES (this file); FAKE_LACKS is a plugin the release does not have; FAKE_DECLARED are the scopes the marketplace is
 * declared in, with commas (default `user`).
 * @param {string[]} args the arguments of `claude`
 * @returns {string | null} why it is refused
 */
function claudeChanges(args) {
  const [home, here] = [process.env.HOME ?? '', process.cwd()];
  const [list, known] = [CLAUDE_INSTALLS, CLAUDE_MARKETS].map((f) => path.join(home, f));
  const data = JSON.parse(fs.readFileSync(list, 'utf8'));
  const at = args.indexOf('--scope');
  const scope = at < 0 ? undefined : args[at + 1];
  const markets = fs.existsSync(known) ? JSON.parse(fs.readFileSync(known, 'utf8')) : {};
  if (args[2] === 'add') {
    const source = args[3];
    const folder = /^[./]/.test(source) ? path.resolve(source) : null;
    const file = folder && path.join(folder, '.claude-plugin', 'marketplace.json');
    if (file && !fs.existsSync(file)) return `Failed to add marketplace: no marketplace file in ${folder}`;
    const { name } = file ? JSON.parse(fs.readFileSync(file, 'utf8')) : { name: 'dfw-marketplace' };
    if (!folder && markets[name]?.source.source === 'directory')
      return `Cannot add marketplace "${name}": its source doesn't match its extraKnownMarketplaces entry`;
    markets[name] = { source: sourceOf(source, folder) };
    fs.writeFileSync(known, JSON.stringify(markets));
    return null;
  }
  if (args[1] === 'install') {
    const [plugin, name] = args[2].split('@');
    const from = markets[name]?.source ?? {};
    const file = from.path && path.join(from.path, '.claude-plugin/marketplace.json');
    const has = file && fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')).plugins.map((p) => p.name) : null;
    if (has ? !has.includes(plugin) : from.repo && plugin === process.env.FAKE_LACKS)
      return `Plugin "${plugin}" not found in marketplace "${name}"`;
    const [id, project] = [args[2], scope === 'user' ? {} : { projectPath: here }];
    const entries = (data.plugins[id] ??= []);
    if (!entries.some((e) => e.scope === scope && (scope === 'user' || e.projectPath === here)))
      entries.push({ scope, ...project, installPath: path.join(home, '.claude/plugins/cache', ...id.split('@').reverse()) });
  } else if (args[1] === 'uninstall') {
    const id = args[2];
    const own = (e) => e.scope === (scope ?? 'user') && (e.scope === 'user' || fs.realpathSync(e.projectPath) === here);
    const entries = data.plugins[id] ?? [];
    if (!entries.some(own)) return `Plugin "${id}" is not installed in ${scope} scope`;
    data.plugins[id] = entries.filter((e) => !own(e));
    if (!data.plugins[id].length) delete data.plugins[id];
  } else {
    const name = args[3];
    if (!markets[name]) return `Marketplace '${name}' not found`;
    const declared = (process.env.FAKE_DECLARED || 'user').split(',');
    if (scope && !declared.includes(scope))
      return `Marketplace '${name}' is not declared in ${scope} settings. Omit --scope to remove it from all scopes.`;
    // Declared in another scope as well, it stays, and so do its plugins.
    if (scope && declared.length > 1) return null;
    // It takes every plugin of the marketplace along, in every scope and folder.
    for (const id of Object.keys(data.plugins)) if (id.endsWith(`@${name}`)) delete data.plugins[id];
    delete markets[name];
    fs.writeFileSync(known, JSON.stringify(markets));
  }
  fs.writeFileSync(list, process.env.FAKE_BREAKS_LIST ? '{' : JSON.stringify(data));
  return null;
}

/** A source as both hosts write it. */
function sourceOf(source, folder) {
  if (folder) return { source: 'directory', path: folder };
  const [repo, ref] = source.split('#');
  return { source: 'github', repo, ...(ref && { ref }) };
}

/**
 * What Copilot CLI 1.0.129 does with its settings on `plugin marketplace add|remove`: the old
 * registration goes before the new source is looked at. `plugin install|uninstall <plugin>`
 * writes and deletes the copy and its entry. A test asks for it with FAKE_COPILOT.
 * @param {string[]} args the arguments of `copilot`
 * @returns {string | null} why it is refused
 */
function copilotChanges(args) {
  const file = path.join(process.env.HOME ?? '', '.copilot/settings.json');
  const settings = JSON.parse(fs.readFileSync(file, 'utf8'));
  const known = (settings.extraKnownMarketplaces ??= {});
  if (args[1] !== 'marketplace') {
    // The bare name means the plugin of dfw's own marketplace.
    const [name, market = 'dfw-marketplace'] = args[2].split('@');
    const copy = path.join(path.dirname(file), 'installed-plugins', market, name);
    const isInstall = args[1] === 'install';
    settings.enabledPlugins = { ...settings.enabledPlugins, [`${name}@${market}`]: isInstall };
    if (isInstall) fs.mkdirSync(path.join(copy, 'bin'), { recursive: true });
    else fs.rmSync(copy, { recursive: true, force: true });
  } else if (args[2] === 'remove') delete known[args[3]];
  else {
    const source = args[3];
    const folder = /^[./]/.test(source) ? path.resolve(source) : null;
    if (folder && !fs.existsSync(path.join(folder, '.claude-plugin/marketplace.json'))) return `No marketplace in ${source}`;
    known['dfw-marketplace'] = { source: sourceOf(source, folder) };
  }
  fs.writeFileSync(file, JSON.stringify(settings));
  return null;
}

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
if [ "$name" = claude ] && [ -n "$FAKE_NODE" ] && [ -f "$HOME/${CLAUDE_INSTALLS}" ]; then
  case "$*" in
    "plugin install "*|"plugin uninstall "*|"plugin marketplace add "*|"plugin marketplace remove "*) "$FAKE_NODE" "$FAKE_CHANGES" --claude "$@" || exit 1 ;;
  esac
fi
if [ "$name" = copilot ] && [ -n "$FAKE_COPILOT" ]; then
  case "$*" in
    "plugin install "*|"plugin uninstall "*|"plugin marketplace add "*|"plugin marketplace remove "*) "$FAKE_NODE" "$FAKE_CHANGES" --copilot "$@" || exit 1 ;;
  esac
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
  const [bin, ...args] = process.argv.slice(2);
  if (bin === '--claude' || bin === '--copilot') {
    const refused = bin === '--claude' ? claudeChanges(args) : copilotChanges(args);
    if (refused) console.error(refused);
    process.exit(refused ? 1 : 0);
  }
  if (!bin) {
    console.error('usage: node tests/support/fake-hosts.mjs <fakebin dir>');
    process.exit(2);
  }
  writeFakes(bin);
}
