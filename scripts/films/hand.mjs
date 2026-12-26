// The hand in a recording of the Studio: a pointer that travels, clicks, types and zooms. The films
// and the demo GIF (scripts/demo-gif.mjs) share it. Playwright's own mouse is invisible.
/* global document */
import { setTimeout as delay } from 'node:timers/promises';

const MAC = process.platform === 'darwin';
export const KEY = { fit: 'Shift+1', toSelection: 'Shift+2', select: 'v', comment: 'c', present: 'p', commit: 'Enter' };
export const SELECT_ALL = MAC ? 'Meta+a' : 'Control+a';
export const SAVE_KEY = MAC ? 'Meta+Enter' : 'Control+Enter';
const ZOOM_KEY = MAC ? 'Meta' : 'Control';
const MOVE_MS = 450;
const MOVE_STEPS = 15;
const ZOOM_STEPS = 24;
const TYPE_MS = 70;
const POINTER = { id: 'demo-pointer', color: '#e5484d', size: 30 };

/** Studio selectors (core/studio/app.html and app/*.js). */
export const SEL = {
  /** @param {string} key */
  frame: (key) => `.page-canvas:not([hidden]) iframe[name="${key}"]`,
  /** @param {string} key */
  frameBox: (key) => `.page-canvas:not([hidden]) .frame[data-key="${key}"]`,
  /** @param {string} key */
  frameTitle: (key) => `.page-canvas:not([hidden]) .frame[data-key="${key}"] .frame-title`,
  /** @param {string} id */
  byId: (id) => `[data-dfw-id="${id}"]`,
  /** @param {string} id */
  page: (id) => `#page-list button[data-page="${id}"]`,
  editing: '[contenteditable]',
  viewport: '#viewport',
  inspector: '#inspector .isec',
  composer: '#composer:not([hidden])',
  composerText: '#composer-text',
  send: '#send-drafts',
  toast: '#toast:not([hidden])',
  systemFrame: '.page-canvas:not([hidden]) .frame',
};

export class Hand {
  /** @param {any} page a Playwright page of the Studio */
  constructor(page) {
    this.page = page;
  }

  /** Draw the pointer into the page. */
  async show() {
    await this.page.evaluate(
      ([p, ms]) => {
        const pointer = document.createElement('div');
        pointer.id = p.id;
        pointer.innerHTML = `<svg width="${p.size}" height="${p.size}" viewBox="0 0 24 24"><path d="M3 2l17 9-7.4 2L9 20z" fill="${p.color}" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/></svg>`;
        const transition = `translate ${ms}ms cubic-bezier(.3,.1,.2,1), scale 120ms ease`;
        const place =
          'position:fixed;left:-4px;top:-3px;pointer-events:none;z-index:2147483647;transform-origin:4px 3px;translate:50vw 60vh;';
        pointer.style.cssText = `${place}transition:${transition}`;
        document.body.append(pointer);
      },
      [POINTER, MOVE_MS],
    );
  }

  async moveTo(x, y) {
    await this.page.evaluate(([id, x, y]) => (document.getElementById(id).style.translate = `${x}px ${y}px`), [POINTER.id, x, y]);
    await this.page.mouse.move(x, y, { steps: MOVE_STEPS });
    await delay(MOVE_MS);
  }

  /** The box of a locator on the page. */
  async box(locator) {
    const box = await locator.boundingBox();
    if (!box) throw new Error(`not on the screen: ${locator}`);
    return box;
  }

  /** Point at a place of a locator (`x` and `y`: its share of the width and height). */
  async pointAt(locator, x = 0.5, y = 0.5) {
    const box = await this.box(locator);
    const at = [box.x + box.width * x, box.y + box.height * y];
    await this.moveTo(at[0], at[1]);
    return at;
  }

  async click(locator, { count = 1, x = 0.5, y = 0.5 } = {}) {
    const press = (scale) => this.page.evaluate(([id, s]) => (document.getElementById(id).style.scale = s), [POINTER.id, scale]);
    const at = await this.pointAt(locator, x, y);
    await press('0.75');
    await this.page.mouse.click(at[0], at[1], { clickCount: count });
    await delay(150);
    await press('1');
  }

  type(text) {
    return this.page.keyboard.type(text, { delay: TYPE_MS });
  }

  press(key) {
    return this.page.keyboard.press(key);
  }

  /** Scroll by a distance, in small steps over `ms`. */
  async pan(dx, dy, ms = 700) {
    for (let i = 0; i < ZOOM_STEPS; i++) {
      await this.page.mouse.wheel(dx / ZOOM_STEPS, dy / ZOOM_STEPS);
      await delay(ms / ZOOM_STEPS);
    }
  }

  /** Zoom at the pointer; a negative distance zooms in. */
  async zoom(distance, ms = 900) {
    await this.page.keyboard.down(ZOOM_KEY);
    await this.pan(0, distance, ms);
    await this.page.keyboard.up(ZOOM_KEY);
  }
}
