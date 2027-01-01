// @ts-check
// Sound, film and moving pictures in a frame. The canvas shows them still (films and sounds by
// studio/quiet/, drawings at their end and other pictures at their first frame by this file), so a
// small mark says what each is; the presenter has no marks, and a click or a key in it is what lets
// the page make a sound.
import { st } from './state.js';
import { seenOf } from './target.js';
import { STILL } from './morph.js';
import { MODE, PRESENTER } from '#studio/shared/enums.js';
import { endSvg, isOwnSvg, stillCopy } from '#studio/shared/still.js';
import { PATH } from '#studio/shared/paths.js';
import { TEXT } from '#studio/shared/text.js';

const capture = { capture: true };
/** A sound a script makes, which has no element. */
const SCRIPTED = /\bnew\s+(?:Audio|(?:webkit)?AudioContext)\b|\bspeechSynthesis\b/;
/** Files that can hold a picture that moves. */
const CAN_MOVE = /\.(gif|a?png|webp|avif|svg)$/i;
/** The mark's distance from the corner it stands in, in screen pixels. */
const GAP = 6;

/** @type {HTMLElement | null} */
let layer = null;
/** @type {{ el: Element | null, text: string, mark: HTMLElement, sign: boolean, width: number, height: number }[]} */
let marks = [];
/** @type {Promise<Set<string>> | null} the addresses of the moving pictures, asked for once */
let moving = null;

const pathOf = (/** @type {string} */ src) => {
  try {
    const url = new URL(src, location.href);
    return url.origin === location.origin ? decodeURIComponent(url.pathname) : '';
  } catch {
    return '';
  }
};

async function movingPictures() {
  try {
    const res = await fetch(PATH.MOVING, { cache: 'no-store' });
    return new Set(/** @type {string[]} */ (res.ok ? await res.json() : []));
  } catch {
    return new Set();
  }
}

/** What can play or move, for the changes a script makes. */
const MEDIA = 'img, svg, audio, video';

/**
 * Every element `name` of the page, those in its open shadow roots with them.
 * @template {keyof HTMLElementTagNameMap | keyof SVGElementTagNameMap} K
 * @param {K} name
 * @returns {(HTMLElementTagNameMap & SVGElementTagNameMap)[K][]}
 */
function everything(name) {
  /** @type {(Document | ShadowRoot)[]} */
  const roots = [document];
  for (const root of roots) for (const el of root.querySelectorAll('*')) if (el.shadowRoot) roots.push(el.shadowRoot);
  return roots.flatMap((root) => /** @type {any[]} */ ([...root.querySelectorAll(name)]));
}

/** What moves or sounds here: the element (none for a sound without a place on the page), and its word. */
async function found() {
  /** @type {{ el: Element | null, text: string }[]} */
  const out = [];
  const seen = (/** @type {Element} */ el) => el.getClientRects().length > 0;
  let hidden = [...document.scripts].some((s) => !s.src && SCRIPTED.test(s.textContent || ''));
  for (const el of [...everything('video'), ...everything('audio')]) {
    if (el.nodeName === 'VIDEO' && seen(el)) out.push({ el, text: TEXT.media.film });
    else if (seen(el)) out.push({ el, text: TEXT.media.sound });
    else hidden = true;
  }
  if (hidden) out.push({ el: null, text: TEXT.media.sound });
  const pictures = everything('img').filter((i) => seen(i) && CAN_MOVE.test(pathOf(i.currentSrc || i.src)));
  if (!pictures.length) return out;
  const names = await (moving ||= movingPictures());
  for (const el of pictures) if (names.has(pathOf(el.currentSrc || el.src))) out.push({ el, text: TEXT.media.moving });
  return out;
}

/**
 * What stands for a moving picture, by its address: the number that names its rule, and the address
 * of the copy ('' when there is none: then the file is seen).
 * @type {Map<string, { n: number, copy: Promise<string>, url: string }>}
 */
const stills = new Map();
const sheet = new CSSStyleSheet();
let count = 0;

