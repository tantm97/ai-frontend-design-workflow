// @ts-check
// Input in the frame: hover, click and double-click select (or comment), drags and handles edit the
// layout, wheel and keys go to the Studio so the canvas pans and zooms over frames, and in the
// interact and present tools links navigate the prototype.
import { cancelAnimationFrame, requestAnimationFrame } from './clock.js';
import { post, st } from './state.js';
import { isTypingTarget } from './fields.js';
import { boxOf, isTool, isUi, labelOf, meaningsAt, pickAt, rectOf, seenFirst, stackAt, wholePage } from './target.js';
import { buildLayers } from './layers.js';
import { endEdit, norm, startEdit } from './edit.js';
import { reportPins, reportSelection, select, unfold } from './select.js';
import {
  armDrag,
  canLayout,
  carrierOf,
  endDrag,
  endResize,
  moveDrag,
  moveResize,
  resetLayout,
  snapOptions,
  startResize,
} from './layout.js';
import { isPlayer } from '#studio/shared/press.js';
import { MSG } from '#studio/shared/protocol.js';
import { MODE, PHASE, KEY } from '#studio/shared/enums.js';

const capture = { capture: true };
/** The keys of the browser's own controls: play, seek, sound. @type {string[]} */
const PLAYER_KEYS = [KEY.SPACE, KEY.LEFT, KEY.RIGHT, KEY.UP, KEY.DOWN, KEY.HOME, KEY.END];
const interactive = () => st.mode === MODE.SELECT || st.mode === MODE.COMMENT;
const inEdit = (/** @type {EventTarget} */ t) => st.editing && st.editing.el.contains(/** @type {Node} */ (t));
const exact = (/** @type {MouseEvent} */ e) => e.metaKey || e.ctrlKey || e.altKey;
/** The element a click at a point takes, and a hover shows. A comment on the ground is about the whole page. */
const takes = (/** @type {number} */ x, /** @type {number} */ y, /** @type {boolean} */ only) =>
  pickAt(x, y, only) || (st.mode === MODE.COMMENT ? wholePage() : null);

/** What is drawn for a hovered element; what plays or moves also says so, as its mark may be a sign only. */
const hoverBox = (/** @type {HTMLElement} */ el) => {
  const box = boxOf(el);
  const word = st.marks.find((m) => m.el === el)?.word;
  return word ? { ...box, label: `${word} · ${box.label}` } : box;
};

/**
 * The element an event means. The resize edges (layout.js) take drags only: a click, a double click
 * or a hover on one goes to what lies under it, so a neighbour next to the selection stays reachable.
 * @param {MouseEvent} e
 * @returns {any}
 */
const targetOf = (e) => {
  const t = /** @type {HTMLElement} */ (e.target);
  return t.dataset?.dfwEdge ? document.elementsFromPoint(e.clientX, e.clientY).find((n) => !isUi(n)) || t : t;
};

let raf = 0;
function onMouseMove(/** @type {MouseEvent} */ e) {
  st.pointer = { x: e.clientX, y: e.clientY, exact: exact(e) };
  if (st.midPan) return post(MSG.PAN, { phase: PHASE.MOVE, sx: e.screenX, sy: e.screenY });
  if (st.resize || st.drag) {
    if (!(e.buttons & 1)) return st.resize ? endResize(false) : endDrag(false); // released outside the frame
    return st.resize ? moveResize(e) : moveDrag(e);
  }
  if (!interactive() || st.editing) return;
  const t = takes(e.clientX, e.clientY, exact(e));
  if (t === st.hoverEl) return;
  st.hoverEl = t;
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(() => post(MSG.HOVER, t ? hoverBox(t) : { rect: null }));
}

/**
 * The camera moved under a still pointer (the Studio sends where the last pointer point is now):
 * hover what is under it, or nothing once it is outside this frame.
 * @param {{ k: number, dx: number, dy: number }} d
 */
export function shiftHover({ k, dx, dy }) {
  const p = st.pointer;
  if (!p || !interactive() || st.editing || st.resize || st.drag) return;
  const x = p.x * k + dx;
  const y = p.y * k + dy;
  const inside = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight;
  st.pointer = inside ? { ...p, x, y } : null;
  const t = inside ? takes(x, y, p.exact) : null;
  if (t === st.hoverEl) return;
  st.hoverEl = t;
  cancelAnimationFrame(raf);
  post(MSG.HOVER, t ? hoverBox(t) : { rect: null });
}

