// Records what the films show: the Studio while somebody uses it, pictures of the screens, and what
// the commands print. Everything is real; only the part of the AI agent is played by this script,
// which runs the same dfw commands and makes the same edits as an agent.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { edit, loadPlaywright, Project } from './project.mjs';
import { Hand, KEY, SAVE_KEY, SEL, SELECT_ALL } from './hand.mjs';

const VIEW = { width: 1440, height: 810 };
const SCALE = 2;
const BROWSER_BAR = 87; // what headless Chrome keeps of --window-size for a bar that nobody sees
const APP_PORT = 3000;
/** A phone page that differs by more than this (%) is no picture of the app of the example, which differs by 4 at most. */
const REPEATED = 10;
const STYLES = ['warm-craft', 'nature-organic', 'playful-bold'];
const PHONE = { breads: 'breads::a::mobile', pickup: 'pickup::a::mobile' };
const NEW_TITLE = 'Tomorrow’s bread';
const COMMENT = 'Say when it is back';
const ANSWER = 'It now says "Sold out, back on Sunday".';
const REASON = 'Guests want to come later';
const APPROVALS = {
  direction: 'dfw approve G1 --note "Warm craft"',
  system: 'dfw approve DS --note "Colours, type, eleven components"',
  screens: 'dfw approve G2 --note "Four screens, phone and tablet"',
  reopen: `dfw reopen --screens pickup --reason "${REASON}"`,
  follow: 'dfw reopen --screens breads --catch-up --reason "The list shows only what is left"',
  again: 'dfw approve G2 --note "Three later pick-up times"',
};
export const INSTALL = 'curl -fsSL https://raw.githubusercontent.com/tantm97/ai-frontend-design-workflow/main/install.sh | sh';
const LATER = ['9:30', '10:00', '10:30'];

/** One clip: frames as the browser paints them, and the moments and places that a film refers to. */
class Clip {
  constructor(page, folder) {
    Object.assign(this, { page, folder, frames: [], marks: {}, boxes: {} });
    fs.rmSync(folder, { recursive: true, force: true });
    fs.mkdirSync(folder, { recursive: true });
  }

  async start() {
    this.cdp = await this.page.context().newCDPSession(this.page);
    this.cdp.on('Page.screencastFrame', ({ data, metadata, sessionId }) => {
      const file = `${String(this.frames.length).padStart(5, '0')}.jpg`;
      this.frames.push([metadata.timestamp, file]);
      fs.writeFileSync(path.join(this.folder, file), Buffer.from(data, 'base64'));
      this.cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
    });
    const size = { maxWidth: VIEW.width * SCALE, maxHeight: VIEW.height * SCALE };
    await this.cdp.send('Page.startScreencast', { format: 'jpeg', quality: 88, ...size });
    await delay(400);
  }

  /** Name this moment, and keep where some elements are, as shares of the picture. */
  async mark(name, boxes = {}) {
    this.marks[name] = Date.now() / 1000;
    for (const [key, locator] of Object.entries(boxes)) {
      const b = await locator.boundingBox();
      if (b) this.boxes[key] = [b.x / VIEW.width, b.y / VIEW.height, b.width / VIEW.width, b.height / VIEW.height];
    }
  }

  async stop() {
    await this.mark('end');
    await delay(300);
    await this.cdp.send('Page.stopScreencast');
    const zero = this.frames[0][0];
    const marks = Object.fromEntries(Object.entries(this.marks).map(([name, at]) => [name, at - zero]));
    const clip = { frames: this.frames.map(([at, file]) => [at - zero, file]), marks, boxes: this.boxes };
    fs.writeFileSync(path.join(this.folder, 'clip.json'), JSON.stringify(clip));
  }
}

async function openStudio(browser, url, page) {
  const tab = await (await browser.newContext({ viewport: null })).newPage();
  await tab.goto(`${url}?page=${page}`);
  await tab.locator(SEL.systemFrame).first().waitFor();
  await delay(3500); // every frame and its fonts
  const hand = new Hand(tab);
  await hand.show();
  return { tab, hand };
}

