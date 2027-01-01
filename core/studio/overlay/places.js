// @ts-check
// Play (the Studio's Flow page): the places of this page that lead to another screen, in the order of
// the page, and the marks on them. What a click does is events.js `prototypeClick`; the same rules
// find the places here.
import { post } from './state.js';
import { pressed } from '#studio/shared/press.js';
import { MSG } from '#studio/shared/protocol.js';

/** The attribute of a marked place: empty, or "next" for the one a walk takes. */
const MARK = 'data-dfw-place';
const LABEL_MAX = 60;
/** @type {HTMLElement[]} */
let places = [];
let listening = false;

/** Where a click on the element leads, or null. */
function leadsTo(/** @type {HTMLElement} */ el) {
  const goto = el.getAttribute('data-dfw-goto');
  if (goto !== null) return goto.trim() ? { goto } : null;
  const href = el.getAttribute('href') || '';
  // Inside a place the outer one decides, as it does for a click.
  if (el.closest('[data-dfw-goto]') || !href || href.startsWith('#') || /^(javascript|mailto|tel):/i.test(href)) return null;
  try {
    const url = new URL(href, location.href);
    return url.origin === location.origin ? { href: url.pathname + url.search } : null;
  } catch {
    return null; // not an address, such as "http://"
  }
}

const labelOf = (/** @type {HTMLElement} */ el) =>
  (el.innerText || el.getAttribute('aria-label') || el.title || el.querySelector('img')?.alt || '')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, LABEL_MAX);

/** dfw:places: tell the Studio what leads on from here, now and after a click that may open more. */
export function sendPlaces() {
  const found = /** @type {HTMLElement[]} */ ([...document.querySelectorAll('[data-dfw-goto], a[href]')])
    .filter((el) => el.checkVisibility?.({ visibilityProperty: true }) ?? el.getClientRects().length > 0)
    .flatMap((el) => {
      const to = leadsTo(el);
      return to ? [{ el, place: { ...to, label: labelOf(el) } }] : [];
    });
  places = found.map((f) => f.el);
  post(MSG.PLACES, { places: found.map((f) => f.place) });
  if (listening) return;
  listening = true;
  document.addEventListener('click', () => setTimeout(sendPlaces, 250), { capture: true });
  // Somebody uses the page: a walk that runs by itself waits.
  for (const type of ['pointerdown', 'keydown']) document.addEventListener(type, () => post(MSG.TOUCHED, {}), { capture: true });
  const onPlayer = (/** @type {Event} */ e) => pressed(/** @type {HTMLMediaElement} */ (e.target)) && post(MSG.TOUCHED, {});
  for (const type of ['play', 'pause', 'volumechange']) document.addEventListener(type, onPlayer, { capture: true });
}

const STYLE = `[${MARK}]{outline:2px dashed #0d99ff!important;outline-offset:0!important}
[${MARK}=next]{outline:3px solid #0d99ff!important;outline-offset:2px!important;animation:dfw-place 1.2s ease-in-out infinite}
@keyframes dfw-place{50%{outline-color:#0d99ff66}}
@media(prefers-reduced-motion:reduce){[${MARK}=next]{animation:none}}`;

/** dfw:mark: outline the places that reach a screen, the next one of a walk stronger. */
export function markPlaces(/** @type {{ on: number[], next: number | null }} */ { on, next }) {
  for (const el of document.querySelectorAll(`[${MARK}]`)) el.removeAttribute(MARK);
  for (const i of on) places[i]?.setAttribute(MARK, i === next ? 'next' : '');
  if (!document.getElementById('dfw-places')) {
    const style = document.createElement('style');
    style.id = 'dfw-places';
    style.setAttribute('data-dfw-ui', '');
    style.textContent = STYLE;
    document.head.append(style);
  }
}

/** dfw:show-place: bring the next place of a walk into view. */
export function showPlace(/** @type {{ i: number }} */ { i }) {
  const r = places[i]?.getBoundingClientRect();
  if (!r || (r.top >= 0 && r.bottom <= innerHeight)) return;
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  places[i].scrollIntoView({ block: 'center', behavior: still ? 'auto' : 'smooth' });
}
