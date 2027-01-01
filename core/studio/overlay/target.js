// @ts-check
// What an element is, for the Studio: the element a click picks, its label, the part of it that is
// seen, and the comment target info of the feedback contract (selector, role and name, text, styles).
// Also shared with live.js in a running app (window.__dfwTargetInfo).
import { st } from './state.js';
import { TEXT } from '#studio/shared/text.js';

/** What a master or a screen names: an id or a component instance. */
const NAMED = '[data-dfw-id],[data-dfw-component]';
const CONTROL = 'button,a[href],summary,[role="button"],[role="link"],[role="tab"],[role="menuitem"],[role="option"],[role="switch"]';
const FIELD = 'input,select,textarea';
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
/**
 * Part of the page that is a tool of its own (the contents and the search of the Design System page):
 * it works in every tool of the Studio and is not selected.
 */
export const isTool = (/** @type {any} */ el) => !!(el && el.closest && el.closest('[data-dfw-tool]'));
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

/** Painted so that nothing shows through, from `el` up to `top`. */
function isOpaque(/** @type {Element} */ el, /** @type {Element} */ top) {
  let filled = false;
  for (let n = /** @type {Element | null} */ (el); n; n = n === top ? null : n.parentElement) {
    const cs = getComputedStyle(n);
    if (cs.opacity !== '1' || cs.mixBlendMode !== 'normal') return false;
    filled ||= !/^(transparent|rgba)|\//.test(cs.backgroundColor);
  }
  return filled;
}

/** Larger than the one pixel that a text for screen readers only is given. */
const isLarge = (/** @type {DOMRect} */ r) => r.width > 1 && r.height > 1;

/** Does an element show nothing of its own: no paint, no picture, and no words but for screen readers? */
function showsNothing(/** @type {Element} */ el) {
  if (isPainted(el) || (CONTENT.has(el.tagName) && el.tagName !== 'BUTTON')) return false;
  const shown = (/** @type {Element} */ n) => {
    const cs = getComputedStyle(n);
    return cs.visibility === 'visible' && cs.opacity !== '0' && cs.clipPath === 'none' && isLarge(n.getBoundingClientRect());
  };
  /** @param {Element} n @returns {boolean} */
  const holds = (n) => [...n.children].some((c) => shown(c) && (CONTENT.has(c.tagName) || isPainted(c) || ownText(c) || holds(c)));
  if (holds(el)) return false;
  const box = el.getBoundingClientRect();
  return [...el.childNodes].every((n) => {
    if (n.nodeType !== 3 || !/\S/.test(n.nodeValue || '')) return true;
    const range = document.createRange();
    range.selectNode(n);
    const r = range.getBoundingClientRect();
    return !isLarge(r) || r.right <= box.left || r.left >= box.right || r.bottom <= box.top || r.top >= box.bottom;
  });
}

/** A link or button laid over the whole of its parent so that all of that can be pressed, with nothing to see. */
function isStretched(/** @type {Element} */ el) {
  if (!el.matches(CONTROL) || !el.parentElement || !OUT_OF_FLOW.test(getComputedStyle(el).position)) return false;
  const [a, b] = [el, el.parentElement].map((n) => n.getBoundingClientRect());
  return a.width >= b.width * 0.9 && a.height >= b.height * 0.9 && showsNothing(el);
}

/**
 * Does a person not mean this element, but what lies under it: an empty layer, decoration
 * (aria-hidden) out of the flow, a link over a whole card, or a bare wrapper over a picture?
 */
