// Records what the films show: the Studio while somebody uses it, pictures of the screens, and what
// the commands print. Everything is real; only the part of the AI agent is played by this script,
// which runs the same dfw commands and makes the same edits as an agent.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { edit, loadPlaywright, Project } from './project.mjs';
import { bell } from './bell.mjs';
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
const QUESTION = 'Can guests pay here?';
const REPLY = 'No: the page of requirements says that guests pay at the counter.';
const WISH = 'With the one tap of The usual, for regulars.';
const CHOOSE = `dfw idea choose _directions/shelf --note "${WISH}"`;
/** The release that is there before the update of the film about the first run. */
const OLDER = '0.14.3';
const REASON = 'Guests want to come later';
const APPROVALS = {
  direction: 'dfw approve G1 --note "The shelf, in Warm craft"',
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
  await tab.locator(SEL.systemFrame).first().waitFor({ state: 'attached' });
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
  await hand.pan(0, 2600, 4500);
  await delay(500);
  const page = tab.frameLocator(SEL.systemFrame + ' iframe');
  await hand.click(page.locator('#contents a[href="#group-1"]'));
  await delay(1500);
  await clip.mark('components');
  await hand.pointAt(tab.locator(SEL.viewport), 0.6, 0.6);
  await hand.pan(0, 2600, 5000);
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

/** The Design System page: find a component by its name, and read its card. */
async function book(browser, url, out) {
  const { tab, hand } = await openStudio(browser, url, 'order');
  const clip = new Clip(tab, path.join(out, 'book'));
  const page = tab.frameLocator(SEL.systemFrame + ' iframe');
  await hand.press(KEY.fit);
  await delay(800);
  await clip.start();
  await clip.mark('before');
  await hand.click(tab.locator(SEL.page('system')));
  await delay(2500);
  await clip.mark('book', { contents: page.locator('#contents') });
  await hand.pointAt(tab.locator(SEL.viewport), 0.6, 0.6);
  await hand.pan(0, 1500, 2600);
  await delay(600);
  await clip.mark('find', { find: page.locator('.ds-find input') });
  await hand.click(page.locator('.ds-find input'));
  await hand.type('bread');
  await delay(700);
  await clip.mark('found', { found: page.locator('a[href="#c-bread-card"]') });
  await hand.click(page.locator('a[href="#c-bread-card"]'));
  await delay(1800);
  const card = page.locator('#c-bread-card');
  await clip.mark('card', { card });
  await hand.pointAt(card, 0.9, 0.3);
  await delay(1500);
  await hand.pointAt(card, 0.3, 0.86);
  await clip.mark('rules');
  await delay(1500);
  const developers = card.locator('details.ds-dev > summary');
  await developers.scrollIntoViewIfNeeded();
  await delay(300);
  await clip.mark('folded', { developers });
  await hand.click(developers);
  await delay(600);
  await hand.pan(0, 260, 800);
  await clip.mark('unfolded');
  await delay(2200);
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
    const price = at('breads.sourdough').locator('.bread__price');
    await hand.pointAt(price, 0.3, 0.3);
    await delay(900);
    await clip.mark('hover', { price });
    await hand.click(price, { x: 0.3, y: 0.3 });
    await delay(600);
    await clip.mark('price', { path: tab.locator('#inspector .path') });
    await delay(1800);
    // dfw 0.15.0: after a click on the title of a frame the canvas has the focus, and Tab leaves it.
    await tab.locator(SEL.viewport).evaluate((/** @type {HTMLElement} */ e) => e.blur());
    for (const step of ['Escape', 'Enter', 'Tab']) {
      await hand.press(step);
      await delay(300);
      await clip.mark(step);
      await delay(1100);
    }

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
    await clip.mark('more'); // the Studio is still in the mode for comments
    await hand.click(at('breads.order'), { x: 0.2, y: 0.5 });
    await tab.waitForSelector(SEL.composer);
    await tab.locator(SEL.composerText).focus();
    await hand.type(QUESTION);
    await delay(400);
    await hand.press(SAVE_KEY);
    await delay(900);
    await clip.mark('send');
    await hand.click(tab.locator(SEL.send));
    await tab.waitForSelector(SEL.toast);
    await clip.mark('sent');

    // The part of the agent: the comment wakes it, it says so, edits the screen, answers, and listens again.
    if (agent.exitCode === null) await new Promise((resolve) => agent.on('exit', resolve));
    const sent = JSON.parse(project.dfw('comments', 'list', '--status', 'active', '--json'));
    const [comment, asked] = [COMMENT, QUESTION].map((text) => sent.find((/** @type {any} */ c) => c.comment === text));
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
    project.dfw('comments', 'reply', asked.id, '--message', REPLY);
    agent = listen();
    await delay(900);
    await clip.mark('fixed');
    await hand.click(tab.locator('button[data-filter="fixed"]'));
    await delay(1500);
    const card = (/** @type {string} */ text) => tab.locator('.comment').filter({ hasText: text });
    await clip.mark('answered', { card: card(COMMENT) });
    await delay(800);
    await hand.click(card(COMMENT).locator('.ok'));
    await delay(1600);
    await clip.mark('reply', { reply: card(QUESTION) });
    await hand.pointAt(card(QUESTION).locator('.status'));
    await delay(2000);
    await clip.mark('settle');
    await hand.pointAt(card(QUESTION).getByRole('button', { name: 'Reply' }));
    await delay(700);
    await hand.click(card(QUESTION).locator('.ok'));
    await delay(1600);
    await clip.stop();
  } finally {
    agent.kill();
    await tab.context().close();
  }
}

