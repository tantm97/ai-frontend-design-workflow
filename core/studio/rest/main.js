// @ts-check
// Brings a page to rest before dfw measures or pictures it (native/src/browser/settle.rs): sound and
// film at their start, a film with its poster, drawings at the end of their movement. Other moving
// pictures stand still by a switch of the browser (launch.rs).
// Bundled into core/studio/rest.js (one script, whose value is `dfwRest`) by scripts/build-overlay.mjs.
import { endSvg, isOwnSvg, stillCopy } from '#studio/shared/still.js';

/** The longest a file may take, in ms. */
const PATIENCE = 2000;
const MARK = 'data-dfw-rest';
/** The parts of an element that can have a background of their own. */
const PARTS = ['', '::before', '::after'];
const ADDRESS = /url\("((?:[^"\\]|\\.)*)"\)/g;

const once = (/** @type {Element} */ el, /** @type {string} */ type) =>
  new Promise((done) => {
    el.addEventListener(type, done, { once: true });
    el.addEventListener('error', done, { once: true });
    setTimeout(done, PATIENCE);
  });

/** The next frame; a page that is not drawn has none. */
const frame = () =>
  new Promise((done) => {
    requestAnimationFrame(done);
    setTimeout(done, 100);
  });

async function shown(/** @type {string} */ src) {
  const picture = new Image();
  picture.src = src;
  await Promise.race([picture.decode().catch(() => {}), new Promise((done) => setTimeout(done, PATIENCE))]);
}

async function atStart(/** @type {HTMLMediaElement} */ el) {
  el.autoplay = false;
  el.pause();
  const named = el.currentSrc || el.getAttribute('src') || el.querySelector('source');
  if (!named || el.error || el.networkState === HTMLMediaElement.NETWORK_NO_SOURCE) return;
  const film = el instanceof HTMLVideoElement ? el : null;
  // What a script made can be gone once it is loaded, and a stream has no second beginning.
  const again = !el.srcObject && !/^blob:/i.test(el.currentSrc);
  // Loaded anew, a film shows its poster again, and its first frame has the same colours each time
  // (after a seek they can differ by one step).
  if (film && again && (el.played.length || el.currentTime > 0)) {
    if (!film.poster && el.preload === 'none') el.preload = 'auto';
    el.load();
  } else if (el.currentTime > 0) el.currentTime = 0;
  if (film?.poster) await shown(film.poster);
  if (el.preload === 'none') return;
  // Before its length and its size are known, a film is laid out in another way and its controls
  // show that they wait; one without a poster has its first frame a little later.
  if (film && !film.poster && el.readyState < 2) await once(el, 'loadeddata');
  else if (el.readyState < 1) await once(el, 'loadedmetadata');
}

/** Takes back what the last call put in the place of the page's own pictures: the page can go on since. */
let undo = () => {};

/** Show each drawing among the pictures of `all` at its end. */
async function drawings(/** @type {Element[]} */ all) {
  /** @type {Map<string, Promise<string | null>>} */
  const copies = new Map();
  const copyOf = (/** @type {string} */ src) => {
    if (!isOwnSvg(src)) return Promise.resolve(null);
    const copy = copies.get(src) || stillCopy(src);
    copies.set(src, copy);
    return copy;
  };
  /** @type {{ el: Element, rules: Promise<string>[] }[]} */
  const found = [];
  for (const el of all) {
    /** @type {Promise<string>[]} */
    const rules = [];
    if (el instanceof HTMLImageElement) {
      const src = el.currentSrc || el.src;
      if (isOwnSvg(src)) rules.push(copyOf(src).then((url) => (url ? `{content:url("${url}")!important}` : '')));
    }
    for (const part of PARTS) {
      const own = getComputedStyle(el, part || null).backgroundImage;
      const names = [...own.matchAll(ADDRESS)].map((m) => m[1]).filter(isOwnSvg);
      if (!names.length) continue;
      const rule = Promise.all(names.map(copyOf)).then((urls) => {
        if (!urls.some(Boolean)) return '';
        const value = names.reduce((text, name, i) => (urls[i] ? text.replace(name, String(urls[i])) : text), own);
        return `${part}{background-image:${value}!important}`;
      });
      rules.push(rule);
    }
    if (rules.length) found.push({ el, rules });
  }
  const sheet = new CSSStyleSheet();
  /** @type {Set<Document | ShadowRoot>} */
  const roots = new Set();
  let n = 0;
  for (const { el, rules } of found) {
    const ready = (await Promise.all(rules)).filter(Boolean);
    if (!ready.length) continue;
    el.setAttribute(MARK, String(++n));
    for (const rule of ready) sheet.insertRule(`[${MARK}="${n}"]${rule}`);
    roots.add(/** @type {Document | ShadowRoot} */ (el.getRootNode()));
  }
  for (const root of roots) root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
  undo = () => {
    for (const root of roots) root.adoptedStyleSheets = root.adoptedStyleSheets.filter((s) => s !== sheet);
    for (const { el } of found) el.removeAttribute(MARK);
    for (const copy of copies.values()) copy.then((url) => url && URL.revokeObjectURL(url));
  };
  return n > 0;
}

/** Every element of `root`, those in open shadow roots with them. */
function* elements(/** @type {Document | ShadowRoot} */ root) {
  /** @type {(Document | ShadowRoot)[]} */
  const roots = [root];
  for (const r of roots) {
    for (const el of r.querySelectorAll('*')) {
      if (el.shadowRoot) roots.push(el.shadowRoot);
      yield el;
    }
  }
}

async function rest() {
  undo();
  const all = [...elements(document)];
  for (const el of all) if (el.localName === 'svg') endSvg(el);
  const media = all.filter((el) => el instanceof HTMLMediaElement);
  const [changed] = await Promise.all([drawings(all), ...media.map(atStart)]);
  if (!changed && !media.length) return;
  // The browser's own controls follow in the next frames, and finish a turn of their loading
  // ring or a fade first, which no script can end: made anew, they have none.
  const controlled = media.filter((el) => el.controls);
  for (const el of controlled) el.controls = false;
  for (let i = 0; i < 2; i++) await frame();
  for (const el of controlled) el.controls = true;
  for (let i = 0; i < 2; i++) await frame();
}

// Asked again in the same page, the first one answers: it knows what it changed.
const page = /** @type {{ __dfwRest?: () => Promise<void> }} */ (/** @type {unknown} */ (window));
export const atRest = () => (page.__dfwRest ||= rest)();