function onMouseDown(/** @type {MouseEvent} */ e) {
  const t = /** @type {HTMLElement} */ (e.target);
  if (e.button === 1 && st.mode !== MODE.PRESENT) {
    e.preventDefault();
    st.midPan = true;
    return post(MSG.PAN, { phase: PHASE.START, sx: e.screenX, sy: e.screenY });
  }
  st.suppressClick = false;
  if (inEdit(t)) return;
  if (isTool(t)) return post(MSG.FOCUS);
  if (st.editing) endEdit(true);
  if (interactive() && !isUi(t)) {
    e.preventDefault();
    e.stopPropagation();
  }
  post(MSG.FOCUS);
  if (e.button !== 0 || st.mode !== MODE.SELECT) return;
  const axis = t.dataset && (t.dataset.dfwHandle || t.dataset.dfwEdge);
  if (axis && canLayout(st.selected)) {
    e.preventDefault();
    e.stopPropagation();
    return startResize(axis, e);
  }
  const carrier = st.selected?.contains(t) && !exact(e) ? carrierOf(st.selected) : null;
  if (carrier) armDrag(carrier, e);
}

function onMouseUp(/** @type {MouseEvent} */ e) {
  if (st.midPan) {
    st.midPan = false;
    e.preventDefault();
    post(MSG.PAN, { phase: PHASE.END });
  }
  if (st.resize) endResize(true);
  else if (st.drag) endDrag(true);
}

function onClick(/** @type {MouseEvent} */ e) {
  if (st.suppressClick) {
    st.suppressClick = false;
    e.preventDefault();
    e.stopPropagation();
    return;
  }
  const at = targetOf(e);
  if (inEdit(at) || isUi(at)) return;
  if (isTool(at) || !interactive()) {
    if (innerLink(e)) return;
    if (isTool(at)) return;
  }
  if (!interactive()) return prototypeClick(e);
  e.preventDefault();
  e.stopPropagation();
  // A folded part of the Design System page opens with the click that selects its title.
  const title = at.closest('summary');
  if (title && st.mode === MODE.SELECT && document.querySelector('script[data-dfw-page]') && !title.closest('[data-dfw-component]'))
    title.parentElement.open = !title.parentElement.open;
  select(takes(e.clientX, e.clientY, exact(e)));
}

/** Right click, or a long press: choose among the elements that lie over each other here. */
function onContextMenu(/** @type {MouseEvent} */ e) {
  if (!interactive() || st.editing || isTool(e.target)) return;
  e.preventDefault();
  e.stopPropagation();
  buildLayers();
  const items = meaningsAt(e.clientX, e.clientY).map((el) => ({ i: st.layerNode.get(el)?.node.i, label: labelOf(el) }));
  post(MSG.STACK, { x: e.clientX, y: e.clientY, items: items.filter((it) => it.i != null) });
}

function onDblClick(/** @type {MouseEvent} */ e) {
  if (st.mode !== MODE.SELECT || inEdit(e.target) || isTool(e.target)) return;
  e.preventDefault();
  e.stopPropagation();
  const t = /** @type {HTMLElement} */ (targetOf(e));
  if (t.dataset && t.dataset.dfwHandle && canLayout(st.selected))
    return resetLayout(st.selected, snapOptions(st.selected, t.dataset.dfwHandle).prop);
  // The text a person sees there: that of a button too, and under a decoration, as a click takes it.
  const words = /** @type {HTMLElement | undefined} */ (seenFirst(stackAt(e.clientX, e.clientY)));
  if (words && !words.children.length && norm(words.textContent)) {
    select(words, { inspectIt: true });
    startEdit(words);
  } else select(takes(e.clientX, e.clientY, false));
}

const fwd = (/** @type {KeyboardEvent} */ e, /** @type {string} */ type) =>
  post(MSG.KEY, { phase: type, key: e.key, code: e.code, meta: e.metaKey, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey });

function onKeyDown(/** @type {KeyboardEvent} */ e) {
  if ((st.resize || st.drag) && e.key === KEY.ESCAPE) {
    e.preventDefault();
    return st.resize ? endResize(false) : endDrag(false);
  }
  if (st.editing) {
    if (e.key === KEY.ENTER && !e.shiftKey) {
      e.preventDefault();
      endEdit(true);
    } else if (e.key === KEY.ESCAPE) {
      e.preventDefault();
      endEdit(false);
    }
    return;
  }
  const target = /** @type {any} */ (e.target);
  const typing = isTypingTarget(target);
  // The search of the contents takes its own keys; Tab and Enter move through the list.
  if (isTool(target) && (typing || e.key === KEY.TAB || e.key === KEY.ENTER)) return;
  if (st.mode === MODE.PRESENT || st.mode === MODE.INTERACT) {
    // The page is live: keep its keyboard behaviour; only forward what the Studio needs.
    if (typing) return e.key === KEY.ESCAPE && fwd(e, PHASE.DOWN);
    if (isPlayer(e) && PLAYER_KEYS.includes(e.key)) return;
    if (st.mode === MODE.PRESENT && (e.key === KEY.LEFT || e.key === KEY.RIGHT) && !e.metaKey && !e.ctrlKey) e.preventDefault();
    if (st.mode === MODE.INTERACT && e.key === KEY.SPACE) e.preventDefault();
    return fwd(e, PHASE.DOWN);
  }
  if (typing && !interactive()) return;
  if (/** @type {string[]} */ ([KEY.SPACE, KEY.UP, KEY.DOWN, KEY.LEFT, KEY.RIGHT, KEY.TAB]).includes(e.key) || e.metaKey || e.ctrlKey) {
    if (!(e.metaKey && ['c', 'v', 'x', 'a', 'r', 'q', 'w', 't'].includes(e.key.toLowerCase()))) e.preventDefault();
  }
  fwd(e, PHASE.DOWN);
}

