// @ts-check
// HUD: the screen-space chrome drawn over the frames (hover and selection boxes, pins, the agent's
// boxes and cursor), and agent presence (what the agent is editing or just changed).
import { frameToScreen, insideFrame } from './geometry.js';
import { $, $$, P, S, frameByKey, hud, viewportRect, visibleFrame, ui } from './state.js';
import { updateMotion } from './motion.js';
import { MODE, AGENT_PHASE } from '#studio/shared/enums.js';
import { TEXT } from '#studio/shared/text.js';

/**
 * Frame-viewport rect -> client (window) coordinates.
 * @param {any} f a frame or the presenter
 * @param {import('./geometry.js').Rect} r
 * @returns {import('./geometry.js').Rect}
 */
export function toScreen(f, r) {
  if (f.present) {
    const b = P.iframe.getBoundingClientRect();
    return [b.left + r[0] * P.scale, b.top + r[1] * P.scale, r[2] * P.scale, r[3] * P.scale];
  }
  return frameToScreen(f, r, S.cam, viewportRect());
}

/**
 * @param {HTMLElement} el
 * @param {import('./geometry.js').Rect} rect
 */
export function place(el, [x, y, w, h]) {
  el.style.transform = `translate(${x}px, ${y}px)`;
  el.style.width = `${w}px`;
  el.style.height = `${h}px`;
}

/**
 * The frame rect of each pin button (set by pins.js), read on every camera frame without parsing.
 * @type {WeakMap<Element, import('./geometry.js').Rect>}
 */
export const pinRect = new WeakMap();

/** The height the name of a box needs above it, and its size below it, in screen pixels. */
const TAG_ROOM = 20;

/**
 * Draw a box of a frame: around the part of the element that is seen, with its name (and size) moved
 * inside where they would leave the frame. All of it scrolled away: no outline, only its name at the
 * top of the frame.
 * @param {HTMLElement} box
 * @param {any} f
 * @param {{ rect: import('./geometry.js').Rect, seen: import('./geometry.js').Rect | null, label: string, comp?: boolean }} at
 * @param {number} grow how far the line lies outside the element
 */
function drawBox(box, f, at, grow) {
  const [left, top, width, height] = toScreen(f, f.present ? [0, 0, P.iframe.clientWidth, P.iframe.clientHeight] : [0, 0, f.w, f.h]);
  const r = at.seen ? toScreen(f, at.seen) : [left, top, width, 0];
  const right = left + width;
  const x0 = Math.max(left, r[0] - grow);
  const y0 = Math.max(top, r[1] - grow);
  place(box, [x0, y0, Math.min(right, r[0] + r[2] + grow) - x0, Math.min(top + height, r[1] + r[3] + grow) - y0]);
  box.classList.toggle('comp', !!at.comp);
  box.classList.toggle('away', !at.seen);
  box.classList.toggle('tag-in', y0 - TAG_ROOM < top);
  box.classList.toggle('dims-in', r[1] + r[3] + TAG_ROOM > top + height);
  const tag = $('.tag', box);
  tag.textContent = at.seen ? at.label : TEXT.outOfSight(at.label);
  tag.style.maxWidth = `${width}px`;
  box.classList.toggle('tag-end', x0 + tag.offsetWidth > right);
  const dims = /** @type {HTMLElement | null} */ (box.querySelector('.dims'));
  if (!dims) return;
  dims.textContent = TEXT.dims(at.rect[2], at.rect[3]);
  const half = dims.offsetWidth / 2;
  const middle = r[0] + r[2] / 2;
  box.classList.toggle('dims-start', middle - half < left);
  box.classList.toggle('dims-end', middle + half > right);
}