function isVeil(/** @type {Element} */ el, /** @type {Element[]} */ below) {
  if (isStretched(el)) return below.some((b) => !!meant(b));
  if (PLAIN.has(el.tagName) && !isLayer(el) && !controlOf(el))
    return below.some((b) => !b.contains(el) && (CONTENT.has(b.tagName) || ownText(b) || isPainted(b)));
  const hidden = el.closest('[aria-hidden="true"]');
  const decoration = hidden && OUT_OF_FLOW.test(getComputedStyle(hidden).position) ? hidden : null;
  const empty = !el.childElementCount && !ownText(el) && !CONTENT.has(el.tagName) && !(/** @type {any} */ (el).ownerSVGElement);
  const veil = decoration || (empty && !isNamed(el) ? el : null);
  return !!veil && !isOpaque(el, veil) && below.some((b) => !b.contains(veil) && !veil.contains(b));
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

/** The elements at a point, top first, without the overlay's own and the tools of the page. */
export const stackAt = (/** @type {number} */ x, /** @type {number} */ y) =>
  document.elementsFromPoint(x, y).filter((n) => !isUi(n) && !isTool(n) && !isPage(n));

/** What an element stands for, or null on the page's ground. */
const meant = (/** @type {Element} */ el) => {
  const layer = meaning(el);
  return layer && !isGround(layer) ? layer : null;
};

/** The topmost of these elements (top first) that is no veil over the others. */
export const seenFirst = (/** @type {Element[]} */ stack) => stack.find((n, i) => !isVeil(n, stack.slice(i + 1)));

/**
 * The control at a point that takes no pointer (`pointer-events: none`, as on a disabled button), so
 * that the browser does not name it there: the last one inside `root`, or null.
 */
function mutedControl(/** @type {Element} */ root, /** @type {number} */ x, /** @type {number} */ y) {
  const holds = (/** @type {Element} */ c) => {
    if (isTool(c)) return false;
    const r = c.getBoundingClientRect();
    if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) return false;
    const cs = getComputedStyle(c);
    if (cs.pointerEvents !== 'none' || cs.visibility !== 'visible' || cs.opacity === '0') return false;
    const seen = seenOf(c);
    return !!seen && x >= seen[0] && x < seen[0] + seen[2] && y >= seen[1] && y < seen[1] + seen[3];
  };
  return /** @type {HTMLElement | null} */ ([...root.querySelectorAll(`${CONTROL},${FIELD}`)].findLast(holds) || null);
}

/** The film, sound or moving picture whose mark lies at a point, or null: the mark stands for it. */
const markedAt = (/** @type {number} */ x, /** @type {number} */ y) =>
  st.marks.find(({ box }) => x >= box.left && x < box.right && y >= box.top && y < box.bottom)?.el || null;

/**
 * The element a click or a hover at a point means: the innermost one a person sees there, or with
 * `exact` the DOM element itself. Null on the page's ground and on a tool of the page.
 * @param {number} x
 * @param {number} y
 * @param {boolean} exact
 * @returns {HTMLElement | null}
 */
export function pickAt(x, y, exact) {
  if (isTool(document.elementFromPoint(x, y))) return null;
  const marked = markedAt(x, y);
  if (marked) return marked;
  const stack = stackAt(x, y);
  if (exact) return mutedControl(stack[0] || document.body, x, y) || /** @type {HTMLElement | null} */ (stack[0] || null);
  const top = seenFirst(stack);
  const el = top ? meant(top) : null;
  return mutedControl(el || document.body, x, y) || el;
}

/** What lies at a point, top first: each element a click could mean there. */
export function meaningsAt(/** @type {number} */ x, /** @type {number} */ y) {
  const all = [markedAt(x, y), mutedControl(document.body, x, y), ...stackAt(x, y).map(meaning)];
  return [...new Set(all.filter((el) => el !== null))];
}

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

/** The selector of a data-dfw-id. */
export const byId = (/** @type {string} */ id) => `[data-dfw-id="${id.replace(/["\\]/g, '\\$&')}"]`;

/** The elements a selector finds; none for a bad selector. */
function allOf(/** @type {string | null | undefined} */ selector) {
  try {
    return /** @type {HTMLElement[]} */ (selector ? [...document.querySelectorAll(selector)] : []);
  } catch {
    return [];
  }
}

/** The one element a selector finds; null for none and for several (which of them is not known). */
export function onlyOne(/** @type {string | null | undefined} */ selector) {
  const found = allOf(selector);
  return found.length === 1 ? found[0] : null;
}

/** The words of an element, as a comment keeps them. */
const textOf = (/** @type {any} */ el) => (el.innerText || el.value || '').replace(/\s+/g, ' ').trim().slice(0, 160);

