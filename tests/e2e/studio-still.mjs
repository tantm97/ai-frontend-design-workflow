// The steps of the Studio end-to-end test about movement that never ends: twenty screens, each with a
// canvas that a script draws and two CSS animations. A frame rests once it has arrived, the one the
// person points at or has selected moves, and nothing a page asks for once is lost.
// studio.e2e.mjs runs them last on the project it has open.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

/** Screens; all but every tenth draw with WebGL: more than the 16 contexts Chrome keeps in a tab. */
export const SCREENS = 20;
const idOf = (n) => `loop-${n}`;
const keyOf = (n) => `${idOf(n)}::a::desktop`;

/** One screen; `gl` draws with WebGL, and keeps no buffer, as most libraries do. */
export const screen = (title, gl, inside = '') => `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>${title}</title><style>
@keyframes turn { to { transform: rotate(360deg) } }
@keyframes enter { from { opacity: 0 } }
.turns, .turns::after { content: ''; display: block; width: 90px; height: 90px; background: #cc4400; animation: turn 3s linear infinite }
h1 { animation: enter 1s }
</style></head><body><main data-dfw-id="${title}"><h1 data-dfw-id="${title}.h">${title}</h1><div class="turns"></div>
<canvas id="figure" width="600" height="400"></canvas></main><script>
  window.count = { frames: 0, ticks: 0 };
  const canvas = document.getElementById('figure');
  const context = canvas.getContext('${gl ? 'webgl' : '2d'}');
  const paint = () => {
    ${gl ? 'context.clearColor(0, 2 / 3, 7 / 15, 1); context.clear(context.COLOR_BUFFER_BIT);' : "context.fillStyle = '#00aa77'; context.fillRect(0, 0, 600, 400);"}
  };
  requestAnimationFrame(function draw() { count.frames++; paint(); requestAnimationFrame(draw); });
  const ticking = setInterval(() => count.ticks++, 16);
</script>${inside}</body></html>
`;

const ORDINARY = 'ordinary::a::desktop';
/**
 * What ordinary pages do: a strip that stops under the pointer, an entrance by a library that counts a
 * long gap as a small step, text that is typed, and a figure that draws only when it is asked to.
 */
