// @ts-check
// Selection and the reports to the Studio: what is selected (with its inspector rows), where the
// selection and the comment pins are, and the document height (frames grow to their content).
import { post, st, ui } from './state.js';
import { boxOf, info, isWhole, meantBy, seenOf, spotOf } from './target.js';
import { pathTo } from './layers.js';
import { inspect } from './tokens.js';
import { MSG } from '#studio/shared/protocol.js';
import { MODE } from '#studio/shared/enums.js';

/** The prop values written on an instance's `<dfw-use>` (the Studio composes them into data-dfw-props). */
function propsOf(/** @type {HTMLElement} */ el) {
  if (!el.dataset.dfwComponent || !el.dataset.dfwProps) return null;
  try {
    const v = JSON.parse(el.dataset.dfwProps);
    return v && typeof v === 'object' && !Array.isArray(v) ? v : null;
  } catch {
    return null;
  }
}

/** What the Studio needs to show a selected element. */
function selPayload(/** @type {HTMLElement} */ el, /** @type {boolean} */ withInspect) {
  const t = ui.editTarget(el);
  const path = pathTo(el);
  return {
    target: info(el),
    ...boxOf(el),
    path,
    whole: isWhole(el),
    layer: st.layerNode.get(el)?.node.i ?? null,
    own: {
      id: el.dataset.dfwId || null,
      comp: el.dataset.dfwComponent || null,
      variant: el.dataset.dfwVariant || null,
      size: el.dataset.dfwSize || null,
      props: propsOf(el),
    },
    textEditable: !t.error,
    inspect: withInspect ? inspect(el) : null,
  };
}

/** Open every folded part (details) around an element, so that it can be shown. */
export function unfold(/** @type {Element} */ el) {
  const own = el.closest('summary')?.parentElement;
  for (let d = el.closest('details'); d; d = d.parentElement?.closest('details') || null) if (d !== own) d.open = true;
}

/** The element itself, or the title of the outermost folded part that hides it. */
function shownOf(/** @type {Element} */ el) {
  let shown = el;
  for (let d = el.closest('details'); d; d = d.parentElement?.closest('details') || null) {
    const title = d.querySelector(':scope > summary');
    if (!d.open && title && !title.contains(shown)) shown = title;
  }
  return shown;
}

/**
 * Select an element (null: nothing) and tell the Studio.
 * @param {HTMLElement | null} el
 * @param {{ inspectIt?: boolean, scroll?: boolean }} [opts]
 */
export function select(el, { inspectIt = true, scroll = false } = {}) {
  st.selected = el;
  ui.placeHandles();
  if (!el) return post(MSG.SELECT, { target: null });
  if (scroll) {
    unfold(el);
    el.scrollIntoView({ block: 'nearest' });
  }
  post(MSG.SELECT, { comment: st.mode === MODE.COMMENT, ...selPayload(el, inspectIt && st.mode !== MODE.COMMENT) });
}

export function reportSelection() {
  if (st.selected && st.selected.isConnected) post(MSG.SEL_RECT, boxOf(st.selected));
  ui.placeHandles();
}

/**
 * Where each comment pin's element is now.
 * @param {{ moved?: boolean }} [opts] moved: the page only scrolled, the elements are the same
 */
export function reportPins({ moved = false } = {}) {
  const out = [];
  for (const p of st.pins) {
    const before = moved && st.pinEls.get(p.id);
    const el = before && before.isConnected ? before : meantBy(p);
    st.pinEls.set(p.id, el);
    if (!el || !el.getClientRects().length) continue;
    const shown = shownOf(el);
    out.push({ id: p.id, rect: spotOf(shown), away: !seenOf(shown) });
  }
  post(MSG.PIN_RECTS, { pins: out });
}

export function reportSize() {
  const d = document.documentElement;
  post(MSG.SIZE, { h: Math.max(d.scrollHeight, document.body ? document.body.scrollHeight : 0), title: document.title });
}