/** The line of the README that installs dfw, run in the home of the project, and what the tools answer. */
function installation(project, texts) {
  texts.install = project.shell(INSTALL);
  if (!texts.install.includes('Done.')) throw new Error(`the installer did not end\n${texts.install}`);
  texts.doctor = project.shell('dfw doctor');
  for (const tool of ['claude', 'git', 'python3']) texts[tool] = project.shell(`${tool} --version`);
}

/** Nobody listens: what the Studio says, and the button that helps. */
async function idle(browser, url, out) {
  const { tab, hand } = await openStudio(browser, url, 'order');
  const clip = new Clip(tab, path.join(out, 'idle'));
  await tab.context().grantPermissions(['clipboard-write', 'clipboard-read']);
  await hand.press(KEY.fit);
  await tab.locator('.ptabs button[data-tab="comments"]').click();
  await tab.locator('#listen-copy').waitFor();
  await delay(500);
  await clip.start();
  await clip.mark('idle');
  await delay(1500);
  await hand.click(tab.locator('#listen-copy'));
  await tab.waitForSelector(SEL.toast);
  await clip.mark('copied');
  await delay(1500);
  await clip.stop();
  const request = await tab.evaluate(() => /** @type {any} */ (globalThis).navigator.clipboard.readText());
  await tab.context().close();
  return request;
}

/** The overview: the Design System page, then all screens. */
async function tour(browser, url, out) {
  const { tab, hand } = await openStudio(browser, url, 'system');
  const clip = new Clip(tab, path.join(out, 'tour'));
  await hand.pointAt(tab.locator(SEL.viewport));
  await clip.start();
  await clip.mark('system');
  await hand.pan(0, 5200, 9000);
  await delay(500);
  await clip.mark('order');
  await hand.click(tab.locator(SEL.page('order')));
  await delay(2600);
  await hand.press(KEY.fit);
  await delay(2000);
  await clip.mark('bakery');
  await hand.click(tab.locator(SEL.page('bakery')));
  await delay(1000);
  await hand.press(KEY.fit);
  await delay(1800);
  await clip.stop();
  await tab.context().close();
}

