// @ts-check
// Keeps the sound and film of a design quiet in the Studio. It is the first script of a page that
// has any, so nothing the page does comes before it. In the canvas nothing plays: many frames show
// the page at once, and none of them is the one the person listens to. In the presenter the page
// plays as in a browser that has not met the person yet: a film without sound may start by itself,
// everything else waits for a click in the page (the click that opened the presenter is none).
// Opened in a tab of its own, a page is left to the browser. In the canvas it also lets the loops of
// the page be held while its frame rests (hold.js).
// Bundled into core/studio/quiet.js (one classic script) by scripts/build-overlay.mjs.
import { PRESENTER } from '#studio/shared/enums.js';
import { presented } from '#studio/shared/page.js';
import { PATH } from '#studio/shared/paths.js';
import { pressed } from '#studio/shared/press.js';
import { keepFigures } from './figures.js';
import { holdLoops } from './hold.js';

const AUTOPLAY = 'autoplay';
const presents = window.name === PRESENTER;
/** The person used the presented page (overlay/media.js says it: a click that places a comment is none). */
let acted = false;
const loud = () => presents && acted;
const mayPlay = (/** @type {HTMLMediaElement} */ el) => loud() || (presents && (el.muted || el.volume === 0));

/** What the browser itself answers when a page may not play yet. */
const refused = () => Promise.reject(new DOMException('dfw Studio: nothing plays here before a click.', 'NotAllowedError'));

/** Elements that are listened to, and shadow roots that are watched. */
const known = new WeakSet();

/** How many changes of its sound by a script an element has still to tell: no press on the controls. */
const scripted = new WeakMap();

/** What no call of the page starts: the browser's own controls, a silent film that is given its sound. */
function stop(/** @type {Event} */ e) {
  const el = /** @type {HTMLMediaElement} */ (e.currentTarget);
  const told = e.type === 'volumechange' ? scripted.get(el) || 0 : 0;
  if (told) scripted.set(el, told - 1);
  if (el.paused || mayPlay(el)) return;
  // No script starts a sound here, and an autoplay is taken away: this was the person.
  if (presents && !told && pressed(el)) return window.__dfwQuiet?.acted();
  el.pause();
  if (!presents && el instanceof HTMLVideoElement) el.load(); // shows its poster again
}

/** Listen to `el` itself: one that is in no document, or in a shadow root, tells nobody else. */
function listen(/** @type {HTMLMediaElement} */ el) {
  if (known.has(el)) return;
  known.add(el);
  for (const type of ['play', 'playing', 'volumechange']) el.addEventListener(type, stop);
}

/** Whether `el` may be told to start by itself. */
function mayStart(/** @type {Element} */ el) {
  if (!(el instanceof HTMLMediaElement)) return true;
  listen(el);
  return mayPlay(el);
}

/** Quiet `n` and everything in it. */
function calm(/** @type {Node} */ n) {
  if (n.nodeType !== 1 && n.nodeType !== 11) return;
  const top = /** @type {Element} */ (n);
  for (const el of [top, ...top.querySelectorAll('*')]) {
    if (!mayStart(el) && el.hasAttribute(AUTOPLAY)) el.removeAttribute(AUTOPLAY);
    if (el.shadowRoot) watch(el.shadowRoot);
  }
}

/** Quiet what comes into `root`: before it has any data, so it has not begun. */
function watch(/** @type {Document | ShadowRoot} */ root) {
  if (known.has(root)) return;
  known.add(root);
  new MutationObserver((changes) => {
    for (const c of changes) {
      if (c.type === 'attributes') calm(c.target);
      else c.addedNodes.forEach(calm);
    }
  }).observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: [AUTOPLAY] });
  if (root !== document) calm(root);
}

function quietElements() {
  const media = HTMLMediaElement.prototype;
  const element = Element.prototype;
  const { play } = media;
  const { setAttribute, toggleAttribute, attachShadow } = element;
  const { cloneNode } = Node.prototype;
  const isAutoplay = (/** @type {string} */ name) => String(name).toLowerCase() === AUTOPLAY;
  media.play = function () {
    return mayStart(this) ? play.call(this) : refused();
  };
  const own = Object.getOwnPropertyDescriptor(media, AUTOPLAY);
  Object.defineProperty(media, AUTOPLAY, {
    ...own,
    set(/** @type {boolean} */ on) {
      own?.set?.call(this, on && mayStart(this));
    },
  });
  for (const name of ['muted', 'volume']) {
    const sound = Object.getOwnPropertyDescriptor(media, name);
    Object.defineProperty(media, name, {
      ...sound,
      set(/** @type {any} */ value) {
        listen(this);
        const before = sound?.get?.call(this);
        sound?.set?.call(this, value);
        if (sound?.get?.call(this) !== before) scripted.set(this, (scripted.get(this) || 0) + 1);
      },
    });
  }
  element.setAttribute = function (name, value) {
    if (!isAutoplay(name) || mayStart(this)) setAttribute.call(this, name, value);
  };
  element.toggleAttribute = function (name, force) {
    const adds = force ?? !this.hasAttribute(name);
    if (isAutoplay(name) && adds && !mayStart(this)) return false;
    return toggleAttribute.call(this, name, adds);
  };
  // Made in one piece, and perhaps never put into the page.
  const inner = Object.getOwnPropertyDescriptor(element, 'innerHTML');
  Object.defineProperty(element, 'innerHTML', {
    ...inner,
    set(/** @type {string} */ html) {
      inner?.set?.call(this, html);
      calm(this);
    },
  });
  Node.prototype.cloneNode = function (deep) {
    const copy = cloneNode.call(this, deep);
    calm(copy);
    return copy;
  };
  // A closed one is seen here only.
  element.attachShadow = function (init) {
    const root = attachShadow.call(this, init);
    watch(root);
    return root;
  };
  watch(document);
}

/** @type {Set<AudioContext>} contexts that would sound now, were it allowed */
const waiting = new Set();

/** `Base`, whose contexts stand still until the page may sound. */
const quiet = (/** @type {typeof AudioContext} */ Base) =>
  class extends Base {
    constructor(/** @type {AudioContextOptions | undefined} */ options) {
      super(options);
      if (!loud()) {
        waiting.add(this);
        super.suspend();
      }
    }
    suspend() {
      waiting.delete(this);
      return super.suspend();
    }
    resume() {
      if (loud()) return super.resume();
      waiting.add(this);
      return new Promise(() => {}); // settles in no browser before the page is used
    }
  };

function quietContexts() {
  const win = /** @type {any} */ (window);
  if (win.AudioContext) win.AudioContext = quiet(win.AudioContext);
  if (win.webkitAudioContext) win.webkitAudioContext = quiet(win.webkitAudioContext);
  const speech = window.speechSynthesis;
  if (!speech) return;
  const speak = speech.speak.bind(speech);
  speech.speak = (said) => {
    if (loud()) speak(said);
  };
}

/** Whether a tab of its own shows the page, or the one it is a frame of. */
function ownTab() {
  if (window.parent === window) return true;
  try {
    return window.top?.location.pathname.startsWith(PATH.DESIGN_BASE);
  } catch {
    return false;
  }
}

if (!ownTab() && !window.__dfwQuiet) {
  quietElements();
  quietContexts();
  const inCanvas = !presented();
  if (inCanvas) keepFigures();
  window.__dfwQuiet = {
    ...(inCanvas ? holdLoops() : {}),
    acted() {
      if (loud() || !presents) return;
      acted = true;
      for (const context of waiting) context.resume();
      waiting.clear();
    },
  };
}
