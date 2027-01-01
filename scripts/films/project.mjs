// The project that the films and the demo GIF show: Morning Loaf, an invented bakery (shop/). It is
// made in a temp folder with the real commands, so what the films show is what dfw does today.
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { stripVTControlCharacters } from 'node:util';

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(HERE, '..', '..');
const SHOP = path.join(HERE, 'shop');
const IDEAS = path.join(HERE, 'ideas');
const PRODUCT = 'Morning Loaf';
const STYLE = 'warm-craft';
const EXE = process.platform === 'win32' ? 'dfw.exe' : 'dfw';
/** The binary: $DFW_BIN, else the debug build of this repository. */
export const DFW = path.resolve(REPO, process.env.DFW_BIN || path.join('native', 'target', 'debug', EXE));
/** The product's own words for the palette of the style guide. */
const PALETTE = [
  ['dat-nung', 'crust'],
  ['lanh', 'flour'],
  ['oliu', 'sage'],
];

/** The three ideas for the first screen. The shelf is the screen that the bakery gets in the end. */
const THREE = [
  [
    'shelf',
    ...['--name', 'The shelf', '--kind', 'familiar', '--recommended'],
    ...['--sentence', 'All breads of tomorrow in one list, like the shelf behind the counter.'],
    ...['--special', 'Everything at one glance.', '--cost', 'Small. Nothing to learn.', '--fits', 'Guests who know what they want.'],
  ],
  [
    'usual',
    ...['--name', 'The usual', '--kind', 'different'],
    ...['--sentence', 'Your last order is there already. One tap orders it again.'],
    ...['--special', 'Ten seconds for a regular.', '--cost', 'A new guest still needs the list.', '--fits', 'Regulars.'],
  ],
  [
    'counter',
    ...['--name', 'The counter', '--kind', 'bold'],
    ...['--sentence', 'One bread at a time, large, as if the baker held it up.'],
    ...['--special', 'The bread sells itself.', '--cost', 'Slower with nine breads.', '--fits', 'New guests.'],
  ],
];

/** Playwright from this repository or $DFW_RUNTIME_DIR, as the Studio e2e test finds it. */
export function loadPlaywright() {
  for (const base of [REPO, process.env.DFW_RUNTIME_DIR].filter(Boolean)) {
    try {
      return createRequire(path.join(base, 'package.json'))('playwright');
    } catch {}
  }
  throw new Error('playwright not found (npm i -D playwright, or set DFW_RUNTIME_DIR)');
}

/** A port nothing listens on now. */
export function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      server.close(() => resolve(typeof address === 'object' && address ? address.port : 0));
    });
  });
}

/** Replace each `from` in a file; a text that is not there is an error, not a silent no-op. */
export function edit(file, ...changes) {
  let text = fs.readFileSync(file, 'utf8');
  for (const [from, to] of changes) {
    if (!text.includes(from)) throw new Error(`${file} has no ${JSON.stringify(from)}`);
    text = text.replaceAll(from, to);
  }
  fs.writeFileSync(file, text);
}

/** Whether a phone picture shows its first 120 rows, the header and the title, once more below: see Project.shoot. */
export function repeats(png) {
  const width = 390;
  const args = `-v error -i ${png} -vf scale=${width}:-1 -f rawvideo -pix_fmt gray -`.split(' ');
  const { stdout, status } = spawnSync(process.env.FFMPEG || 'ffmpeg', args, { maxBuffer: 1 << 26 });
  if (status !== 0) throw new Error(`ffmpeg cannot read ${png}`);
  return stdout.indexOf(stdout.subarray(0, 120 * width), width) > 0;
}

/** The projects whose folders are there. */
const open = new Set();
// The Studio and what start() starts are processes of their own: without this they would outlive
// the script.
for (const [signal, code] of /** @type {const} */ ([
  ['SIGINT', 130],
  ['SIGTERM', 143],
])) {
  process.once(signal, () => {
    for (const project of open) project.remove();
    process.exit(code);
  });
}

export class Project {
  /** An empty folder with a home of its own: no setting of the machine changes the result. */
  constructor() {
    if (!fs.existsSync(DFW)) throw new Error(`no dfw binary at ${DFW}: cd native && cargo build, or set DFW_BIN`);
    this.temp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-films-')));
    this.dir = path.join(this.temp, 'morning-loaf');
    fs.mkdirSync(this.dir);
    const home = path.join(this.temp, 'home');
    fs.mkdirSync(home);
    this.env = {
      ...process.env,
      HOME: home,
      XDG_CONFIG_HOME: path.join(home, '.config'),
      DFW_HOME: path.join(home, '.config', 'dfw'),
      CLAUDE_CONFIG_DIR: path.join(home, '.claude'),
      COPILOT_HOME: path.join(home, '.copilot'),
      DO_NOT_TRACK: '1',
    };
    for (const name of ['CLAUDE_PROJECT_DIR', 'DFW_PROJECT_DIR', 'DFW_VERSION', 'CLAUDECODE', 'CLAUDE_CODE_ENTRYPOINT'])
      delete this.env[name];
    /** What start() started. */
    this.started = [];
    open.add(this);
  }