/**
 * What says which element is meant ([info] of it, or an id alone).
 * @typedef {{ dfwId?: string | null, selector?: string | null, text?: string | null, exact?: boolean, instance?: string | null }} Target
 */

/**
 * The element of a target, or null when it is gone. A selector is a place in the page: after cards
 * were added or removed another one lies there, which has other words. Then the one element of its
 * kind with the words of the target is meant. Without one, the words of the element itself changed,
 * unless the page has more or fewer of them than it had.
 */
export function foundBy(/** @type {Target} */ d) {
  const inId = (/** @type {Element} */ el) => !d.dfwId || el.closest('[data-dfw-id]')?.getAttribute('data-dfw-id') === d.dfwId;
  const says = (/** @type {Element} */ el) => !!d.text && textOf(el) === d.text;
  const at = allOf(d.selector).filter(inId);
  if (at.length === 1 && (!d.text || says(at[0]))) return at[0];
  const kind = (d.selector || '')
    .split(' > ')
    .at(-1)
    ?.replace(/:nth-of-type\(\d+\)$/, '');
  const alike = d.text ? allOf(kind).filter((el) => inId(el) && says(el)) : [];
  if (alike.length === 1) return alike[0];
  if (at.length === 1) {
    const count = / of (\d+)$/.exec(d.instance || '');
    return !count || !d.dfwId || allOf(byId(d.dfwId)).length === Number(count[1]) ? at[0] : null;
  }
  // dfw 0.14 kept the id alone, also for one of several instances: it showed the first.
  if (at.length) return at.find(says) || at[0];
  return d.dfwId && !d.exact ? onlyOne(byId(d.dfwId)) : null;
}

/**
 * The element a comment or a link is about. On a page that was built anew its own element may be gone:
 * the part it lay in, the first id of its selector, is its place then, when one element has that id.
 */
export const meantBy = (/** @type {Target} */ d) => foundBy(d) || onlyOne(/\[data-dfw-id="(?:[^"\\]|\\.)*"\]/.exec(d.selector || '')?.[0]);

/** The selector of an element's own id when no other element has the same one, as the instances of a component do. */
function ownSelector(/** @type {any} */ el) {
  const ids = [el.dataset?.dfwId && byId(el.dataset.dfwId), el.id && `#${CSS.escape(el.id)}`];
  return ids.find((s) => s && onlyOne(s) === el) || null;
}

/** A selector that finds this element only: its id, else a path from the nearest id, or from the body. */
export function cssPath(/** @type {any} */ el) {
  const parts = [];
  for (let n = el; n; n = n.parentElement) {
    const start = isPage(n) ? n.localName : ownSelector(n);
    if (start) return [start, ...parts].join(' > ');
    const same = n.parentElement ? [...n.parentElement.children].filter((c) => c.localName === n.localName) : [];
    parts.unshift(CSS.escape(n.localName) + (same.length > 1 ? `:nth-of-type(${same.indexOf(n) + 1})` : ''));
  }
  return parts.join(' > ');
}

/** Which one of the elements with the same id this one is or is in ("2 of 3"); null for an id of one element. */
function instanceOf(/** @type {any} */ el) {
  const named = el.closest('[data-dfw-id]');
  const all = named ? [...document.querySelectorAll(byId(named.dataset.dfwId))] : [];
  return all.length > 1 ? `${all.indexOf(named) + 1} of ${all.length}` : null;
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
  const selector = cssPath(el);
  return {
    dfwId: el.dataset?.dfwId || el.closest('[data-dfw-id]')?.dataset.dfwId || null,
    exact: !el.dataset?.dfwId || selector !== byId(el.dataset.dfwId),
    instance: instanceOf(el),
    whole: isWhole(el),
    selector,
    tag: el.tagName.toLowerCase(),
    component: instance?.dataset.dfwComponent || null,
    variant: instance?.dataset.dfwVariant || null,
    bbox: [Math.round(r.left + scrollX), Math.round(r.top + scrollY), Math.round(r.width), Math.round(r.height)],
    viewportBbox: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
    a11y: a11y(el),
    text: textOf(el),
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
