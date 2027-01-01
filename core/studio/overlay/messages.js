// @ts-check
// Messages from the Studio (the parent window): tool, tokens, pins, layers, selection, layout keys,
// soft updates and the agent's presence.
import { post, st } from './state.js';
import { boxOf, byId, foundBy, labelOf, meantBy, rectOf } from './target.js';
import { buildLayers, navLayer } from './layers.js';
import { endEdit, startEdit } from './edit.js';
import { reportPins, select, unfold } from './select.js';
import { shiftHover } from './events.js';
import { layoutKey, placeHandles } from './layout.js';
import { verifyLayout } from './verify.js';
import { softReload } from './update.js';
import { placeMarks } from './media.js';
import { ask } from './motion.js';
import { markPlaces, sendPlaces, showPlace } from './places.js';
import { MSG, PAGE_EVENT } from '#studio/shared/protocol.js';
import { MODE } from '#studio/shared/enums.js';
import { TEXT } from '#studio/shared/text.js';

const interactive = () => st.mode === MODE.SELECT || st.mode === MODE.COMMENT;

/** @type {CSSStyleSheet | null} */
let reach = null;

/**
 * While a click selects, every control is in its reach. The browser sends no click for a disabled one:
 * without a pointer of its own the click goes to what holds it, and the control is found by its box
 * (target.js mutedControl). And its own controls on a film or a sound keep each press to themselves.
 */
function reachControls(/** @type {boolean} */ on) {
  if (!reach) {
    reach = new CSSStyleSheet();
    reach.replaceSync(':is(button, input, select, textarea):disabled, ::-webkit-media-controls { pointer-events: none !important; }');
    // Not a <style>: a soft update would take it out of the head.
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, reach];
  }
  reach.disabled = !on;
}

/** Where the agent works: the first element with the id, else the first instance of the component. */
const placeOf = (/** @type {{ dfwId?: string, component?: string }} */ d) =>
  /** @type {HTMLElement | null} */ (
    (d.dfwId && document.querySelector(byId(d.dfwId))) ||
      (d.component && document.querySelector(`[data-dfw-component="${CSS.escape(d.component)}"]`)) ||
      null
  );

/**
 * What each Studio message does, by type.
 * @type {Record<string, (d: any) => void>}
 */
const ON = {
  [MSG.MODE]: (d) => {
    st.mode = d.mode;
    reachControls(interactive());
    if (!interactive()) {
      st.hoverEl = null;
      post(MSG.HOVER, { rect: null });
    }
    document.documentElement.style.cursor = st.mode === MODE.COMMENT ? 'crosshair' : '';
    placeHandles();
  },
  [MSG.MOTION]: (d) => ask(!!d.on),
  [MSG.ZOOM]: (d) => {
    st.zoom = d.z > 0 ? d.z : 1;
    placeMarks();
    placeHandles();
  },
  [MSG.VIEW]: (d) => document.dispatchEvent(new CustomEvent(PAGE_EVENT.VIEW, { detail: { top: d.top, height: d.height } })),
  [MSG.LAYOUT]: (d) => {
    st.layoutCfg = { enabled: !!d.enabled, scope: d.scope || '' };
    placeHandles();
  },
  [MSG.LAYOUT_KEY]: (d) => layoutKey(d.key, !!d.shift),
  [MSG.LAYOUT_VERIFY]: verifyLayout,
  [MSG.TOKENS]: (d) => {
    st.tokenVars = d.vars || [];
    st.tokenCache = null;
  },
  [MSG.PINS]: (d) => {
    st.pins = d.pins || [];
    st.pinEls.clear();
    reportPins();
  },
  [MSG.LAYERS]: () =>
    post(MSG.LAYERS, { tree: buildLayers(), selected: st.selected ? (st.layerNode.get(st.selected)?.node.i ?? null) : null }),
  [MSG.LAYER_HOVER]: (d) => {
    const el = st.layerEls[d.i];
    post(MSG.HOVER, el ? boxOf(el) : { rect: null });
  },
  [MSG.HOVER_SHIFT]: shiftHover,
  [MSG.LAYER_SELECT]: (d) => {
    if (st.layerEls[d.i]) select(st.layerEls[d.i], { scroll: true });
  },
  [MSG.SELECT_ID]: (d) => {
    if (!st.layerEls.length) buildLayers();
    const el = (d.keep && st.selected?.isConnected && st.selected) || (d.keep ? foundBy(d) : meantBy(d));
    if (el) {
      if (!d.keep) unfold(el);
      return select(el, { scroll: !!d.scroll });
    }
    if (d.required) post(MSG.TOAST, { message: TEXT.elementNotFound(d.dfwId || d.selector) });
    // What the Studio shows as selected is gone, as after a reload without it: it forgets it.
    if (d.keep) select(null);
  },
  [MSG.CLEAR_SELECTION]: () => {
    st.selected = null;
    if (st.editing) endEdit(false);
    placeHandles();
  },
  [MSG.SOFT_RELOAD]: softReload,
  [MSG.PLACES]: sendPlaces,
  [MSG.MARK]: markPlaces,
  [MSG.SHOW_PLACE]: showPlace,
  [MSG.TO_TOP]: () => scrollTo(0, 0),
  [MSG.PRESENCE]: (d) => {
    const el = placeOf(d);
    post(
      MSG.PRESENCE,
      el && el.getClientRects().length ? { rect: rectOf(el), label: labelOf(el) } : { rect: null, fallback: !!d.fallback },
    );
  },
  [MSG.EDIT]: () => {
    if (st.selected) startEdit(st.selected);
  },
  [MSG.NAV]: (d) => {
    if (!st.selected?.isConnected) return select(null);
    const next = navLayer(d.dir);
    if (next) select(next, { scroll: true });
    else if (d.leave) select(null);
    else if (d.tab) post(MSG.NAV, { dir: d.dir });
  },
};

/** Listen to the Studio: only the parent window, from our own origin (javascript.md J6). */
export function listenStudio() {
  addEventListener('message', (e) => {
    if (e.source !== parent || e.origin !== location.origin) return;
    const d = e.data || {};
    if (Object.hasOwn(ON, d.type)) ON[d.type](d);
  });
}
