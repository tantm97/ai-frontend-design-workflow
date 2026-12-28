// The drag steps of the Studio end-to-end test: resizing by an edge at several canvas zooms, and
// sideways swipes. Real pointer and wheel input. studio.e2e.mjs runs them one after the other; each
// starts from the untouched file, so one can also run alone.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';

const KEY = 'edges::a::desktop';
const ZOOMS = [1, 0.5, 0.2];
const SOURCE = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Edges</title>
  <link rel="stylesheet" href="../../tokens/tokens.css">
  <style>body { margin: 0 } main { padding: 40px } main section { margin-bottom: 40px } main div { min-height: 120px }
    .grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px } .single { grid-template-columns: 1fr }
    .row { display: flex; gap: 16px } .row > * { flex: 1 } .half { width: 50% } .bleed { margin: 0 -40px }</style>
</head>
<body>
  <main data-dfw-id="edges.main">
    <section class="grid" data-dfw-id="edges.grid"><div data-dfw-id="edges.one">One</div><div data-dfw-id="edges.two">Two</div></section>
    <section><div class="half" data-dfw-id="edges.half">Half</div></section>
    <section class="row" data-dfw-id="edges.row"><div data-dfw-id="edges.share">Share</div><div>Rest</div></section>
    <section class="grid single" data-dfw-id="edges.single"><div data-dfw-id="edges.only">Only</div></section>
    <p>Some <span data-dfw-id="edges.text">inline text</span> here</p>
    <div class="bleed" data-dfw-id="edges.bleed">Full width</div>
  </main>
