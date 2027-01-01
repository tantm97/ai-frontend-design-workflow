// The Flow page in the Studio's end-to-end test: one line per link with the text of its control, what lights
// up, and Play: the marked places, the path, going back, the walk by itself and the way back to the map.
// The project has two screens: home (a link "Order details") and detail (a button "Back home", to home/b).
import assert from 'node:assert/strict';

const CANVAS = '.page-canvas:not([hidden])';

/** @param {import('playwright').Page} page */
export async function runFlowSteps(page) {
  const path = () => page.$$eval('#play-path li', (l) => l.map((x) => x.textContent));
  const walked = (/** @type {number} */ n) => page.waitForFunction((n) => document.querySelectorAll('#play-path li').length === n, n);
  const marked = () => page.waitForFunction(() => document.querySelector('#play-places summary')?.textContent === 'Go to (1)');
  const shown = page.frameLocator('#p-frame');
  await page.click('#page-list button[data-page="flow"]');
  await page.waitForSelector(`${CANVAS} svg.flow .line`, { state: 'attached' });
  assert.equal(await page.$$eval(`${CANVAS} .frame`, (f) => f.length), 2);
  assert.equal(await page.$$eval(`${CANVAS} svg.flow .line`, (l) => l.length), 2);
  assert.deepEqual(await page.$$eval(`${CANVAS} .flow-label`, (l) => l.map((x) => x.textContent).sort()), ['Back home', 'Order details']);
  assert.equal(await page.$$eval(`${CANVAS} svg.flow .back`, (l) => l.length), 1, 'the link back is drawn apart');
  // A line under the pointer lights up with both its screens.
  await page.hover(`${CANVAS} .flow-label span`);
  await page.waitForFunction(
    () => document.querySelectorAll('.flow .on').length === 1 && document.querySelectorAll('.frame.lit').length === 2,
  );
  const size = await page.$eval('.flow-lit', (l) => l.getBoundingClientRect().height);
  assert.ok(size >= 12, `the text of a lit line can be read at every zoom (${size}px high)`);
  // Play from the start: the place that leads on is marked; a click on it is the next step.
  await page.click('.flow-play');
  await marked();
  assert.deepEqual(await path(), ['Home']);
  assert.equal(await page.locator('#play-back').isDisabled(), true);
  assert.equal(await shown.locator('[data-dfw-place]').textContent(), 'Order details');
  await shown.locator('a[data-dfw-id="home.link"]').click();
  await walked(2);
  await marked();
  // The list leads on too; Back and a step of the path go back.
  await page.click('#play-places summary');
  await page.click('#play-places [data-place]');
  await walked(3);
  await page.click('#play-back');
  await walked(2);
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'play-back', 'the focus stays in the bar');
  await marked();
  assert.equal(await page.$$eval('#play-places i', (l) => l.length), 1, 'the screen one went back from was seen');
  await page.click('#play-restart');
  await walked(1);
  await marked();
  assert.equal(await page.$$eval('#play-places i', (l) => l.length), 0, 'a new walk sees everything again');
  assert.equal(await page.evaluate(() => document.activeElement?.getAttribute('aria-current')), 'step');
  // By itself: about two seconds a screen, until Pause or until somebody uses the design or opens the list.
  const waits = () => page.waitForFunction(() => document.querySelector('#play-auto')?.getAttribute('aria-pressed') === 'false');
  await page.click('#play-auto');
  await shown.locator('h1').click();
  await waits();
  await page.click('#play-auto');
  await page.click('#play-places summary');
  await waits();
  await page.click('#play-places summary');
  await page.click('#play-auto');
  assert.equal(await page.getAttribute('#play-auto', 'aria-pressed'), 'true');
  await walked(2);
  await page.click('#play-auto');
  assert.equal(await page.getAttribute('#play-auto', 'aria-pressed'), 'false');
  // Esc: back on the map, the path lit and its steps numbered, until something is selected or Esc again.
  await page.keyboard.press('Escape');
  await page.waitForSelector('#present', { state: 'hidden' });
  assert.deepEqual(await page.$$eval(`${CANVAS} .frame-title`, (t) => t.map((x) => x.dataset.step)), ['1', '2']);
  assert.equal(await page.$$eval('.flow .on', (l) => l.length), 1);
  await page.keyboard.press('Escape');
  assert.equal(await page.$$eval('.frame.lit', (l) => l.length), 0);
  // A frame scrolled to what is selected in it shows its top again when something else is selected.
  const home = await (await page.$(`${CANVAS} iframe[name="home::a::desktop"]`))?.contentFrame();
  await home?.evaluate(() => {
    document.body.style.minHeight = '3000px';
    scrollTo(0, 600);
  });
  await page.click(`${CANVAS} .frame[data-key^="detail"] .frame-title`);
  await home?.waitForFunction(() => scrollY === 0);
  await page.keyboard.press('Escape');
}