/** The first frame of `img`, in the size of the picture. */
async function firstFrame(/** @type {HTMLImageElement} */ img) {
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = [img.naturalWidth, img.naturalHeight];
  canvas.getContext('2d')?.drawImage(img, 0, 0);
  /** @type {Blob | null} */
  const blob = await new Promise((done) => canvas.toBlob(done));
  if (!blob) return '';
  const url = URL.createObjectURL(blob);
  const ready = new Image();
  ready.src = url;
  await ready.decode(); // else the picture is empty for a moment
  return url;
}

function rules() {
  const all = [...stills.values()].filter((still) => still.url);
  sheet.replaceSync(all.map(({ n, url }) => `img[${STILL}="${n}"]{content:url("${url}")!important}`).join('\n'));
}

/** Let go of the copies no picture of the page shows any more. */
function tidy() {
  const used = new Set(everything('img').map((img) => img.getAttribute(STILL)));
  for (const [src, still] of stills) {
    if (!still.url || used.has(String(still.n))) continue;
    URL.revokeObjectURL(still.url);
    stills.delete(src);
  }
  rules();
}

/** Show a drawing of `pictures` at its end, every other one at its first frame. */
async function hold(/** @type {HTMLImageElement[]} */ pictures) {
  for (const img of pictures) {
    const src = img.currentSrc || img.src;
    if (!img.complete || !img.naturalWidth) {
      img.addEventListener('load', markMedia, { once: true });
      continue;
    }
    const make = () => (isOwnSvg(src) ? stillCopy(src) : firstFrame(img));
    const still = stills.get(src) || { n: ++count, copy: make().then((url) => url || '', () => ''), url: '' }; // prettier-ignore
    stills.set(src, still);
    still.url = await still.copy;
    if (!still.url || (img.currentSrc || img.src) !== src) continue;
    img.setAttribute(STILL, String(still.n));
    const root = /** @type {Document | ShadowRoot} */ (img.getRootNode());
    if (!root.adoptedStyleSheets.includes(sheet)) root.adoptedStyleSheets.push(sheet);
    rules();
  }
  tidy();
}

/** What a click can take for `el`: the element itself, or the one of the page whose shadow root it is in. */
function holderOf(/** @type {Element} */ el) {
  let at = el;
  for (let root = at.getRootNode(); root instanceof ShadowRoot; root = at.getRootNode()) at = root.host;
  return /** @type {HTMLElement} */ (at);
}

/** The signs for what is too small for a word, as paths in a box of 16. */
const SIGNS = {
  [TEXT.media.sound]: 'M3 6v4h2.5L9 13V3L5.5 6zM11 5.5a3.5 3.5 0 0 1 0 5z',
  [TEXT.media.film]: 'M4.5 2.5v11L13 8z',
  [TEXT.media.moving]: 'M2 4h9v8H2zM12 5.5h1V12h-1zM14 7h1v4h-1z',
};
/** What is smaller than this in the design gets a sign and no word. */
const ROOM = { width: 160, height: 90 };
const SIGN = 14;

/** Where the marks stand: in the upper left corner of what each is about, beside another that is there. None for what is scrolled or cut away. */
export function placeMarks() {
  /** @type {DOMRect[]} */
  const taken = [];
  st.marks = [];
  for (const m of marks) {
    const away = !!m.el && !seenOf(m.el);
    m.mark.style.visibility = away ? 'hidden' : '';
    if (away) continue;
    const r = m.el ? m.el.getBoundingClientRect() : null;
    // As large on the screen at every zoom, down to a limit; a sign leaves the picture to be seen.
    let scale = Math.min(1 / st.zoom, 2.5);
    if (m.sign && r) scale = Math.min(scale, Math.max(0.7, Math.min(r.width, r.height) / 3 / SIGN));
    const gap = m.sign ? 2 : GAP;
    const box = new DOMRect((r?.left ?? 0) + gap, (r?.top ?? 0) + gap, m.width * scale, m.height * scale);
    const meets = (/** @type {DOMRect} */ o) => box.left < o.right && o.left < box.right && box.top < o.bottom && o.top < box.bottom;
    for (let other = taken.find(meets); other; other = taken.find(meets)) box.x = other.right + 2;
    taken.push(box);
    if (m.el) st.marks.push({ el: holderOf(m.el), word: m.text, box });
    m.mark.style.transform = `translate(${box.x}px, ${box.y}px) scale(${scale})`;
  }
}

