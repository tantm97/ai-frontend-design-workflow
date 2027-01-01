// @ts-check
// Shared state of the Studio and the small helpers every feature module uses: DOM lookup, local
// settings, the server API, the toast, and messages to the frames.
import { pageModel as modelOf, screenById as findScreen } from './model.js';
import { LIVE_BUDGET } from './schedule.js';
import { MODE, LISTENER, PRESENTER } from '#studio/shared/enums.js';
import { TEXT } from '#studio/shared/text.js';

/**
 * querySelector with a loose result type: the Studio's own markup (app.html) is known.
 * @param {string} s
 * @param {ParentNode} [el]
 * @returns {any}
 */
export const $ = (s, el = document) => el.querySelector(s);
/**
 * @param {string} s
 * @param {ParentNode} [el]
 * @returns {any[]}
 */
export const $$ = (s, el = document) => [...el.querySelectorAll(s)];

/** Per-viewer settings in localStorage (`dfw:<key>`); never fails (private windows, blocked storage). */
export const store = {
  /**
   * @param {string} k
   * @param {any} d
   */
  get(k, d) {
    try {
      const v = localStorage.getItem(`dfw:${k}`);
      return v == null ? d : JSON.parse(v);
    } catch {
      return d;
    }
  },
  /**
   * @param {string} k
   * @param {any} v
   */
  set(k, v) {
    try {
      localStorage.setItem(`dfw:${k}`, JSON.stringify(v));
    } catch {}
  },
};

/**
 * The Studio state (also `window.__dfwStudio`, for debugging and the e2e test).
 * @type {Record<string, any>}
 */
export const S = {
  agent: new Map(), // frame key -> what the agent is editing / just changed there
  agentLast: null,
  selfEditUntil: 0,
  manifest: null,
  pages: [],
  state: null,
  comments: [],
  listener: LISTENER.OFF, // LISTENER: a wait listens, the agent works on comments, or neither (GET /__dfw/api/listening)
  tokens: [],
  components: new Map(),
  page: null,
  mode: MODE.SELECT,
  cam: { x: 0, y: 0, z: 0.25 },
  cams: new Map(), // page id -> camera
  secBounds: new Map(), // page id -> [x, y, w, h] of its section on the canvas
  activeBps: store.get('bps3', null), // null = all
  activeStates: store.get('states3', null), // null = all
  fullHeight: store.get('full2', true), // frames grow to their content height by default; the toggle crops to the viewport
  theme: store.get('theme', ''),
  ideas: {}, // screen id -> the one idea the canvas shows of it (the Idea switch); none = all
  compare: false, // the overview of the ideas is open
  frames: new Map(), // key -> frame
  byWin: new Map(), // contentWindow -> frame
  liveBudget: LIVE_BUDGET, // most frame documents alive at once (the e2e test lowers it)
  rows: [],
  selKey: null, // selected frame
  sel: null, // selected element payload {key, ...}
  hover: null,
  walk: null, // ids of the screens the last walk went through, lit on the Flow page
  layers: null, // {key, tree, parents}
  layerOpen: new Map(),
  filter: 'active',
  selectedComment: null,
  pending: null,
  space: false,
  panning: null,
  zoomOnSelect: false,
  revealOnSelect: false, // a layer was picked in the Layers pane: pan to it when it is out of view
  // Comment pins on the canvas: 'active' (open + to verify), 'all' (also closed) or 'off'.
  pins: store.get('pins', 'active'),
  pop: null, // comment id shown in the pin popover
};

export const ALL = '__all';
export const PKEY = PRESENTER;
/**
 * Presenter state: a pseudo-frame shown full-window.
 * @type {Record<string, any>}
 */
export const P = {
  present: true,
  key: PKEY,
  open: false,
  loaded: false,
  pins: store.get('ppins', false),
  fit: store.get('pfit', true),
  scale: 1,
  screen: null,
  variant: null,
  bp: null,
  state: null,
  file: null,
  system: false,
  play: false, // opened by Play on the Flow page: the path, the places that lead on (play.js)
  pinRects: [],
};

export const viewport = $('#viewport');
export const world = $('#world');
export const hud = $('#hud');
/** The canvas element's client rect, cached until a resize. */
export const view = { /** @type {DOMRect | null} */ rect: null };
export const viewportRect = () => view.rect || (view.rect = viewport.getBoundingClientRect());

/**
 * JSON call to the Studio server; a non-2xx answer throws its `error`.
 * @param {string} path
 * @param {RequestInit} [opts]
 * @returns {Promise<any>}
 */
