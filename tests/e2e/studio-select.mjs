// The selection steps of the Studio end-to-end test: what a click, a hover and a comment take, the
// way up and down from there, and where the outline is drawn. studio.e2e.mjs runs them on a screen of
// their own, with real pointer and key input.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

const WIDE = 'pick::a::desktop';
const PHONE = 'pick::a::mobile';
const COMPONENTS = {
  'pick-shell': `<dfw-component name="pick-shell" description="Frame of the page">
<style>.pick { display: grid; grid-template: auto 1fr / minmax(0, 1fr); min-height: 100vh; background: var(--bg); color: var(--fg) } .pick main { padding: 24px }
.pick__bar { padding: 16px 24px }</style>
<template><div class="pick"><header class="pick__bar"><dfw-slot name="bar"></dfw-slot></header><main><dfw-slot></dfw-slot></main></div></template>
</dfw-component>`,
  'task-list': `<dfw-component name="task-list" description="A list of tasks">
<style>.task-list { margin: 0; padding: 0; list-style: none; display: grid; gap: 12px }</style>
<template><ul class="task-list"><dfw-slot></dfw-slot></ul></template>
</dfw-component>`,
  'task-item': `<dfw-component name="task-item" variants="open overdue" props="due" description="One task">
<style>.task-item { position: relative; display: flex; gap: 12px; align-items: center; padding: 16px; border: 1px solid #8888 }
.task-item__meta { display: flex; gap: 8px; margin-left: auto } .task-item__glow { position: absolute; inset: 0; background: linear-gradient(90deg, #f0f2, #0ff2) }
.task-item__add { padding: 8px 16px }</style>
<template><li class="task-item"><strong class="task-item__title"><dfw-slot></dfw-slot></strong>
<div class="task-item__meta"><span class="task-item__due-date">{{due}}</span><dfw-slot name="tag"></dfw-slot></div>
<button type="button" class="task-item__add"><svg width="16" height="16" viewBox="0 0 16 16"><path d="M0 8h16M8 0v16" stroke="currentColor" stroke-width="4"/></svg> <span>Add</span></button>
<span class="task-item__glow" aria-hidden="true"></span></li></template>
</dfw-component>`,
  'pick-tag': `<dfw-component name="pick-tag" description="A small word"><style>.pick-tag { padding: 2px 8px; background: #246; color: #fff }</style>
<template><span class="pick-tag"><dfw-slot></dfw-slot></span></template></dfw-component>`,
};
const item = (/** @type {number} */ n) =>
  `<dfw-use c="task-item" variant="overdue" due="${n} March">Task ${n}<dfw-fill slot="tag"><dfw-use c="pick-tag">Tag ${n}</dfw-use></dfw-fill></dfw-use>`;