/** Three ideas side by side: try one, look at one alone, choose one, and then its looks. */
async function explore(browser, url, out, project, texts) {
  const { tab, hand } = await openStudio(browser, url, 'explorations');
  const clip = new Clip(tab, path.join(out, 'ideas'));
  const card = (/** @type {string} */ id) => tab.locator(`#ideas-body [data-idea="${id}"]`);
  const agent = project.start(['comments', 'wait', '--timeout', '600'], { stdio: ['ignore', 'pipe', 'inherit'] });
  const select = async (/** @type {string} */ what, /** @type {string} */ value) => {
    await hand.click(tab.locator(what), { x: 0.6 });
    await hand.press('Escape'); // the list of the system is in no picture of the page
    await tab.selectOption(what, value);
  };
  const names = (/** @type {string} */ what) => tab.$$eval(`${what} option`, (all) => all.map((o) => o.textContent));
  try {
    await clip.start();
    await clip.mark('open');
    await delay(1500);
    await hand.pointAt(card('shelf'), 0.5, 0.9);
    await hand.pan(0, 330, 1100);
    await clip.mark('cards', { shelf: card('shelf'), usual: card('usual'), counter: card('counter') });
    for (const id of ['shelf', 'usual', 'counter']) {
      await hand.pointAt(card(id).locator('h3'));
      await delay(900);
    }
    await hand.pointAt(card('shelf').locator('.idea-mark.rec'));
    await clip.mark('recommended', { rec: card('shelf').locator('.idea-mark.rec') });
    await delay(1600);

    await clip.mark('try', { try: card('usual').locator('button[data-try]') });
    await hand.click(card('usual').locator('button[data-try]'));
    await delay(1400);
    await clip.mark('trying', { idea: tab.locator('#p-wrap iframe') });
    await delay(700);
    await hand.click(tab.frameLocator('#p-wrap iframe').locator(SEL.byId('usual.again')));
    await clip.mark('tried');
    await delay(1600);
    await hand.press('Escape');
    await delay(900);
    await clip.mark('back');
    await delay(600);

    texts.ideaMenu = await names('#idea');
    await clip.mark('switch', { idea: tab.locator('#idea-wrap'), theme: tab.locator('#theme-wrap') });
    await hand.pointAt(tab.locator('#idea'), 0.6);
    await delay(900);
    await select('#idea', '_directions/counter');
    await delay(1400);
    await clip.mark('one');
    await delay(1000);
    await clip.mark('grey');
    await hand.pointAt(tab.locator('#theme-wrap'));
    texts.themesLater = await tab.getAttribute('#theme-wrap', 'title');
    await delay(1800);
    await clip.mark('again');
    await select('#idea', 'compare');
    await delay(1200);

    await hand.pointAt(card('shelf'), 0.5, 0.9);
    await hand.pan(0, 600, 800);
    await clip.mark('choose', { choose: card('shelf') });
    await hand.click(card('shelf').locator('button[data-choose]'));
    await card('shelf').locator('textarea').waitFor();
    await clip.mark('writing');
    await hand.type(WISH);
    await delay(500);
    await clip.mark('sending');
    await hand.click(card('shelf').locator('button[type="submit"]'));
    await clip.mark('sent');
    if (agent.exitCode === null) await new Promise((resolve) => agent.on('exit', resolve));
    const [comment] = JSON.parse(project.dfw('comments', 'list', '--status', 'active', '--json'));
    texts.choice = comment.comment;
    await delay(900);
    project.dfw('comments', 'ack', comment.id);
    await delay(300);
    await clip.mark('heard');
    await delay(2000);

    const other = tab.locator('.idea-other');
    await other.scrollIntoViewIfNeeded();
    await delay(400);
    await clip.mark('other', { other });
    await hand.click(other.locator('button[data-choose]'));
    await delay(2200);
    await clip.mark('asking', { other });
    await hand.click(other.getByRole('button', { name: 'Cancel' }));
    await delay(700);

    texts.chosen = project.shell(CHOOSE);
    await tab.waitForSelector('.idea.chosen');
    await tab.locator('#ideas').evaluate((e) => e.scrollTo({ top: 0, behavior: 'smooth' }));
    await delay(1800);
    await clip.mark('chosen', { card: card('shelf') });
    await delay(1500);
    await clip.stop();
  } finally {
    agent.kill();
    await tab.context().close();
  }
  texts.ideaList = project.dfw('idea', 'list');
  project
    .directions(...STYLES)
    .forEach((/** @type {Buffer} */ png, /** @type {number} */ i) => fs.writeFileSync(path.join(out, `direction-${i}.png`), png));
  await looks(browser, url, out, texts);
}

