// The browser's own controls of a film and a sound, in the Studio end-to-end test. Chrome keeps a press
// on them to itself: the page gets no pointer event. In Present the first press plays, a walk that runs
// by itself waits, the arrows seek, and what starts by itself stays silent. The browser mutes itself.
// studio.e2e.mjs runs them after the sound and film steps, which bring the files.
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

const KEY = 'press::a::desktop';
const SOURCE = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Press</title></head>
<body style="margin:20px"><main data-dfw-id="press">
<video id="film" controls width="400" height="225" style="display:block" src="../../assets/media/film.webm"></video>
<audio id="tone" controls style="display:block;width:400px" src="../../assets/media/tone.wav"></audio>
<video id="silent" autoplay muted loop controls width="400" height="225" style="display:block" src="../../assets/media/tone.wav"></video>
<audio id="early" autoplay loop controls src="../../assets/media/tone.wav"></audio>
<video id="given" muted loop controls width="160" height="90" src="../../assets/media/tone.wav"></video>
<p><a data-dfw-id="press.on" href="../press-end/a.html">Go on</a></p>
</main><script>
  for (const id of ['film', 'tone']) document.getElementById(id).loop = true;
  const given = document.getElementById('given');
  given.play().then(() => { given.muted = false; }, () => {}); // a script gives it its sound: refused
</script></body></html>
`;
const END = '<!doctype html><html lang="en"><head><title>End</title></head><body><main data-dfw-id="end">End</main></body></html>';

export async function runPressSteps(page, dir, shot) {
  for (const [id, source] of [
    ['press', SOURCE],
    ['press-end', END],
  ]) {
    fs.mkdirSync(path.join(dir, 'design/screens', id), { recursive: true });
    fs.writeFileSync(path.join(dir, 'design/screens', id, 'a.html'), source);
  }
  const manifestFile = path.join(dir, 'design/design.json');
  const manifest = JSON.parse(fs.readFileSync(manifestFile, 'utf8'));
  for (const id of ['press', 'press-end'])
    manifest.screens.push({ id, title: id, variants: [{ id: 'a', label: 'A', file: `screens/${id}/a.html` }] });
  fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2));
  const title = `.page-canvas:not([hidden]) .frame[data-key="${KEY}"] .frame-title`;
  await page.waitForSelector(title, { state: 'attached' });

  let shown;
  const arrive = async () => {
    await page.waitForFunction(() => window.frames.__present?.document.querySelector('#silent')?.currentTime > 0);
    shown = page.frames().find((f) => f.name() === '__present');
    await page.waitForTimeout(700); // what starts by itself has had its time
  };
  const present = async () => {
    await page.dispatchEvent(title, 'dblclick');
    await arrive();
  };
  const close = async () => {
    await page.click('#p-close');
    await page.waitForFunction(() => !document.querySelector('iframe[name="__present"]'));
  };
  /** Press a point of the controls of `#id`: from its left (from its right when negative) and its bottom. */
  const press = async (id, x, up) => {
    const box = await (await shown.$(`#${id}`)).boundingBox();
    await page.mouse.click(x < 0 ? box.x + box.width + x : box.x + x, box.y + box.height - up);
  };
  const plays = (id) => shown.evaluate((id) => !document.getElementById(id).paused, id);
  const PLAY = { film: [24, 48], tone: [24, 27] };
  const wrong = [];
  const check = (ok, what) => ok || wrong.push(what);

  for (const [id, at] of Object.entries(PLAY)) {
    await present();
    check(!(await plays('early')), 'a sound with controls starts by itself');
    check(!(await plays('given')), 'a script gives a silent film its sound before a press');
    await press(id, ...at);
    await page.waitForTimeout(900);
    const time = await shown.evaluate((id) => document.getElementById(id).currentTime, id);
    check((await plays(id)) && time > 0, `the first press on the controls of the ${id} does not play it (at ${time})`);
    if (id === 'film') await shot('media-press');
    // The arrows belong to the controls that have the focus.
    await shown.evaluate((id) => {
      const el = document.getElementById(id);
      el.pause();
      el.currentTime = 0;
      el.focus();
    }, id);
    await page.keyboard.press('ArrowRight');
    await page.waitForTimeout(300);
    const still = await page.evaluate(() => window.frames.__present?.document.title);
    check(still === 'Press', `an arrow on the ${id} leaves the screen for ${still}`);
    if (still === 'Press')
      check(await shown.evaluate((id) => document.getElementById(id).currentTime > 0, id), `an arrow does not seek the ${id}`);
    await close();
  }

  // The sound of a silent film, given by the person; a script that gives it is refused, also just
  // after a click on the bar of the Studio.
  await present();
  await page.click('#p-count');
  const given = await shown.evaluate(async () => {
    const { given } = window;
    given.muted = true;
    await given.play();
    given.volume = 0.5;
    given.muted = false;
    await new Promise((done) => setTimeout(done, 400));
    return !given.paused;
  });
  check(!given, 'a script gives a silent film its sound after a click on the bar');
  await press('silent', -58, 27);
  await page.waitForTimeout(500);
  const silent = await shown.evaluate(() => ({ muted: window.silent.muted, paused: window.silent.paused }));
  check(!silent.muted && !silent.paused, `a silent film that is given its sound: ${JSON.stringify(silent)}`);
  await close();

  // A walk by itself waits for the person, as for a press anywhere else.
  await page.click('#page-list button[data-page="flow"]');
  for (const [id, at] of Object.entries(PLAY)) {
    await page.evaluate((key) => {
      const title = document.querySelector(`.page-canvas:not([hidden]) .frame[data-key="${key}"] .frame-title`);
      title.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }));
    }, KEY);
    await page.waitForSelector('#flow-bar [data-play="press"]');
    await page.evaluate(() => document.querySelector('#flow-bar [data-play="press"]').click());
    await arrive();
    await page.click('#play-auto');
    await press(id, ...at);
    await page.waitForTimeout(600);
    check((await page.getAttribute('#play-auto', 'aria-pressed')) === 'false', `a walk goes on after a press on the ${id}`);
    check(await plays(id), `the ${id} does not play during a walk`);
    await page.keyboard.press('Escape');
    await page.click('#p-close').catch(() => {});
    await page.waitForFunction(() => !document.querySelector('iframe[name="__present"]'));
  }
  assert.deepEqual(wrong, []);
}
