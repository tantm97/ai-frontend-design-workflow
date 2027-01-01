// The sound and film steps of the Studio end-to-end test: silent and still in the canvas, playing in
// the presenter, sound only after a click there. The browser is headless and mutes itself.
// studio.e2e.mjs runs them on the project it has open.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

const KEY = 'media::a::desktop';
const FIXTURES = fileURLToPath(new URL('../fixtures/media', import.meta.url));
const SOURCE = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Media</title></head>
<body><main data-dfw-id="media">
<video id="film" muted width="160" height="90" poster="../../assets/media/poster.png" src="../../assets/media/film.webm"></video>
<video id="loop" autoplay muted loop playsinline width="160" height="90" poster="../../assets/media/poster.png" src="../../assets/media/film.webm"></video>
<audio id="tone" controls src="../../assets/media/tone.wav"></audio>
<img id="wave" alt="A wave" width="60" height="40" src="../../assets/media/moving.gif">
<button id="chime" type="button">Chime</button>
</main><script>
  window.sound = new Audio('../../assets/media/tone.wav');
  sound.loop = true;
  window.early = sound.play().then(() => 'played', (e) => e.name);
  document.getElementById('chime').onclick = () => sound.play();
</script></body></html>
`;

/** What the page says about its film, its loop, its sound and the sound of its script. */
const states = (frame) =>
  frame.evaluate(() => {
    const of = (m) => ({ paused: m.paused, at: m.currentTime });
    return { film: of(window.film), loop: of(window.loop), tone: of(window.tone), sound: of(window.sound) };
  });

/** Put a screen with every kind into the project in `dir`, and look at it in the canvas and the presenter. */
export async function runMediaSteps(page, dir, shot) {
  fs.cpSync(FIXTURES, path.join(dir, 'design/assets/media'), { recursive: true });
  const file = path.join(dir, 'design/screens/media/a.html');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, SOURCE);
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  manifest.screens.push({ id: 'media', title: 'Media', variants: [{ id: 'a', label: 'A', file: 'screens/media/a.html' }] });
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  const title = `.page-canvas:not([hidden]) .frame[data-key="${KEY}"] .frame-title`;
  await page.waitForSelector(title, { state: 'attached' });

  // The canvas: bring the frame into view, then nothing in it plays and each part says what it is.
  await page.dispatchEvent(title, 'mousedown');
  await page.keyboard.press('Shift+2');
  const frameOf = (name) => page.frames().find((f) => f.name() === name);
  await page.waitForFunction((k) => document.querySelector(`.page-canvas:not([hidden]) iframe[name="${k}"]`), KEY);
  const canvas = frameOf(KEY);
  await canvas.waitForSelector('[data-dfw-media]', { state: 'attached' });
  const marks = await canvas.$$eval('[data-dfw-media]', (all) => all.map((m) => m.textContent).sort());
  assert.deepEqual(marks, ['Film', 'Film', 'Moving picture', 'Sound', 'Sound'], 'each part says what it is');
  assert.equal(await canvas.evaluate(() => window.early), 'NotAllowedError');
  const still = await states(canvas);
  for (const [name, { paused, at }] of Object.entries(still)) assert.deepEqual([name, paused, at], [name, true, 0]);
  assert.match(await canvas.$eval('#wave', (img) => getComputedStyle(img).content), /^image-set\(/, 'its first frame');
  await shot('media-canvas');

  // The presenter: the silent loop runs, the sound waits for a click in the page, a film can be sought.
  await page.keyboard.press('Escape');
  await page.dispatchEvent(title, 'dblclick');
  await page.waitForFunction(() => document.querySelector('iframe[name="__present"]'));
  const shown = frameOf('__present');
  await shown.waitForFunction(() => window.loop?.currentTime > 0);
  assert.equal(await shown.evaluate(() => window.early), 'NotAllowedError', 'no sound before a click in the page');
  assert.equal(await shown.$$eval('[data-dfw-media]', (all) => all.length), 0, 'the presenter has no marks');
  await shown.click('#chime');
  await shown.waitForFunction(() => !window.sound.paused && window.sound.currentTime > 0);
  const at = await shown.evaluate(
    () =>
      new Promise((done) => {
        window.film.onseeked = () => done(window.film.currentTime);
        window.film.currentTime = 0.5;
      }),
  );
  assert.equal(at, 0.5, 'a film goes to the place the person asks for');
  await shot('media-present');
  await page.click('#p-close');
  await page.waitForFunction(() => !document.querySelector('iframe[name="__present"]'));
}