/** The chosen idea in its themes; the ideas that were not chosen. */
async function looks(browser, url, out, texts) {
  const { tab, hand } = await openStudio(browser, url, 'explorations');
  const clip = new Clip(tab, path.join(out, 'looks'));
  if (await tab.isVisible('#ideas')) await tab.click('#ideas-close');
  await tab.selectOption('#idea', '_directions/shelf');
  await delay(1500);
  const themes = await tab.$$eval('#theme option', (all) => all.map((o) => [/** @type {HTMLOptionElement} */ (o).value, o.textContent]));
  texts.themeMenu = themes.map(([, name]) => name);
  await clip.start();
  await clip.mark('looks', { theme: tab.locator('#theme-wrap') });
  await delay(900);
  for (const style of STYLES) {
    const [value] = themes.find(([v]) => v.includes(style));
    await hand.click(tab.locator('#theme'), { x: 0.6 });
    await hand.press('Escape');
    await tab.selectOption('#theme', value);
    await delay(700);
    await clip.mark(style);
    await delay(1900);
  }
  await hand.click(tab.locator('#theme'), { x: 0.6 });
  await hand.press('Escape');
  await tab.selectOption('#theme', themes.find(([v]) => v.includes(STYLES[0]))[0]);
  await delay(700);
  await clip.mark('picked');
  await delay(1500);
  await tab.selectOption('#idea', 'compare');
  await delay(1500);
  const aside = tab.locator('.idea-aside');
  await aside.scrollIntoViewIfNeeded();
  await delay(500);
  await clip.mark('aside', { aside });
  await delay(600);
  await hand.click(aside.locator('summary'), { x: 0.05 });
  await delay(600);
  await hand.pan(0, 500, 900);
  await clip.mark('unfolded');
  await delay(2400);
  await clip.stop();
  await tab.context().close();
}

