// @ts-check
// What an element is, for the Studio: the element a click picks, its label, the part of it that is
// seen, and the comment target info of the feedback contract (selector, role and name, text, styles).
// Also shared with live.js in a running app (window.__dfwTargetInfo).
import { TEXT } from '#studio/shared/text.js';

/** What a master or a screen names: an id or a component instance. */
const NAMED = '[data-dfw-id],[data-dfw-component]';
const CONTROL = 'button,a[href],summary,[role="button"],[role="link"],[role="tab"],[role="menuitem"],[role="option"],[role="switch"]';
/** All a control holds when it is one thing to a person: words and icons. */
const WORDS = 'span,b,i,em,strong,small,br,svg,svg *';
/** Elements that say nothing by their tag: they mean something by a name, words of their own or paint. */
const PLAIN = new Set(['DIV', 'SPAN', 'B', 'I', 'EM', 'STRONG', 'SMALL']);
/** Elements that are content without having any inside. */
const CONTENT = new Set([
  'IMG',
  'PICTURE',
  'VIDEO',
  'CANVAS',
  'IFRAME',
  'INPUT',
  'TEXTAREA',
  'SELECT',
  'BUTTON',
  'PROGRESS',
  'METER',
  'HR',
  'svg',
]);
/** The regions of a page. Without a name they belong to the page's ground (groundOf). */
const REGION = new Set(['HEADER', 'NAV', 'MAIN', 'ASIDE', 'FOOTER', 'SECTION', 'ARTICLE']);

/** Part of the overlay's own UI (never selected, never in layers). */
export const isUi = (/** @type {any} */ el) => el && el.closest && el.closest('[data-dfw-ui]');
/** `position` values that take an element out of the flow. */
const OUT_OF_FLOW = /absolute|fixed/;
const isNamed = (/** @type {Element} */ el) => el.matches(NAMED);
const isPage = (/** @type {Element} */ el) => el === document.body || el === document.documentElement;
const ownText = (/** @type {Element} */ el) => [...el.childNodes].some((n) => n.nodeType === 3 && /\S/.test(n.nodeValue || ''));
const isPainted = (/** @type {Element} */ el) => {
  const cs = getComputedStyle(el);
  const clear = /^(transparent|rgba\(.*, 0\))$/.test(cs.backgroundColor);
  return (
    !clear || cs.backgroundImage !== 'none' || cs.boxShadow !== 'none' || parseFloat(cs.borderTopWidth) + parseFloat(cs.borderLeftWidth) > 0
  );
};

/** The button or link `el` is only the words or the icon of, or null. */
function controlOf(/** @type {Element} */ el) {
  const control = el.parentElement?.closest(CONTROL);
  if (!control || control.querySelector(`:not(${WORDS})`)) return null;
  const named = el.closest(NAMED);
  return named && named !== control && control.contains(named) ? null : control;
}

/**
 * Does an element mean something to a person, so that a click, the Layers list and the path stop at
 * it? All do, at any depth, but a part of an svg, the words of a button or link, and a wrapper that
 * has no name, no words of its own and no paint.
 */
export function isLayer(/** @type {Element} */ el) {
  if (isNamed(el)) return true;
  if (/** @type {any} */ (el).ownerSVGElement || controlOf(el)) return false;
  return !PLAIN.has(el.tagName) || el.hasAttribute('role') || ownText(el) || isPainted(el);
}

/** The element itself when it means something, else the nearest one around it; null on the bare page. */
export function meaning(/** @type {any} */ el) {
  let n = el;
  while (n && !isPage(n) && !isLayer(n)) n = n.parentElement;
  return n && !isPage(n) ? /** @type {HTMLElement} */ (n) : null;
}

/** An empty layer, or decoration (aria-hidden) out of the flow: nobody means it when content lies under it. */
function isVeil(/** @type {Element} */ el, /** @type {Element[]} */ below) {
  const hidden = el.closest('[aria-hidden="true"]');
  const decoration = hidden && OUT_OF_FLOW.test(getComputedStyle(hidden).position) ? hidden : null;
  const empty = !el.childElementCount && !ownText(el) && !CONTENT.has(el.tagName) && !(/** @type {any} */ (el).ownerSVGElement);
  const veil = decoration || (empty && !isNamed(el) ? el : null);
  return !!veil && below.some((b) => !b.contains(veil) && !veil.contains(b));
}

/** As wide and as high as the page, and part of its flow (a dialog over the page is not its ground). */
const coversPage = (/** @type {Element} */ el) => {
  const r = el.getBoundingClientRect();
  const fills = r.width >= innerWidth - 1 && r.height >= Math.max(innerHeight, document.documentElement.scrollHeight) - 1;
  return fills && !OUT_OF_FLOW.test(getComputedStyle(el).position);
};

