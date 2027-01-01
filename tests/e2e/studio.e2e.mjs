// End-to-end test of the dfw Studio click-to-comment flow (real browser via Playwright).
// Usage: node tests/e2e/studio.e2e.mjs [--keep] [--shots <dir>]
// Dev-only: needs the "playwright" package (its click/keyboard API drives the Studio). It is
// resolved from this repo's node_modules or from $DFW_RUNTIME_DIR (a folder with playwright installed).
// The browser is Playwright's own Chromium, or $DFW_BROWSER / $CHROME_PATH (e.g. the CI runner's
// Google Chrome, so no browser download is needed). With $CI set, a missing playwright fails.
// dfw is the binary in $DFW_BIN, else native/target/debug/dfw (cd native && cargo build); without
// either the test fails. dfw itself does not use Playwright (it drives the browser over CDP).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { setTimeout as delay } from 'node:timers/promises';
import { STEPS as STEP_ZOOMS } from '../../core/studio/app/geometry.js';
import { dragBench, runDragSteps } from './studio-drag.mjs';
import { runSelectSteps } from './studio-select.mjs';
import { runHardSelectSteps } from './studio-select-hard.mjs';
import { runFlowSteps } from './studio-flow.mjs';
import { runMediaSteps } from './studio-media.mjs';
import { runPressSteps } from './studio-press.mjs';
import { runStillSteps } from './studio-still.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const DFW = process.env.DFW_BIN
  ? path.resolve(REPO, process.env.DFW_BIN)
  : path.join(REPO, 'native', 'target', 'debug', process.platform === 'win32' ? 'dfw.exe' : 'dfw');
const args = process.argv.slice(2);
const shotsDir = args.includes('--shots') ? path.resolve(args[args.indexOf('--shots') + 1]) : null;

function loadPlaywright() {
  for (const base of [REPO, process.env.DFW_RUNTIME_DIR].filter(Boolean)) {
    try {
      return createRequire(path.join(base, 'package.json'))('playwright');
    } catch {}
  }
  return null;
}
const pw = loadPlaywright();
if (!pw) {
  console.log('SKIP: playwright not found (npm i -D playwright, or set DFW_RUNTIME_DIR).');
  process.exit(process.env.CI ? 1 : 0);
}
if (!fs.existsSync(DFW)) {
  console.error(`FAIL studio e2e: no dfw binary at ${DFW}. Build it (cd native && cargo build) or set DFW_BIN.`);
  process.exit(1);
}
if (shotsDir) fs.mkdirSync(shotsDir, { recursive: true });

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-e2e-'));
const env = { ...process.env, DFW_HOME: path.join(tmp, '.dfwhome') };
const dfw = (...a) => execFileSync(DFW, a, { cwd: tmp, env, encoding: 'utf8' });
const studio = (...a) => dfw('studio', ...a);
/** The background waits started by the test, stopped at the end whatever happened. */
const waits = [];
/** A background `dfw comments wait`, as the agent runs it; `exited` gives its stdout. */
function startWait() {
  const child = spawn(DFW, ['comments', 'wait', '--timeout', '60'], { cwd: tmp, env, stdio: ['ignore', 'pipe', 'inherit'] });
  waits.push(child);
  let out = '';
  child.stdout.on('data', (d) => (out += d));
  const exited = new Promise((resolve) => child.on('exit', () => resolve(out)));
  return { child, exited };
}

dfw('init', '--product', 'E2E Shop');
fs.mkdirSync(path.join(tmp, 'design/screens/home'), { recursive: true });
fs.writeFileSync(
  path.join(tmp, 'design/screens/home/a.html'),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Home</title>
<link rel="stylesheet" href="../../tokens/tokens.css"><link rel="stylesheet" href="../../styles/base.css">
<style>main{padding:var(--space-8)} .cta{background:var(--color-accent);color:var(--color-surface);border:0;padding:var(--space-3) var(--space-6);border-radius:var(--radius-md)}</style>
</head><body><main data-dfw-id="home.main"><h1 data-dfw-id="home.title">Welcome back</h1>
<p data-dfw-id="home.lede">Your orders and stock at a glance.</p>
<button class="cta" data-dfw-id="home.cta">New order</button>
<p data-dfw-id="home.raw" style="color:#ff00aa">Hard-coded colour</p>
<dfw-use c="button" variant="primary" id="home.buy" hint="Ships &quot;today&quot; &amp; free">Buy now</dfw-use>
<a data-dfw-id="home.link" href="../detail/a.html">Order details</a>
<p class="when-empty" data-dfw-id="home.empty">No orders yet.</p><p class="when-loading" data-dfw-id="home.loading">Loading orders</p><p class="when-error" data-dfw-id="home.error">Orders could not load.</p></main></body></html>`,
);
fs.mkdirSync(path.join(tmp, 'design/screens/detail'), { recursive: true });
fs.writeFileSync(
  path.join(tmp, 'design/screens/detail/a.html'),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Detail</title><link rel="stylesheet" href="../../tokens/tokens.css"></head>
<body><main data-dfw-id="detail.main"><h1 data-dfw-id="detail.title">Order 1042</h1><dfw-use c="button" variant="secondary" data-dfw-goto="home/b">Back home</dfw-use><ul id="made"></ul><img id="logo" alt="" src="../../assets/logo.svg" width="8" height="8"></main>
<p class="when-empty">No lines.</p><p class="when-loading">Loading lines</p><p class="when-error">Lines could not load.</p>
<script>for (const n of ['Bolts', 'Nuts']) document.getElementById('made').append(Object.assign(document.createElement('li'), { textContent: n }));</script></body></html>`,
);
const logoFile = path.join(tmp, 'design/assets/logo.svg');
const logo = (fill) => `<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="${fill}"/></svg>\n`;
fs.mkdirSync(path.dirname(logoFile), { recursive: true });
fs.writeFileSync(logoFile, logo('#ff0000'));
fs.mkdirSync(path.join(tmp, 'design/system/components'), { recursive: true });
fs.writeFileSync(
  path.join(tmp, 'design/system/components/button.html'),
  `<dfw-component name="button" variants="primary secondary" sizes="md lg" props="hint, tone=calm" description="Action button">
<style>.btn{border:0;border-radius:var(--radius-md);padding:var(--space-2) var(--space-4)} .btn--primary{background:var(--color-accent);color:var(--color-surface)} .btn--secondary{background:var(--color-surface);color:var(--color-ink)}</style>
<template><button class="btn btn--{{variant}} btn--{{size}}" type="button"><dfw-slot></dfw-slot></button></template>
<dfw-examples><dfw-use c="button">Primary</dfw-use> <dfw-use c="button" variant="secondary">Secondary</dfw-use></dfw-examples>
</dfw-component>`,
);

function undoAll() {
  // Restore the source from the edit journal so the live-reload step starts clean.
  const dir = path.join(tmp, '.dfw/edits');
  for (const f of fs.existsSync(dir) ? fs.readdirSync(dir).sort().reverse() : []) {
    const rec = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8'));
    fs.writeFileSync(path.join(tmp, rec.file), rec.before);
    fs.unlinkSync(path.join(dir, f));
  }
}
const manifestFile = path.join(tmp, 'design/design.json');
const m = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
m.screens = [
  {
    id: 'home',
    title: 'Home',
    variants: [
      { id: 'a', label: 'A', file: 'screens/home/a.html' },
      { id: 'b', label: 'B', file: 'screens/home/a.html' },
    ],
  },
  { id: 'detail', title: 'Detail', variants: [{ id: 'a', label: 'A', file: 'screens/detail/a.html' }] },
];
m.states = ['empty', 'loading', 'error'];
fs.writeFileSync(manifestFile, JSON.stringify(m, null, 2));

/**
 * Text set in a monospace font with a weight above 400, in `target`'s own document (not inside its
 * frames). Mono fonts often ship one weight, so bold renders as faux bold or not at all
 * (studio-ui.md U2, README §0 row 3). Read from computed styles: the `font` shorthand and
 * inheritance set weights a CSS scan cannot see. `monoVar` is the custom property of the
 * document's own mono font.
 */
