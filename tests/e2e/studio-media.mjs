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

const ODD_KEY = 'odd::a::desktop';
/** The ways a page makes a sound that no `<audio>` of it shows, drawings that enter, and small pictures. */
const ODD = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Odd</title></head>
<body><main data-dfw-id="odd">
<img id="smil" alt="" src="../../assets/media/enter-smil.svg"><img id="css" alt="" src="../../assets/media/enter-css.svg">
<img id="swapped" alt="" width="60" height="40" src="../../assets/media/moving.gif">
<svg id="inline" width="60" height="40"><rect width="60" height="40" fill="#00aa77" opacity="0"><animate attributeName="opacity" from="0" to="1" begin="1s" dur="1s" fill="freeze"/></rect></svg>
<iframe title="Sound" width="200" height="60" src="../../assets/media/tone.wav"></iframe>
<iframe title="Film" width="200" height="60" src="../../assets/media/film.webm"></iframe>
<div id="host"></div>
</main><script>
  const TONE = '../../assets/media/tone.wav';
  const loud = (el) => { el.loop = true; el.src = TONE; return el; };
  window.detached = document.createElement('audio');
  detached.setAttribute('autoplay', '');
  loud(detached);
  window.toggled = document.createElement('audio');
  toggled.toggleAttribute('autoplay');
  loud(toggled);
  const box = document.createElement('div');
  box.innerHTML = '<audio autoplay loop src="' + TONE + '"></audio>';
  window.written = box.firstChild;
  window.copied = written.cloneNode();
  window.shadow = document.getElementById('host').attachShadow({ mode: 'closed' });
  shadow.innerHTML = '<audio autoplay loop controls src="' + TONE + '"></audio>';
  window.unmuted = loud(document.createElement('audio'));
  unmuted.muted = true;
  unmuted.play().then(() => { unmuted.muted = false; }, () => {});
</script></body></html>
`;

/** The colour `[r, g, b]` in the middle of the element `selector` of `frame`, as the person sees it. */
async function colourOf(page, frame, selector) {
  const png = (await (await frame.$(selector)).screenshot()).toString('base64');
  return page.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    [canvas.width, canvas.height] = [image.width, image.height];
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    return [...context.getImageData(image.width * 0.7, image.height * 0.7, 1, 1).data].slice(0, 3);
  }, png);
}

/** What plays in the frame `frame` of the odd screen, by name. */
async function playing(frame) {
  const inPage = await frame.evaluate(() => {
    const all = { detached, toggled, written, copied, unmuted, shadow: shadow.querySelector('audio') }; // eslint-disable-line no-undef -- globals of the page above
    return Object.keys(all).filter((name) => !all[name].paused && !all[name].muted);
  });
  for (const child of frame.childFrames())
    if (await child.evaluate(() => [...document.querySelectorAll('audio, video')].some((m) => !m.paused))) inPage.push(child.url());
  return inPage;
}

/** A page whose sounds and drawings are not plain elements. */
async function runOddSteps(page, shot) {
  const title = `.page-canvas:not([hidden]) .frame[data-key="${ODD_KEY}"] .frame-title`;
  await page.waitForSelector(title, { state: 'attached' });
  await page.dispatchEvent(title, 'mousedown');
  await page.keyboard.press('Shift+2');
  await page.waitForFunction((k) => document.querySelector(`.page-canvas:not([hidden]) iframe[name="${k}"]`), ODD_KEY);
  const canvas = page.frames().find((f) => f.name() === ODD_KEY);
  await canvas.waitForSelector('[data-dfw-media]', { state: 'attached' });
  const wrong = [];
  const check = (ok, what) => ok || wrong.push(what);
  await page.waitForTimeout(1500); // a sound that starts, or a drawing that moves, has had its time
  for (const name of await playing(canvas)) check(false, `plays in the canvas: ${name}`);
  const green = ([r, g, b]) => r < 12 && Math.abs(g - 170) < 12 && Math.abs(b - 119) < 12;
  for (const id of ['smil', 'css', 'inline']) {
    const colour = await colourOf(page, canvas, `#${id}`);
    check(green(colour), `the drawing ${id} has not arrived: ${colour}`);
  }
  // A script shows another picture: that one is seen.
  await canvas.evaluate(async () => {
    window.swapped.src = '../../assets/media/arrived.svg';
    await window.swapped.decode();
  });
  await page.waitForTimeout(300);
  const colour = await colourOf(page, canvas, '#swapped');
  check(green(colour), `the picture from before is still there: ${colour}`);
  const after = await colourOf(page, canvas, '#inline');
  check(green(after), `the drawing inline goes when the marks are made again: ${after}`);
  // Over what is small only a sign, and no two marks on one place.
  const marks = await canvas.$$eval('[data-dfw-media]', (all) =>
    all.map((m) => {
      const { left, top, right, bottom } = m.getBoundingClientRect();
      return { text: m.textContent, title: m.title, box: [left, top, right, bottom] };
    }),
  );
  check(!marks.some((m) => m.text), `words over small things: ${JSON.stringify(marks.map((m) => m.text))}`);
  check(
    marks.every((m) => ['Sound', 'Film', 'Moving picture'].includes(m.title)),
    'a sign has its word as title',
  );
  const meet = (a, b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
  check(!marks.some((a, i) => marks.slice(i + 1).some((b) => meet(a.box, b.box))), 'two marks on one place');
  await shot('media-odd');

  await page.keyboard.press('Escape');
  await page.dispatchEvent(title, 'dblclick');
  await page.waitForFunction(() => document.querySelector('iframe[name="__present"]'));
  const shown = page.frames().find((f) => f.name() === '__present');
  await shown.waitForFunction(() => window.unmuted && document.readyState === 'complete');
  await page.waitForTimeout(1000);
  for (const name of await playing(shown)) check(false, `plays in Present before a click: ${name}`);
  await page.click('#p-close');
  await page.waitForFunction(() => !document.querySelector('iframe[name="__present"]'));
  assert.deepEqual(wrong, []);
}

