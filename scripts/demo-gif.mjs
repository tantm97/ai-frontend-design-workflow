// @ts-check
// Records the demo GIF of the dfw Design Studio (media/demo.gif): the canvas with several screens,
// a zoom, selecting an element (the inspector shows its component and tokens), a direct
// text edit, then click-to-comment and "Send to AI".
//
// Usage: node scripts/demo-gif.mjs
// Needs: a built dfw binary ($DFW_BIN, else native/target/debug/dfw: cd native && cargo build),
// the dev-only "playwright" package (this repo's node_modules or $DFW_RUNTIME_DIR, as the Studio e2e
// test finds it) with its Chromium or a Chrome in $DFW_BROWSER / $CHROME_PATH, and ffmpeg ($FFMPEG,
// else ffmpeg on PATH). The project is the example of the films (scripts/films/shop, an invented
// bakery) in a temp folder; it is removed at the end, and the Studio is stopped.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';
import { Hand, KEY, SAVE_KEY, SEL, SELECT_ALL } from './films/hand.mjs';
import { DFW, loadPlaywright, Project, REPO } from './films/project.mjs';

const FFMPEG = process.env.FFMPEG || 'ffmpeg';
const OUT = path.join(REPO, 'media', 'demo.gif');

/** Recording: the browser viewport, then the GIF scaled to OUT_WIDTH at FPS. */
const VIEWPORT = { width: 1440, height: 900 };
const OUT_WIDTH = 960;
const FPS = 10;
const MAX_BYTES = 4 * 1024 * 1024;

/** Pacing (ms): a pause lets a viewer read a step. */
const PAUSE = { short: 600, step: 1000, read: 1600 };
const WAIT_MS = 15000;
const ZOOM = -120;

/** The page, the frame and the elements the demo acts on, the texts typed. */
const PAGE = 'order';
const FRAME = 'breads::a::mobile';
const TARGET = { select: 'breads.next', edit: 'breads.title', comment: 'breads.knot' };
const EDIT_TEXT = 'Tomorrow’s bread';
const COMMENT_TEXT = 'Say when it is back';

/** The demo itself, step by step. */
async function demo(/** @type {any} */ page, /** @type {Hand} */ hand) {
  const frame = page.frameLocator(SEL.frame(FRAME));
  const at = (/** @type {string} */ id) => frame.locator(SEL.byId(id));

  // 1. The canvas with every screen of the page, fitted.
  await hand.press(KEY.fit);
  await hand.pointAt(page.locator(SEL.viewport));
  await delay(PAUSE.read);

  // 2. Zoom in at the pointer (Cmd/Ctrl + scroll), then fit again.
  await hand.pointAt(page.locator(SEL.frameBox(FRAME)));
  await hand.zoom(ZOOM);
  await delay(PAUSE.step);
  await hand.press(KEY.fit);
  await delay(PAUSE.step);

  // Zoom to the first phone frame so its text is readable.
  await hand.click(page.locator(SEL.frameTitle(FRAME)));
  await hand.press(KEY.toSelection);
  await delay(PAUSE.step);

  // 3. Select a component instance: the inspector shows the component, its variant and tokens.
  await hand.press(KEY.select);
  await hand.click(at(TARGET.select));
  await page.waitForSelector(SEL.inspector);
  await delay(PAUSE.read);

  // 4. Direct edit: double-click the heading, type a new text, Enter writes it to the source.
  await hand.click(at(TARGET.edit), { count: 2 });
  await frame.locator(`${SEL.byId(TARGET.edit)}${SEL.editing}`).waitFor({ timeout: WAIT_MS });
  await hand.press(SELECT_ALL);
  await hand.type(EDIT_TEXT);
  await delay(PAUSE.short);
  await hand.press(KEY.commit);
  await at(TARGET.edit).filter({ hasText: EDIT_TEXT }).waitFor({ timeout: WAIT_MS });
  await delay(PAUSE.step);

  // 5. Click-to-comment: C, click an element, type, save the draft, then Send to AI.
  await hand.press(KEY.comment);
  await delay(PAUSE.short);
  await hand.click(at(TARGET.comment), { x: 0.7, y: 0.3 });
  await page.waitForSelector(SEL.composer);
  await page.locator(SEL.composerText).focus();
  await hand.type(COMMENT_TEXT);
  await delay(PAUSE.short);
  await hand.press(SAVE_KEY);
  await delay(PAUSE.step);
  await hand.click(page.locator(SEL.send));
  await page.waitForSelector(SEL.toast, { timeout: WAIT_MS });
  await delay(PAUSE.read);
}

const fail = (/** @type {Error} */ e) => {
  console.error('demo-gif:', e.message);
  process.exit(1);
};
process.on('uncaughtException', fail);
const pw = loadPlaywright();
const project = new Project();
const videoDir = path.join(project.temp, 'video');
const executablePath = process.env.DFW_BROWSER || process.env.CHROME_PATH || undefined;
const browser = await pw.chromium.launch({ executablePath });
let failed = false;
let agent;
try {
  project.design();
  const url = await project.studio();
  // The agent of the demo: it listens, so that the comment reaches it at once.
  agent = spawn(DFW, ['comments', 'wait'], { cwd: project.dir, env: project.env, stdio: 'ignore' });
  const context = await browser.newContext({ viewport: VIEWPORT, recordVideo: { dir: videoDir, size: VIEWPORT } });
  const page = await context.newPage();
  const opened = Date.now();
  await page.goto(`${url}?page=${PAGE}`);
  await page.frameLocator(SEL.frame(FRAME)).locator(SEL.byId(TARGET.edit)).waitFor({ timeout: WAIT_MS });
  const hand = new Hand(page);
  await hand.show();
  await delay(PAUSE.read);
  const start = (Date.now() - opened) / 1000;
  await demo(page, hand);
  const length = (Date.now() - opened) / 1000 - start;
  const video = page.video();
  await context.close();
  const webm = await video.path();

  // Two-pass GIF: one palette for the whole clip, then dithered frames that change only where the UI did.
  const palette = path.join(project.temp, 'palette.png');
  const filters = `fps=${FPS},scale=${OUT_WIDTH}:-1:flags=lanczos`;
  const trim = ['-ss', start.toFixed(2), '-t', length.toFixed(2), '-i', webm];
  execFileSync(FFMPEG, ['-v', 'error', '-y', ...trim, '-vf', `${filters},palettegen=stats_mode=diff`, palette]);
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  const use = `${filters}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle`;
  execFileSync(FFMPEG, ['-v', 'error', '-y', ...trim, '-i', palette, '-lavfi', use, OUT]);
  const bytes = fs.statSync(OUT).size;
  console.log(`demo-gif: wrote ${path.relative(REPO, OUT)} (${bytes} bytes, ${length.toFixed(1)} s, ${FPS} fps, ${OUT_WIDTH} px wide)`);
  if (bytes > MAX_BYTES) {
    console.error(`demo-gif: the GIF is over ${MAX_BYTES} bytes; lower FPS or OUT_WIDTH.`);
    failed = true;
  }
} catch (e) {
  failed = true;
  console.error('demo-gif:', e.message);
} finally {
  agent?.kill();
  await browser.close();
  project.remove();
}
process.exit(failed ? 1 : 0);
