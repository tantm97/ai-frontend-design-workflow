// More selection steps of the Studio end-to-end test, on a page that is hard to pick from: no ids,
// ids that every instance of a master repeats, wrappers and links over content, a disabled button,
// a selection that is deleted, and the keyboard's way out of the canvas.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { still } from './studio-select.mjs';

const KEY = 'hard::a::desktop';
const CARD = `<dfw-component name="tea-card" description="A tea">
<style>.tea-card { padding: 16px; border: 1px solid #8888 } .tea-card h3 { margin: 0 }</style>
<template><article class="tea-card"><h3 data-dfw-id="card.title"><dfw-slot></dfw-slot></h3></article></template>
</dfw-component>`;
const PICTURE = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="600" height="120"><rect width="600" height="120" fill="#7a9"/></svg>')}`;
const LAST = '<li data-dfw-id="hard.c"><strong>Gamma</strong></li>';
const SOURCE = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Hard</title>
<link rel="stylesheet" href="../../tokens/tokens.css">
<style>body { margin: 24px; font: 16px/1.5 sans-serif; background: #fff; color: #111 } section, .row, .cards, .linked, .deco, .stack { margin: 0 0 20px }
.cards, .row { display: flex; gap: 16px; list-style: none; padding: 0 } .row li { padding: 16px 32px; border: 1px solid #8888 }
.hero { position: relative; height: 120px } .hero img { position: absolute; inset: 0; width: 600px; height: 120px } .hero__wrap { position: relative; height: 120px; width: 600px }
.save { padding: 8px 24px; pointer-events: none } .linked, .deco, .stack { position: relative; width: 400px; padding: 16px; border: 1px solid #8888 } .linked * { margin: 0 }
.linked__all, .cover, .glow { position: absolute; inset: 0 } .cover { background: #fed } .glow { background: linear-gradient(90deg, #f0f2, #0ff2) }
.clip { position: relative; height: 10px; margin: 0 0 90px; overflow: hidden } .clip button { position: absolute; top: 30px; left: 0 }
.vh { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap }</style></head>
<body><header><section><p>One</p><p>Two</p></section></header>
<section class="news"><p>Three</p><p class="aim">Four</p></section>
<div class="cards" data-dfw-id="hard.cards">${['Green', 'Black', 'White'].map((t) => `<dfw-use c="tea-card">${t}</dfw-use>`).join('')}</div>
<section class="hero"><img src="${PICTURE}" alt="Tea field"><div class="hero__wrap"><div></div></div></section>
<form data-dfw-id="hard.form"><button class="save" disabled>Save</button><button class="pay" disabled>Pay</button></form>
<div class="clip"><button class="save" disabled>Cut off</button></div>
<div class="linked" data-dfw-id="hard.linked"><h2 data-dfw-id="hard.offer">Offer</h2><p>Only today</p><a class="linked__all" href="#offer"><span class="vh">Open the offer</span></a></div>
<div class="stack"><p>Under</p><div class="cover" aria-hidden="true" title="cover"></div></div>
<div class="deco"><span data-dfw-id="hard.words">Words</span><i class="glow" aria-hidden="true"></i></div>
<ul class="row" data-dfw-id="hard.row"><li data-dfw-id="hard.a"><strong>Alpha</strong></li><li data-dfw-id="hard.b"><strong>Beta</strong></li>${LAST}</ul>
</body></html>`;

/**
 * @param {import('playwright').Page} page a page that shows the Studio
 * @param {string} dir the project folder
 * @param {{ shotsDir?: string | null, dfw: (...args: string[]) => string }} opts
 */
export async function runHardSelectSteps(page, dir, { shotsDir, dfw }) {
  const source = path.join(dir, 'design/screens/hard/a.html');
  fs.mkdirSync(path.dirname(source), { recursive: true });
  fs.mkdirSync(path.join(dir, 'design/system/components'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'design/system/components/tea-card.html'), CARD);
  fs.writeFileSync(source, SOURCE);
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  manifest.screens = [{ id: 'hard', title: 'Hard', variants: [{ id: 'a', label: 'A', file: 'screens/hard/a.html' }] }];
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  await page.click('#page-list button[data-page="screens"]', { timeout: 15000 });
  await page.waitForFunction((k) => window.__dfwStudio.frames.has(k), KEY, { timeout: 15000 });
  await page.keyboard.press('v');
  await page.evaluate((k) => {
    const S = window.__dfwStudio;
    const f = S.frames.get(k);
    S.cam = { z: 0.6, x: 40 - f.x * 0.6, y: 60 - f.y * 0.6 };
  }, KEY);
  const vp = await page.locator('#viewport').boundingBox();
  await page.mouse.move(vp.x + 5, vp.y + vp.height - 5);
  await page.mouse.wheel(0, -1);
  await page.waitForFunction((k) => window.__dfwStudio.frames.get(k)?.loaded, KEY);
  await page.waitForFunction(() => !document.querySelector('#world').classList.contains('moving'));

  const host = page.frameLocator(`.page-canvas:not([hidden]) iframe[name="${KEY}"]`);
  const at = async (/** @type {string} */ css, nth = 0) => {
    await still(page);
    const b = await host.locator(css).nth(nth).boundingBox();
    assert.ok(b, css);
    return /** @type {[number, number]} */ ([b.x + b.width / 2, b.y + b.height / 2]);
  };
  const click = async (/** @type {string} */ css, nth = 0, opts = {}) => page.mouse.click(...(await at(css, nth)), opts);
  const label = () => page.evaluate(() => window.__dfwStudio.sel?.label ?? null);
  const selected = async (/** @type {string | null} */ want) => {
    await page.waitForFunction((w) => (window.__dfwStudio.sel?.label ?? null) === w, want, { timeout: 4000 }).catch(() => {});
    assert.equal(await label(), want);
  };
  const shot = async (/** @type {string} */ name) => shotsDir && page.screenshot({ path: path.join(shotsDir, `select-hard-${name}.png`) });
  const comment = async (/** @type {string} */ css, /** @type {number} */ nth, /** @type {string} */ text) => {
    await page.keyboard.press('c');
    await click(css, nth);
    await page.waitForSelector('#composer:not([hidden])');
    await page.fill('#composer-text', text);
    await page.click('#composer-save');
    await page.waitForFunction(() => document.querySelector('#composer').hidden);
    await page.keyboard.press('v');
  };

  // A selector finds the element that was clicked: without an id around it, and with an id that three instances have.
  await comment('.aim', 0, 'Shorter');
  await comment('[data-dfw-id="card.title"]', 1, 'Stronger');
  await page.click('.ptabs button[data-tab="comments"]');
  await page.click('#send-drafts');
  await page.waitForFunction(() => !document.querySelector('.status[data-s="draft"]'));
  const mine = JSON.parse(dfw('comments', 'list', '--json')).slice(-2);
  const found = await page
    .frame({ name: KEY })
    .evaluate((list) => list.map((s) => [...document.querySelectorAll(s)].map((e) => e.textContent)), mine.map((/** @type {any} */ c) => c.target.selector)); // prettier-ignore
  assert.deepEqual(found, [['Four'], ['Black']], mine.map((/** @type {any} */ c) => c.target.selector).join('\n'));
  const pinOf = async (/** @type {any} */ c) =>
    page.evaluate(([k, id]) => window.__dfwStudio.frames.get(k).pinRects.find((p) => p.id === id)?.rect[0], [KEY, c.id]);
  const second = await page
    .frame({ name: KEY })
    .evaluate(() => document.querySelectorAll('[data-dfw-id="card.title"]')[1].getBoundingClientRect().x);
  assert.equal(await pinOf(mine[1]), second, 'the pin is on the second card');
  const inbox = dfw('comments', 'inbox', '--peek');
  assert.match(inbox, /-> body > section:nth-of-type\(1\) > p:nth-of-type\(2\) "Four"/);
  assert.match(inbox, /-> card\.title, instance 2 of 3, at \[data-dfw-id="hard\.cards"\] > article:nth-of-type\(2\) > h3 "Black"/);
  await shot('1-pins');
  // Opening the comment selects that card's title, also after a reload of the source.
  await page.click(`.comment[data-id="${mine[1].id}"] button.open`);
  const text = () => page.evaluate(() => window.__dfwStudio.sel?.target?.text);
  await page.waitForFunction(() => window.__dfwStudio.sel?.target?.text === 'Black', null, { timeout: 4000 }).catch(() => {});
  assert.equal(await text(), 'Black');

  // A card that comes before it takes its place, not its comment.
  const first = '<dfw-use c="tea-card">Green</dfw-use>';
  fs.writeFileSync(source, SOURCE.replace(first, `<dfw-use c="tea-card">Tea</dfw-use>${first}`));
  await host.locator('[data-dfw-id="card.title"]').nth(3).waitFor();
  const black = await page
    .frame({ name: KEY })
    .evaluate(() => document.querySelectorAll('[data-dfw-id="card.title"]')[2].getBoundingClientRect().x);
  await page
    .waitForFunction(
      ([k, id, x]) => window.__dfwStudio.frames.get(k).pinRects.find((p) => p.id === id)?.rect[0] === x,
      [KEY, mine[1].id, black],
      { timeout: 4000 },
    ) // prettier-ignore
    .catch(() => {});
  assert.equal(await pinOf(mine[1]), black, 'the pin went with its card');
  fs.writeFileSync(source, SOURCE);
  await host.locator('[data-dfw-id="card.title"]').nth(3).waitFor({ state: 'detached' });

  // What a person sees is taken, whatever lies over it without showing.
  const seen = {
    '.hero__wrap': 'img “Tea field”',
    '.save': 'button “Save”',
    '.pay': 'button “Pay”',
    '[data-dfw-id="hard.offer"]': 'hard.offer',
    '.linked p': 'p “Only today”',
    '.cover': 'div',
  };
  /** @type {Record<string, string | null>} */
  const taken = {};
  for (const css of Object.keys(seen)) {
    const [x, y] = await at(css);
    await page.keyboard.press('Escape');
    // The Studio passes it on as a message: a click that overtakes it would be followed by "the parent".
    await page.frame({ name: KEY })?.evaluate(
      () =>
        new Promise((done) => {
          addEventListener('message', (e) => e.data === 'after' && done(null));
          postMessage('after', '*');
        }),
    );
    await page.mouse.move(x + 1, y);
    await page.mouse.click(x, y);
    await page.waitForFunction((w) => window.__dfwStudio.sel?.label === w, seen[css], { timeout: 2000 }).catch(() => {});
    taken[css] = await label();
  }
  assert.deepEqual(taken, seen);
  await click('.save');
  await shot('2-disabled');
  // What its box cuts off is not there: the click is on the ground of the page.
  await click('.clip .save');
  await selected(null);
  await click('[data-dfw-id="hard.b"] strong');
  await selected('strong “Beta”');
  await click('[data-dfw-id="hard.offer"]', 0, { button: 'right' });
  await page.waitForSelector('#pick-menu button');
  const names = () => page.$$eval('#pick-menu button', (b) => b.map((x) => x.textContent));
  assert.ok((await names()).includes('all'), 'the link over the card is in the menu');

  // The menu keeps its keys: letters and Escape do not reach the canvas, the arrows move and outline.
  await page.keyboard.press('h');
  assert.equal(await page.getAttribute('body', 'data-mode'), 'select');
  await page.keyboard.press('ArrowDown');
  await page.waitForFunction(() => window.__dfwStudio.hover?.label === document.activeElement.textContent);
  await shot('3-menu');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#pick-menu', { state: 'hidden' });
  assert.equal(await label(), 'strong “Beta”', 'Escape closed the menu only');

  // A double click edits the words a person sees, under a decoration too.
  await page.mouse.dblclick(...(await at('[data-dfw-id="hard.words"]')));
  await host.locator('[data-dfw-id="hard.words"][contenteditable]').waitFor({ timeout: 4000 });
  await page.keyboard.press('Escape');

  // Tab past the last sibling leaves the canvas for the right panel, Shift+Tab before the first one for the Layers.
  const focusIn = (/** @type {string} */ css) => page.waitForFunction((c) => !!document.activeElement?.closest(c), css, { timeout: 4000 });
  await click('[data-dfw-id="hard.c"] strong');
  await page.keyboard.press('Escape');
  await selected('hard.c');
  await page.keyboard.press('Tab');
  await focusIn('#inspector');
  await shot('4-tab-out');
  await click('[data-dfw-id="hard.a"] strong');
  await page.keyboard.press('Escape');
  await selected('hard.a');
  await page.keyboard.press('Shift+Tab');
  await focusIn('#layers');

  // A card is dragged by its words: what moves is outlined.
  await click('[data-dfw-id="hard.b"] strong');
  await selected('strong “Beta”');
  const [x, y] = await at('[data-dfw-id="hard.b"] strong');
  const [ax] = await at('[data-dfw-id="hard.a"]');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 10, y, { steps: 3 });
  await page.mouse.move(ax - 20, y, { steps: 5 });
  await page.waitForFunction(() => window.__dfwStudio.hover?.label === 'hard.b', null, { timeout: 4000 });
  assert.ok(await page.isVisible('#hover-box'));
  await shot('5-drag');
  await page.mouse.up();
  for (let i = 0; i < 40 && !/hard\.b.*hard\.a/s.test(fs.readFileSync(source, 'utf8')); i++) await page.waitForTimeout(100);
  assert.match(fs.readFileSync(source, 'utf8'), /hard\.b.*hard\.a/s, 'moved in the source');

  // The selected element is deleted from the source: nothing is selected any more, and Escape is free again.
  await click('[data-dfw-id="hard.c"] strong');
  await selected('strong “Gamma”');
  fs.writeFileSync(source, fs.readFileSync(source, 'utf8').replace(LAST, ''));
  await host.locator('[data-dfw-id="hard.c"]').waitFor({ state: 'detached' });
  await selected(null);
  assert.equal(await page.isVisible('#sel-box'), false);
}
