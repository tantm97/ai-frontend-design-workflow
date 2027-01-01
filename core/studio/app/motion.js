// @ts-check
// Which frames of the canvas move: the one the person points at and the one that is selected. Every
// other rests once it has arrived (overlay/motion.js), so many screens with movement stay light.
import { P, S, post, viewport, world } from './state.js';
import { MODE } from '#studio/shared/enums.js';
import { MSG } from '#studio/shared/protocol.js';

/** The pointer must stay this long on a frame, so that crossing the canvas wakes none. */
const DWELL_MS = 150;
/** A frame moves on for this long after the pointer left it. */
const LEAVE_MS = 800;

/** The key of the frame under the pointer. @type {string | null} */
let pointed = null;
/** The key the pointer is over now, before it counts. @type {string | null} */
let over = null;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let soon;
/** The interact tool keeps the frame that the pointer has left. */
let kept = false;
/** @type {Set<any>} the frames that were told to move */
let moving = new Set();

/** Tell the frames whose turn has changed. Cheap when none has: called on every redraw of the HUD. */
export function updateMotion() {
  // Another tool than interact, and the pointer has long left the page that was used.
  if (kept && S.mode !== MODE.INTERACT) {
    kept = false;
    countSoon(null);
  }
  const keys = P.open ? [] : [pointed, S.sel?.key, S.selKey];
  const now = new Set(keys.map((key) => S.frames.get(key)).filter(Boolean));
  for (const f of moving) if (!now.has(f)) post(f, { type: MSG.MOTION, on: false });
  for (const f of now) if (!moving.has(f)) post(f, { type: MSG.MOTION, on: true });
  moving = now;
}

/** Tell a frame whose page is new whether it moves. */
export const sendMotion = (/** @type {any} */ f) => post(f, { type: MSG.MOTION, on: moving.has(f) });

function point(/** @type {string | null} */ key) {
  if (key === over) return;
  over = key;
  clearTimeout(soon);
  // With the interact tool the page that was used last goes on.
  kept = !key && S.mode === MODE.INTERACT;
  if (!kept) countSoon(key);
}

/** `key` counts as the frame under the pointer after a while, once the camera is still. */
function countSoon(/** @type {string | null} */ key) {
  const count = () => {
    if (world.classList.contains('moving')) return void (soon = setTimeout(count, DWELL_MS));
    pointed = key;
    updateMotion();
  };
  soon = setTimeout(count, key ? DWELL_MS : LEAVE_MS);
}

export function initMotion() {
  viewport.addEventListener('mouseover', (/** @type {MouseEvent} */ e) => {
    const frame = /** @type {HTMLElement | null} */ (/** @type {Element} */ (e.target).closest('.frame'));
    point(frame?.dataset.key ?? null);
  });
  viewport.addEventListener('mouseleave', () => point(null));
}