/** A review from the first look to a comment that is closed. */
async function review(browser, url, out, project) {
  const { tab, hand } = await openStudio(browser, url, 'order');
  const clip = new Clip(tab, path.join(out, 'review'));
  const phone = tab.frameLocator(SEL.frame(PHONE.breads));
  const at = (id) => phone.locator(SEL.byId(id));
  const listen = () => project.start(['comments', 'wait', '--timeout', '600'], { stdio: ['ignore', 'pipe', 'inherit'] });
  let agent = listen();
  try {
    await hand.press(KEY.fit);
    await delay(800);
    await clip.start();
    await clip.mark('canvas');
    await hand.pointAt(tab.locator(SEL.frameBox(PHONE.breads)), 0.6, 0.2);
    await delay(500);
    await clip.mark('move');
    await hand.pan(0, 260, 900);
    await hand.pan(0, -260, 900);
    await delay(300);
    await clip.mark('zoom');
    await hand.zoom(-190);
    await delay(500);
    await hand.pan(500, 0, 1200);
    await delay(500);
    await clip.mark('fit');
    await hand.press(KEY.fit);
    await delay(900);

    await clip.mark('play');
    await hand.click(tab.locator(SEL.frameTitle(PHONE.breads)));
    await hand.press(KEY.present);
    await delay(1100);
    const shown = tab.frameLocator('#p-wrap iframe');
    await clip.mark('playing', { phone: tab.locator('#p-wrap iframe') });
    for (const id of ['breads.next', 'pickup.send']) {
      const button = shown.locator(SEL.byId(id));
      await button.scrollIntoViewIfNeeded();
      await hand.click(button);
      await delay(1300);
    }
    await clip.mark('played');
    await hand.press('Escape');
    await delay(700);
    await clip.mark('back');

    await hand.click(tab.locator(SEL.frameTitle(PHONE.breads)));
    await hand.press(KEY.toSelection);
    await delay(900);
    await clip.mark('inspect');
    await hand.click(at('breads.next'));
    await tab.waitForSelector(SEL.inspector);
    await delay(300);
    await clip.mark('inspected', { inspector: tab.locator('#panel') });
    await delay(2500);

    await clip.mark('edit', { title: at('breads.title') });
    await hand.click(at('breads.title'), { count: 2 });
    await phone.locator(`${SEL.byId('breads.title')}${SEL.editing}`).waitFor();
    await hand.press(SELECT_ALL);
    await hand.type(NEW_TITLE);
    await delay(300);
    await hand.press(KEY.commit);
    await at('breads.title').filter({ hasText: NEW_TITLE }).waitFor();
    await clip.mark('edited');
    await delay(1500);

    await clip.mark('comment', { knot: at('breads.knot') });
    await hand.press(KEY.comment);
    await hand.click(at('breads.knot'), { x: 0.7, y: 0.3 });
    await tab.waitForSelector(SEL.composer);
    await clip.mark('writing', { composer: tab.locator('#composer') });
    await tab.locator(SEL.composerText).focus();
    await hand.type(COMMENT);
    await delay(400);
    await hand.press(SAVE_KEY);
    await delay(900);
    await clip.mark('send');
    await hand.click(tab.locator(SEL.send));
    await tab.waitForSelector(SEL.toast);
    await clip.mark('sent');

    // The part of the agent: the comment wakes it, it says so, edits the screen, answers, and listens again.
    if (agent.exitCode === null) await new Promise((resolve) => agent.on('exit', resolve));
    const [comment] = JSON.parse(project.dfw('comments', 'list', '--status', 'active', '--json'));
    await delay(1200);
    project.dfw('comments', 'ack', comment.id);
    await clip.mark('working');
    await delay(1600);
    const file = project.file('design', 'screens', 'breads', 'a.html');
    const knot =
      '<dfw-use c="bread-card" variant="sold-out" name="Cinnamon knot" price="€3.20" left="Sold out" picture="knot" count="0" id="breads.knot">';
    const change = [knot, knot.replace('Sold out', 'Sold out, back on Sunday')];
    project.hook('Edit', { file_path: file, old_string: change[0], new_string: change[1] });
    await delay(1800);
    edit(file, change);
    await at('breads.knot').filter({ hasText: 'Sunday' }).waitFor();
    await clip.mark('changed');
    await delay(1500);
    project.dfw('comments', 'fixed', comment.id, '--message', ANSWER);
    agent = listen();
    await delay(900);
    await clip.mark('fixed');
    await hand.click(tab.locator('button[data-filter="fixed"]'));
    await delay(1500);
    await clip.mark('answered', { card: tab.locator('.comment').first() });
    await delay(800);
    await hand.click(tab.locator('.comment .ok'));
    await delay(1600);
    await clip.stop();
  } finally {
    agent.kill();
    await tab.context().close();
  }
}

/** The approved design: a refused edit, one screen that changes, and the app that somebody built. */
async function after(out, project, texts) {
  const picture = (id) => {
    project.dfw('shoot', '--screen', id, '--bp', 'mobile', '--viewport');
    const shots = project.file('.dfw', 'shots');
    const [last] = fs
      .readdirSync(shots)
      .filter((v) => /^v\d+$/.test(v))
      .sort()
      .reverse();
    return path.join(shots, last, `${id}__a__mobile.png`);
  };
  for (const id of ['breads', 'pickup', 'confirmed', 'baking']) fs.copyFileSync(picture(id), path.join(out, `${id}.png`));
  const file = project.file('design', 'screens', 'pickup', 'a.html');
  texts.asksReopen = project.asks(APPROVALS.reopen);
  texts.refused = project.hook('Edit', { file_path: file }).permissionDecisionReason;
  texts.reopen = project.dfw('reopen', '--screens', 'pickup', '--reason', REASON);
  const last = '<dfw-use c="time-slot" variant="free" time="9:00" left="10 left" id="pickup.t900"></dfw-use>';
  const slot = (time) => last.replace('9:00', time).replace('t900', `t${time.replace(':', '')}`);
  edit(file, [last, [last, ...LATER.map(slot)].join('\n          ')]);
  fs.copyFileSync(picture('pickup'), path.join(out, 'pickup-later.png'));
  texts.asksAgain = project.asks(APPROVALS.again);
  texts.approve2 = project.dfw('approve', 'G2', '--note', 'Three later pick-up times');
  texts.changes = fs.readFileSync(project.file('design', 'CHANGELOG.md'), 'utf8');
  texts.handoff2 = project.dfw('handoff');
  project.commit('design: three later pick-up times, v2');
  texts.verify = await compare(project, false);
  for (const kind of ['design', 'app', 'diff'])
    fs.copyFileSync(project.file('.dfw', 'shots', 'verify', 'breads', `tablet-${kind}.png`), path.join(out, `verify-${kind}.png`));
  texts.verified = await compare(project, true);
  for (const kind of ['app', 'diff'])
    fs.copyFileSync(project.file('.dfw', 'shots', 'verify', 'breads', `tablet-${kind}.png`), path.join(out, `verified-${kind}.png`));
}