/** Is this element the whole page: its shell, or the body? */
export const isWhole = (/** @type {Element} */ el) => isPage(el) || coversPage(el);

/** Is this element the page's ground: the whole page, or a region of it that has neither name nor paint? */
function isGround(/** @type {Element} */ el) {
  if (isWhole(el)) return true;
  if (!REGION.has(el.tagName) || isNamed(el) || ownText(el) || isPainted(el)) return false;
  const around = meaning(el.parentElement);
  return !around || isGround(around);
}

/** The element a comment on the whole page is about: its shell, else the body. */
export const wholePage = () => /** @type {HTMLElement} */ ([...document.body.querySelectorAll(NAMED)].find(coversPage) || document.body);

/** @returns {[number, number, number, number]} */
export const rectOf = (/** @type {Element} */ el) => {
  const r = el.getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};

/**
 * The part of an element that is seen: clipped by the frame and by each ancestor that scrolls or
 * clips it. Null when all of it is scrolled or cut away.
 * @param {Element} el
 * @returns {[number, number, number, number] | null}
 */
export function seenOf(el) {
  const b = el.getBoundingClientRect();
  let [x0, y0, x1, y1] = [Math.max(0, b.left), Math.max(0, b.top), Math.min(innerWidth, b.right), Math.min(innerHeight, b.bottom)];
  let position = getComputedStyle(el).position;
  for (let a = el.parentElement; a && !isPage(a); a = a.parentElement) {
    const cs = getComputedStyle(a);
    if (cs.display === 'contents') continue;
    // An element out of the flow is held, and clipped, only by the boxes it is placed in.
    const holds = cs.transform !== 'none' || cs.filter !== 'none' || /paint|layout|strict|content/.test(cs.contain);
    if (!holds && OUT_OF_FLOW.test(position) && (/fixed/.test(position) || cs.position === 'static')) continue;
    position = cs.position;
    const r = a.getBoundingClientRect();
    if (cs.overflowX !== 'visible') [x0, x1] = [Math.max(x0, r.left + a.clientLeft), Math.min(x1, r.left + a.clientLeft + a.clientWidth)];
    if (cs.overflowY !== 'visible') [y0, y1] = [Math.max(y0, r.top + a.clientTop), Math.min(y1, r.top + a.clientTop + a.clientHeight)];
  }
  return x1 > x0 && y1 > y0 ? [x0, y0, x1 - x0, y1 - y0] : null;
}

/** Where a mark on an element goes: the part that is seen, else the nearest place in the frame. */
export const spotOf = (/** @type {Element} */ el) => {
  const [x, y] = rectOf(el);
  return seenOf(el) || [Math.min(Math.max(0, x), innerWidth), Math.min(Math.max(0, y), innerHeight), 0, 0];
};

/** The elements at a point, top first, without the overlay's own. */
export const stackAt = (/** @type {number} */ x, /** @type {number} */ y) =>
  document.elementsFromPoint(x, y).filter((n) => !isUi(n) && !isPage(n));

/**
 * The element a click or a hover means, of those under the pointer (top first): the innermost one a
 * person sees there, or with `exact` the DOM element itself. Null on the page's ground.
 * @param {Element[]} stack
 * @param {boolean} exact
 * @returns {HTMLElement | null}
 */
export function pick(stack, exact) {
  if (exact) return /** @type {HTMLElement | null} */ (stack[0] || null);
  const el = meaning(stack.find((n, i) => !isVeil(n, stack.slice(i + 1))));
  return el && !isGround(el) ? el : null;
}

/** What lies under the pointer, top first: each element a click could mean there. */
export const meanings = (/** @type {Element[]} */ stack) => [...new Set(stack.map(meaning).filter((el) => el !== null))];

const short = (/** @type {string} */ s, max = 24) => (s.length > max ? `${s.slice(0, max - 1).trimEnd()}…` : s);

/** Name of an element: its component or id, else what its class calls it in the component, else its words. */
export function labelOf(/** @type {any} */ el) {
  if (el.dataset.dfwComponent) return `${el.dataset.dfwComponent}${el.dataset.dfwVariant ? ` · ${el.dataset.dfwVariant}` : ''}`;
  if (el.dataset.dfwId) return el.dataset.dfwId;
  const part = /__([a-z][a-z0-9]*(?:-[a-z0-9]+)*)(?=\s|--|$)/i.exec(el.getAttribute('class') || '');
  if (part) return part[1].replace(/-/g, ' ');
  const tag = el.tagName.toLowerCase();
  const words = el.getAttribute('aria-label') || el.getAttribute('alt') || (el.childElementCount ? '' : el.textContent) || '';
  return /\S/.test(words) ? `${tag} “${short(words.replace(/\s+/g, ' ').trim())}”` : tag;
}

