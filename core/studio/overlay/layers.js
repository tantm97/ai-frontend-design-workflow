// @ts-check
// Layers: the tree of the elements that mean something (target.js isLayer), down into the components,
// as the Studio's Layers pane shows it; the path to an element, and moves from one to the next.
import { st } from './state.js';
import { isLayer, isTool, isUi, labelOf } from './target.js';
import { NAV_DIR } from '#studio/shared/enums.js';

/**
 * @typedef {{ i: number, id: string | null, comp: string | null, variant: string | null, size: string | null, tag: string,
 *   name: string, hidden: boolean, children: LayerNode[] }} LayerNode
 */

/** More layers than this are not listed: a page of that size is no screen. */
const MAX_LAYERS = 8000;

/** Walk the body. @returns {LayerNode[]} */
export function buildLayers() {
  st.layerEls = [];
  st.layerNode = new Map();
  const walk = (/** @type {Element} */ el, /** @type {LayerNode[]} */ out, /** @type {HTMLElement | null} */ parentNode) => {
    for (const c of /** @type {HTMLCollectionOf<HTMLElement>} */ (el.children)) {
      if (isUi(c) || isTool(c) || /^(SCRIPT|STYLE|TEMPLATE|LINK|META|NOSCRIPT)$/.test(c.tagName)) continue;
      if (st.layerEls.length > MAX_LAYERS) return;
      if (isLayer(c)) {
        /** @type {LayerNode} */
        const node = {
          i: st.layerEls.length,
          id: c.dataset.dfwId || null,
          comp: c.dataset.dfwComponent || null,
          variant: c.dataset.dfwVariant || null,
          size: c.dataset.dfwSize || null,
          tag: c.tagName.toLowerCase(),
          name: labelOf(c),
          hidden: c.getClientRects().length === 0,
          children: [],
        };
        st.layerEls.push(c);
        st.layerNode.set(c, { node, parent: parentNode });
        out.push(node);
        if (node.tag !== 'svg') walk(c, node.children, c);
      } else walk(c, out, parentNode);
    }
  };
  /** @type {LayerNode[]} */
  const tree = [];
  if (document.body) walk(document.body, tree, null);
  return tree;
}

/** Build the layers when there are none yet, or when the page changed under them. */
function needLayers(/** @type {Element} */ el) {
  if (!st.layerEls.length || (!st.layerNode.has(el) && isLayer(el))) buildLayers();
}

/**
 * The way from the page down to an element: the layers around it, outermost first, and itself.
 * @param {HTMLElement} el
 * @returns {{ i: number | null, label: string, comp: string | null, id: string | null }[]} `i` is null for an element that is no layer
 */
export function pathTo(el) {
  needLayers(el);
  const steps = [];
  for (let n = st.layerNode.has(el) ? el : layerAncestor(el); n; n = st.layerNode.get(n).parent)
    steps.unshift({ i: st.layerNode.get(n).node.i, label: labelOf(n), comp: n.dataset.dfwComponent || null, id: n.dataset.dfwId || null });
  if (!st.layerNode.has(el) && el !== document.body) steps.push({ i: null, label: labelOf(el), comp: null, id: null });
  return steps;
}

/** @returns {any} */
function layerAncestor(/** @type {Element} */ el) {
  for (let n = el.parentElement; n && n !== document.body; n = n.parentElement) if (st.layerNode.has(n)) return n;
  return null;
}

/**
 * The layer an arrow key moves to from the selection: up = parent, down = first child, left/right =
 * previous/next sibling. Null when there is none.
 * @param {string} dir
 * @returns {HTMLElement | null}
 */
export function navLayer(dir) {
  const selected = st.selected;
  needLayers(selected);
  const cur = st.layerNode.has(selected) ? selected : layerAncestor(selected);
  if (!cur) return null;
  const meta = st.layerNode.get(cur);
  const sibs = meta.parent
    ? st.layerNode.get(meta.parent).node.children
    : [...st.layerNode.values()].filter((x) => !x.parent).map((x) => x.node);
  const idx = sibs.findIndex((/** @type {LayerNode} */ n) => st.layerEls[n.i] === cur);
  let next = null;
  if (dir === NAV_DIR.UP) next = cur !== selected ? cur : meta.parent;
  else if (dir === NAV_DIR.DOWN) next = meta.node.children[0] ? st.layerEls[meta.node.children[0].i] : null;
  else if (dir === NAV_DIR.LEFT) next = sibs[idx - 1] ? st.layerEls[sibs[idx - 1].i] : null;
  else if (dir === NAV_DIR.RIGHT) next = sibs[idx + 1] ? st.layerEls[sibs[idx + 1].i] : null;
  return next;
}
