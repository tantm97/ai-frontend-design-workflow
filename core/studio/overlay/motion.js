// @ts-check
// A frame of the canvas rests: once it has arrived, its endless movement stands still and the loops
// of its scripts go on about once a second (studio/quiet/hold.js). It moves while the Studio says so
// (app/motion.js: the person points at it or has it selected), and for a moment after a change, so
// that what comes in gets to its end. The presenter, and a page inside the page shown there, never rest.
import { clearTimeout, setTimeout } from './clock.js';
import { presented, roots } from '#studio/shared/page.js';

/** What a page has after its load, or after an update in place, to come in. */
const ARRIVAL_MS = 2000;
/** What it has to draw itself again in a new size. */
const RESIZE_MS = 600;
/** A page that never ends loading has arrived after this long. */
const LOAD_MS = 6000;
/** How often a resting page is looked at for movement that a script began. */
const LOOK_MS = 1000;
/** And how often when one look takes longer than `SLOW_MS`. */
const SELDOM_MS = 5000;
const SLOW_MS = 10;
/** Movement with more than this to go is not an entrance. */
const LONG_MS = 10_000;

/** The Studio lets this frame move. */
let asked = false;
/** The page may move until then (`performance.now()`). */
let free = Infinity;
/** @type {Map<Animation, number>} what stands still, and the speed it had */
const held = new Map();
let look = LOOK_MS;
/** @type {any} */
let next;

/** Movement that runs by the clock (not by the scroll position) and does not come to an end soon. */
function isEndless(/** @type {Animation} */ a) {
  const rate = a.playbackRate;
  if (!rate || a.playState !== 'running' || a.timeline !== document.timeline) return false;
  const at = Number(a.currentTime ?? 0);
  const way = rate > 0 ? Number(a.effect?.getComputedTiming().endTime ?? 0) - at : at;
  return way / Math.abs(rate) > LONG_MS;
}

/**
 * Hold the movement by its speed: after `pause()` and `play()` by a script, the browser no longer
 * follows `animation-play-state` of the page (a strip that stops under the pointer would run on).
 */
function stand() {
  // Ended, its element is gone, or the page has given it another speed.
  for (const a of held.keys()) if (a.playbackRate !== 0 || a.playState === 'idle') held.delete(a);
  const from = performance.now();
  const running = roots().flatMap((root) => root.getAnimations());
  for (const a of running) {
    if (held.has(a) || !isEndless(a)) continue;
    held.set(a, a.playbackRate);
    a.playbackRate = 0;
  }
  look = performance.now() - from > SLOW_MS ? SELDOM_MS : LOOK_MS;
}

function go() {
  for (const [a, rate] of held) if (a.playbackRate === 0 && a.playState !== 'idle') a.playbackRate = rate;
  held.clear();
}

/** Move or rest, as it is now, with the pages inside this one. */
function settle() {
  clearTimeout(next);
  const left = free - performance.now();
  const moves = asked || left > 0;
  window.__dfwQuiet?.hold?.(!moves);
  if (moves) go();
  else stand();
  for (let i = 0; i < window.frames.length; i++) {
    try {
      window.frames[i].__dfwMotion?.ask(moves);
    } catch {} // a page from another server
  }
  if (asked) return;
  if (!moves) next = setTimeout(settle, look);
  else if (left < Infinity) next = setTimeout(settle, left);
}

/** Let the page move for `ms` from now: something changed in it. */
function letMove(/** @type {number} */ ms) {
  if (free === Infinity) return; // it has not arrived yet
  free = Math.max(free, performance.now() + ms);
  settle();
}

const arrived = () => {
  if (free !== Infinity) return;
  free = performance.now() + ARRIVAL_MS;
  try {
    asked ||= Boolean(window.parent.__dfwMotion?.asked()); // a page inside the page goes with it
  } catch {} // it is in a page from another server
  settle();
};

/** The page was updated in place. */
export const updated = () => letMove(ARRIVAL_MS);

/** The Studio (or the page this one is in) lets the page move, or no more. */
export function ask(/** @type {boolean} */ on) {
  if (asked === on) return;
  asked = on;
  settle();
}

export function listenMotion() {
  if (presented()) return;
  window.__dfwMotion = { ask, asked: () => asked };
  addEventListener('resize', () => letMove(RESIZE_MS));
  if (document.readyState === 'complete') return arrived();
  addEventListener('load', arrived);
  setTimeout(arrived, LOAD_MS);
}