  /** Run a dfw command in the project; its output, both streams. */
  dfw = (...args) => {
    const done = spawnSync(DFW, args, { cwd: this.dir, env: this.env, encoding: 'utf8' });
    if (done.status !== 0) throw new Error(`dfw ${args.join(' ')} (exit ${done.status})\n${done.stdout}${done.stderr}`);
    return `${done.stdout}${done.stderr}`.trim();
  };

  /** Run a line of a shell in the project, as a user types it; its output, both streams, without colours and paths of this machine. */
  shell(line) {
    const env = { ...this.env, PATH: `${path.join(this.env.HOME, '.local', 'bin')}${path.delimiter}${process.env.PATH}` };
    for (const name of ['DFW_BROWSER', 'CHROME_PATH', 'DFW_BIN']) delete env[name]; // a user has none of them
    const done = spawnSync('sh', ['-c', line], { cwd: this.dir, env, encoding: 'utf8' });
    if (done.status !== 0) throw new Error(`${line} (exit ${done.status})\n${done.stdout}${done.stderr}`);
    return this.plain(`${done.stdout}${done.stderr}`.trim());
  }

  /** A text of a command as it looks on the machine of a user, whose project is in the home folder. */
  plain = (text) => stripVTControlCharacters(text).replaceAll(this.env.HOME, '~').replaceAll(this.dir, '~/morning-loaf');

  /** Start a dfw command that goes on beside the script; remove() ends it. */
  start(args, options) {
    const child = spawn(DFW, args, { cwd: this.dir, env: this.env, ...options });
    this.started.push(child);
    return child;
  }

  /** What the hook answers when the agent uses a tool. */
  hook(tool_name, tool_input) {
    const input = JSON.stringify({
      session_id: 'film',
      cwd: this.dir,
      hook_event_name: 'PreToolUse',
      permission_mode: 'default',
      tool_name,
      tool_input,
    });
    const out = execFileSync(DFW, ['hook', 'pre-tool-use'], { cwd: this.dir, env: this.env, input, encoding: 'utf8' });
    return out.trim() ? JSON.parse(out).hookSpecificOutput : null; // silent: allowed
  }

  file = (...parts) => path.join(this.dir, ...parts);

  commit(message) {
    const git = (...args) => execFileSync('git', args, { cwd: this.dir, env: this.env });
    git('add', '-A');
    git('-c', 'user.name=Demo', '-c', 'user.email=demo@example.com', 'commit', '-qm', message);
  }

  /** The requirements, the tokens of the style guide in the product's words, the components and the screens. */
  design() {
    execFileSync('git', ['init', '-q'], { cwd: this.dir, env: this.env });
    fs.cpSync(path.join(SHOP, 'docs'), this.file('docs'), { recursive: true });
    this.initialized = this.dfw('init', '--mode', 'design', '--product', PRODUCT, '--from', 'docs/prd.md');
    this.dfw('system', 'init', '--style', STYLE, '--fonts', 'latin');
    fs.cpSync(SHOP, this.dir, { recursive: true });
    const tokens = this.file('design', 'tokens', 'tokens.json');
    edit(tokens, ...PALETTE);
    edit(this.file('design', 'system', 'style.json'), ...PALETTE);
    const all = JSON.parse(fs.readFileSync(tokens, 'utf8'));
    all.color['brand-soft'] = {
      $value: '{color.palette.crust-100}',
      $description: 'The tile behind the picture of a bread; never behind text.',
    };
    for (const name of ['on-accent', 'on-fill']) all.color[name].$value = '{color.palette.flour-50}';
    fs.writeFileSync(tokens, JSON.stringify(all, null, 2));
    this.dfw('icons', 'add', 'minus', 'plus', 'check');
    this.dfw('build');
  }