/**
 * A link to a place on the page itself. On the canvas the frame shows its whole document, so the
 * Studio moves there; in Present the page scrolls as in any browser.
 */
function innerLink(/** @type {MouseEvent} */ e) {
  if (st.mode === MODE.PRESENT) return false;
  const a = /** @type {any} */ (e.target).closest?.('a[href^="#"]');
  const to = a && document.getElementById(decodeURIComponent(a.hash.slice(1)));
  if (!to) return false;
  e.preventDefault();
  unfold(to);
  post(MSG.REVEAL, { rect: rectOf(to) });
  return true;
}

/** A wheel over a tool of the page that can still scroll that way is its own. */
function scrollsInTool(/** @type {WheelEvent} */ e) {
  const target = /** @type {any} */ (e.target);
  if (!isTool(target)) return false;
  for (let el = target; el && isTool(el); el = el.parentElement) {
    const room = e.deltaY < 0 ? el.scrollTop : el.scrollHeight - el.clientHeight - el.scrollTop;
    if (room > 1 && /auto|scroll/.test(getComputedStyle(el).overflowY)) return true;
  }
  return false;
}

/** Interact and present tools: data-dfw-goto and links to other design files navigate the prototype. */
function prototypeClick(/** @type {MouseEvent} */ e) {
  const target = /** @type {any} */ (e.target);
  const goto = target.closest && target.closest('[data-dfw-goto]');
  if (goto) {
    e.preventDefault();
    e.stopPropagation();
    return post(MSG.GOTO, { goto: goto.getAttribute('data-dfw-goto') });
  }
  const a = target.closest && target.closest('a[href]');
  if (!a || e.defaultPrevented) return;
  const href = a.getAttribute('href');
  if (!href || href.startsWith('#') || /^(javascript|mailto|tel):/i.test(href)) return;
  const url = new URL(href, location.href);
  e.preventDefault();
  if (url.origin !== location.origin) return void window.open(url.href, '_blank', 'noopener');
  post(MSG.GOTO, { href: url.pathname + url.search });
}

/** Listen to pointer, wheel, keys and scroll in the frame (capture: the page's own handlers come after). */
export function listenInput() {
  document.addEventListener('mousemove', onMouseMove, capture);
  document.addEventListener('mouseleave', () => {
    st.hoverEl = null;
    st.pointer = null;
    post(MSG.HOVER, { rect: null });
  });
  document.addEventListener('mousedown', onMouseDown, capture);
  document.addEventListener('mouseup', onMouseUp, capture);
  document.addEventListener('auxclick', (e) => e.button === 1 && e.preventDefault(), capture);
  document.addEventListener('click', onClick, capture);
  document.addEventListener('dblclick', onDblClick, capture);
  document.addEventListener('contextmenu', onContextMenu, capture);
  // Prototype forms have no backend: never submit (and never navigate the frame away).
  document.addEventListener('submit', (e) => e.cancelable && e.preventDefault(), capture);
  addEventListener(
    'wheel',
    (e) => {
      if (st.mode === MODE.PRESENT) return; // the presented page scrolls normally
      if (!e.ctrlKey && !e.metaKey && scrollsInTool(e)) return;
      e.preventDefault();
      post(MSG.WHEEL, {
        dx: e.deltaX,
        dy: e.deltaY,
        dm: e.deltaMode,
        ctrl: e.ctrlKey || e.metaKey,
        shift: e.shiftKey,
        x: e.clientX,
        y: e.clientY,
      });
    },
    { passive: false, capture: true },
  );
  document.addEventListener('keydown', onKeyDown, capture);
  document.addEventListener('keyup', (e) => !st.editing && st.mode !== MODE.PRESENT && e.key === KEY.SPACE && fwd(e, PHASE.UP), capture);
  addEventListener(
    'scroll',
    () => {
      reportSelection();
      if (st.pins.length) reportPins({ moved: true });
      if (st.hoverEl) post(MSG.HOVER, hoverBox(st.hoverEl));
    },
    true,
  );
}
