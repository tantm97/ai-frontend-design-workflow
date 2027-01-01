// @ts-check
// Selection and the reports to the Studio: what is selected (with its inspector rows), where the
// selection and the comment pins are, and the document height (frames grow to their content).
import { post, st, ui } from './state.js';
import { boxOf, info, isWhole, spotOf } from './target.js';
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

/**
 * Select an element (null: nothing) and tell the Studio.
 * @param {HTMLElement | null} el
 * @param {{ inspectIt?: boolean, scroll?: boolean }} [opts]
 */
export function select(el, { inspectIt = true, scroll = false } = {}) {
  st.selected = el;
  ui.placeHandles();
  if (!el) return post(MSG.SELECT, { target: null });
  if (scroll) el.scrollIntoView({ block: 'nearest' });
  post(MSG.SELECT, { comment: st.mode === MODE.COMMENT, ...selPayload(el, inspectIt && st.mode !== MODE.COMMENT) });
}

export function reportSelection() {
  if (st.selected && st.selected.isConnected) post(MSG.SEL_RECT, boxOf(st.selected));
  ui.placeHandles();
}

/** Where each comment pin's element is now. */
export function reportPins() {
  const out = [];
  for (const p of st.pins) {
    let el = null;
    try {
      el =
        (p.selector && document.querySelector(p.selector)) ||
        (p.dfwId && document.querySelector(`[data-dfw-id="${CSS.escape(p.dfwId)}"]`)) ||
        null;
    } catch {}
    if (el && el.getClientRects().length) out.push({ id: p.id, rect: spotOf(el) });
  }
  post(MSG.PIN_RECTS, { pins: out });
}

export function reportSize() {
  const d = document.documentElement;
  post(MSG.SIZE, { h: Math.max(d.scrollHeight, document.body ? document.body.scrollHeight : 0), title: document.title });
}