  /**
   * Pictures of a screen on the phone. Now and then the browser gives a picture that repeats its first
   * part (seen with Chrome 156 and 159, dfw 0.9.0 and later): then all are taken again.
   */
  shoot(screen, names, ...options) {
    for (let i = 0; i < 6; i++) {
      this.dfw('shoot', '--screen', screen, '--bp', 'mobile', '--viewport', ...options);
      const shots = this.file('.dfw', 'shots');
      const versions = fs.readdirSync(shots).filter((v) => /^v\d+$/.test(v));
      const last = versions.sort((a, b) => Number(b.slice(1)) - Number(a.slice(1)))[0];
      const files = names.map((name) => path.join(shots, last, `${name}.png`));
      if (!files.some(repeats)) return files;
      console.error(`films: a picture of ${screen} repeats itself; once more`);
    }
    throw new Error(`dfw shoot gave no whole picture of ${screen} in six runs`);
  }

  /** As design(), at the moment when only the first screen was drawn, as three ideas that wait for a choice. */
  ideas() {
    this.design();
    const file = this.file('design', 'design.json');
    const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
    fs.writeFileSync(file, JSON.stringify({ ...manifest, pages: [], screens: [] }, null, 2));
    const shelf = fs.readFileSync(this.file('design', 'screens', 'breads', 'a.html'), 'utf8').replace(' data-dfw-goto="pickup"', '');
    fs.rmSync(this.file('design', 'screens'), { recursive: true });
    for (const [id, ...texts] of THREE) {
      this.dfw('idea', 'add', id, ...texts);
      const drawing = id === 'shelf' ? shelf : fs.readFileSync(path.join(IDEAS, `${id}.html`), 'utf8');
      fs.writeFileSync(this.file('design', 'screens', '_directions', `${id}.html`), drawing);
    }
    this.dfw('build');
  }

  /** The chosen idea in several styles, as the direction phase shows it: a picture of each on the phone. */
  directions(...styles) {
    this.dfw('system', 'options', ...styles, '--fonts', 'latin');
    const names = styles.map((s) => `_directions__shelf__mobile__opt-${s}`);
    return this.shoot('_directions', names, '--themes').map((shot) => fs.readFileSync(shot));
  }

  /** What Claude Code shows before it runs a command that records the user's decision. */
  asks(command) {
    const { permissionDecision, permissionDecisionReason } = this.hook('Bash', { command });
    if (permissionDecision !== 'ask') throw new Error(`the hook does not ask before ${command}`);
    return this.plain(permissionDecisionReason);
  }

  /** The approvals of the direction and the design system; the screens are open for review. */
  review() {
    this.dfw('setup', '--a11y'); // axe-core and the Impeccable engine: G2 wants every check to have run
    this.dfw('check', '--setup');
    this.dfw('approve', 'G1', '--note', 'Warm craft: a crust-brown band, flour, dark buttons');
    this.dfw('phase', 'system');
    this.dfw('approve', 'DS', '--note', 'Tokens and eleven components');
    this.dfw('phase', 'concepts');
    this.commit('design: four screens, ready for review');
  }

  /** Start the Studio; `studioSaid` is what it says, with the port that a user sees (4600). */
  async studio() {
    const port = String(await freePort());
    const said = this.dfw('studio', 'start', '--port', port);
    this.studioSaid = said.replaceAll(port, '4600');
    return said.match(/http:\/\/\S+/)[0];
  }

  /**
   * An app that somebody built from the approved screens, with one mistake until it is mended: the
   * bread that is sold out is missing. The pages are the composed ones that dfw rendered.
   */
  async app(port, mended = false) {
    const page = (id) => fs.readFileSync(this.file('.dfw', 'build', 'design', 'screens', id, 'a.html'), 'utf8');
    const server = http.createServer((request, answer) => {
      const { pathname } = new URL(request.url, 'http://localhost');
      if (pathname === '/') {
        const html = page('breads').replace(/<base [^>]*>/, '<base href="/design/screens/breads/">');
        const shown = mended ? html : html.replace(/<li>(?:(?!<\/li>)[\s\S])*bread--sold-out[\s\S]*?<\/li>/, '');
        answer.writeHead(200, { 'content-type': 'text/html' }).end(shown);
      } else if (/^\/design\/assets\/[a-z]+\.svg$/.test(pathname)) {
        answer.writeHead(200, { 'content-type': 'image/svg+xml' }).end(fs.readFileSync(this.file(pathname)));
      } else answer.writeHead(404).end();
    });
    await new Promise((resolve) => server.listen(port, 'localhost', () => resolve(undefined)));
    return server;
  }

  remove() {
    for (const child of this.started) child.kill();
    try {
      if (fs.existsSync(this.file('.dfw', 'studio.json'))) this.dfw('studio', 'stop');
    } catch (e) {
      // Its record is in the folder: without it nobody can stop that Studio any more.
      console.error(`The folder ${this.temp} stays, as its Studio may still run: ${e.message}`);
      return;
    }
    fs.rmSync(this.temp, { recursive: true, force: true });
    open.delete(this);
  }
}