export async function api(path, opts = {}) {
  const res = await fetch(path, { headers: { 'Content-Type': 'application/json' }, ...opts });
  const data = await res.json();
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

/** @type {ReturnType<typeof setTimeout> | undefined} */
let toastTimer;
/** Show a short message at the bottom of the window. */
export function toast(/** @type {string} */ msg) {
  const t = $('#toast');
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), 3200);
}

/** The toolbar choices the page model depends on. */
export const viewContext = () => ({
  manifest: S.manifest,
  activeBps: S.activeBps,
  activeStates: S.activeStates,
  fullHeight: S.fullHeight,
  theme: S.theme,
  ideas: S.ideas,
});
export const pageModel = (/** @type {any} */ page) => modelOf(viewContext(), page);
export const screenById = (/** @type {string} */ id) => findScreen(S.manifest, id);
export const currentPage = () =>
  S.page === ALL ? { id: ALL, title: TEXT.label.allPages, screens: [], all: true } : S.pages.find((p) => p.id === S.page) || S.pages[0];

/**
 * Message to the overlay of a frame. Frames show /design/ and /__dfw/ pages of this Studio, so the
 * target origin is ours ('/'): a frame that navigated elsewhere gets nothing (javascript.md J6).
 * @param {any} f a frame, or the presenter
 * @param {Record<string, any>} msg
 */
export const post = (f, msg) => f?.iframe?.contentWindow?.postMessage(msg, '/');
export const postAll = (/** @type {Record<string, any>} */ msg) => S.frames.forEach((f) => f.loaded && post(f, msg));

/** Frames by key, including the presenter's pseudo-frame. */
export const frameByKey = (/** @type {string} */ k) => (k === PKEY ? (P.open ? P : null) : S.frames.get(k));
/** Frames whose chrome is visible right now: the presenter hides the canvas. */
export const visibleFrame = (/** @type {any} */ f) => !!f && (P.open ? f === P : !f.present);

/** A placeholder of `ui` that says which entry was not wired. */
const notWired = (/** @type {string} */ name) => () => {
  throw new Error(`ui.${name} is not wired (app start-up)`);
};

/**
 * Calls from a lower module to a higher one (the layer order is in tests/unit/imports.test.mjs):
 * the lower module calls `ui.<name>()`, and app.js fills this table at start-up. A call
 * before that throws, so a missing entry shows at once.
 */
export const ui = {
  /** @type {(...args: any[]) => any} */ applyCam: notWired('applyCam'), // canvas.js
  /** @type {(...args: any[]) => any} */ closeComposer: notWired('closeComposer'), // comments.js
  /** @type {(...args: any[]) => any} */ closePop: notWired('closePop'), // pins.js
  /** @type {(...args: any[]) => any} */ closePresent: notWired('closePresent'), // present.js
  /** @type {(...args: any[]) => any} */ commentActions: notWired('commentActions'), // comments.js
  /** @type {(...args: any[]) => any} */ endPlay: notWired('endPlay'), // play.js
  /** @type {(...args: any[]) => any} */ flash: notWired('flash'), // present.js
  /** @type {(...args: any[]) => any} */ loadPresent: notWired('loadPresent'), // present.js
  /** @type {(...args: any[]) => any} */ openPresent: notWired('openPresent'), // present.js
  /** @type {(...args: any[]) => any} */ placePop: notWired('placePop'), // pins.js
  /** @type {(...args: any[]) => any} */ playFrom: notWired('playFrom'), // play.js
  /** @type {(...args: any[]) => any} */ playLoads: notWired('playLoads'), // play.js
  /** @type {(...args: any[]) => any} */ renderComments: notWired('renderComments'), // comments.js
  /** @type {(...args: any[]) => any} */ renderIdeas: notWired('renderIdeas'), // ideas.js
  /** @type {(...args: any[]) => any} */ renderInspector: notWired('renderInspector'), // inspector.js
  /** @type {(...args: any[]) => any} */ renderLayers: notWired('renderLayers'), // layers.js
  /** @type {(...args: any[]) => any} */ selectFrame: notWired('selectFrame'), // frames.js
  /** @type {(...args: any[]) => any} */ setTab: notWired('setTab'), // comments.js
  /** @type {(...args: any[]) => any} */ showIdea: notWired('showIdea'), // ideas.js
  /** @type {(...args: any[]) => any} */ startChoice: notWired('startChoice'), // ideas.js
  /** @type {(...args: any[]) => any} */ zoomToFit: notWired('zoomToFit'), // canvas.js
  /** @type {(...args: any[]) => any} */ zoomToSection: notWired('zoomToSection'), // canvas.js
  /** @type {(...args: any[]) => any} */ zoomToSelection: notWired('zoomToSelection'), // canvas.js
};
