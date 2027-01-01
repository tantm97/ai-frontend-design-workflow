// @ts-check
// A drawing whose movement is over. An SVG file in an <img> has a clock no script can reach, so its
// source is read and written again the way it looks at the end: what enters has entered, what runs
// for ever is at its start. The canvas (overlay/media.js) and the checks (rest/main.js) show that
// copy in the place of the file. An <svg> of the page itself is brought to its end by its own clock.

import { METHOD } from './paths.js';

const MOVES = 'animate, animateTransform, animateMotion, animateColor, set';
const KEYFRAMES = /@(-webkit-)?keyframes\b/i;
const SVG = 'http://www.w3.org/2000/svg';
/** A beginning that comes by itself: a time, or the end of another movement; a click is none. */
const REACHED = /^\s*([+-]?[\d.:]+(h|min|s|ms)?|[\w-]+\.(begin|end)([+-][\d.]+(h|min|s|ms)?)?)\s*$/;
/**
 * CSS movement at its end. The time is a whole number of turns for the usual lengths, so what runs
 * for ever stands where a turn starts.
 */
const ENDED = '*,*::before,*::after{animation-delay:-3600000s!important;animation-play-state:paused!important}';

/** Write what the movement `el` leaves behind: one that stays its last value, one without end its first. */
function leave(/** @type {Element} */ el) {
  const href = el.getAttribute('href') || el.getAttribute('xlink:href');
  const target = /** @type {SVGElement | null} */ (
    /** @type {Element | null} */ (href ? el.ownerDocument.getElementById(href.slice(1)) : el.parentElement)
  );
  const name = el.getAttribute('attributeName');
  if (!target || !name || !(el.getAttribute('begin') || '0').split(';').some((b) => REACHED.test(b))) return;
  const values = (el.getAttribute('values') || '').split(';').filter((v) => v.trim());
  const endless = [el.getAttribute('repeatCount'), el.getAttribute('repeatDur')].includes('indefinite');
  const stays = el.getAttribute('fill') === 'freeze' || (el.localName === 'set' && !/\d/.test(el.getAttribute('dur') || ''));
  let value = null;
  if (endless) value = el.getAttribute('from') ?? values[0];
  else if (stays) value = el.getAttribute('to') ?? values.at(-1);
  if (value == null) return;
  value = value.trim();
  if (el.localName === 'animateTransform') {
    value = `${el.getAttribute('type') || 'translate'}(${value})`;
    if (el.getAttribute('additive') === 'sum') value = `${target.getAttribute(name) || ''} ${value}`.trim();
  }
  target.setAttribute(name, value);
  target.style?.setProperty(name, value, 'important'); // over a style sheet, as a movement is
}

/**
 * The drawing `source` at its end, or null when nothing in it moves.
 * @param {string} source
 * @param {typeof DOMParser} [Parser]
 */
export function stillSvg(source, Parser = DOMParser) {
  const doc = new Parser().parseFromString(source, 'image/svg+xml');
  const root = doc.documentElement;
  if (!root || root.localName !== 'svg' || doc.querySelector('parsererror')) return null;
  const moves = [...doc.querySelectorAll(MOVES)];
  const styled = KEYFRAMES.test(source);
  if (!moves.length && !styled) return null;
  for (const el of moves) leave(el);
  for (const el of moves) el.remove();
  if (styled) {
    const style = doc.createElementNS(SVG, 'style');
    style.textContent = ENDED;
    root.append(style);
  }
  return root.outerHTML;
}

/** Whether the address `src` names an SVG file of this origin, or holds one. */
export function isOwnSvg(/** @type {string} */ src) {
  if (/^data:image\/svg/i.test(src)) return true;
  try {
    const url = new URL(src, location.href);
    return url.origin === location.origin && /\.svg$/i.test(url.pathname);
  } catch {
    return false;
  }
}

/** The text at `src`; '' when there is none. Not by fetch(), which reads no file: address. */
const textAt = (/** @type {string} */ src) =>
  new Promise((/** @type {(text: string) => void} */ done) => {
    const asked = new XMLHttpRequest();
    asked.timeout = 2000;
    asked.onloadend = () => done(asked.status === 200 || asked.status === 0 ? asked.responseText || '' : '');
    try {
      asked.open(METHOD.GET, src);
      asked.send();
    } catch {
      done('');
    }
  });

/** The address of a copy of the drawing at `src` at its end; null when it does not move, or no copy can be shown. */
export async function stillCopy(/** @type {string} */ src) {
  const still = stillSvg(await textAt(src));
  if (!still) return null;
  const url = URL.createObjectURL(new Blob([still], { type: 'image/svg+xml' }));
  const image = new Image();
  image.src = url;
  try {
    await image.decode();
    return url;
  } catch {
    URL.revokeObjectURL(url); // a page can forbid such addresses: then its file stays
    return null;
  }
}

/** When the movement `el` of a page is over, in seconds of its clock; 0 without an end. */
function endOf(/** @type {SVGAnimationElement} */ el) {
  try {
    const all = el.getStartTime() + el.getSimpleDuration() * (Number(el.getAttribute('repeatCount') || '1') || 0);
    return Number.isFinite(all) ? all : 0;
  } catch {
    return 0; // never begins, or has no length
  }
}

/** Bring the <svg> `svg` of a page to the end of its movements, and hold it there. */
export function endSvg(/** @type {Element} */ svg) {
  if (!(svg instanceof SVGSVGElement) || svg.ownerSVGElement) return;
  const moves = /** @type {SVGAnimationElement[]} */ ([...svg.querySelectorAll(MOVES)]);
  if (!moves.length) return;
  svg.pauseAnimations();
  // A movement that is over has no beginning any more, so the clock never goes back.
  svg.setCurrentTime(Math.max(0.001, svg.getCurrentTime(), ...moves.map(endOf)));
  // The browser of the checks holds picture files still (launch.rs), and with them this clock: it
  // never starts, and the movements change nothing.
  if (svg.getCurrentTime() === 0) moves.forEach(leave);
}