/** The Flow page: the map, a button that leads nowhere, and a walk; then a screen with a sound. */
async function walk(browser, url, out, project) {
  const { tab, hand } = await openStudio(browser, url, 'order');
  const clip = new Clip(tab, path.join(out, 'walk'));
  const file = project.file('design', 'screens', 'pickup', 'a.html');
  const frame = (/** @type {string} */ id) => tab.locator(`.page-canvas:not([hidden]) .frame[data-key^="${id}::"]`).first();
  const shown = tab.frameLocator('#p-wrap iframe');
  await hand.press(KEY.fit);
  await delay(600);
  await clip.start();
  await clip.mark('before');
  await hand.click(tab.locator('#page-list button[data-page="flow"]'));
  await delay(2200);
  await clip.mark('map', { first: frame('breads'), last: frame('confirmed') });
  await hand.pointAt(frame('breads'));
  await delay(1100);
  await hand.pointAt(frame('pickup'));
  await delay(700);
  await clip.mark('lit');
  await delay(1700);
  await hand.pointAt(tab.locator('#flow-bar'), 0.5, 0.5);
  await delay(300);
  const [right, wrong] = ['confirmed', 'thanks'].map((id) => `data-dfw-goto="${id}"`);
  // The Studio draws the map again when design.json changes, as it does after the work of an agent.
  const list = project.file('design', 'design.json');
  const link = (/** @type {[string, string]} */ change) => {
    edit(file, change);
    fs.appendFileSync(list, '\n');
  };
  link([right, wrong]);
  const broken = tab.locator('.flow-broken');
  await broken.waitFor();
  await delay(400);
  await clip.mark('broken', { broken });
  await hand.click(broken.locator('summary'));
  await delay(2200);
  await clip.mark('named');
  link([wrong, right]);
  await broken.waitFor({ state: 'detached' });
  await delay(900);
  await clip.mark('mended');
  await delay(700);

  await clip.mark('play', { play: tab.locator('.flow-play').first() });
  await hand.click(tab.locator('.flow-play').first());
  await delay(1500);
  await clip.mark('playing', { phone: tab.locator('#p-wrap iframe'), bar: tab.locator('#play-bar') });
  for (const id of ['breads.next', 'pickup.send']) {
    const button = shown.locator(SEL.byId(id));
    await button.scrollIntoViewIfNeeded();
    await delay(500);
    await hand.click(button);
    await delay(1400);
  }
  await clip.mark('ordered');
  await hand.click(tab.locator('#play-restart'));
  await delay(900);
  await clip.mark('auto', { auto: tab.locator('#play-auto') });
  await hand.click(tab.locator('#play-auto'));
  await tab.locator('#play-now').filter({ hasText: 'Ordered' }).waitFor({ state: 'attached' });
  await delay(1500);
  await clip.mark('walked');
  await hand.press('Escape');
  await delay(900);
  await clip.mark('path');
  await hand.pointAt(tab.locator('#flow-bar'), 0.6, 0.5);
  await delay(2200);

  await clip.mark('choose');
  await hand.click(frame('pickup').locator('.frame-title'));
  await delay(900);
  const here = tab.locator('.flow-play.quiet');
  await clip.mark('here', { here });
  await hand.click(here);
  await delay(2200);
  await clip.mark('middle');
  await hand.press('Escape');
  await delay(900);
  await clip.stop();
  await tab.context().close();
}

/** The last screen has a bell: still on the canvas, heard in the full window. */
async function ring(browser, url, out) {
  const { tab, hand } = await openStudio(browser, url, 'order');
  const clip = new Clip(tab, path.join(out, 'ring'));
  const last = 'confirmed::a::mobile';
  await hand.press(KEY.fit);
  await delay(600);
  await clip.start();
  await clip.mark('canvas');
  await delay(500);
  await hand.click(tab.locator(SEL.frameTitle(last)));
  await hand.press(KEY.toSelection);
  await delay(900);
  const inFrame = tab.frameLocator(SEL.frame(last)).locator(SEL.byId('confirmed.bell'));
  await hand.pointAt(inFrame, 0.5, 1.8);
  await clip.mark('still', { bell: inFrame });
  await delay(2600);
  await clip.mark('open');
  await hand.press(KEY.present);
  await delay(1300);
  const player = tab.frameLocator('#p-wrap iframe').locator(SEL.byId('confirmed.bell'));
  await player.scrollIntoViewIfNeeded();
  await delay(300);
  await clip.mark('full', { player });
  const at = await hand.box(player);
  await hand.click(player, { x: 22 / at.width });
  while ((await player.evaluate((/** @type {HTMLAudioElement} */ e) => e.currentTime)) === 0) await delay(20);
  await clip.mark('rings');
  await delay(3000);
  await clip.stop();
  await tab.context().close();
}

