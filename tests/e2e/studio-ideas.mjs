// What a chosen idea means beside the overview, in the Studio's end-to-end test: on the Flow page, in Play
// and in the page list. A project of its own: home still links to the file of the idea that was not
// chosen, as a design does right after the choice. Every miss is collected, then told at once.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const ABOUT = { sentence: 's', special: 's', cost: 'c', fits: 'f' };
const html = (/** @type {string} */ body) =>
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>x</title></head><body>${body}</body></html>`;
const FILES = {
  'home/a': '<a data-dfw-id="home.rooms" href="../room/one.html">Rooms</a>',
  'room/one': '<h1>one</h1><a data-dfw-id="one.more" href="../more/one.html">More</a>',
  'room/two': '<h1>two</h1>',
  'more/one': '<h1>more one</h1>',
  'more/two': '<h1>more two</h1>',
};

/**
 * @param {import('playwright').Browser} browser
 * @param {string} bin the dfw program
 * @param {NodeJS.ProcessEnv} env
 */
export async function runIdeaSteps(browser, bin, env) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-e2e-chosen-'));
  const dfw = (/** @type {string[]} */ ...a) => execFileSync(bin, a, { cwd: dir, env, encoding: 'utf8' });
  const wrong = [];
  const check = (/** @type {boolean} */ ok, /** @type {string} */ what) => ok || wrong.push(what);
  const project = (/** @type {string} */ name) => path.join(dir, 'design', name);
  dfw('init');
  for (const [name, body] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(project(`screens/${name}.html`)), { recursive: true });
    fs.writeFileSync(project(`screens/${name}.html`), html(body));
  }
  const ideas = (/** @type {string} */ id) => ({
    id,
    title: id,
    variants: ['one', 'two'].map((v) => ({ id: v, label: v, file: `screens/${id}/${v}.html`, idea: ABOUT })),
  });
  const manifest = JSON.parse(fs.readFileSync(project('design.json'), 'utf8'));
  manifest.screens = [{ id: 'home', title: 'home', variants: [{ id: 'a', file: 'screens/home/a.html' }] }, ideas('room'), ideas('more')];
  manifest.pages = [
    { id: 'start', title: 'Start', screens: ['home'] },
    { id: 'rooms', title: 'Rooms', screens: ['room', 'more'] },
  ];
  fs.writeFileSync(project('design.json'), JSON.stringify(manifest));
  const url = dfw('studio', 'start').match(/http:\S+/)?.[0] || '';
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  try {
    const shown = () => page.evaluate(() => window.__dfwStudio.page);
    const button = (/** @type {string} */ id) => `#page-list button[data-page="${id}"]`;
    const title = async () => (await page.textContent('#p-title')) || '';
    const walked = () => page.waitForFunction(() => document.querySelectorAll('#play-path li').length === 2);

    // The Flow page is the map, also while ideas wait; on their own page they open.
    await page.goto(`${url}?page=flow`);
    await page.waitForSelector('.page-canvas:not([hidden]) svg.flow .line', { state: 'attached' });
    check(await page.isHidden('#ideas'), 'the overview lies over the Flow page');
    if (await page.isVisible('#ideas')) await page.keyboard.press('Escape');
    check(await page.isVisible('#idea-new'), 'the mark tells of the ideas there');
    await page.selectOption('#idea', 'compare');
    check(await page.isVisible('#ideas'), 'the Idea switch opens the overview there');
    await page.goto(`${url}?page=rooms`);
    await page.waitForSelector('#ideas:not([hidden]) .idea');
    await page.keyboard.press('Escape');

    // One click in the list opens a page, from "All pages" too.
    for (const id of ['flow', 'start']) {
      await page.click(button('__all'));
      await page.click(button(id));
      check((await shown()) === id, `from All pages one click on ${id} leads to ${await shown()}`);
    }

    // The mark counts what waits for the user, not what they chose.
    for (const id of ['room', 'more']) dfw('idea', 'choose', `${id}/two`);
    await page.goto(`${url}?page=rooms`);
    await page.waitForSelector('.page-canvas:not([hidden]) .frame iframe');
    check(await page.isHidden('#idea-new'), `after the choice the mark says ${await page.textContent('#idea-new')}`);

    // A link to the file of the idea set aside leads to the chosen one, for the walk and for a click.
    await page.goto(`${url}?page=flow`);
    await page.click('.flow-play');
    const now = page.frameLocator('#p-frame');
    await now.locator('a[data-dfw-place]').waitFor();
    await page.click('#play-auto');
    await walked();
    check((await title()).includes('two'), `the walk goes to ${await title()}`);
    await page.click('#play-back');
    await now.locator('a[data-dfw-id="home.rooms"]').click();
    await walked();
    check((await title()).includes('two'), `a click goes to ${await title()}`);
    await page.click('#p-close');

    // Who looks at the idea set aside stays in it.
    await page.goto(`${url}?page=rooms`);
    await page.selectOption('#idea', 'room/one');
    const frame = '.page-canvas:not([hidden]) .frame[data-key="room::one::desktop"]';
    await page.dispatchEvent(`${frame} .frame-title`, 'dblclick');
    await now.locator('a[data-dfw-id="one.more"]').click();
    await now.locator('h1', { hasText: 'more' }).waitFor();
    check((await title()).includes('one'), `a link inside the idea set aside goes to ${await title()}`);
  } finally {
    await page.close();
    dfw('studio', 'stop');
    fs.rmSync(dir, { recursive: true, force: true });
  }
  assert.deepEqual(wrong, []);
}