const ORDINARY_PAGE = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Ordinary</title><style>
body { margin: 0 }
@keyframes slide { to { translate: -50% } }
.strip { height: 300px; width: 200%; background: linear-gradient(90deg, #cc4400, #0044cc); animation: slide 40s linear infinite }
.strip:hover { animation-play-state: paused }
</style></head><body><main data-dfw-id="ordinary"><div class="strip"></div><canvas id="asked" width="600" height="400"></canvas></main><script>
  window.enter = () => {
    window.entered = 0;
    let last = performance.now();
    requestAnimationFrame(function step() {
      const now = performance.now();
      entered += now - last > 500 ? 33 : now - last;
      last = now;
      if (entered < 2500) requestAnimationFrame(step);
    });
  };
  window.type = () => {
    window.typed = '';
    (function next() { typed += '.'; if (typed.length < 60) setTimeout(next, 30); })();
  };
  setTimeout(enter, 1500); // gets half way before the frame rests
  const gl = document.getElementById('asked').getContext('webgl');
  const fill = (...colour) => { gl.clearColor(...colour); gl.clear(gl.COLOR_BUFFER_BIT); };
  fill(1, 0, 0, 1);
  setTimeout(() => fill(0, 2 / 3, 7 / 15, 1), 100);
</script></body></html>
`;

/** Put `total` such screens into the project in `dir`, and only them on its canvas. */
export function writeScreens(dir, total, glOf = (n) => n % 10 !== 9) {
  const screens = [];
  for (let n = 0; n < total; n++) {
    const file = `screens/${idOf(n)}/a.html`;
    fs.mkdirSync(path.join(dir, 'design', path.dirname(file)), { recursive: true });
    // The last one shows the first one inside itself.
    const inside = n === total - 1 ? `<iframe title="Inside" width="700" height="600" src="../${idOf(0)}/a.html"></iframe>` : '';
    fs.writeFileSync(path.join(dir, 'design', file), screen(idOf(n), glOf(n), inside));
    screens.push({ id: idOf(n), title: idOf(n), variants: [{ id: 'a', label: 'A', file }] });
  }
  const file = path.join(dir, 'design/design.json');
  const { pages: _pages, flows: _flows, ...manifest } = JSON.parse(fs.readFileSync(file, 'utf8'));
  fs.writeFileSync(file, JSON.stringify({ ...manifest, states: [], screens }, null, 2));
}

/** What each frame of `frames` does in `ms`: frames drawn and ticks a second, and animations that run. */
async function pace(page, frames, ms = 3000) {
  const look = () =>
    Promise.all(
      frames.map((f) =>
        f.evaluate(() => ({
          ...window.count,
          at: performance.now(),
          running: document.getAnimations().filter((a) => a.playState === 'running' && a.playbackRate !== 0).length,
        })),
      ),
    );
  const before = await look();
  await page.waitForTimeout(ms);
  const after = await look();
  return after.map((now, i) => {
    const a_second = (what) => Math.round(((now[what] - before[i][what]) * 10_000) / (now.at - before[i].at)) / 10;
    return { name: frames[i].name(), frames: a_second('frames'), ticks: a_second('ticks'), running: now.running };
  });
}

const rests = (p) => p.frames <= 2 && p.ticks <= 2 && p.running === 0;
const moves = (p) => p.frames >= 10 && p.ticks >= 10 && p.running === 2;

async function runOrdinarySteps(page) {
  const wrong = [];
  const check = (ok, what) => ok || wrong.push(what);
  const frame = page.frames().find((f) => f.name() === ORDINARY);
  const strip = () =>
    frame.$eval('.strip', (el) =>
      el
        .getAnimations()
        .map((a) => `${a.playState} ${a.playbackRate}`)
        .join(),
    );
  check(await frame.evaluate(() => window.entered >= 2500), 'an entrance that was not done when the frame came to rest hangs');
  // At rest: what begins gets to its end.
  await frame.evaluate(() => window.enter());
  await page.waitForTimeout(3500);
  const entered = await frame.evaluate(() => window.entered);
  check(entered >= 2500, `an entrance that begins at rest hangs at ${Math.round(entered / 25)} %`);
  await page.waitForTimeout(1500);
  await frame.evaluate(() => window.type());
  await page.waitForTimeout(3000);
  const typed = await frame.evaluate(() => window.typed.length);
  check(typed === 60, `${typed} of 60 letters are typed`);
  // After a rest the page still stops its own strip, and lets it go on.
  const at = (x, y) =>
    page.evaluate(
      ([key, x, y]) => {
        const r = window.__dfwStudio.frames.get(key).iframe.getBoundingClientRect();
        return [r.x + x * window.__dfwStudio.cam.z, r.y + y * window.__dfwStudio.cam.z];
      },
      [ORDINARY, x, y],
    );
  await page.mouse.move(...(await at(700, 150)), { steps: 3 });
  await page.waitForTimeout(600);
  check((await strip()) === 'paused 1', `under the pointer the strip is ${await strip()}`);
  await page.mouse.move(...(await at(900, 600)), { steps: 3 });
  await page.waitForTimeout(600);
  check((await strip()) === 'running 1', `beside the pointer the strip is ${await strip()}`);
  await page.mouse.move(2, 2);
  await page.waitForTimeout(1500);
  check(/^paused|0$/.test(await strip()), `at rest the strip is ${await strip()}`);
  // A figure whose context is gone shows what it drew last.
  await frame.evaluate(async () => {
    document.getElementById('asked').getContext('webgl').getExtension('WEBGL_lose_context')?.loseContext();
    await new Promise((done) => setTimeout(done, 400));
  });
  const shows = await frame.$eval('#asked', async (canvas) => {
    const url = getComputedStyle(canvas).backgroundImage.match(/blob:[^"]+/)?.[0];
    if (!url) return 'nothing';
    const image = new Image();
    image.src = url;
    await image.decode();
    const context = Object.assign(document.createElement('canvas'), { width: 9, height: 9 }).getContext('2d');
    context.drawImage(image, 0, 0, 9, 9);
    return String(context.getImageData(4, 4, 1, 1).data);
  });
  check(shows === '0,170,119,255', `a figure that draws when it is asked shows ${shows}`);
  assert.deepEqual(wrong, []);
}

export async function runStillSteps(page, dir, shot) {
  writeScreens(dir, SCREENS);
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  fs.mkdirSync(path.join(dir, 'design/screens/ordinary'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'design/screens/ordinary/a.html'), ORDINARY_PAGE);
  manifest.screens.push({ id: 'ordinary', title: 'Ordinary', variants: [{ id: 'a', label: 'A', file: 'screens/ordinary/a.html' }] });
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  await page.waitForFunction((n) => window.__dfwStudio.manifest?.screens.length === n, SCREENS + 1);
  await page.evaluate(() => document.querySelector('#page-list [data-page="__all"]').click());
  await page.waitForFunction(() => window.__dfwStudio.page === '__all');
  for (const bp of ['Tablet', 'Mobile'])
    await page.evaluate((name) => {
      const box = [...document.querySelectorAll('#breakpoints label')].find((l) => l.textContent.includes(name))?.querySelector('input');
      if (box?.checked) box.click();
    }, bp);
  await page.mouse.move(2, 2);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Shift+1');
  await page.waitForFunction(
    (keys) => keys.every((key) => window.__dfwStudio.frames.get(key)?.loaded),
    [...Array.from({ length: SCREENS }, (_, n) => keyOf(n)), ORDINARY],
  );
  const frameOf = (n) => page.frames().find((f) => f.name() === keyOf(n) && !f.isDetached());
  const all = Array.from({ length: SCREENS }, (_, n) => frameOf(n));
  const inside = (f) => f.childFrames()[0];
  await page.waitForTimeout(6500); // every frame has arrived, and its loops have had their free turns
  await runOrdinarySteps(page);

  // Nobody points at anything: all rest, and what they show is still there.
  const wrong = (list, good) => list.filter((p) => !good(p));
  assert.deepEqual(wrong(await pace(page, [...all, inside(all[SCREENS - 1])]), rests), [], 'every frame rests');
  const middle = async (n) => {
    const png = (await (await all[n].$('#figure')).screenshot({ animations: 'allow' })).toString('base64');
    return page.evaluate(async (data) => {
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
      const context = canvas.getContext('2d');
      context.drawImage(image, 0, 0);
      return [...context.getImageData(image.width / 2, image.height / 2, 1, 1).data].slice(0, 3);
    }, png);
  };
  for (let n = 0; n < SCREENS; n++) {
    const [r, g, b] = await middle(n);
    assert.ok(r < 30 && Math.abs(g - 170) < 20 && Math.abs(b - 119) < 20, `the canvas of ${idOf(n)} shows ${[r, g, b]}`);
  }
  assert.equal(await all[3].$eval('h1', (h) => getComputedStyle(h).opacity), '1', 'an entrance is at its end');
  await shot('still-rest');

  // What a page asks for once comes, in its order, and what it takes back does not.
  const once = await all[1].evaluate(async () => {
    clearInterval(ticking); // eslint-disable-line no-undef -- a global of the page above
    const at = performance.now();
    const came = [];
    await new Promise((done) => {
      const gone = requestAnimationFrame(() => came.push('cancelled'));
      requestAnimationFrame(() => came.push('frame'));
      cancelAnimationFrame(gone);
      clearTimeout(setTimeout(() => came.push('cleared'), 5));
      setTimeout((a, b) => came.push(a + b), 10, 'ti', 'mer');
      setTimeout(() => requestAnimationFrame(done), 20);
    });
    const { ticks } = count; // eslint-disable-line no-undef -- a global of the page above
    await new Promise((done) => setTimeout(done, 1200));
    return { came: came.sort(), took: performance.now() - at - 1200, ticks: count.ticks - ticks }; // eslint-disable-line no-undef -- a global of the page above
  });
  assert.deepEqual([once.came, once.ticks], [['frame', 'timer'], 0]);
  assert.ok(once.took < 2500, `a page waits ${once.took} ms for its turn`);

  // The frame under the pointer moves, alone, and rests again when the pointer has left.
  const pointAt = async (n) => {
    const box = await page.evaluate((key) => {
      const r = window.__dfwStudio.frames.get(key).el.getBoundingClientRect();
      return [r.x + r.width / 2, r.y + r.height / 2];
    }, keyOf(n));
    await page.mouse.move(box[0], box[1], { steps: 3 });
  };
  await pointAt(4);
  await page.waitForTimeout(600);
  let list = await pace(page, all, 2000);
  assert.ok(moves(list[4]), `the frame under the pointer moves: ${JSON.stringify(list[4])}`);
  assert.deepEqual(wrong([...list.slice(0, 1), ...list.slice(2, 4), ...list.slice(5)], rests), [], 'the others rest');
  await page.mouse.move(2, 2);
  await page.waitForTimeout(5000);
  assert.ok(rests((await pace(page, [all[4]]))[0]), 'it rests again');

  // With the interact tool the page that is used goes on after the pointer has left it, and a page
  // inside the page goes with it.
  await page.keyboard.press('i');
  await pointAt(SCREENS - 1);
  await page.waitForTimeout(600);
  await page.mouse.move(2, 2);
  await page.waitForTimeout(1500);
  const last = all[SCREENS - 1];
  list = await pace(page, [last, inside(last), all[4]], 2000);
  assert.ok(moves(list[0]) && moves(list[1]) && rests(list[2]), `the page that is used moves: ${JSON.stringify(list)}`);
  await page.keyboard.press('v');
  await page.waitForTimeout(5000);
  assert.ok(rests((await pace(page, [last], 2000))[0]), 'with another tool the page that was used rests');

  // A new size lets the page draw itself again at once.
  const drawn = await all[8].evaluate(async () => {
    const { frames } = count; // eslint-disable-line no-undef -- a global of the page above
    dispatchEvent(new Event('resize'));
    await new Promise((done) => setTimeout(done, 400));
    return count.frames - frames; // eslint-disable-line no-undef -- a global of the page above
  });
  assert.ok(drawn > 5, `a new size drew ${drawn} frames`);

  // The selected frame moves, and the presenter as before; the canvas behind it rests.
  await page.dispatchEvent(`.page-canvas:not([hidden]) .frame[data-key="${keyOf(6)}"] .frame-title`, 'mousedown');
  await page.waitForTimeout(600);
  list = await pace(page, [all[6], all[7]], 2000);
  assert.ok(moves(list[0]) && rests(list[1]), `the selected frame moves: ${JSON.stringify(list)}`);
  await page.keyboard.press('p');
  await page.waitForFunction(() => window.frames.__present?.count);
  await page.waitForTimeout(5000);
  const shown = page.frames().find((f) => f.name() === '__present');
  list = await pace(page, [shown, all[6]], 2000);
  assert.ok(moves(list[0]) && rests(list[1]), `Present moves, the canvas rests: ${JSON.stringify(list)}`);
  // A page inside the presented one moves as well.
  await page.click('#p-close');
  await page.dispatchEvent(`.page-canvas:not([hidden]) .frame[data-key="${keyOf(SCREENS - 1)}"] .frame-title`, 'dblclick');
  await page.waitForFunction(() => window.frames.__present?.frames[0]?.count);
  await page.waitForTimeout(3500);
  const nested = inside(page.frames().find((f) => f.name() === '__present'));
  list = await pace(page, [nested], 2000);
  assert.ok(moves(list[0]), `a page inside the presented one moves: ${JSON.stringify(list)}`);
  await page.click('#p-close');
  await page.keyboard.press('Escape');
}