/** The approved design: a refused edit, one screen that changes, and the app that somebody built. */
async function after(out, project, texts) {
  const picture = (id) => project.shoot(id, [`${id}__a__mobile`])[0];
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
 * long phone page that repeats its first part, as in Project.shoot: such a run is made again, so
 * that the film does not show a difference that the app does not have.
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

/** The bakery from the first command to the app that somebody built: most of the films. */
async function bakery(project, browser, out, texts) {
  texts.commands = { ...APPROVALS, install: INSTALL, choose: CHOOSE };
  installation(project, texts);
  project.design();
  texts.init = project.plain(project.initialized);
  texts.asksSystem = project.asks(APPROVALS.system);
  const url = await project.studio();
  texts.studio = project.studioSaid;
  project.review();
  texts.check = project.dfw('check', '--states');
  texts.layout = project.dfw('layout', 'check', '--states', '--no-system');
  await tour(browser, url, out);
  await book(browser, url, out);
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
}

/** The first choice: three ideas, then three looks of the chosen one. */
async function ideas(project, browser, out, texts) {
  project.ideas();
  const url = await project.studio();
  for (const id of ['shelf', 'usual', 'counter'])
    fs.copyFileSync(project.shoot('_directions', [`_directions__${id}__mobile`])[0], path.join(out, `idea-${id}.png`));
  await explore(browser, url, out, project, texts);
  texts.asksDirection = project.asks(APPROVALS.direction);
}

/** A walk through the screens. The bell of the last one is made here. */
async function flow(project, browser, out) {
  project.design();
  const url = await project.studio();
  await walk(browser, url, out, project);
  const sound = bell();
  for (const file of [project.file('design', 'assets', 'bell.wav'), path.join(out, 'bell.wav')]) fs.writeFileSync(file, sound);
  const change = '<div data-dfw-id="confirmed.change">';
  const player = '<audio controls src="../../assets/bell.wav" data-dfw-id="confirmed.bell" aria-label="The bell of the shop"></audio>';
  edit(project.file('design', 'screens', 'confirmed', 'a.html'), [change, `${player}\n      ${change}`]);
  await ring(browser, url, out);
}

/** The line that installs dfw, on a machine that has an older release. */
async function update(project, _browser, _out, texts) {
  project.shell(INSTALL.replace('| sh', `| DFW_VERSION=${OLDER} sh`));
  texts.update = project.shell(INSTALL);
}

/** Record everything into `out`. A part that is there already is kept: delete <part>.json to record it again. */
export async function record(out) {
  fs.mkdirSync(out, { recursive: true });
  const executablePath = process.env.DFW_BROWSER || process.env.CHROME_PATH || undefined;
  const args = [`--force-device-scale-factor=${SCALE}`, `--window-size=${VIEW.width},${VIEW.height + BROWSER_BAR}`];
  const texts = {};
  for (const part of [bakery, ideas, flow, update]) {
    const file = path.join(out, `${part.name}.json`);
    if (!fs.existsSync(file)) {
      const project = new Project();
      const browser = await loadPlaywright().chromium.launch({ executablePath, args });
      try {
        /** @type {Record<string, any>} */
        const said = {};
        await part(project, browser, out, said);
        const all = JSON.stringify(said);
        for (const own of [os.homedir(), os.userInfo().username, project.temp])
          if (new RegExp(`(?<![\\w-])${own.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&')}(?![\\w-])`).test(all))
            throw new Error(`a text of the films names this machine: ${own}`);
        fs.writeFileSync(file, JSON.stringify(said, null, 2));
      } finally {
        await browser.close();
        project.remove();
      }
    }
    Object.assign(texts, JSON.parse(fs.readFileSync(file, 'utf8')));
  }
  fs.writeFileSync(path.join(out, 'texts.json'), JSON.stringify(texts, null, 2));
}