async function mark() {
  for (const svg of everything('svg')) endSvg(svg);
  const list = await found();
  layer?.remove();
  layer = null;
  marks = [];
  st.marks = [];
  hold(/** @type {HTMLImageElement[]} */ (list.filter((m) => m.text === TEXT.media.moving).flatMap((m) => m.el || [])));
  if (!list.length) return;
  layer = document.createElement('div');
  layer.setAttribute('data-dfw-ui', '');
  layer.style.cssText = 'position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:2147483645;';
  for (const { el, text } of list) {
    const r = el?.getBoundingClientRect();
    const sign = Boolean(!r || r.width < ROOM.width || r.height < ROOM.height);
    const m = document.createElement('div');
    m.setAttribute('data-dfw-ui', '');
    m.dataset.dfwMedia = text;
    m.title = text;
    m.style.cssText =
      'position:fixed;left:0;top:0;transform-origin:0 0;border-radius:4px;background:rgba(20,20,20,.82);color:#fff;' +
      'font:600 11px/16px system-ui,sans-serif;letter-spacing:0;text-transform:none;white-space:nowrap;' +
      (sign ? `width:${SIGN}px;height:${SIGN}px;` : 'padding:1px 6px;');
    if (sign)
      m.innerHTML = `<svg viewBox="0 0 16 16" width="${SIGN}" height="${SIGN}" style="display:block"><path fill="currentColor" d="${SIGNS[text]}"/></svg>`;
    else m.textContent = text;
    layer.append(m);
    marks.push({ el, text, mark: m, sign, width: 0, height: 0 });
  }
  document.documentElement.append(layer);
  for (const m of marks) [m.width, m.height] = [m.mark.offsetWidth, m.mark.offsetHeight];
  placeMarks();
}

/** @type {ReturnType<typeof setTimeout> | undefined} */
let soon;
/** The page, its size or the zoom changed: the marks are made again once it is quiet. */
export function markMedia() {
  if (window.name === PRESENTER) return;
  clearTimeout(soon);
  soon = setTimeout(mark, 120);
}

/** A script of the page shows another picture, or brings one: the copy of the one before goes at once. */
function onChange(/** @type {MutationRecord[]} */ changes) {
  const ours = (/** @type {Node} */ n) => n.nodeType !== 1 || /** @type {Element} */ (n).hasAttribute('data-dfw-ui');
  const plays = (/** @type {Node} */ n) => !ours(n) && /** @type {Element} */ (n).matches(`${MEDIA}, :has(${MEDIA})`);
  let again = false;
  for (const { type, target, addedNodes } of changes) {
    if (type === 'childList') again ||= [...addedNodes].some(plays);
    else if (target.nodeName === 'IMG' || target.nodeName === 'SOURCE') {
      const holder = /** @type {Element} */ (target);
      (target.nodeName === 'IMG' ? holder : holder.parentElement?.querySelector('img'))?.removeAttribute(STILL);
      again = true;
    }
  }
  if (again) markMedia();
}

/** The person uses the presented page (before the page's own handlers run). */
function onAct(/** @type {Event} */ e) {
  if (e.isTrusted && st.mode === MODE.PRESENT) window.__dfwQuiet?.acted();
}

export function listenMedia() {
  for (const type of ['pointerdown', 'keydown']) document.addEventListener(type, onAct, capture);
  addEventListener('scroll', () => marks.length && placeMarks(), true);
  for (const type of ['load', 'resize']) addEventListener(type, markMedia);
  if (window.name === PRESENTER) return;
  new MutationObserver(onChange).observe(document, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ['src', 'srcset'],
  });
}