const SOURCE = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Pick</title>
<link rel="stylesheet" href="../../tokens/tokens.css">
<style>:root { --bg: #fff; --fg: #111 } [data-theme="dark"] { --bg: #15171a; --fg: #eee } body { margin: 0 }
.cards { display: flex; gap: 16px; overflow-x: auto; margin-top: 24px; max-width: 500px } .cards > div { flex: none; width: 280px; padding: 24px 0; border: 1px solid #8888; text-align: center }</style></head>
<body><dfw-use c="pick-shell"><dfw-fill slot="bar"><h1 data-dfw-id="pick.title">Tasks</h1></dfw-fill>
<dfw-use c="task-list" id="pick.list">${[1, 2, 3].map(item).join('')}</dfw-use>
<div class="cards" data-dfw-id="pick.cards"><div data-dfw-id="pick.one">One</div><div data-dfw-id="pick.two">Two</div><div data-dfw-id="pick.three">Three</div></div>
</dfw-use></body></html>`;

/** Wait until the camera stands: a point measured while it glides is somewhere else a moment later. */
export const still = (/** @type {import('playwright').Page} */ page) =>
  page.evaluate(async () => {
    const place = () => {
      const r = document.querySelector('.page-canvas:not([hidden]) .frame-body').getBoundingClientRect();
      return `${r.x} ${r.y} ${r.width}`;
    };
    for (let last = '', same = 0; same < 4;) {
      await new Promise((next) => requestAnimationFrame(next));
      const now = place();
      same = now === last && !document.querySelector('#world').classList.contains('moving') ? same + 1 : 0;
      last = now;
    }
  });

/**
 * @param {import('playwright').Page} page a page that shows the Studio
 * @param {string} dir the project folder
 * @param {{ shotsDir?: string | null, dfw: (...args: string[]) => string }} opts
 */
export async function runSelectSteps(page, dir, { shotsDir, dfw }) {
  const write = (/** @type {string} */ rel, /** @type {string} */ text) => {
    fs.mkdirSync(path.dirname(path.join(dir, rel)), { recursive: true });
    fs.writeFileSync(path.join(dir, rel), text);
  };
  for (const [name, text] of Object.entries(COMPONENTS)) write(`design/system/components/${name}.html`, text);
  write('design/screens/pick/a.html', SOURCE);
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  manifest.screens = [{ id: 'pick', title: 'Pick', variants: [{ id: 'a', label: 'A', file: 'screens/pick/a.html' }] }];
  manifest.states = [];
  manifest.themes = ['light', 'dark'];
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  await page.click('#page-list button[data-page="screens"]', { timeout: 15000 });
  await page.waitForFunction((k) => window.__dfwStudio.frames.has(k), WIDE, { timeout: 15000 });
  const bps = page.locator('#breakpoints .ms-all input');
  if (!(await bps.isChecked())) {
    await page.click('#bp-menu summary');
    await bps.check();
    await page.click('#bp-menu summary');
  }

  let key = WIDE;
  const frame = () => page.frame({ name: key });
  const el = (/** @type {string} */ css) => page.frameLocator(`.page-canvas:not([hidden]) iframe[name="${key}"]`).locator(css).first();
  const center = async (/** @type {string} */ css) => {
    await still(page);
    const b = await el(css).boundingBox();
    assert.ok(b, css);
    return [b.x + b.width / 2, b.y + b.height / 2];
  };
  const click = async (/** @type {string} */ css, opts = {}) => {
    const [x, y] = await center(css);
    await page.mouse.click(x, y, opts);
  };
  const shot = async (/** @type {string} */ name) => shotsDir && page.screenshot({ path: path.join(shotsDir, `select-${name}.png`) });
  const label = () => page.evaluate(() => window.__dfwStudio.sel?.label ?? null);
  const selected = async (/** @type {string | null} */ want) => {
    await page.waitForFunction((w) => (window.__dfwStudio.sel?.label ?? null) === w, want, { timeout: 4000 }).catch(() => {});
    assert.equal(await label(), want);
  };
  const box = (/** @type {string} */ css) => page.locator(css).boundingBox();
  /** Show the frame's top left corner at zoom z, and the whole of it in reach. */
  const view = async (/** @type {string} */ k, /** @type {number} */ z) => {
    key = k;
    await page.evaluate(
      ([k, z]) => {
        const S = window.__dfwStudio;
        const f = S.frames.get(k);
        S.cam = { z, x: 40 - f.x * z, y: 60 - f.y * z };
      },
      [k, z],
    );
    const vp = await box('#viewport');
    await page.mouse.move(vp.x + 5, vp.y + vp.height - 5);
    await page.mouse.wheel(0, -1);
    await page.waitForFunction((k) => window.__dfwStudio.frames.get(k)?.loaded, k);
    await page.waitForFunction(() => !document.querySelector('#world').classList.contains('moving'));
  };
  /** The marks of the selection that leave the device frame, both measured at one moment. */
  const inside = async (/** @type {string} */ what) => {
    await still(page);
    const out = await page.evaluate((k) => {
      const f = document.querySelector(`.page-canvas:not([hidden]) .frame[data-key="${k}"] .frame-body`).getBoundingClientRect();
      return ['#sel-box', '#sel-box .tag', '#sel-box .dims']
        .map((css) => [css, document.querySelector(css).getBoundingClientRect()])
        .filter(([, b]) => b.width && (b.left < f.left - 1 || b.top < f.top - 1 || b.right > f.right + 1 || b.bottom > f.bottom + 1))
        .map(([css, b]) => `${css} ${JSON.stringify(b)} leaves ${JSON.stringify(f)}`);
    }, key);
    assert.deepEqual(out, [], what);
  };

  await view(WIDE, 0.6);
  // One click takes what is seen there, at any depth, in a slot too; a hover shows the same.
  const takes = [
    ['.task-item__due-date', 'due date'],
    ['.pick-tag', 'pick-tag'],
    ['.task-item__title', 'title'],
    ['.task-item__add svg', 'add'],
    ['.task-item__add span', 'add'],
    ['[data-dfw-id="pick.title"]', 'pick.title'],
  ];
  for (const [css, want] of takes) {
    const [x, y] = await center(css);
    await page.mouse.move(x + 1, y);
    await page.waitForFunction((w) => window.__dfwStudio.hover?.label === w, want, { timeout: 4000 }).catch(() => {});
    assert.equal(await page.evaluate(() => window.__dfwStudio.hover?.label), want, `hover ${css}`);
    await page.mouse.click(x, y);
    await selected(want);
  }
  await page.keyboard.down('Alt');
  await click('.task-item__due-date');
  await page.keyboard.up('Alt');
  await page.waitForFunction(() => window.__dfwStudio.sel?.target?.tag === 'span');
  assert.equal(await label(), 'glow', 'with Alt: the exact element, here the decoration on top');

  // The way to it: a path whose steps select, and the component it is part of.
  await click('.task-item__due-date');
  await selected('due date');
  await page.waitForFunction(() => document.querySelector('#inspector .path'));
  const steps = () => page.$$eval('#inspector .path > :not([aria-hidden])', (s) => s.map((x) => x.textContent));
  assert.deepEqual(await steps(), ['pick-shell', 'main', 'task-list', 'task-item · overdue', 'due date']);
  assert.match(await page.textContent('#inspector'), /part of task-item · overdue/);
  assert.equal(await page.$eval('#layers [aria-selected="true"] .nm', (e) => e.textContent), 'due date', 'Layers opens down to it');
  await shot('1-child');
  await page.hover('#inspector .path button:has-text("task-item")');
  await page.waitForFunction(() => window.__dfwStudio.hover?.label === 'task-item · overdue');
  await shot('2-path-hover');
  await page.click('#inspector .path button:has-text("task-item")');
  await selected('task-item · overdue');

  // Keys: Enter to the first child, Tab and Shift+Tab to the siblings, Escape to the parent and out.
  await click('.task-item__due-date');
  await selected('due date');
  await page.keyboard.press('Tab');
  await selected('pick-tag');
  await page.keyboard.press('Shift+Tab');
  await selected('due date');
  await page.keyboard.press('Escape');
  await selected('task-item · overdue');
  await page.keyboard.press('Enter');
  await selected('title');
  for (const up of ['task-item · overdue', 'task-list', 'main', 'pick-shell, the whole page', null]) {
    await page.keyboard.press('Escape');
    await selected(up);
  }

  // The empty ground selects nothing, and a click there ends a selection.
  await click('.task-item__title');
  await selected('title');
  const clickGround = async () => {
    await still(page);
    const ground = await el('main').boundingBox();
    await page.mouse.click(ground.x + ground.width / 2, ground.y + ground.height - 20);
  };
  await clickGround();
  await selected(null);
  assert.equal(await page.isVisible('#sel-box'), false);
  await page.click('#layers .row >> nth=0');
  await selected('pick-shell, the whole page');
  await inside('the whole page');
  await shot('3-whole-page');

  // Right click: what lies over each other, top first.
  await click('.task-item__due-date', { button: 'right' });
  await page.waitForSelector('#pick-menu button');
  const stack = await page.$$eval('#pick-menu button', (b) => b.map((x) => x.textContent));
  assert.deepEqual(stack.slice(0, 3), ['glow', 'due date', 'task-item · overdue']);
  await shot('4-stack');
  await page.click('#pick-menu button:has-text("due date")');
  await selected('due date');

  // A comment on a part carries what finds it again; one on the ground is about the whole page.
  await page.keyboard.press('c');
  await page.waitForFunction(() => document.body.dataset.mode === 'comment');
  await click('.task-item__due-date');
  await page.waitForSelector('#composer:not([hidden])');
  assert.match(await page.textContent('#composer-target'), /→ due date, in task-item · overdue$/);
  await page.fill('#composer-text', 'Red when late');
  await page.click('#composer-save');
  await page.waitForFunction(() => document.querySelector('#composer').hidden);
  await clickGround();
  await page.waitForSelector('#composer:not([hidden])');
  assert.match(await page.textContent('#composer-target'), /→ pick-shell, the whole page$/);
  await shot('5-comment-page');
  await page.fill('#composer-text', 'More air');
  await page.click('#composer-save');
  await page.waitForFunction(() => document.querySelector('#composer').hidden);
  await page.click('#send-drafts');
  await page.waitForFunction(() => !document.querySelector('.status[data-s="draft"]'));
  const cards = await page.$$eval('#comments .comment-target, .comment-target', (c) => c.map((x) => x.textContent.split(' · design')[0]));
  assert.deepEqual(cards, ['pick-shell, the whole page', 'due date, in task-item · overdue']);
  const inbox = dfw('comments', 'inbox', '--peek');
  assert.match(
    inbox,
    /-> pick\.list, in it \[data-dfw-id="pick\.list"\] > li:nth-of-type\(1\) > div > span:nth-of-type\(1\) "1 March".* component task-item\/overdue/,
  );
  assert.match(inbox, /-> the whole page, /);
  await page.keyboard.press('v');

  // The outline stays in the device frame and in the row that scrolls, at any zoom.
  for (const [k, z, name] of /** @type {[string, number, string][]} */ ([
    [PHONE, 1, 'phone'],
    [PHONE, 0.5, 'phone-half'],
    [WIDE, 0.6, 'wide'],
  ])) {
    await view(k, z);
    await frame().evaluate(() => document.querySelector('.cards').scrollTo(0, 0));
    const row = await el('.cards').boundingBox();

    const b = await el(`[data-dfw-id="pick.two"]`).boundingBox();
    await page.mouse.click(b.x + 8 * z, b.y + b.height / 2);
    await selected('pick.two');
    await inside(name);
    const line = await box('#sel-box');
    for (const pin of await page.$$eval(`#pins button[data-key="${k}"]`, (b) => b.map((x) => parseFloat(x.style.left))))
      assert.ok(
        pin <= (await page.locator(`.frame[data-key="${k}"] .frame-body`).boundingBox()).width + 281,
        `${name}: a pin is at the frame`,
      );
    assert.ok(line.x + line.width <= row.x + row.width + 2, `${name}: the outline ends with the row`);
    await shot(`6-${name}`);
    await frame().evaluate(() => document.querySelector('.cards').scrollBy(200, 0));
    await page.waitForFunction((x) => document.querySelector('#sel-box').getBoundingClientRect().x < x - 20, line.x);
    await inside(`${name}, scrolled`);
    await frame().evaluate(() => document.querySelector('.cards').scrollTo(0, 0));
    await click('[data-dfw-id="pick.one"]');
    await selected('pick.one');
    await frame().evaluate(() => document.querySelector('.cards').scrollTo(9999, 0));
    await page.waitForFunction(() => window.__dfwStudio.sel?.seen === null);
    assert.equal(await page.textContent('#sel-box .tag'), 'pick.one (scrolled out of sight)');
    await inside(`${name}, out of sight`);
    await shot(`7-${name}-away`);
  }
  // Dark theme and a dark Studio.
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.selectOption('#theme', 'dark');
  for (const [k, z, name] of /** @type {[string, number, string][]} */ ([
    [PHONE, 1, 'phone'],
    [WIDE, 0.6, 'wide'],
  ])) {
    await view(k, z);
    await el('.cards').waitFor();
    await frame().evaluate(() => document.querySelector('.cards').scrollTo(60, 0));
    const b = await el('[data-dfw-id="pick.two"]').boundingBox();
    await page.mouse.click(b.x + 8 * z, b.y + b.height / 2);
    await selected('pick.two');
    await inside(`${name}, dark`);
    await shot(`8-${name}-dark`);
  }
  await page.emulateMedia({ colorScheme: null });
}