/** The label of a selected or hovered element; a whole page says so. */
export const nameOf = (/** @type {HTMLElement} */ el) => (isWhole(el) ? TEXT.wholePage(isPage(el) ? '' : labelOf(el)) : labelOf(el));

/** What the Studio draws for an element: its box, the part of it that is seen, and its name. */
export const boxOf = (/** @type {HTMLElement} */ el) => ({
  rect: rectOf(el),
  seen: seenOf(el),
  label: nameOf(el),
  comp: !!el.dataset.dfwComponent,
});

/** A selector for the element: its data-dfw-id, else a path from the nearest id. */
export function cssPath(/** @type {any} */ el) {
  if (el.dataset && el.dataset.dfwId) return `[data-dfw-id="${el.dataset.dfwId}"]`;
  if (el === document.body) return 'body';
  const parts = [];
  let n = el;
  while (n && n.nodeType === 1 && n !== document.body) {
    if (n.id) {
      parts.unshift(`#${CSS.escape(n.id)}`);
      break;
    }
    const anc = n.parentElement && n.parentElement.closest('[data-dfw-id]');
    let sel = n.tagName.toLowerCase();
    const sibs = n.parentElement ? [...n.parentElement.children].filter((c) => c.tagName === n.tagName) : [];
    if (sibs.length > 1) sel += `:nth-of-type(${sibs.indexOf(n) + 1})`;
    parts.unshift(sel);
    if (anc && n.parentElement === anc) {
      parts.unshift(`[data-dfw-id="${anc.dataset.dfwId}"]`);
      break;
    }
    n = n.parentElement;
  }
  return parts.join(' > ');
}

const IMPLICIT_ROLE = {
  BUTTON: 'button',
  A: 'link',
  INPUT: 'textbox',
  SELECT: 'combobox',
  TEXTAREA: 'textbox',
  NAV: 'navigation',
  HEADER: 'banner',
  FOOTER: 'contentinfo',
  MAIN: 'main',
  FORM: 'form',
  TABLE: 'table',
  IMG: 'img',
  H1: 'heading',
  H2: 'heading',
  H3: 'heading',
  H4: 'heading',
  DIALOG: 'dialog',
  UL: 'list',
  OL: 'list',
  LI: 'listitem',
  SECTION: 'region',
  ASIDE: 'complementary',
};

/** Role and accessible name, roughly as a screen reader would get them. */
function a11y(/** @type {any} */ el) {
  let role = el.getAttribute('role') || IMPLICIT_ROLE[el.tagName] || null;
  if (el.tagName === 'INPUT') {
    const t = (el.getAttribute('type') || 'text').toLowerCase();
    role = { checkbox: 'checkbox', radio: 'radio', search: 'searchbox', button: 'button', submit: 'button', range: 'slider' }[t] || role;
  }
  let name = el.getAttribute('aria-label') || el.getAttribute('alt') || el.getAttribute('title') || '';
  if (!name && el.getAttribute('aria-labelledby'))
    name = el
      .getAttribute('aria-labelledby')
      .split(/\s+/)
      .map((/** @type {string} */ id) => document.getElementById(id)?.textContent || '')
      .join(' ');
  if (!name && el.id) name = document.querySelector(`label[for="${CSS.escape(el.id)}"]`)?.textContent || '';
  if (!name && el.getAttribute('placeholder')) name = el.getAttribute('placeholder');
  if (!name) name = el.textContent || '';
  return { role, name: name.replace(/\s+/g, ' ').trim().slice(0, 120) };
}

/** Comment target info (feedback contract). */
export function info(/** @type {any} */ el) {
  const r = el.getBoundingClientRect();
  const cs = getComputedStyle(el);
  const instance = el.closest('[data-dfw-component]');
  return {
    dfwId: el.dataset?.dfwId || el.closest('[data-dfw-id]')?.dataset.dfwId || null,
    exact: !el.dataset?.dfwId,
    whole: isWhole(el),
    selector: cssPath(el),
    tag: el.tagName.toLowerCase(),
    component: instance?.dataset.dfwComponent || null,
    variant: instance?.dataset.dfwVariant || null,
    bbox: [Math.round(r.left + scrollX), Math.round(r.top + scrollY), Math.round(r.width), Math.round(r.height)],
    viewportBbox: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
    a11y: a11y(el),
    text: (el.innerText || el.value || '').replace(/\s+/g, ' ').trim().slice(0, 160),
    styles: {
      color: cs.color,
      background: cs.backgroundColor,
      font: `${cs.fontWeight} ${cs.fontSize}/${cs.lineHeight} ${cs.fontFamily.split(',')[0]}`,
      padding: cs.padding,
      radius: cs.borderRadius,
    },
    scroll: [Math.round(scrollX), Math.round(scrollY)],
  };
}