/**
 * What "dfw verify" says about the app, with its mistake or mended. Now and then the browser gives a
 * long phone page that repeats its first part (seen with Chrome 156 and 159, dfw 0.9.0 and later):
 * such a run is made again, so that the film does not show a difference that the app does not have.
 */
async function compare(project, mended) {
  for (let i = 0; i < 6; i++) {
    const said = await verifyOnce(project, mended);
    if (Number(said.match(/mobile: ([\d.]+)%/)[1]) < REPEATED) return said;
    console.error('films: the phone page repeats itself; once more');
  }
  throw new Error('dfw verify gave no whole picture of the phone page in six runs');
}

async function verifyOnce(project, mended) {
  const app = await project.app(APP_PORT, mended);
  // Not project.dfw: that one blocks, and the app is served by this process.
  const verify = project.start(['verify', '--screens', 'breads', '--url', `http://localhost:${APP_PORT}`]);
  let said = '';
  for (const stream of [verify.stdout, verify.stderr]) stream.on('data', (part) => (said += part));
  const code = await new Promise((resolve) => verify.on('close', resolve));
  app.close();
  if (code !== 0) throw new Error(`dfw verify (exit ${code})\n${said}`);
  return project.plain(said.trim());
}

/** Record everything into `out`. */
export async function record(out) {
  fs.mkdirSync(out, { recursive: true });
  const project = new Project();
  const executablePath = process.env.DFW_BROWSER || process.env.CHROME_PATH || undefined;
  const args = [`--force-device-scale-factor=${SCALE}`, `--window-size=${VIEW.width},${VIEW.height + BROWSER_BAR}`];
  const browser = await loadPlaywright().chromium.launch({ executablePath, args });
  try {
    const texts = { commands: { ...APPROVALS, install: INSTALL } };
    installation(project, texts);
    project.design();
    texts.init = project.plain(project.initialized);
    texts.asksDirection = project.asks(APPROVALS.direction);
    texts.asksSystem = project.asks(APPROVALS.system);
    const url = await project.studio();
    texts.studio = project.studioSaid;
    project.directions(...STYLES).forEach((png, i) => fs.writeFileSync(path.join(out, `direction-${i}.png`), png));
    project.review();
    texts.check = project.dfw('check', '--states');
    texts.layout = project.dfw('layout', 'check', '--states', '--no-system');
    await tour(browser, url, out);
    texts.request = await idle(browser, url, out);
    const file = project.file('design', 'screens', 'breads', 'a.html');
    const approved = fs.readFileSync(file);
    await review(browser, url, out, project);
    fs.writeFileSync(file, approved);
    texts.asksScreens = project.asks(APPROVALS.screens);
    texts.approve = project.dfw('approve', 'G2', '--note', 'Four screens, phone and tablet');
    texts.handoff = project.dfw('handoff');
    texts.sections = fs.readFileSync(project.file('design', 'handoff', 'v1.md'), 'utf8').match(/^## .+$/gm);
    project.commit('design: v1 approved');
    texts.status = project.dfw('status');
    await after(out, project, texts);
    texts.follow = project.shell(APPROVALS.follow);
    texts.stop = project.dfw('studio', 'stop');
    const all = JSON.stringify(texts);
    for (const own of [os.homedir(), os.userInfo().username, project.temp])
      if (new RegExp(`(?<![\\w-])${own.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&')}(?![\\w-])`).test(all))
        throw new Error(`a text of the films names this machine: ${own}`);
    fs.writeFileSync(path.join(out, 'texts.json'), JSON.stringify(texts, null, 2));
  } finally {
    await browser.close();
    project.remove();
  }
}