</body>
</html>`;

/**
 * Add the screen of these steps to the project and return what the steps need.
 * @param {import('playwright').Page} page a page that shows the Studio
 * @param {string} dir the project folder
 */
export async function dragBench(page, dir) {
  const file = path.join(dir, 'design/screens/edges/a.html');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, SOURCE);
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  manifest.screens.push({ id: 'edges', title: 'Edges', variants: [{ id: 'a', label: 'A', file: 'screens/edges/a.html' }] });
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  await page.waitForSelector(`.page-canvas:not([hidden]) .frame[data-key="${KEY}"]`, { state: 'attached' });

  const frame = page.frameLocator(`.page-canvas:not([hidden]) iframe[name="${KEY}"]`);
  const el = (id) => frame.locator(`[data-dfw-id="edges.${id}"]`);
  const handle = frame.locator('[data-dfw-handle="x"]');
  const read = () => fs.readFileSync(file, 'utf8');
  const canvas = () => page.locator('#viewport').boundingBox();
  const inFrame = (fn, arg) => page.frame({ name: KEY }).evaluate(fn, arg);
  /** Show the frame's top left corner at zoom z. */
  const view = async (z) => {
    await page.evaluate(
      ([k, z]) => {
        const S = window.__dfwStudio;
        const f = S.frames.get(k);
        S.cam = { z, x: 60 - f.x * z, y: 79 - f.y * z };
      },
      [KEY, z],
    );
    const vp = await canvas();
    await page.mouse.move(vp.x + 5, vp.y + vp.height - 5);
    await page.mouse.wheel(0, -1); // applies the camera
    await page.waitForFunction((k) => window.__dfwStudio.frames.get(k)?.loaded, KEY);
    // The next animation frame draws the camera; then it settles.
    await page.waitForFunction((z) => {
      const world = document.querySelector('#world');
      return world.style.transform.endsWith(`scale(${z})`) && !world.classList.contains('moving');
    }, z);
  };
  const select = async (id) => {
    const b = await el(id).boundingBox();
    await page.mouse.click(b.x + b.width / 2, b.y + b.height / 2);
    await page.waitForFunction((i) => window.__dfwStudio.sel?.own?.id === i, `edges.${id}`);
    return b;
  };
  /** Press at one point, go to the other, release. */
  const drag = async (from, to) => {
    await page.mouse.move(...from);
    await page.mouse.down();
    await page.mouse.move(...to, { steps: 8 });
    await page.mouse.up();
  };
  /** The file after a drag: the server writes it at once, "No change." says it stays. */
  const written = async () => {
    for (const end = Date.now() + 3000; read() === SOURCE && Date.now() < end;) await delay(50);
    return read();
  };
  /** Back to the untouched file, in the frame too. */
  const reset = async () => {
    if (read() === SOURCE) return;
    fs.writeFileSync(file, SOURCE);
    await page.waitForFunction(
      (k) => {
        const doc = window.__dfwStudio.frames.get(k)?.iframe?.contentDocument;
        return doc?.querySelector('main') && !doc.querySelector('style[data-dfw-layout]') && !doc.querySelector('main [style]');
      },
      KEY,
      { timeout: 10000 },
    );
  };
  return { page, el, handle, inFrame, canvas, view, select, drag, written, reset };
}

/** @typedef {Awaited<ReturnType<typeof dragBench>>} Bench */

/** @type {[string, (b: Bench) => Promise<void>][]} */
export const DRAG_STEPS = [
  [
    'the whole right edge resizes, with the same reach on the screen at every zoom',
    async ({ view, select, drag, written, reset }) => {
      for (const z of ZOOMS)
        for (const [dx, along] of [
          [-4, 0.5],
          [4, 0.5],
          [-4, 0.2],
          [4, 0.8],
        ]) {
          await reset();
          await view(z);
          const b = await select('one');
          const y = b.y + b.height * along;
          await drag([b.x + b.width + dx, y], [b.x + b.width * 2.05, y]);
          assert.match(
            await written(),
            /\[data-dfw-id='edges.one'\]:not\(#dfw\) \{ grid-column: span 2; \}/,
            `zoom ${z}: a drag that starts ${dx}px beside the edge, at ${along} of its height, resizes`,
          );
        }
    },
  ],
  [
    'the handle is 10px on the screen at every zoom',
    async ({ handle, view, select }) => {
      for (const z of ZOOMS) {
        await view(z);
        await select('one');
        const h = await handle.boundingBox();
        assert.ok(Math.abs(h.width - 10) < 0.6 && Math.abs(h.height - 10) < 0.6, `zoom ${z}: the handle is ${h.width} x ${h.height}px`);
      }
    },
  ],
  [
    'an element as wide as the frame can be resized',
    async ({ handle, view, select, drag, written }) => {
      await view(0.5);
      await select('bleed');
      const h = await handle.boundingBox();
      const y = h.y + h.height / 2;
      await drag([h.x + h.width / 2, y], [h.x - 340, y]);
      assert.match(
        await written(),
        /\[data-dfw-id='edges.bleed'\]:not\(#dfw\) \{ width: 50%; \}/,
        'the middle of its handle takes the drag',
      );
    },
  ],
  [
    'no handle where a drag could not change the width',
    async ({ handle, view, select }) => {
      await view(0.5);
      await select('half');
      assert.equal(await handle.isVisible(), true, 'a block has one');
      for (const [id, why] of [
        ['share', 'flex: 1 sets its width'],
        ['only', 'the only column of a grid'],
        ['text', 'inline text has no width'],
      ]) {
        await select(id);
        assert.equal(await handle.isVisible(), false, why);
      }
    },
  ],
  [
    'the handle stays after a resize that changes nothing',
    async ({ page, handle, inFrame, view, select, drag }) => {
      await view(0.5);
      await select('half');
      const saved = () => page.evaluate(() => document.querySelector('#toast').textContent);
      for (const want of [/^50%\. Saved/, /^No change/, /^No change/]) {
        assert.equal(await handle.isVisible(), true, `a handle to drag (before "${want.source}")`);
        const h = await handle.boundingBox();
        const y = h.y + h.height / 2;
        await page.evaluate(() => (document.querySelector('#toast').textContent = ''));
        await drag([h.x + h.width / 2, y], [h.x + h.width / 2 + 20, y]);
        await page.waitForFunction(() => document.querySelector('#toast').textContent);
        assert.match(await saved(), want);
        // The first save patches the frame and selects again.
        if (want.source.includes('Saved'))
          await page.waitForFunction(
            (k) => window.__dfwStudio.frames.get(k).iframe.contentDocument.querySelector('style[data-dfw-layout]'),
            KEY,
          );
        await inFrame(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      }
    },
  ],
  [
    'a click that trembles by 2px is no drag, at every zoom',
    async ({ page, handle, inFrame, view, select }) => {
      for (const z of ZOOMS) {
        await view(z);
        const b = await select('one');
        const h = await handle.boundingBox();
        for (const [what, x, y] of [
          ['the handle', h.x + h.width / 2, h.y + h.height / 2],
          ['the element', b.x + b.width / 2, b.y + b.height / 4],
        ]) {
          await page.mouse.move(x, y);
          await page.mouse.down();
          await page.mouse.move(x + 2, y, { steps: 2 });
          const feedback = await inFrame(() =>
            [...document.querySelectorAll('[data-dfw-ui] > [data-dfw-ui]')]
              .filter((e) => e.style.display === 'block')
              .map((e) => e.textContent)
              .join(''),
          );
          await page.mouse.up();
          assert.equal(feedback, '', `zoom ${z}, on ${what}`);
        }
      }
    },
  ],
  [
    'a click on the edge band selects the neighbour under it',
    async ({ page, el, view, select }) => {
      await view(0.2);
      const b = await select('one');
      const n = await el('two').boundingBox();
      const x = b.x + b.width + 4;
      assert.ok(x > n.x, 'the band reaches over the neighbour');
      await page.mouse.click(x, b.y + b.height * 0.2);
      await page.waitForFunction(() => window.__dfwStudio.sel?.own?.id === 'edges.two');
    },
  ],
  [
    "a sideways swipe never reaches the browser's history gesture",
    async ({ page }) => {
      // Chrome takes a swipe that no handler and no scroll box used, unless the page's root says no.
      const root = await page.evaluate(() => getComputedStyle(document.documentElement).overscrollBehaviorX);
      assert.equal(root, 'none', 'overscroll-behavior-x of the Studio page');
    },
  ],
  [
    'a swipe that starts on a frame that still loads pans the canvas',
    async ({ page, canvas }) => {
      let release = () => {};
      const held = new Promise((r) => (release = () => r(undefined)));
      const slow = await page.context().browser().newPage({ viewport: page.viewportSize() });
      try {
        await slow.route('**/screens/edges/**', async (route) => {
          await held;
          await route.continue().catch(() => {});
        });
        await slow.goto(page.url());
        const sel = `.page-canvas:not([hidden]) .frame[data-key="${KEY}"]`;
        await slow.waitForSelector(sel, { state: 'attached' });
        await slow.evaluate(
          (s) => document.querySelector(`${s} .frame-title`).dispatchEvent(new MouseEvent('mousedown', { bubbles: true })),
          sel,
        );
        await slow.keyboard.press('Shift+2');
        await slow.waitForSelector(`${sel} iframe`, { state: 'attached' });
        await slow.waitForFunction(() => !document.querySelector('#world').classList.contains('moving'));
        assert.equal(await slow.evaluate((k) => window.__dfwStudio.frames.get(k).loaded, KEY), false, 'the frame still loads');
        const vp = await canvas();
        await slow.mouse.move(vp.x + vp.width / 2, vp.y + vp.height / 2);
        const x = await slow.evaluate(() => window.__dfwStudio.cam.x);
        await slow.mouse.wheel(-80, 0);
        await slow.waitForFunction((x) => window.__dfwStudio.cam.x === x + 80, x, { timeout: 3000 });
      } finally {
        release();
        await slow.close();
      }
    },
  ],
];

/** Run every step, each from the untouched file. @param {Bench} bench */
export async function runDragSteps(bench) {
  for (const [name, step] of DRAG_STEPS) {
    await bench.reset();
    try {
      await step(bench);
    } catch (e) {
      e.message = `${name}: ${e.message}`;
      throw e;
    }
  }
  await bench.reset();
}