const boldMono = (target, monoVar) =>
  target.evaluate((monoVar) => {
    const first = (f) =>
      f
        .split(',')[0]
        .trim()
        .replace(/^["']|["']$/g, '')
        .toLowerCase();
    const monos = new Set(['ui-monospace', 'sfmono-regular', 'menlo', 'consolas', 'monospace']);
    const own = getComputedStyle(document.documentElement).getPropertyValue(monoVar).trim();
    if (own) monos.add(first(own));
    const found = [];
    for (const el of document.querySelectorAll('body *')) {
      if (![...el.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent.trim())) continue;
      const cs = getComputedStyle(el);
      if (monos.has(first(cs.fontFamily)) && Number(cs.fontWeight) > 400) {
        found.push(
          `${el.tagName.toLowerCase()}.${el.className} "${el.textContent.trim().slice(0, 24)}": ${cs.fontFamily} ${cs.fontWeight}`,
        );
      }
    }
    return found;
  }, monoVar);

const port = 4700 + Math.floor(Math.random() * 200);
const started = studio('start', '--port', String(port));
const url = started.match(/http:\/\/\S+/)[0];
const { chromium } = pw;
const executablePath = process.env.DFW_BROWSER || process.env.CHROME_PATH || undefined;
const browser = await chromium.launch(executablePath ? { executablePath } : {});
let failed = false;
let page = null;
try {
  page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(url);
  await page.waitForSelector('.frame iframe');
  assert.deepEqual(await boldMono(page, '--mono'), [], "no bold text in the Studio's mono font");
  // Steps wait on conditions, not sleeps (testing.md T12). A changed design file reaches the frames
  // through the server's 'design' event (after the watcher's debounce); a frame that took the change
  // (patched in place or reloaded) posts dfw:ready again. Both are counted here.
  await page.evaluate(() => {
    window.__e2e = { design: 0, ready: {} };
    new EventSource('/__dfw/events').addEventListener('design', () => window.__e2e.design++);
    addEventListener('message', (e) => {
      const name = e.source && e.source.name;
      if (e.data && e.data.type === 'dfw:ready' && name) window.__e2e.ready[name] = (window.__e2e.ready[name] || 0) + 1;
    });
  });
  /** The counters now, to wait for what comes after. */
  const mark = () => page.evaluate(() => JSON.parse(JSON.stringify(window.__e2e)));
  /** A design event came after `since` and the frame `key` posted dfw:ready after it. */
  const settled = (key, since) =>
    page.waitForFunction(([k, s]) => window.__e2e.design > s.design && (window.__e2e.ready[k] || 0) > (s.ready[k] || 0), [key, since], {
      timeout: 10000,
    });
  /** The camera is applied on the next animation frame. */
  const painted = () => page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  /** The Studio has the frame's overlay ready (tool, tokens and layout settings sent). */
  const frameReady = (key) => page.waitForFunction((k) => window.__dfwStudio.frames.get(k)?.loaded === true, key);
  /** The send bar shows the listener state `state` (the Studio re-checks every 3 s). */
  const listenerIs = (state) => page.waitForFunction((s) => document.querySelector('#listen').dataset.on === s, state, { timeout: 10000 });
  /**
   * Wait until a file on disk passes `ok`. A file has no page event to wait on, so it is read again
   * every 50 ms until the deadline (testing.md T12: a condition with a deadline, not a fixed sleep).
   */
  const fileUntil = async (file, ok, timeout = 5000) => {
    for (const end = Date.now() + timeout; !ok(fs.readFileSync(file, 'utf8')) && Date.now() < end;) await delay(50);
  };
  /** Wait until an element of a frame has a computed grid-column-start (the frame may reload meanwhile). */
  const waitSpan = async (name, id, want, msg) => {
    const fr = page.frame({ name });
    const get = ([i]) => {
      const el = document.querySelector(`[data-dfw-id="${i}"]`);
      return el ? getComputedStyle(el).gridColumnStart : null;
    };
    await fr
      .waitForFunction(
        ([i, w]) => {
          const el = document.querySelector(`[data-dfw-id="${i}"]`);
          return !!el && getComputedStyle(el).gridColumnStart === w;
        },
        [id, want],
        { timeout: 6000 },
      )
      .catch(() => {});
    assert.equal(await fr.evaluate(get, [id]), want, msg);
  };
  const count = () => page.$$eval('.page-canvas:not([hidden]) .frame[data-key]', (f) => f.length); // frames of the page shown (kept pages are hidden), not iframes (off-screen iframes load lazily)
  const summary = (id) => page.textContent(`#${id} summary`);
  // Default: every breakpoint and every state. 2 screens x 3 breakpoints + 1 variant + 2 screens x 3 states.
  assert.equal(await count(), 13);
  assert.equal(await summary('bp-menu'), 'All breakpoints');
  assert.equal(await summary('state-menu'), 'States: all');
  const pages = await page.$$eval('#page-list button', (bs) => bs.map((b) => b.textContent));
  assert.match(pages[0], /All pages/, 'All pages entry first');
  assert.match(pages[1], /Design System/, 'Design System is the first page');
  assert.match(pages[2], /Flow\s*2/, 'Flow page (home <-> detail links) after the Design System');
  assert.match(pages[3], /Screens\s*13/, 'Screens page with frame count');
  await runFlowSteps(page);
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-0-flow.png') });
  await page.click('#page-list button[data-page="screens"]');
  // State menu: "All" off -> no state frames; pick some -> only those; "All" back on.
  await page.click('#state-menu summary');
  await page.uncheck('#states .ms-all input');
  assert.equal(await count(), 7);
  assert.equal(await summary('state-menu'), 'States: off');
  await page.check('#states label:has-text("empty") input');
  await page.check('#states label:has-text("error") input');
  assert.equal(await count(), 11);
  assert.equal(await summary('state-menu'), 'States: empty, error');
  assert.equal(await page.$eval('#states .ms-all input', (i) => i.indeterminate), true);
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-0-menus.png') });
  await page.check('#states .ms-all input');
  assert.equal(await count(), 13);
  await page.uncheck('#states .ms-all input');
  // Breakpoint menu (opening it closes the state menu): "All" off keeps the first one.
  await page.click('#bp-menu summary');
  assert.equal(await page.$eval('#state-menu', (d) => d.open), false);
  await page.uncheck('#breakpoints .ms-all input');
  assert.equal(await count(), 3, 'desktop only: 2 screens + 1 variant');
  assert.equal(await summary('bp-menu'), 'Desktop 1440');
  await page.click('#breakpoints label:has-text("Desktop") input');
  assert.equal(await page.isChecked('#breakpoints label:has-text("Desktop") input'), true, 'last breakpoint stays on');
  await page.check('#breakpoints label:has-text("Tablet") input');
  await page.click('#bp-menu summary');
  // Auto sections: one row per breakpoint (primary variants) + a Variants row.
  assert.equal(await count(), 5, '2 screens x 2 breakpoints + 1 variant');
  assert.deepEqual(await page.$$eval('.page-canvas:not([hidden]) .prow-gutter h2', (h) => h.map((x) => x.textContent)), [
    'Desktop 1440',
    'Tablet 834',
    'Variants',
  ]);
  assert.equal(await page.textContent('.page-canvas:not([hidden]) .frame[data-key="home::a::desktop"] .frame-title'), 'D · Home · A↗');
  // Screenshot all: every screen of every page (5 frames + Design System) -> PNG files under .dfw/shots/studio/<time>/.
  // The camera opens a picker (all screens checked by default); "Screenshot N" shoots the checked ones.
  await page.click('#shoot-btn');
  await page.waitForFunction(() => /\d/.test(document.querySelector('#shoot-go').textContent)); // the menu renders on its (async) toggle event
  assert.equal(await page.textContent('#shoot-go'), 'Screenshot 6');
  await page.click('#shoot-go');
  await page.waitForFunction(() => /PNG saved/.test(document.querySelector('#toast').textContent), null, { timeout: 60000 });
  const shootMsg = await page.textContent('#toast');
  assert.match(shootMsg, /^6\/6 PNG saved in \.dfw\/shots\/studio\//);
  const shotRoot = path.join(tmp, '.dfw/shots/studio');
  const shotFiles = fs.readdirSync(path.join(shotRoot, fs.readdirSync(shotRoot)[0])).sort();
  assert.deepEqual(shotFiles, [
    'design-system.png',
    'detail__a__desktop.png',
    'detail__a__tablet.png',
    'home__a__desktop.png',
    'home__a__tablet.png',
    'home__b__desktop.png',
  ]);
  // Pick only some screens: untick All, tick Detail -> only its frames are shot; the choice is remembered.
  await page.click('#shoot-btn');
  await page.uncheck('#shoot-items .ms-all input');
  assert.equal(await page.isDisabled('#shoot-go'), true, 'nothing picked');
  await page.check('#shoot-items label:has-text("Detail") input');
  assert.equal(await page.textContent('#shoot-go'), 'Screenshot 2');
  await page.click('#shoot-go');
  await page.waitForFunction(() => /^2\/2 PNG saved/.test(document.querySelector('#toast').textContent), null, { timeout: 60000 });
  assert.equal(await page.evaluate(() => document.querySelector('#shoot-menu').open), false, 'menu closes after shooting');
  await page.click('#shoot-btn');
  await page.waitForFunction(() => /\d/.test(document.querySelector('#shoot-go').textContent));
  assert.equal(await page.textContent('#shoot-go'), 'Screenshot 2', 'picked screens are remembered');
  await page.check('#shoot-items .ms-all input');
  await page.click('#shoot-btn');
  const bad = await page.evaluate(() =>
    fetch('/__dfw/api/shoot', { method: 'POST', body: JSON.stringify({ frames: [{ src: 'file:///etc/passwd' }] }) }).then((r) => r.status),
  );
  assert.equal(bad, 400, 'only Studio design URLs can be screenshotted');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-1-canvas.png') });

  // Enter comment mode and click the CTA inside the first (desktop, variant A) frame.
  await page.keyboard.press('c');
  const frame = page.frameLocator('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]');
  await frame.locator('[data-dfw-id="home.cta"]').hover();
  await frame.locator('[data-dfw-id="home.cta"]').click();
  await page.waitForSelector('#composer:not([hidden])');
  const target = await page.textContent('#composer-target');
  assert.match(target, /home\.cta/);
  await page.fill('#composer-text', 'Make the primary action more prominent and move it next to the title.');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-2-composer.png') });
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+Enter' : 'Control+Enter');
  await page.waitForSelector('.comment[data-id="fb_001"]');
  assert.equal(await page.isVisible('#composer'), false, 'composer closes after saving');

  // A Studio comment is a draft: the agent gets nothing until the user presses "Send to AI".
  assert.match(await page.textContent('.comment[data-id="fb_001"] .status'), /Draft/);
  assert.match(dfw('comments', 'inbox', '--peek'), /No new comments/, 'a draft is not delivered');
  assert.match(await page.textContent('#listen'), /not listening/, 'no dfw comments wait runs');
  assert.doesNotMatch(await page.textContent('#listen'), /terminal/, 'the Studio never sends the user to the terminal');
  assert.equal(await page.isVisible('#listen-copy'), true, 'not listening: a request to copy for the agent');
  if (shotsDir) await page.locator('#tab-comments').screenshot({ path: path.join(shotsDir, 'studio-2a-not-listening.png') });
  assert.equal(await page.textContent('#send-drafts'), 'Send to AI (1)');
  const sendBg = () => page.$eval('#send-drafts', (b) => getComputedStyle(b).backgroundColor);
  const enabledBg = await sendBg();
  await page.click('#send-drafts');
  await page.waitForFunction(() => /^Saved and queued\./.test(document.querySelector('#toast').textContent));
  await page.waitForSelector('.comment[data-id="fb_001"] .status[data-s="open"]');
  assert.equal(await page.textContent('.comment[data-id="fb_001"] .status'), 'Sent · waiting for the AI');
  assert.match(dfw('comments', 'inbox', '--peek'), /fb_001/, 'sent: the inbox delivers it');
  assert.equal(await page.isDisabled('#send-drafts'), true, 'nothing left to send');
  assert.notEqual(await sendBg(), enabledBg, 'a disabled Send looks disabled');
  // The agent starts listening: the queued comment wakes the wait at once, then the agent works on it.
  const first = startWait();
  const woke = await first.exited;
  assert.match(woke, /fb_001/, 'the wait prints the queued comment');
  assert.match(woke, /start "dfw comments wait --timeout 3600" again in the background/, 'and says to re-arm');
  await page.waitForFunction(() => document.querySelector('.comment[data-id="fb_001"] .status')?.textContent === 'Received by the AI');
  await listenerIs('working');
  assert.match(await page.textContent('#listen'), /The AI is working on your comments/);
  if (shotsDir) await page.locator('#tab-comments').screenshot({ path: path.join(shotsDir, 'studio-2b-working.png') });
  // A wait that is killed sends no event: the Studio's re-check shows it within seconds.
  const second = startWait();
  await listenerIs('listening');
  assert.equal(await page.isVisible('#listen-copy'), false, 'listening: nothing to copy');
  if (shotsDir) await page.locator('#tab-comments').screenshot({ path: path.join(shotsDir, 'studio-2c-listening.png') });
  second.child.kill('SIGKILL');
  await second.exited;
  await page.waitForFunction(() => document.querySelector('#listen').dataset.on !== 'listening', null, { timeout: 10000 });
  // The user answers the agent in the Studio; the reply reaches the inbox as a follow-up.
  await page.click('.comment[data-id="fb_001"] .comment-actions button:has-text("Reply")');
  await page.fill('.comment[data-id="fb_001"] .comment-actions textarea', 'Use the darker blue.');
  await page.click('.comment[data-id="fb_001"] .comment-actions button.ok');
  await page.waitForFunction(() =>
    /Use the darker blue\./.test(document.querySelector('.comment[data-id="fb_001"] .thread')?.textContent || ''),
  );
  assert.match(dfw('comments', 'inbox'), /follow-up by user: "Use the darker blue\."/, 'the reply reaches the agent');

  // The comment is stored in the feedback contract with source mapping.
  const stored = JSON.parse(dfw('comments', 'list', '--json'));
  assert.equal(stored.length, 1);
  assert.equal(stored[0].target.dfwId, 'home.cta');
  assert.equal(stored[0].screen, 'home');
  assert.equal(stored[0].breakpoint, 'desktop');
  assert.match(stored[0].target.source, /design\/screens\/home\/a\.html:\d+/);
  assert.ok(stored[0].target.a11y.role === 'button', 'a11y role captured');

  // A pin is drawn (in screen space, over every frame of that screen/variant).
  await page.keyboard.press('v');
  assert.equal(await page.getAttribute('body', 'data-mode'), 'select', 'V returns to the select tool');
  await page.waitForSelector('#pins button[data-id="fb_001"]');
  const pinCount = await page.locator('#pins button[data-id="fb_001"]').count();
  assert.equal(pinCount, 2, 'pin drawn in both breakpoint frames of variant A');

  // Pins follow the canvas: zooming moves them.
  const pinBefore = await page.locator('#pins button[data-id="fb_001"]').first().boundingBox();
  await page.keyboard.press('0');
  await page.waitForFunction(() => document.querySelector('#zoom-label').textContent === '100%');
  await page.waitForFunction((b) => {
    const r = document.querySelector('#pins button[data-id="fb_001"]').getBoundingClientRect();
    return r.x !== b.x || r.y !== b.y;
  }, pinBefore);
  const pinAfter = await page.locator('#pins button[data-id="fb_001"]').first().boundingBox();
  assert.notDeepEqual(pinBefore, pinAfter, 'pin moved with zoom');
  await page.keyboard.press('-');
  await page.waitForFunction(() => parseInt(document.querySelector('#zoom-label').textContent) < 100);
  assert.ok(parseInt(await page.textContent('#zoom-label')) < 100, 'minus zooms out');
  await page.keyboard.press('Shift+1');
  await painted();

  // Claude marks it fixed (CLI); the studio shows it under "To verify"; the user resolves it.
  dfw('comments', 'fixed', 'fb_001', '--message', 'CTA moved next to the title and given the accent fill.');
  await page.click('.tabs button[data-filter="fixed"]');
  await page.waitForSelector('.comment[data-id="fb_001"] .status[data-s="fixed"]');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-3-to-verify.png') });
  await page.click('.comment[data-id="fb_001"] button.ok');
  await page.waitForFunction(() => !document.querySelector('.comment[data-id="fb_001"]'));
  const after = JSON.parse(dfw('comments', 'show', 'fb_001'));
  assert.equal(after.status, 'resolved');
  assert.equal(after.thread.at(-1).by, 'user');

  // Frame select by title.
  await page.click('.page-canvas:not([hidden]) .frame[data-key="home::b::desktop"] .frame-title');
  assert.equal(await page.getAttribute('.page-canvas:not([hidden]) .frame[data-key="home::b::desktop"]', 'class'), 'frame selected');
  await page.waitForSelector('#layers .row');

  // Element select -> inspector shows the design tokens in use.
  await frame.locator('[data-dfw-id="home.cta"]').click();
  await page.waitForFunction(() => /color\.accent/.test(document.querySelector('#inspector').textContent));
  const insp = await page.textContent('#inspector');
  assert.match(insp, /home\.cta/);
  assert.match(insp, /background-color\s*color\.accent/);
  assert.match(insp, /padding-block/);
  assert.equal(await page.$eval('#inspector select[data-space]', (s) => s.value), 'space.3', 'padding-block maps to space.3');
  assert.ok(await page.isVisible('#layers .row[aria-selected="true"]'), 'layer highlighted');
  assert.deepEqual(await boldMono(page, '--mono'), [], 'no bold text in the mono font of the inspector');
  await frame.locator('[data-dfw-id="home.raw"]').click();
  // Wait for the selection itself: the inspector of home.cta already holds "raw value (no
  // token)", so waiting for that text went on while home.cta was still selected, and the
  // keyboard steps below then started from the wrong row (an intermittent timeout).
  await page.waitForFunction(() => window.__dfwStudio.sel?.own?.id === 'home.raw');
  await page.waitForFunction(() => /raw value \(no token\)/.test(document.querySelector('#inspector').textContent));
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-5-inspect.png') });
  // Layers from the keyboard (studio-ui.md U7): one row is in the tab order; arrows move, Enter selects.
  assert.equal(await page.locator('#layers .row[tabindex="0"]').count(), 1, 'one roving tab stop');
  assert.equal(await page.getAttribute('#layers .row[tabindex="0"]', 'aria-selected'), 'true', 'the tab stop is the selected layer');
  await page.focus('#layers .row[tabindex="0"]');
  await page.keyboard.press('ArrowUp');
  await page.waitForFunction(() => document.activeElement?.matches('#layers .row[tabindex="0"]:not([aria-selected="true"])'));
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => window.__dfwStudio.sel?.own?.id === 'home.cta');
  await page.waitForFunction(() => document.activeElement?.matches('#layers .row[aria-selected="true"][tabindex="0"]'));
  assert.equal(await page.evaluate(() => document.body.classList.contains('space')), false);
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-5a-layers-keyboard.png') });
  const vp = await page.locator('#viewport').boundingBox();
  // The canvas viewport never scrolls: the camera moves the canvas. A frame's scrollIntoView (what
  // overlay/select.js does for a keyboard or layer selection) reaches every ancestor that can scroll,
  // the Studio page included; with the element below the view, a scrollable #viewport moved the
  // whole canvas under a HUD placed from the camera, and every selection box was off by that much.
  await page.mouse.move(vp.x + 8, vp.y + 8);
  for (let i = 0; i < 3; i++) await page.mouse.wheel(0, -2000);
  await painted();
  await frame.locator('[data-dfw-id="home.cta"]').evaluate((el) => el.scrollIntoView({ block: 'nearest' }));
  await painted();
  assert.deepEqual(await page.$eval('#viewport', (v) => [v.scrollLeft, v.scrollTop]), [0, 0], 'the canvas viewport does not scroll');
  // Picking a layer brings its element into view (same zoom) when the camera is elsewhere.
  await page.mouse.move(vp.x + 8, vp.y + vp.height - 8);
  for (let i = 0; i < 6; i++) await page.mouse.wheel(0, 2000);
  await page.waitForTimeout(250);
  const zBefore = await page.evaluate(() => window.__dfwStudio.cam.z);
  const elInView = () =>
    page.evaluate(() => {
      const S = window.__dfwStudio;
      const f = S.frames.get(S.sel.key);
      const [x, y, w, h] = S.sel.rect;
      const r = document.querySelector('#viewport').getBoundingClientRect();
      const sx = (f.x + x) * S.cam.z + S.cam.x;
      const sy = (f.y + y) * S.cam.z + S.cam.y;
      return sx + w * S.cam.z > 0 && sx < r.width && sy + h * S.cam.z > 0 && sy < r.height;
    });
  assert.equal(await elInView(), false, 'the selection is out of view after panning away');
  await page.click('#layers .row[aria-selected="true"] .nm');
  await page.waitForFunction(
    () => {
      const S = window.__dfwStudio;
      const f = S.frames.get(S.sel?.key);
      if (!f || !S.sel.rect) return false;
      const sy = (f.y + S.sel.rect[1]) * S.cam.z + S.cam.y;
      return sy > 0 && sy < document.querySelector('#viewport').clientHeight;
    },
    null,
    { timeout: 5000 },
  );
  assert.equal(await elInView(), true, 'the layer pick revealed the element');
  assert.equal(await page.evaluate(() => window.__dfwStudio.cam.z), zBefore, 'the zoom did not change');
  // The selection box sits on the element. The frame's scrollIntoView reaches the Studio page too;
  // a scrolled #viewport moved the whole canvas under a box placed from the camera alone.
  await painted();
  assert.deepEqual(
    await page.$eval('#viewport', (v) => [v.scrollLeft, v.scrollTop]),
    [0, 0],
    'the canvas viewport never scrolls (the camera moves it)',
  );
  const elBox = await frame.locator('[data-dfw-id="home.cta"]').boundingBox();
  const selBox = await page.locator('#sel-box').boundingBox();
  for (const [k, a, b] of [
    ['x', selBox.x + 1, elBox.x],
    ['y', selBox.y + 1, elBox.y],
    ['width', selBox.width - 2, elBox.width],
    ['height', selBox.height - 2, elBox.height],
  ])
    assert.ok(Math.abs(a - b) < 1.5, `selection box ${k} ${a} matches the element's ${b}`);

  // Zoom sweep: at every zoom step from zoom-to-selection down, and at the odd zooms of Ctrl-wheel,
  // the selection box sits on the element (1px) and a click at the element's centre picks it.
  const cta = frame.locator('[data-dfw-id="home.cta"]');
  const camZ = () => page.evaluate(() => window.__dfwStudio.cam.z);
  const zoomed = async (z) => {
    await page.waitForFunction((z) => window.__dfwStudio.cam.z !== z, z);
    await painted();
  };
  /** The selection box (drawn 1px outside the element) against the element's real rect in the page. */
  const selOffset = async (loc) => {
    const e = await loc.boundingBox();
    const s = await page.locator('#sel-box').boundingBox();
    return Math.max(Math.abs(s.x + 1 - e.x), Math.abs(s.y + 1 - e.y), Math.abs(s.width - 2 - e.width), Math.abs(s.height - 2 - e.height));
  };
  const clickCentre = async (loc) => {
    const e = await loc.boundingBox();
    await page.mouse.click(e.x + e.width / 2, e.y + e.height / 2);
    await page.waitForFunction(() => window.__dfwStudio.sel?.own?.id === 'home.cta');
    await painted();
  };
  let z = await camZ();
  await page.keyboard.press('Shift+2');
  await zoomed(z);
  const sweep = [];
  for (let i = 0; i < 9; i++) {
    z = await camZ();
    sweep.push(z);
    assert.ok((await selOffset(cta)) < 1, `selection box on the element at zoom ${z}`);
    await clickCentre(cta);
    assert.ok((await selOffset(cta)) < 1, `a click at the centre at zoom ${z} selects the element under it`);
    await page.keyboard.press('-');
    await zoomed(z);
  }
  for (const dy of [7, -13, 5, -3]) {
    const e = await cta.boundingBox();
    z = await camZ();
    await page.mouse.move(e.x + e.width / 2, e.y + e.height / 2);
    await page.keyboard.down('Control');
    for (let i = 0; i < 3; i++) await page.mouse.wheel(0, dy);
    await page.keyboard.up('Control');
    await zoomed(z);
    z = await camZ();
    sweep.push(z);
    assert.ok((await selOffset(cta)) < 1, `selection box on the element after Ctrl-wheel to zoom ${z}`);
    await clickCentre(cta);
  }
  assert.ok(
    sweep.some((v) => v >= 3) && sweep.some((v) => v <= 0.25) && sweep.some((v) => !STEP_ZOOMS.includes(v)),
    `zooms swept: ${sweep}`,
  );
  // A zoom under a still pointer: the content slides under it with no mousemove in the frame. The
  // hover box follows what is under the pointer (what a click picks), not the element it was on.
  // From the CTA centred at zoom 1, the title is above the centre: zooming in moves it up and away.
  z = await camZ();
  await page.keyboard.press('Shift+2');
  await zoomed(z);
  while ((z = await camZ()) > 1) {
    await page.keyboard.press('-');
    await zoomed(z);
  }
  const title = frame.locator('[data-dfw-id="home.title"]');
  const tb = await title.boundingBox();
  const at = { x: tb.x + tb.height, y: tb.y + tb.height / 2 }; // on its first word (the heading is as wide as the page)
  await page.mouse.move(at.x, at.y);
  await page.waitForFunction(() => window.__dfwStudio.hover?.label?.includes('home.title'));
  for (let i = 0; i < 3; i++) {
    z = await camZ();
    await page.keyboard.press('=');
    await zoomed(z);
  }
  await page.waitForFunction(() => !window.__dfwStudio.hover?.label?.includes('home.title'), null, { timeout: 3000 }).catch(() => {});
  const inBox = (b) => !!b && b.x <= at.x && at.x <= b.x + b.width && b.y <= at.y && at.y <= b.y + b.height;
  assert.equal(inBox(await title.boundingBox()), false, 'the zoom moved the title out from under the pointer');
  const hb = await page.locator('#hover-box').boundingBox();
  assert.ok(inBox(hb), `the hover box is under the pointer after a zoom (box ${JSON.stringify(hb)}, pointer ${at.x},${at.y})`);
  const under = await page.evaluate(() => window.__dfwStudio.hover?.label);
  await page.mouse.click(at.x, at.y);
  await page.waitForFunction((l) => window.__dfwStudio.sel?.label === l, under);
  if (shotsDir) {
    await page.mouse.move(at.x, at.y + 1);
    await page.waitForFunction(() => !document.querySelector('#world').classList.contains('moving')); // zoom styles settle
    await page.screenshot({ path: path.join(shotsDir, 'studio-5b-zoomed-selection.png') });
  }
  await page.keyboard.press('Shift+2');
  await painted();

  // Direct text edit writes back to the source; Cmd/Ctrl+Z undoes it.
  const src = path.join(tmp, 'design/screens/home/a.html');
  const waitFile = async (re, msg) => {
    await fileUntil(src, (t) => re.test(t));
    assert.match(fs.readFileSync(src, 'utf8'), re, msg);
  };
  await frame.locator('[data-dfw-id="home.title"]').dblclick();
  await frame.locator('[data-dfw-id="home.title"][contenteditable]').waitFor();
  await page.keyboard.type('Hello there');
  const beforeEdit = await mark();
  await page.keyboard.press('Enter');
  await waitFile(/<h1 data-dfw-id="home.title">Hello there<\/h1>/, 'text written to source');
  assert.equal(fs.readdirSync(path.join(tmp, '.dfw/edits')).length, 1, 'edit journaled');
  await settled('home::a::desktop', beforeEdit);
  const beforeUndo = await mark();
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z');
  await waitFile(/<h1 data-dfw-id="home.title">Welcome back<\/h1>/, 'undo restored the source');

  // Component instance: the inspector's variant select rewrites <dfw-use>; Go to master opens the system page.
  await settled('home::a::desktop', beforeUndo);
  await frame.locator('[data-dfw-id="home.buy"]').click();
  await page.waitForSelector('#inspector select[data-edit="variant"]');
  assert.equal(await frame.locator('[data-dfw-id="home.buy"]').getAttribute('data-dfw-component'), 'button');
  // Each prop input shows the value written on the <dfw-use> (not the master's default).
  assert.equal(await page.inputValue('#inspector input[data-prop="hint"]'), 'Ships "today" & free', 'prop value shown');
  assert.equal(await page.inputValue('#inspector input[data-prop="tone"]'), '', 'unset prop left empty');
  await page.selectOption('#inspector select[data-edit="variant"]', 'secondary');
  await waitFile(
    /<dfw-use c="button" variant="secondary" id="home.buy" hint="Ships &quot;today&quot; &amp; free">Buy now<\/dfw-use>/,
    'variant written to source',
  );
  await page.click('#inspector [data-act="master"]');
  await page.waitForSelector('.page-canvas:not([hidden]) iframe[name="system"]');
  assert.match(await page.textContent('#page-list [aria-current="page"]'), /Design System/);
  await page.waitForFunction(() => window.__dfwStudio.sel?.target?.dfwId === 'system.component.button', null, { timeout: 8000 });
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-6-master.png') });

  // Page switch back.
  await page.click('#page-list button[data-page="screens"]');
  await page.waitForSelector('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]');
  const beforeUndoAll = await mark();
  undoAll();
  await settled('home::a::desktop', beforeUndoAll);

  // All pages: every page section stacked on one canvas, Design System first.
  await page.click('#page-list button[data-page="__all"]');
  await page.waitForFunction(() => document.querySelectorAll('.page-canvas:not([hidden]) .psec').length === 2);
  assert.deepEqual(await page.$$eval('.page-canvas:not([hidden]) .psec', (s) => s.map((x) => x.dataset.page)), ['system', 'screens']);
  await page.click('#page-list button[data-page="screens"]');
  assert.equal(await page.getAttribute('#page-list button[data-page="__all"]', 'aria-current'), 'page', 'single click stays in All pages');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-7-all-pages.png') });
  await page.dblclick('#page-list button[data-page="screens"]');
  await page.waitForFunction(() => document.querySelectorAll('.page-canvas:not([hidden]) .psec').length === 1);
  await page.waitForSelector('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]');
  await page.keyboard.press('Shift+1');
  await frameReady('home::a::desktop');

  // Interact tool: links in a frame act as prototype links on the canvas (jump to the target frame).
  await page.keyboard.press('i');
  assert.equal(await page.getAttribute('body', 'data-mode'), 'interact');
  await frame.locator('[data-dfw-id="home.link"]').click();
  await page.waitForFunction(() => window.__dfwStudio.selKey === 'detail::a::desktop');
  assert.equal(await frame.locator('[data-dfw-id="home.title"]').count(), 1, 'the source frame did not navigate away');
  await page.keyboard.press('v');
  await page.keyboard.press('Shift+1');
  await painted();

  // Present: full-window, interactive prototype with link + data-dfw-goto navigation and comments.
  await page.click('.page-canvas:not([hidden]) .frame[data-key="home::a::desktop"] .frame-title');
  await page.keyboard.press('p');
  await page.waitForSelector('#present:not([hidden])');
  const pf = page.frameLocator('#p-frame');
  await pf.locator('[data-dfw-id="home.link"]').waitFor();
  assert.match(await page.textContent('#p-title'), /Home · A/);
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-8-present.png') });
  // Present screenshot: the screen being shown, saved and downloaded.
  const [download] = await Promise.all([page.waitForEvent('download', { timeout: 60000 }), page.click('#p-shoot')]);
  assert.equal(download.suggestedFilename(), 'home__a__desktop.png');
  await page.waitForFunction(() => /^1\/1 PNG saved/.test(document.querySelector('#toast').textContent));
  await pf.locator('[data-dfw-id="home.link"]').click();
  await page.waitForFunction(() => /Detail/.test(document.querySelector('#p-title').textContent));
  await pf.locator('[data-dfw-goto="home/b"]').click();
  await page.waitForFunction(() => /Home · B/.test(document.querySelector('#p-title').textContent));
  assert.equal(await page.textContent('#p-count'), '5 / 5', 'Home B is the last frame (Variants row)');
  await page.keyboard.press('ArrowRight'); // wraps to the first frame
  await page.waitForFunction(() => document.querySelector('#p-count').textContent === '1 / 5');
  await page.keyboard.press('ArrowRight');
  await page.waitForFunction(() => /Detail/.test(document.querySelector('#p-title').textContent));
  await page.keyboard.press('ArrowLeft');
  await page.waitForFunction(() => /Home · A/.test(document.querySelector('#p-title').textContent));
  await pf.locator('[data-dfw-id="home.lede"]').waitFor();
  await page.keyboard.press('c');
  await page.waitForFunction(() => document.querySelector('#p-comment').getAttribute('aria-pressed') === 'true');
  await pf.locator('[data-dfw-id="home.lede"]').click();
  await page.waitForSelector('#composer:not([hidden])');
  await page.fill('#composer-text', 'Shorter lede, please.');
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+Enter' : 'Control+Enter');
  await page.waitForFunction(() => /Draft #002 saved/.test(document.querySelector('#toast').textContent));
  const c2 = JSON.parse(dfw('comments', 'show', 'fb_002'));
  assert.equal(c2.target.dfwId, 'home.lede');
  assert.equal(c2.screen, 'home');
  await page.waitForSelector('#pins button[data-id="fb_002"]:not([hidden])');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#present', { state: 'hidden' });

  // Live comment status: Claude acknowledges via the CLI -> chip updates over SSE.
  await page.click('.ptabs button[data-tab="comments"]');
  await page.click('.tabs button[data-filter="active"]');
  // Sent while the agent listens: the wait wakes with the comment at once.
  const third = startWait();
  await listenerIs('listening');
  await page.click('#send-drafts');
  await page.waitForFunction(() => /^Sent 1 comment to the AI\./.test(document.querySelector('#toast').textContent));
  assert.match(await third.exited, /fb_002/, 'Send to AI wakes the listening wait');
  await page.waitForSelector('.comment[data-id="fb_002"] .status[data-s="open"]');
  dfw('comments', 'ack', 'fb_002', '--message', 'On it.');
  await page.waitForSelector('.comment[data-id="fb_002"] .status[data-s="acknowledged"]');
  assert.match(await page.textContent('.comment[data-id="fb_002"] .status'), /AI is working/);
  // An answer that changes nothing is the person's turn: it leaves Open for To verify, with its own label and notice.
  const openCount = () => page.textContent('#open-count');
  const openBefore = Number(await openCount());
  dfw('comments', 'reply', 'fb_002', '--message', 'Three lines on purpose: the offer needs them. Shorter anyway?');
  await page.waitForFunction(() => /The AI answered #002/.test(document.querySelector('#toast').textContent));
  await page.waitForSelector('.comment[data-id="fb_002"]', { state: 'detached' });
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-9-answered-open-tab.png') });
  await page.click('.tabs button[data-filter="fixed"]');
  await page.waitForSelector('.comment[data-id="fb_002"] .status[data-s="answered"]');
  assert.equal(await page.textContent('.comment[data-id="fb_002"] .status'), 'Answered · your turn');
  assert.equal(Number(await openCount()), openBefore, 'the count holds what is not closed');
  await page.waitForSelector('.comment[data-id="fb_002"] .comment-actions button.ok:has-text("That settles it")');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-9-answered-verify-tab.png') });
  assert.match(dfw('comments', 'list'), /fb_002 \[acknowledged, answered: waits for the user\]/);
  assert.match(dfw('comments', 'inbox', '--peek'), /No new comments/, 'no open work of the agent');
  // The person's reply brings it back to Open and to the agent.
  await page.click('.comment[data-id="fb_002"] .comment-actions button:has-text("Reply")');
  await page.fill('.comment[data-id="fb_002"] .comment-actions textarea', 'Yes, two lines.');
  await page.click('.comment[data-id="fb_002"] .comment-actions textarea + button.ok');
  await page.waitForSelector('.comment[data-id="fb_002"]', { state: 'detached' });
  await page.click('.tabs button[data-filter="active"]');
  await page.waitForSelector('.comment[data-id="fb_002"] .status[data-s="acknowledged"]');
  assert.match(dfw('comments', 'inbox'), /follow-up by user: "Yes, two lines\."/);
  dfw('comments', 'fixed', 'fb_002', '--message', 'Lede shortened.');
  await page.click('.tabs button[data-filter="fixed"]');
  await page.waitForSelector('.comment[data-id="fb_002"] .status[data-s="fixed"]');
  assert.match(await page.textContent('.comment[data-id="fb_002"] .status'), /please verify/);
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-9-live-status.png') });
  // A comment opens from the keyboard: Shift+Tab from its first action reaches its "#n" button; Space presses it, not the hand tool.
  await page.focus('.comment[data-id="fb_002"] .comment-actions button');
  await page.keyboard.press('Shift+Tab');
  await page.waitForFunction(() => document.activeElement?.matches('.comment[data-id="fb_002"] button.open'));
  await page.keyboard.press('Space');
  // Attached, not visible: the Inspect panel takes the place of the list as soon as the frame is selected.
  await page.waitForSelector('.comment.selected[data-id="fb_002"]', { state: 'attached' });
  await page.waitForFunction(() => window.__dfwStudio.selKey?.startsWith('home::a::'));
  assert.equal(await page.evaluate(() => document.body.classList.contains('space')), false, 'Space did not start panning');
  // The selection shows the Inspect panel: the focus moves to its tab instead of falling to the page.
  await page.waitForFunction(() => document.activeElement?.matches('.ptabs button[data-tab="inspect"]'));
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-9a-comment-keyboard.png') });
  // Opening the comment stays on Screens: the Flow page shows only the top of a screen.
  await page.waitForSelector('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]');
  // Going to another page and back keeps the loaded frames (no blank canvas, no reload).
  await frameReady('home::a::desktop');
  await page.evaluate(() => (document.querySelector('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]').dataset.kept = 'yes'));
  await page.click('#page-list button[data-page="flow"]');
  await page.click('#page-list button[data-page="screens"]');
  assert.equal(
    await page.evaluate(() => document.querySelector('.page-canvas:not([hidden]) iframe[name="home::a::desktop"]')?.dataset.kept),
    'yes',
    'the frame kept its document across the page switch',
  );
  assert.equal(await page.evaluate(() => window.__dfwStudio.frames.get('home::a::desktop').loaded), true);
  // The live budget: with more frames than the budget (lowered to 3 here), at most that many
  // documents stay alive over every kept page, the hidden pages' first; the others show their
  // placeholder and load again when they are needed.
  const liveDocs = () => page.evaluate(() => document.querySelectorAll('.world iframe').length);
  const budget = await page.evaluate(() => window.__dfwStudio.liveBudget);
  assert.ok((await liveDocs()) > 3, 'the small fixture keeps every frame under the default budget');
  await page.evaluate(() => (window.__dfwStudio.liveBudget = 3));
  // All pages kept the documents of its last visit, and fitted every frame there is near: a near
  // frame is never unloaded. Switch once the budget has freed the hidden pages' documents first.
  await page.waitForFunction(
    () => document.querySelectorAll('.world iframe').length <= 3 || !document.querySelector('.page-canvas[hidden] iframe'),
    null,
    { timeout: 8000 },
  );
  await page.click('#page-list button[data-page="__all"]');
  await page.keyboard.press('Shift+1');
  await page.waitForFunction(() => document.querySelectorAll('.world iframe').length <= 3, null, { timeout: 8000 });
  await page.waitForFunction(() => [...window.__dfwStudio.frames.values()].filter((f) => f.loaded).length === 3, null, { timeout: 8000 });
  assert.ok((await page.$$('.page-canvas:not([hidden]) .frame .placeholder')).length > 0, 'frames over the budget show their placeholder');
  assert.ok((await liveDocs()) <= 3, 'live documents stay within the budget');
  await page.evaluate((n) => (window.__dfwStudio.liveBudget = n), budget);
  await page.dblclick('#page-list button[data-page="screens"]');
  await page.keyboard.press('Shift+1');
  await frameReady('home::a::desktop');

  // Live update: the agent's edit shows up in the frame without a reload, with a cursor on what it touches.
  const homeFile = path.join(tmp, 'design/screens/home/a.html');
  await frame.locator('html').evaluate(() => (window.__dfwKept = true));
  // 1. The pre-tool-use hook (what Claude Code runs before an Edit) announces the element.
  execFileSync(DFW, ['hook', 'pre-tool-use'], {
    cwd: tmp,
    env,
    encoding: 'utf8',
    input: JSON.stringify({
      cwd: tmp,
      tool_name: 'Edit',
      tool_input: { file_path: homeFile, old_string: 'Welcome back', new_string: 'Good morning' },
    }),
  });
  await page.waitForFunction(
    () => /AI is editing home\.title/.test(document.querySelector('#agent .box.agent:not([hidden]) .tag')?.textContent || ''),
    null,
    { timeout: 5000 },
  );
  assert.equal(await page.locator('#agent-cursor').isHidden(), false, 'the agent cursor is shown');
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-4a-agent-editing.png') });
  // 2. The edit lands: the frame is patched in place and the changed element is marked.
  fs.writeFileSync(homeFile, fs.readFileSync(homeFile, 'utf8').replace('Welcome back', 'Good morning'));
  await page.waitForFunction(
    () => /AI changed/.test(document.querySelector('#agent .box.agent.changed:not([hidden]) .tag')?.textContent || ''),
    null,
    { timeout: 5000 },
  );
  assert.equal(await frame.locator('[data-dfw-id="home.title"]').textContent(), 'Good morning', 'frame updated after edit');
  assert.equal(await frame.locator('html').evaluate(() => window.__dfwKept === true), true, 'the frame was patched, not reloaded');
  await page.waitForFunction(() => !document.querySelector('#agent .box.agent:not([hidden])'), null, { timeout: 6000 }); // the mark goes away by itself
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-4-reloaded.png') });

  // What cannot be patched in place reloads the frame: a screen whose own script builds DOM, and a changed image.
  const detail = page.frameLocator('.page-canvas:not([hidden]) iframe[name="detail::a::desktop"]');
  const detailFile = path.join(tmp, 'design/screens/detail/a.html');
  const kept = () => detail.locator('html').evaluate(() => window.__dfwKept === true);
  /** The frame took the change (it posts dfw:ready after the design event) and lost the marker: it reloaded. */
  const reloaded = async (what, since) => {
    await settled('detail::a::desktop', since);
    assert.equal(await kept(), false, `${what}: the frame was reloaded`);
  };
  assert.equal(await detail.locator('#made li').count(), 2);
  await detail.locator('html').evaluate(() => (window.__dfwKept = true));
  let since = await mark();
  fs.writeFileSync(detailFile, fs.readFileSync(detailFile, 'utf8').replace('Order 1042', 'Order 1043'));
  await reloaded('a screen with a script', since);
  assert.equal(await detail.locator('[data-dfw-id="detail.title"]').textContent(), 'Order 1043');
  assert.equal(await detail.locator('#made li').count(), 2, 'the list its script builds is still there');
  await detail.locator('html').evaluate(() => (window.__dfwKept = true));
  since = await mark();
  fs.writeFileSync(logoFile, logo('#0000ff'));
  await reloaded('a changed image', since);
  fs.writeFileSync(detailFile, fs.readFileSync(detailFile, 'utf8').replace('Order 1043', 'Order 1042'));
  await detail.locator('[data-dfw-id="detail.title"]', { hasText: 'Order 1042' }).waitFor();

  // Constrained layout edits: drag to reorder grid items, drag the handle to change the column span.
  const boardFile = path.join(tmp, 'design/screens/board/a.html');
  fs.mkdirSync(path.dirname(boardFile), { recursive: true });
  fs.writeFileSync(
    boardFile,
    `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8"><title>Board</title>
  <link rel="stylesheet" href="../../tokens/tokens.css">
  <style>.cards { display: grid; grid-template-columns: repeat(4, 1fr); gap: var(--space-4); padding: var(--space-8) } .cards > * { min-height: var(--space-16) }
    main .cards > div { grid-column: span 1 } .cards > .pinned { grid-column: span 1 !important }</style>
</head>
<body>
  <main data-dfw-id="board.main">
    <section class="cards" data-dfw-id="board.cards">
      <div data-dfw-id="board.one">One</div>
      <div data-dfw-id="board.two">Two</div>
      <div data-dfw-id="board.three">Three</div>
    </section>
    <section class="cards" data-dfw-id="board.more">
      <div class="pinned" data-dfw-id="board.pinned">Pinned</div>
    </section>
    <section class="cards" data-dfw-id="board.empty"></section>
  </main>
</body>
</html>`,
  );
  const m2 = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  m2.screens.push({ id: 'board', title: 'Board', variants: [{ id: 'a', label: 'A', file: 'screens/board/a.html' }] });
  fs.writeFileSync(manifestFile, JSON.stringify(m2, null, 2));
  await page.waitForSelector('.page-canvas:not([hidden]) .frame[data-key="board::a::desktop"] iframe');
  await page.click('.page-canvas:not([hidden]) .frame[data-key="board::a::desktop"] .frame-title');
  await page.keyboard.press('Shift+2');
  await frameReady('board::a::desktop');
  const board = page.frameLocator('.page-canvas:not([hidden]) iframe[name="board::a::desktop"]');
  const waitBoard = async (re, msg) => {
    await fileUntil(boardFile, (t) => re.test(t));
    assert.match(fs.readFileSync(boardFile, 'utf8'), re, msg);
  };
  const center = (b) => [b.x + b.width / 2, b.y + b.height / 2];
  await board.locator('[data-dfw-id="board.three"]').click();
  await board.locator('[data-dfw-handle="x"]').waitFor({ state: 'visible' });
  const b3 = await board.locator('[data-dfw-id="board.three"]').boundingBox();
  const b1 = await board.locator('[data-dfw-id="board.one"]').boundingBox();
  since = await mark();
  await page.mouse.move(...center(b3));
  await page.mouse.down();
  await page.mouse.move(b1.x + b1.width * 0.2, b1.y + b1.height / 2, { steps: 10 });
  await page.mouse.up();
  await waitBoard(
    /<section class="cards" data-dfw-id="board.cards">\n {6}<div data-dfw-id="board.three">Three<\/div>\n {6}<div data-dfw-id="board.one">One<\/div>\n {6}<div data-dfw-id="board.two">Two<\/div>\n {4}<\/section>/,
    'drag reordered the source (indentation kept)',
  );
  await settled('board::a::desktop', since); // the live update after the drag
  await board.locator('[data-dfw-id="board.two"]').click();
  await board.locator('[data-dfw-handle="x"]').waitFor({ state: 'visible' });
  const b2 = await board.locator('[data-dfw-id="board.two"]').boundingBox();
  const hx = await board.locator('[data-dfw-handle="x"]').boundingBox();
  since = await mark();
  await page.mouse.move(...center(hx));
  await page.mouse.down();
  await page.mouse.move(b2.x + b2.width * 2.05, hx.y + hx.height / 2, { steps: 10 });
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-10-resize.png') });
  await page.mouse.up();
  await waitBoard(
    /<style data-dfw-layout>[\s\S]*\[data-dfw-id='board.two'\]:not\(#dfw\) \{ grid-column: span 2; \}[\s\S]*<\/style>\n<\/head>/,
    'resize wrote a grid-column span rule',
  );
  // The rule wins over the more specific class rule "main .cards > div { grid-column: span 1 }".
  await waitSpan('board::a::desktop', 'board.two', 'span 2', 'layout rule beats the more specific screen rule');
  // Keyboard alternative: Alt+Shift+Right steps the span.
  await settled('board::a::desktop', since);
  await board.locator('[data-dfw-id="board.two"]').click();
  await page.keyboard.press('Alt+Shift+ArrowRight');
  await waitBoard(/\[data-dfw-id='board.two'\]:not\(#dfw\) \{ grid-column: span 3; \}/, 'Alt+Shift+Right widened the span');
  await waitSpan('board::a::desktop', 'board.two', 'span 3', 'computed span follows the keyboard step');

  // Narrower breakpoint: a resize in the Mobile frame lands in @media (max-width: 390px) and only affects that width.
  await page.click('#bp-menu summary');
  await page.check('#breakpoints label:has-text("Mobile") input');
  await page.click('#bp-menu summary');
  await page.waitForSelector('.page-canvas:not([hidden]) .frame[data-key="board::a::mobile"]', { state: 'attached' });
  // Select a frame by its title even when it is off-screen (titles select on mousedown).
  const pickFrame = (key) =>
    page.evaluate(
      (k) =>
        document
          .querySelector(`.page-canvas:not([hidden]) .frame[data-key="${k}"] .frame-title`)
          .dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 })),
      key,
    );
  await pickFrame('board::a::mobile');
  await page.keyboard.press('Shift+2');
  await page.waitForSelector('.page-canvas:not([hidden]) .frame[data-key="board::a::mobile"] iframe', { state: 'attached' });
  await frameReady('board::a::mobile');
  const boardM = page.frameLocator('.page-canvas:not([hidden]) iframe[name="board::a::mobile"]');
  await boardM.locator('[data-dfw-id="board.two"]').click();
  await boardM.locator('[data-dfw-handle="x"]').waitFor({ state: 'visible' });
  const m2b = await boardM.locator('[data-dfw-id="board.two"]').boundingBox();
  const mhx = await boardM.locator('[data-dfw-handle="x"]').boundingBox();
  since = await mark();
  await page.mouse.move(...center(mhx));
  await page.mouse.down();
  await page.mouse.move(m2b.x + m2b.width / 3, mhx.y + mhx.height / 2, { steps: 10 }); // ~1 of the 3 spanned columns
  await page.mouse.up();
  await waitBoard(
    /\[data-dfw-id='board.two'\]:not\(#dfw\) \{ grid-column: span 3; \}\n {4}@media \(max-width: 390px\) \{\n {6}\[data-dfw-id='board.two'\]:not\(#dfw\) \{ grid-column: span 1; \}\n {4}\}/,
    'mobile resize went into the 390px media block; base rule kept',
  );
  await waitSpan('board::a::mobile', 'board.two', 'span 1', 'mobile frame (390px) uses the media rule');
  await waitSpan('board::a::desktop', 'board.two', 'span 3', 'desktop frame (1440px) is unaffected');

  // Reset to auto: Alt+Shift+0 in the Mobile frame drops only the 390px rule (and the empty @media block).
  await settled('board::a::mobile', since);
  await boardM.locator('[data-dfw-id="board.two"]').click();
  since = await mark();
  await page.keyboard.press('Alt+Shift+Digit0');
  await fileUntil(boardFile, (t) => !/@media/.test(t));
  assert.doesNotMatch(fs.readFileSync(boardFile, 'utf8'), /@media/, 'Alt+Shift+0 removed the media rule and its empty block');
  await waitSpan('board::a::mobile', 'board.two', 'span 3', 'mobile falls back to the base rule');
  // Double-click the width handle in the Desktop frame: the base rule goes, and with it the whole block.
  await pickFrame('board::a::desktop');
  await page.keyboard.press('Shift+2');
  await settled('board::a::desktop', since); // the desktop frame shows the same file
  await board.locator('[data-dfw-id="board.two"]').click();
  await board.locator('[data-dfw-handle="x"]').waitFor({ state: 'visible' });
  since = await mark();
  await board.locator('[data-dfw-handle="x"]').dblclick();
  await fileUntil(boardFile, (t) => !/data-dfw-layout/.test(t));
  assert.doesNotMatch(
    fs.readFileSync(boardFile, 'utf8'),
    /data-dfw-layout/,
    'double-click on the handle reset the span; empty block removed',
  );
  await waitSpan('board::a::desktop', 'board.two', 'span 1', 'back to the screen rule');

  // Drop into an empty grid container with a data-dfw-id (dashed highlight while dragging).
  await settled('board::a::desktop', since);
  await board.locator('[data-dfw-id="board.one"]').click();
  const bOne = await board.locator('[data-dfw-id="board.one"]').boundingBox();
  const bEmpty = await board.locator('[data-dfw-id="board.empty"]').boundingBox();
  since = await mark();
  await page.mouse.move(...center(bOne));
  await page.mouse.down();
  await page.mouse.move(...center(bEmpty), { steps: 10 });
  assert.equal(
    await board
      .locator('[data-dfw-ui]')
      .evaluateAll((els) => els.some((e) => e.style.borderStyle === 'dashed' && e.style.display === 'block')),
    true,
    'empty container highlighted',
  );
  if (shotsDir) await page.screenshot({ path: path.join(shotsDir, 'studio-11-drop-inside.png') });
  await page.mouse.up();
  await waitBoard(
    /<section class="cards" data-dfw-id="board.empty">\n {6}<div data-dfw-id="board.one">One<\/div>\n {4}<\/section>/,
    'dropped into the empty container (source moved and indented)',
  );

  // A rule that still wins (!important) is named instead of the resize silently doing nothing; the inspector resets it.
  await settled('board::a::desktop', since);
  await board.locator('[data-dfw-id="board.pinned"]').click();
  since = await mark();
  await page.keyboard.press('Alt+Shift+ArrowRight');
  await waitBoard(/\[data-dfw-id='board.pinned'\]:not\(#dfw\) \{ grid-column: span 2; \}/, 'pinned resize written');
  await page.waitForFunction(() => /did not change/.test(document.querySelector('#toast').textContent), null, { timeout: 8000 });
  assert.match(await page.textContent('#toast'), /"\.cards > \.pinned" still sets grid-column/, 'toast names the conflicting selector');
  assert.equal(await page.evaluate(() => window.__dfwStudio.layoutConflict?.selector), '.cards > .pinned');
  await settled('board::a::desktop', since);
  await board.locator('[data-dfw-id="board.pinned"]').click();
  await page.click('#inspector [data-act="layout-reset"]');
  await fileUntil(boardFile, (t) => !/data-dfw-layout/.test(t));
  assert.doesNotMatch(fs.readFileSync(boardFile, 'utf8'), /data-dfw-layout/, 'inspector "Reset size to auto" removed the rule');
  const lint = JSON.parse(spawnSync(DFW, ['lint', 'design/screens/board/a.html', '--json'], { cwd: tmp, env, encoding: 'utf8' }).stdout);
  assert.equal(lint.tally.error, 0, `lint clean after layout edits: ${JSON.stringify(lint.results).slice(0, 400)}`);

  // Drags by an edge and sideways swipes, at several zooms (studio-drag.mjs).
  await runDragSteps(await dragBench(page, tmp));

  // Sound, film and moving pictures in the canvas and the presenter (studio-media.mjs).
  const stepShot = async (name) => {
    if (shotsDir) await page.screenshot({ path: path.join(shotsDir, `studio-${name}.png`) });
  };
  await runMediaSteps(page, tmp, stepShot);
  await runPressSteps(page, tmp, stepShot);

  // Twenty screens with movement that never ends (studio-still.mjs).
  await runStillSteps(page, tmp, stepShot);

  // The link the agent gives (`dfw studio start` prints it) opens the Design System page, not the
  // page the Studio would open by itself; an unknown page id is ignored.
  const link = studio('status').match(/^design system: (\S+)$/m)?.[1];
  assert.equal(link, `${url}?page=system`);
  const linked = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  try {
    await linked.goto(link);
    await linked.waitForFunction(() => window.__dfwStudio?.page === 'system');
    await linked.goto(`${url}?page=nope`);
    await linked.waitForFunction(() => !!window.__dfwStudio?.page);
    assert.notEqual(await linked.evaluate(() => window.__dfwStudio.page), 'nope');
  } finally {
    await linked.close();
  }

  // What a click takes and where the outline is drawn, in a project of its own (studio-select.mjs).
  const selectProject = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-e2e-select-'));
  const inSelect = (...a) => execFileSync(DFW, a, { cwd: selectProject, env, encoding: 'utf8' });
  inSelect('init', '--product', 'E2E Select');
  const selectUrl = inSelect('studio', 'start', '--port', String(port + 300)).match(/http:\/\/\S+/)[0];
  const pick = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
  pick.on('pageerror', (e) => errors.push(e.message));
  try {
    await pick.goto(selectUrl);
    await runSelectSteps(pick, selectProject, { shotsDir, dfw: inSelect });
    await runHardSelectSteps(pick, selectProject, { shotsDir, dfw: inSelect });
  } catch (e) {
    if (shotsDir) await pick.screenshot({ path: path.join(shotsDir, 'select-failure.png') }).catch(() => {});
    throw e;
  } finally {
    await pick.close();
    inSelect('studio', 'stop');
    fs.rmSync(selectProject, { recursive: true, force: true });
  }

  // The Design System page of a project with a style guide (palette ramps, used-token chips):
  // no bold text in its mono font either.
  // Its own folder: inside the first project, dfw would find that project instead.
  const dsProject = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-e2e-ds-'));
  const inDs = (...a) => execFileSync(DFW, a, { cwd: dsProject, env, encoding: 'utf8' });
  inDs('init', '--product', 'E2E Palette');
  inDs('system', 'init', '--style', 'heritage-signboard');
  const dsPort = port + 200;
  const dsUrl = inDs('studio', 'start', '--port', String(dsPort)).match(/http:\/\/\S+/)[0];
  try {
    const ds = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    await ds.goto(new URL('/__dfw/system.html', dsUrl).href);
    await ds.waitForSelector('.ds-chip.is-used');
    assert.deepEqual(await boldMono(ds, '--font-family-mono'), [], "no bold text in the Design System page's mono font");
    if (shotsDir) await ds.screenshot({ path: path.join(shotsDir, 'studio-12-ds-palette.png'), fullPage: true });
    // The page fits a phone: nothing makes it scroll sideways, and what is wider than the phone
    // (the app-shell frames) scrolls in its own box instead of being cut off. The masters of the
    // starter kit bring tables, frames and fields.
    fs.cpSync(path.join(REPO, 'core/kits/base/components'), path.join(dsProject, 'design/system/components'), { recursive: true });
    // And one with a name and addresses that have no place to break.
    const longName = 'a'.repeat(53);
    const address = `https://example.com/${'path'.repeat(30)}`;
    fs.writeFileSync(
      path.join(dsProject, `design/system/components/${longName}.html`),
      `<dfw-component name="${longName}" group="Forms" variants="plain" description="See ${address} first. plain = ${address}. Rule: ${address}."><style>.long { grid-template-columns: ${'1fr'.repeat(40)}; }</style><template><p class="long"><slot></slot></p></template></dfw-component>`,
    );
    // More pictures than are shown at once, one that is none, and a program.
    const pictures = path.join(dsProject, 'design/assets/pictures');
    fs.mkdirSync(pictures, { recursive: true });
    for (let n = 10; n < 40; n++) fs.writeFileSync(path.join(pictures, `p${n}.svg`), logo('#00aa00'));
    fs.writeFileSync(path.join(pictures, 'broken.png'), 'no picture');
    fs.writeFileSync(path.join(pictures, 'move.js'), 'export {};');
    inDs('build');
    await ds.reload();
    await ds.waitForSelector('.ds-stage--screen');
    await ds.waitForSelector('.ds-lost');
    const lost = await ds.$$eval('.ds-assets figure:has(.ds-lost)', (figures) =>
      figures.map((f) => [f.textContent, f.querySelector('img').checkVisibility()]),
    );
    assert.deepEqual(lost, [['This file cannot be shownbroken.png', false]], 'a picture that cannot be shown says so');
    await ds.waitForFunction(() => [...document.querySelectorAll('.ds-assets img')].every((img) => img.complete));
    const loaded = await ds.$$eval('.ds-assets img', (all) => all.filter((img) => img.naturalWidth).length);
    assert.equal(loaded, 30, 'the folded pictures are loaded too, for paper');
    for (const width of [320, 390, 768, 1280]) {
      await ds.setViewportSize({ width, height: 844 });
      await ds.waitForFunction((w) => innerWidth === w, width);
      const wide = await ds.evaluate(() => document.documentElement.scrollWidth);
      assert.equal(wide, width, `the Design System page is as wide as a window of ${width}px`);
    }
    await ds.setViewportSize({ width: 390, height: 844 });
    const frames = await ds.$eval('.ds-stage--screen', (box) => [box.scrollWidth > box.clientWidth, getComputedStyle(box).overflowX]);
    assert.deepEqual(frames, [true, 'auto'], 'the app-shell frames scroll in their own box');
    const upDown = await ds.$$eval('.ds-type__sample', (cells) => cells.filter((c) => getComputedStyle(c).overflow !== 'visible').length);
    assert.equal(upDown, 0, 'no type sample is cut off or scrolls');
    if (shotsDir) await ds.screenshot({ path: path.join(shotsDir, 'studio-13-ds-phone.png') });
    // A4 is about 718px wide: paper cannot scroll, so the frames are whole there.
    await ds.setViewportSize({ width: 718, height: 1000 });
    await ds.emulateMedia({ media: 'print' });
    const paper = await ds.$$eval('.ds-stage--screen', (boxes) => boxes.map((box) => box.scrollWidth <= box.clientWidth));
    assert.ok(paper.length && paper.every(Boolean), 'the app-shell frames are not cut off on paper');
    const right = await ds.$$eval('.ds-screen', (frames) => Math.max(...frames.map((f) => f.getBoundingClientRect().right)));
    assert.ok(right <= 718, `the frames end on the paper (${right}px)`);
    const folded = await ds.$$eval('.ds-dev__body', (parts) => parts.filter((p) => !p.checkVisibility()).length);
    assert.equal(folded, 0, 'on paper the folded parts are open');
    assert.equal(await ds.isVisible('.ds-nav'), false, 'and the list of contents is gone');
    await ds.emulateMedia({ media: 'screen' });

    // A link to a token opens the folded list at its row; the keyboard alone finds a component.
    await ds.setViewportSize({ width: 1440, height: 900 });
    await ds.goto(new URL('/__dfw/system.html#t-color-accent', dsUrl).href);
    await ds.reload();
    await ds.waitForFunction(() => {
      const row = document.getElementById('t-color-accent').getBoundingClientRect();
      return row.height > 0 && row.top >= 0 && row.bottom <= innerHeight;
    });
    // The native controls of the examples are those of the product, light or dark; the page has its own.
    const schemes = () => ds.$$eval('.ds-stage, .ds-nav', (all) => [...new Set(all.map((el) => getComputedStyle(el).colorScheme))].sort());
    assert.deepEqual(await schemes(), ['light', 'light dark']);
    await ds.evaluate(() => (document.documentElement.style.colorScheme = 'dark'));
    assert.deepEqual(await schemes(), ['dark', 'light dark'], 'the examples of a dark product are dark');
    await ds.evaluate(() => (document.documentElement.style.colorScheme = ''));
    await ds.focus('.ds-find input');
    await ds.keyboard.type('nothing like it');
    assert.equal(await ds.textContent('.ds-nav [role="status"]'), 'Nothing has this name.');
    await ds.fill('.ds-find input', '');
    await ds.keyboard.type('data tab');
    assert.equal(await ds.textContent('.ds-nav [role="status"]'), '');
    assert.deepEqual(await ds.$$eval('.ds-nav li a', (links) => links.filter((a) => a.checkVisibility()).map((a) => a.textContent)), [
      'data-table',
    ]);
    await ds.keyboard.press('Enter');
    await ds.waitForFunction(() => Math.abs(document.getElementById('c-data-table').getBoundingClientRect().top - 24) < 4);
    await ds.waitForSelector('.ds-nav a[href="#c-data-table"][aria-current]');

    // In the Studio the frame is as tall as the page: a link of the contents moves the canvas, the
    // contents stay on screen, and a comment or a click lands on what is under the pointer.
    await ds.goto(`${dsUrl}?page=system`);
    const sys = ds.frameLocator('iframe[name="system"]');
    const top = (selector) =>
      sys.locator(selector).evaluate((el) => {
        const studio = /** @type {any} */ (window.parent).__dfwStudio;
        return el.getBoundingClientRect().top * studio.cam.z + studio.cam.y + studio.frames.get('system').y * studio.cam.z;
      });
    const near = async (selector, max, what) => {
      for (let i = 0; i < 60; i++) {
        const y = await top(selector);
        if (y > -8 && y < max) return;
        await ds.waitForTimeout(100);
      }
      if (shotsDir) await ds.screenshot({ path: path.join(shotsDir, 'studio-failure.png') });
      assert.fail(`${what}: ${await top(selector)}px from the top of the canvas`);
    };
    await ds.waitForFunction(() => /** @type {any} */ (window).__dfwStudio?.frames.get('system')?.loaded);
    await near('.ds-main > header h1', 300, 'the page opens at its top');
    await sys.locator('.ds-nav a[href="#c-button"]').click();
    await near('#c-button', 80, 'a link of the contents goes to the component');
    await near('.ds-nav a[href="#c-button"]', 860, 'the contents are still there');
    await sys.locator('.ds-nav a[href="#c-button"][aria-current]').waitFor();
    await sys.locator('#c-button summary').click();
    await ds.waitForFunction(() => /** @type {any} */ (window).__dfwStudio.sel?.target?.dfwId === 'system.component.button');
    assert.equal(
      await sys.locator('#c-button details').evaluate((d) => /** @type {any} */ (d).open),
      true,
      'a click opens the folded part',
    );
    if (shotsDir) await ds.screenshot({ path: path.join(shotsDir, 'studio-14-ds-canvas.png') });
    await ds.keyboard.press('c');
    await sys.locator('#c-button .ds-ex figcaption').first().click();
    await ds.waitForSelector('#composer:not([hidden])');
    assert.match(await ds.textContent('#composer-target'), /system\.example\.button\.1/);
    await ds.keyboard.press('Escape');
    // The contents are a tool: no layer, no menu of the right click, no selection.
    assert.doesNotMatch(await ds.textContent('#layers'), /contents/i, 'the contents are no layer');
    await sys.locator('.ds-nav a[href="#c-button"]').click({ button: 'right' });
    assert.equal(await ds.$eval('#pick-menu', (m) => m.matches(':popover-open')), false, 'no menu of the elements under the contents');
    // A change of a master is patched in: the folded part stays open.
    const buttonFile = path.join(dsProject, 'design/system/components/button.html');
    fs.writeFileSync(buttonFile, fs.readFileSync(buttonFile, 'utf8').replace(/description="/, 'description="Patched in. '));
    await sys.locator('#c-button header', { hasText: 'Patched in.' }).waitFor();
    assert.equal(await sys.locator('#c-button details').evaluate((d) => /** @type {any} */ (d).open), true, 'an update leaves it open');
    // A comment made when the page was built another way is pinned to the part it lay in, and the
    // list leads there; one whose part is gone has no pin.
    const older = await ds.evaluate(async () => {
      const ids = [];
      for (const id of ['system.component.button', 'system.component.gone']) {
        const target = { dfwId: null, selector: `[data-dfw-id="${id}"] > div:nth-of-type(9) > table > tbody > tr` };
        const body = JSON.stringify({ screen: 'system', comment: `About ${id}`, target });
        const res = await fetch('/__dfw/api/comments', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body });
        ids.push((await res.json()).id);
      }
      return ids;
    });
    await ds.reload();
    const pinned = (id) => /** @type {any} */ (window).__dfwStudio.frames.get('system')?.pinRects?.some((p) => p.id === id);
    await ds.waitForFunction(pinned, older[0]);
    assert.equal(await ds.evaluate(pinned, older[1]), false, 'no pin without its part');
    // A fold above a pin moves it: the pin goes along.
    const pinGap = () =>
      sys.locator('#c-button').evaluate((part, id) => {
        const { frames } = /** @type {any} */ (window.parent).__dfwStudio;
        const pin = frames.get('system').pinRects.find((/** @type {any} */ p) => p.id === id);
        return Math.abs(pin.rect[1] - part.getBoundingClientRect().top);
      }, older[0]);
    const above = sys.locator('details.ds-dev').first();
    const was = await sys.locator('#c-button').evaluate((el) => el.getBoundingClientRect().top);
    await above.evaluate((d) => /** @type {any} */ (d.open = !(/** @type {any} */ (d).open)));
    for (let i = 0; i < 30 && (await pinGap()) > 2; i++) await ds.waitForTimeout(100);
    assert.notEqual(await sys.locator('#c-button').evaluate((el) => el.getBoundingClientRect().top), was, 'the part moved');
    assert.ok((await pinGap()) <= 2, 'and its pin with it');
    await ds.click('#panel [role="tab"]:has-text("Comments")');
    await ds.locator('#tab-comments li', { hasText: 'About system.component.button' }).click();
    await ds.waitForFunction(() => /** @type {any} */ (window).__dfwStudio.sel?.target?.dfwId === 'system.component.button');
  } finally {
    inDs('studio', 'stop');
    fs.rmSync(dsProject, { recursive: true, force: true });
  }

  // Ideas: side by side while there is something to choose, tried, chosen (the agent hears it at
  // once, past the drafts), and the Idea switch beside the Theme switch.
  const ideasProject = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-e2e-ideas-'));
  const inIdeas = (...a) => execFileSync(DFW, a, { cwd: ideasProject, env, encoding: 'utf8' });
  inIdeas('init', '--product', 'E2E Ideas');
  for (const [id, more] of [
    ['shelf', []],
    ['letter', ['--recommended']],
  ])
    inIdeas('idea', 'add', id, '--name', `The ${id}`, '--sentence', 's', '--special', 's', '--cost', 'c', '--fits', 'f', ...more);
  const ideasUrl = inIdeas('studio', 'start').match(/http:\S+/)[0];
  try {
    const ip = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    ip.on('pageerror', (e) => errors.push(String(e)));
    await ip.goto(ideasUrl);
    await ip.waitForSelector('#ideas:not([hidden]) .idea');
    assert.equal(await ip.$$eval('.idea', (cards) => cards.length), 2, 'the ideas open side by side');
    assert.deepEqual(
      [await ip.isVisible('#idea'), await ip.isVisible('#theme'), await ip.isDisabled('#theme')],
      [true, true, true],
      'both switches are there; themes come after the idea',
    );
    await ip.keyboard.press('Escape');
    assert.ok(await ip.isHidden('#ideas'), 'Escape leads to the canvas');
    await ip.selectOption('#idea', '_directions/shelf');
    await ip.waitForFunction(() => [...document.querySelectorAll('.frame')].every((f) => /shelf/.test(f.textContent)));
    assert.ok(await ip.isHidden('#ideas'), 'the overview does not come back by itself');
    // A new idea while the user writes a comment: the words and the focus stay, a mark tells of it.
    await ip.evaluate(() => /** @type {any} */ (document.activeElement)?.blur());
    await ip.keyboard.press('c');
    const words = ip.frameLocator('.page-canvas:not([hidden]) .frame iframe >> nth=0').locator('[data-dfw-id="shelf.body"]');
    await words.hover();
    await words.click();
    await ip.waitForSelector('#composer:not([hidden])');
    await ip.fill('#composer-text', 'half a sentence');
    inIdeas('idea', 'add', 'window', '--name', 'The window', '--sentence', 's', '--special', 's', '--cost', 'c', '--fits', 'f');
    await ip.waitForFunction(() => document.querySelector('#idea-new').textContent === '1 new idea');
    assert.deepEqual(
      await ip.evaluate(() => [document.querySelector('#ideas').hidden, document.activeElement?.id, document.activeElement?.value]),
      [true, 'composer-text', 'half a sentence'],
      'the overview waits',
    );
    await ip.click('#composer-cancel');
    await ip.click('#idea-new');
    assert.ok((await ip.isVisible('#ideas')) && (await ip.isHidden('#idea-new')), 'the mark leads to the ideas');
    await ip.selectOption('#idea', 'compare');
    assert.equal(await ip.evaluate(() => document.activeElement?.id), 'ideas', 'the keys scroll the overview');
    await ip.click('[data-idea="shelf"] .idea-actions [data-try]');
    await ip.waitForSelector('#p-choose:not([hidden])');
    await ip.click('#p-choose');
    await ip.waitForSelector('[data-idea="shelf"] .idea-form textarea');
    await ip.keyboard.type('calmer, please');
    await ip.keyboard.press('ControlOrMeta+Enter');
    await ip.waitForFunction(() => /Your choice/.test(document.querySelector('[data-idea="shelf"] .idea-sent').textContent));
    const heard = inIdeas('comments', 'wait', '--timeout', '20');
    assert.match(heard, /I choose the idea "The shelf"\. calmer, please/);
    assert.match(heard, /dfw idea choose _directions\/shelf/);
    assert.equal(JSON.parse(inIdeas('idea', 'list', '--json')).ideas[0].status, 'open', 'the Studio decides nothing');
    // The same answer is not sent twice from the full window either.
    await ip.click('[data-idea="shelf"] .idea-actions [data-try]');
    await ip.waitForSelector('#p-idea-wrap:not([hidden])');
    assert.ok(await ip.isHidden('#p-choose'), 'it is the choice already');
    await ip.selectOption('#p-idea', 'letter');
    await ip.waitForSelector('#p-choose:not([hidden])');
    await ip.click('#p-close');
    // The agent asks back: its words are on the card in full, with the way to reply, and every idea can be chosen.
    const question = `${'Calmer can mean two things here. '.repeat(8)}\nFewer pictures, or softer colours?`;
    const chosen = JSON.parse(inIdeas('comments', '--json')).at(-1).id;
    inIdeas('comments', 'reply', chosen, '--message', question);
    const shelf = ip.locator('[data-idea="shelf"]');
    await shelf.locator('.idea-says', { hasText: 'softer colours?' }).waitFor();
    assert.equal(await shelf.locator('.idea-says').textContent(), question);
    assert.match(await shelf.locator('.idea-sent').textContent(), /your turn/);
    assert.equal(await ip.locator('.idea [data-choose]:visible').count(), 3, 'every idea can still be chosen');
    await shelf.locator('[data-reply]').click();
    assert.equal(await ip.locator('.idea [data-choose]:visible').count(), 3, 'while a reply is written too');
    if (shotsDir) await ip.screenshot({ path: path.join(shotsDir, 'studio-14-ideas-answer.png'), fullPage: true });
    await ip.keyboard.type('fewer pictures');
    await ip.keyboard.press('ControlOrMeta+Enter');
    await shelf.locator('.idea-answer').waitFor({ state: 'hidden' });
    assert.match(inIdeas('comments', 'wait', '--timeout', '20'), new RegExp(`${chosen} [^]*follow-up by user: "fewer pictures"`));
    assert.equal(JSON.parse(inIdeas('comments', '--json')).length, 1, 'the reply is in the same comment');
    inIdeas('idea', 'choose', 'shelf', '--note', 'calmer, please');
    await ip.waitForSelector('.idea.chosen[data-idea="shelf"]');
    assert.equal(await ip.$$eval('.idea-aside .idea', (cards) => cards.length), 2, 'the others stay to be seen');
    // A change of the design keeps the list unfolded and the focus.
    await ip.click('.idea-aside summary');
    await ip.focus('.idea-aside [data-idea="letter"] button[data-try]');
    inIdeas('idea', 'add', 'letter', '--cost', 'less');
    await ip.waitForFunction(() => /less/.test(document.querySelector('[data-idea="letter"] dl').textContent));
    assert.deepEqual(
      await ip.evaluate(() => [
        document.querySelector('.idea-aside').open,
        document.activeElement?.closest('[data-idea]')?.dataset.idea,
        document.activeElement?.hasAttribute('data-try'),
      ]),
      [true, 'letter', true],
    );
    inIdeas('system', 'options', 'swiss-grid', 'dark-console');
    await ip.waitForFunction(() => !document.querySelector('#theme').disabled);
    // A phone: nothing scrolls sideways, and the two switches are there.
    await ip.setViewportSize({ width: 390, height: 844 });
    assert.equal(await ip.$eval('#ideas', (el) => el.scrollWidth - el.clientWidth), 0, 'the overview fits a phone');
    assert.ok((await ip.isVisible('#idea')) && (await ip.isVisible('#theme')));
    if (shotsDir) await ip.screenshot({ path: path.join(shotsDir, 'studio-14-ideas-phone.png') });
    // Without the overview a small window has its panes, as ever.
    await ip.keyboard.press('Escape');
    assert.ok((await ip.isVisible('.left')) && (await ip.isVisible('.right-panel')), 'the panes stay');
    await ip.setViewportSize({ width: 1440, height: 900 });
    // "Choose this one" after a link in Present led to the ideas of a screen on another page.
    const file = path.join(ideasProject, 'design/design.json');
    const design = JSON.parse(fs.readFileSync(file, 'utf8'));
    const about = { sentence: 's', special: 's', cost: 'c', fits: 'f' };
    const variant = (screen, id) => ({ id, label: `${screen} ${id}`, file: `screens/${screen}/${id}.html`, idea: about });
    design.screens.push({ id: 'start', title: 'Start', variants: [{ id: 'a', file: 'screens/start/a.html' }] });
    design.screens.push({ id: 'room', title: 'Room', variants: [variant('room', 'one'), variant('room', 'two')] });
    design.screens.push({ id: 'plan', title: 'Plan', variants: [{ id: 'a', file: 'screens/plan/a.html' }] });
    design.pages = [
      { id: 'first', title: 'First', screens: ['start'] },
      { id: 'second', title: 'Second', screens: ['room', 'plan'] },
    ];
    const html = (body) => `<!doctype html><html lang="en"><head><title>x</title></head><body>${body}</body></html>`;
    for (const [name, body] of [
      ['start/a', '<a id="go" data-dfw-id="go" href="../room/one.html">Go</a>'],
      ['room/one', '<p>one</p>'],
      ['plan/a', '<h1 data-dfw-id="plan.title">Plan</h1>'],
      ['room/two', '<h1>two</h1>'],
    ]) {
      fs.mkdirSync(path.dirname(path.join(ideasProject, `design/screens/${name}.html`)), { recursive: true });
      fs.writeFileSync(path.join(ideasProject, `design/screens/${name}.html`), html(body));
    }
    fs.writeFileSync(file, JSON.stringify(design));
    await ip.goto(new URL('/?page=first', ideasUrl).href);
    await ip.waitForSelector('.frame iframe');
    await ip.keyboard.press('p');
    await ip.frameLocator('#present iframe').locator('#go').click();
    await ip.waitForSelector('#p-choose:not([hidden])');
    await ip.click('#p-choose');
    await ip.waitForSelector('[data-screen="room"][data-idea="one"] .idea-form textarea');
    // A comment on a screen without ideas, on a page where others have some: the canvas shows it, not the overview.
    const placed = (/** @type {string} */ dfwId, /** @type {string} */ comment) => {
      const target = { dfwId, selector: `[data-dfw-id="${dfwId}"]` };
      inIdeas('comments', 'add', '--json', JSON.stringify({ screen: 'plan', variant: 'a', breakpoint: 'desktop', target, comment }));
      return JSON.parse(inIdeas('comments', '--json')).at(-1).id;
    };
    const there = placed('plan.title', 'Shorter');
    const gone = placed('plan.gone', 'Where is it?');
    await ip.goto(new URL('/?page=first', ideasUrl).href);
    await ip.waitForSelector('.frame iframe');
    await ip.click('.ptabs button[data-tab="comments"]');
    await ip.click(`.comment[data-id="${there}"] button.open`);
    await ip.waitForFunction(() => window.__dfwStudio.sel?.label === 'plan.title');
    assert.ok(await ip.isHidden('#ideas'), 'the overview does not lie over the comment');
    await ip.click('.ptabs button[data-tab="comments"]');
    await ip.click(`.comment[data-id="${gone}"] button.open`);
    await ip.getByText('Element plan.gone not found in this frame.').waitFor();
  } finally {
    inIdeas('studio', 'stop');
    fs.rmSync(ideasProject, { recursive: true, force: true });
  }

  assert.deepEqual(errors, [], `no page errors: ${errors.join('; ')}`);
  console.log('PASS studio e2e');
} catch (e) {
  failed = true;
  console.error('FAIL studio e2e:', e.message, (e.stack.match(/studio\.e2e\.mjs:\d+/) || [''])[0]);
  if (shotsDir && page) await page.screenshot({ path: path.join(shotsDir, 'studio-failure.png'), fullPage: true }).catch(() => {});
} finally {
  for (const w of waits) w.kill('SIGKILL');
  await browser.close();
  studio('stop');
  if (!args.includes('--keep')) fs.rmSync(tmp, { recursive: true, force: true });
  else console.log(`kept ${tmp}`);
}
process.exit(failed ? 1 : 0);
