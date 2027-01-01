// @ts-check
// A browser keeps only so many WebGL contexts in a tab (Chrome 16), and takes the oldest away when a
// new one comes: with many such screens in the canvas, the first ones would be empty. So what a
// figure drew last is kept as a picture, and stands in its place when its context is gone.

/** The mark on a canvas whose picture stands in for it: the number of its rule. */
const LOST = 'data-dfw-lost';
/** A figure that goes on is copied this often. */
const COPY_MS = 500;
const DRAWS = [
  'clear',
  'drawArrays',
  'drawElements',
  'drawArraysInstanced',
  'drawElementsInstanced',
  'drawRangeElements',
  'blitFramebuffer',
];

/** @type {WeakMap<HTMLCanvasElement, { picture: HTMLCanvasElement, at: number, url: string, n: number }>} */
const figures = new WeakMap();
const sheet = new CSSStyleSheet();
let count = 0;

/**
 * The page draws with `context`: copy its canvas when the script is done, before the browser clears
 * the buffer. A page goes on drawing when its context is gone, and that leaves nothing to copy.
 */
function drawn(/** @type {WebGLRenderingContext} */ context) {
  const { canvas } = context;
  if (!(canvas instanceof HTMLCanvasElement) || context.isContextLost()) return;
  let figure = figures.get(canvas);
  if (!figure) {
    figure = { picture: document.createElement('canvas'), at: -COPY_MS, url: '', n: ++count };
    figures.set(canvas, figure);
    canvas.addEventListener('webglcontextlost', () => standIn(canvas));
    canvas.addEventListener('webglcontextrestored', () => canvas.removeAttribute(LOST));
  }
  const now = performance.now();
  if (now - figure.at < COPY_MS) return;
  figure.at = now;
  const { picture } = figure;
  queueMicrotask(() => {
    if (context.isContextLost() || !canvas.width || !canvas.height) return;
    [picture.width, picture.height] = [canvas.width, canvas.height]; // empties it too
    picture.getContext('2d')?.drawImage(canvas, 0, 0);
  });
}

function standIn(/** @type {HTMLCanvasElement} */ canvas) {
  const figure = figures.get(canvas);
  figure?.picture.toBlob((blob) => {
    if (!blob) return;
    // The browser paints an empty canvas white: that goes out of the box, and the background is seen.
    if (figure.url) URL.revokeObjectURL(figure.url);
    figure.url = URL.createObjectURL(blob);
    const root = /** @type {Document | ShadowRoot} */ (canvas.getRootNode());
    if (!root.adoptedStyleSheets?.includes(sheet)) root.adoptedStyleSheets?.push(sheet);
    sheet.insertRule(
      `canvas[${LOST}="${figure.n}"]{background:url("${figure.url}") 0 0/100% 100% no-repeat!important;object-position:-99999px 0!important}`,
      sheet.cssRules.length,
    );
    canvas.setAttribute(LOST, String(figure.n));
  });
}

/** `type` whose drawing is seen, under each of its names. */
function watch(/** @type {typeof WebGLRenderingContext | typeof WebGL2RenderingContext | undefined} */ type) {
  for (const name of DRAWS) {
    const draw = type && Object.getOwnPropertyDescriptor(type.prototype, name);
    if (!draw) continue;
    Object.defineProperty(type.prototype, name, {
      ...draw,
      value(/** @type {any[]} */ ...args) {
        draw.value.apply(this, args);
        drawn(this);
      },
    });
  }
}

export function keepFigures() {
  watch(window.WebGLRenderingContext);
  watch(window.WebGL2RenderingContext);
}
