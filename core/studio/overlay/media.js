// @ts-check
// Sound, film and moving pictures in a frame. The canvas shows them still (films and sounds by
// studio/quiet/, pictures at their first frame by this file), so a
// small mark says what each is; the presenter has no marks, and a click or a key in it is what lets
// the page make a sound.
import { st } from './state.js';
import { MODE, PRESENTER } from '#studio/shared/enums.js';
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
/** @type {{ el: Element | null, mark: HTMLElement }[]} */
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

/** What moves or sounds here: the element (none for a sound without a place on the page), and its word. */
async function found() {
  /** @type {{ el: Element | null, text: string }[]} */
  const out = [];
  const seen = (/** @type {Element} */ el) => el.getClientRects().length > 0;
  let hidden = [...document.scripts].some((s) => !s.src && SCRIPTED.test(s.textContent || ''));
  for (const el of document.querySelectorAll('audio, video')) {
    if (el.nodeName === 'VIDEO' && seen(el)) out.push({ el, text: TEXT.media.film });
    else if (seen(el)) out.push({ el, text: TEXT.media.sound });
    else hidden = true;
  }
  if (hidden) out.push({ el: null, text: TEXT.media.sound });
  const pictures = [...document.images].filter((i) => seen(i) && CAN_MOVE.test(pathOf(i.currentSrc || i.src)));
  if (!pictures.length) return out;
  const names = await (moving ||= movingPictures());
  for (const el of pictures) if (names.has(pathOf(el.currentSrc || el.src))) out.push({ el, text: TEXT.media.moving });
  return out;
}

/** @type {Map<string, string>} the first frame of a moving picture, by its address */
const firstFrames = new Map();
/** Shows the first frames: an attribute the page cannot know names the rule of each picture. */
const sheet = new CSSStyleSheet();
const STILL = 'data-dfw-still';

/** The first frame of `img` as a picture of the same size; a drawing is kept sharp when zoomed in. */
function firstFrame(/** @type {HTMLImageElement} */ img) {
  const r = img.getBoundingClientRect();
  const sharp = img.naturalWidth > 1000 ? 1 : 2;
  const size = document.createElement('canvas');
  size.width = (img.naturalWidth || r.width) * sharp;
  size.height = (img.naturalHeight || r.height) * sharp;
  size.getContext('2d')?.drawImage(img, 0, 0, size.width, size.height);
  return `image-set(url("${size.toDataURL()}") ${sharp}x)`;
}

/** Hold the moving `pictures` and the drawings of the page at their start. */
function hold(/** @type {Element[]} */ pictures) {
  for (const svg of document.querySelectorAll('svg')) {
    if (!svg.ownerSVGElement && svg.querySelector('animate, animateTransform, animateMotion, set')) svg.pauseAnimations();
  }
  for (const img of /** @type {HTMLImageElement[]} */ (pictures)) {
    const src = img.currentSrc || img.src;
    if (!img.complete) {
      img.addEventListener('load', markMedia, { once: true });
      continue;
    }
    try {
      if (!firstFrames.has(src)) firstFrames.set(src, firstFrame(img));
    } catch {
      continue; // a picture that does not load, or has no size yet, has no first frame
    }
    img.setAttribute(STILL, String([...firstFrames.keys()].indexOf(src)));
  }
  sheet.replaceSync([...firstFrames.values()].map((url, i) => `img[${STILL}="${i}"]{content:${url}!important}`).join('\n'));
  if (firstFrames.size && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets.push(sheet);
}

/** Put each mark in the upper left corner of what it is about, as large on the screen at every zoom down to a limit. */
export function placeMarks() {
  const scale = Math.min(1 / st.zoom, 2.5);
  for (const { el, mark } of marks) {
    const r = el ? el.getBoundingClientRect() : null;
    const at = r ? [r.left + GAP, r.top + GAP] : [GAP, GAP];
    // Over a small picture the word is cut, so the marks of a row stay apart.
    mark.style.maxWidth = r ? `${Math.max(14, (r.width - GAP) / scale)}px` : '';
    mark.style.transform = `translate(${at[0]}px, ${at[1]}px) scale(${scale})`;
  }
}

async function mark() {
  const list = await found();
  hold(list.filter((m) => m.text === TEXT.media.moving).flatMap((m) => m.el || []));
  layer?.remove();
  layer = null;
  marks = [];
  if (!list.length) return;
  layer = document.createElement('div');
  layer.setAttribute('data-dfw-ui', '');
  layer.style.cssText = 'position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:2147483645;';
  for (const { el, text } of list) {
    const m = document.createElement('div');
    m.setAttribute('data-dfw-ui', '');
    m.dataset.dfwMedia = text;
    m.style.cssText =
      'position:fixed;left:0;top:0;transform-origin:0 0;padding:1px 6px;border-radius:4px;background:rgba(20,20,20,.82);' +
      'color:#fff;font:600 11px/16px system-ui,sans-serif;letter-spacing:0;text-transform:none;white-space:nowrap;' +
      'box-sizing:border-box;overflow:hidden;text-overflow:ellipsis;';
    m.textContent = text;
    layer.append(m);
    marks.push({ el, mark: m });
  }
  document.documentElement.append(layer);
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

/** The person uses the presented page (before the page's own handlers run). */
function onAct(/** @type {Event} */ e) {
  if (e.isTrusted && st.mode === MODE.PRESENT) window.__dfwQuiet?.acted();
}

export function listenMedia() {
  for (const type of ['pointerdown', 'keydown']) document.addEventListener(type, onAct, capture);
  addEventListener('scroll', () => marks.length && placeMarks(), true);
  for (const type of ['load', 'resize']) addEventListener(type, markMedia);
}