/** What the page says about its film, its loop, its sound and the sound of its script. */
const states = (frame) =>
  frame.evaluate(() => {
    const of = (m) => ({ paused: m.paused, at: m.currentTime });
    return { film: of(window.film), loop: of(window.loop), tone: of(window.tone), sound: of(window.sound) };
  });

/** Put a screen with every kind into the project in `dir`, and look at it in the canvas and the presenter. */
export async function runMediaSteps(page, dir, shot) {
  fs.cpSync(FIXTURES, path.join(dir, 'design/assets/media'), { recursive: true });
  const screens = { media: SOURCE, odd: ODD };
  for (const [id, source] of Object.entries(screens)) {
    fs.mkdirSync(path.join(dir, 'design/screens', id), { recursive: true });
    fs.writeFileSync(path.join(dir, 'design/screens', id, 'a.html'), source);
  }
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  for (const id of Object.keys(screens))
    manifest.screens.push({ id, title: id, variants: [{ id: 'a', label: 'A', file: `screens/${id}/a.html` }] });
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
  const marks = await canvas.$$eval('[data-dfw-media]', (all) => all.map((m) => m.title).sort());
  assert.deepEqual(marks, ['Film', 'Film', 'Moving picture', 'Sound', 'Sound'], 'each part says what it is');
  assert.equal(await canvas.evaluate(() => window.early), 'NotAllowedError');
  const still = await states(canvas);
  for (const [name, { paused, at }] of Object.entries(still)) assert.deepEqual([name, paused, at], [name, true, 0]);
  assert.match(await canvas.$eval('#wave', (img) => getComputedStyle(img).content), /^url\("blob:/, 'its first frame');
  // A mark stands for what it is about: the pointer on it outlines that, and a click selects it.
  // The marks are made again when the frame gets its height: take one that stands still.
  const on = async (/** @type {string} */ id) => {
    let last = '';
    for (let i = 0; i < 50; i++) {
      const sign = await canvas.evaluateHandle((of) => {
        const at = document.getElementById(of).getBoundingClientRect();
        const far = (m) => Math.hypot(m.getBoundingClientRect().left - at.left, m.getBoundingClientRect().top - at.top);
        return [...document.querySelectorAll('[data-dfw-media]')].sort((a, b) => far(a) - far(b))[0];
      }, id);
      const box = await sign.asElement()?.boundingBox();
      if (box && JSON.stringify(box) === last) return [box.x + box.width / 2, box.y + box.height / 2];
      last = JSON.stringify(box);
      await page.waitForTimeout(200);
    }
    throw new Error(`no mark stands still on ${id}`);
  };
  await page.keyboard.press('v');
  for (const [id, word, label] of [
    ['wave', 'Moving picture', 'img “A wave”'],
    ['film', 'Film', 'video'],
    ['tone', 'Sound', 'audio'],
  ]) {
    const [x, y] = await on(id);
    await page.mouse.move(x, y);
    await page.waitForFunction((want) => window.__dfwStudio.hover?.label === want, `${word} · ${label}`);
    await page.mouse.click(x, y);
    await page.waitForFunction((want) => window.__dfwStudio.sel?.label === want, label);
  }
  const names = await page.$$eval('#layers .row', (rows) => rows.map((r) => r.textContent).join(' '));
  assert.ok(!/Film|Sound|Moving/.test(names), 'the marks are no layers');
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

  // A comment on the controls of a film opens the composer and starts nothing.
  await shown.evaluate(() => {
    window.film.controls = true;
    window.film.pause();
  });
  await page.click('#p-comment');
  await shown.waitForFunction(() => document.documentElement.style.cursor === 'crosshair');
  const box = await (await shown.$('#film')).boundingBox();
  await page.mouse.click(box.x + 20, box.y + box.height - 20);
  await page.waitForSelector('#composer:not([hidden])');
  assert.equal(await shown.evaluate(() => window.film.paused), true, 'a comment starts no film');
  await page.keyboard.press('Escape');
  await page.click('#p-close');
  await page.waitForFunction(() => !document.querySelector('iframe[name="__present"]'));
  await runOddSteps(page, shot);
}
