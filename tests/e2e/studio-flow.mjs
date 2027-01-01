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
  await page.click('#play-path [data-step="0"]');
  await walked(1);
  // By itself: about two seconds a screen, until Pause.
  await marked();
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
}