/** Redraw the HUD after anything moved: camera, selection, hover, pins, agent marks. */
export function updateHud() {
  // Clip the HUD to the canvas (or to the presenter stage).
  const clip = P.open ? $('#p-stage').getBoundingClientRect() : viewportRect();
  hud.style.clipPath = `inset(${clip.top}px ${innerWidth - clip.right}px ${innerHeight - clip.bottom}px ${clip.left}px)`;
  const hb = $('#hover-box');
  const hf = S.hover && frameByKey(S.hover.key);
  const same = S.sel && S.hover && S.sel.key === S.hover.key && S.sel.rect && S.hover.rect && S.sel.rect.join() === S.hover.rect.join();
  if (visibleFrame(hf) && S.hover.rect && S.hover.seen && !same && S.mode !== MODE.HAND) {
    hb.hidden = false;
    drawBox(hb, hf, S.hover, 0);
  } else hb.hidden = true;
  const sb = $('#sel-box');
  const sf = S.sel && frameByKey(S.sel.key);
  if (visibleFrame(sf) && S.sel.rect) {
    sb.hidden = false;
    drawBox(sb, sf, S.sel, 1);
  } else sb.hidden = true;
  for (const b of $$('#pins button')) {
    const f = frameByKey(b.dataset.key);
    // A frame of the Flow page shows the top of its screen: the pin of what is not seen there would stand at its edge.
    b.hidden = !visibleFrame(f) || (f.crop && b.hasAttribute('data-away'));
    if (b.hidden) continue;
    const r = toScreen(f, pinRect.get(b) || [0, 0, 0, 0]);
    b.style.left = `${r[0] + r[2]}px`;
    b.style.top = `${r[1]}px`;
  }
  drawAgent();
  updateMotion();
  ui.placePop();
}

/**
 * Mark what the agent is editing (dashed) or just changed (solid, fades) in a frame.
 * @param {any} f
 * @param {'editing' | 'changed'} phase
 * @param {{ rect: import('./geometry.js').Rect, label?: string, whole?: boolean }[]} items
 * @param {number} [count] changed elements, when more than the items shown
 */
export function showAgent(f, phase, items, count = items.length) {
  const cur = S.agent.get(f.key);
  clearTimeout(cur?.timer);
  S.agent.set(f.key, { phase, items, count, timer: setTimeout(() => clearAgent(f.key), phase === AGENT_PHASE.EDITING ? 6000 : 2600) });
  S.agentLast = f.key;
  updateHud();
}

export function clearAgent(/** @type {string} */ key) {
  clearTimeout(S.agent.get(key)?.timer);
  S.agent.delete(key);
  updateHud();
}

/** The agent's boxes and its cursor, which glides to the last frame it touched. */
function drawAgent() {
  const host = $('#agent');
  const boxes = [];
  /** @type {[number, number] | null} */
  let cursorAt = null;
  for (const [key, a] of S.agent) {
    const f = frameByKey(key);
    if (!visibleFrame(f)) continue;
    a.items.forEach((/** @type {any} */ it, /** @type {number} */ i) => {
      const at = f.crop ? insideFrame(it.rect, f) : it.rect;
      if (!at) return;
      const r = toScreen(f, at);
      const more = i === 0 && a.count > a.items.length ? ` +${a.count - a.items.length}` : '';
      boxes.push({
        r,
        phase: a.phase,
        label: i === 0 ? TEXT.agentLabel(a.phase === AGENT_PHASE.EDITING, it.whole ? TEXT.agentWholeFrame : it.label || '', more) : '',
      });
      if (i === 0 && (key === S.agentLast || !cursorAt)) cursorAt = [r[0] + Math.min(r[2] - 4, 14), r[1] + Math.min(r[3] - 4, 14)];
    });
  }
  while (host.children.length - 1 < boxes.length) {
    const b = document.createElement('div');
    b.className = 'box agent';
    b.append(Object.assign(document.createElement('span'), { className: 'tag' }));
    host.append(b);
  }
  [...host.children].slice(1).forEach((b, i) => {
    const x = boxes[i];
    b.hidden = !x;
    if (!x) return;
    b.classList.toggle('changed', x.phase === AGENT_PHASE.CHANGED);
    place(b, [x.r[0] - 2, x.r[1] - 2, x.r[2] + 4, x.r[3] + 4]);
    b.firstChild.textContent = x.label;
    b.firstChild.hidden = !x.label;
  });
  const cursor = $('#agent-cursor');
  cursor.style.display = cursorAt ? '' : 'none'; // an SVG element has no .hidden property
  if (cursorAt) cursor.style.transform = `translate(${cursorAt[0]}px, ${cursorAt[1]}px)`;
}
