// @ts-check
// Keeps the sound and film of a design quiet in the Studio. It is the first script of a page that
// has any, so nothing the page does comes before it. In the canvas nothing plays: many frames show
// the page at once, and none of them is the one the person listens to. In the presenter the page
// plays as in a browser that has not met the person yet: a film without sound may start by itself,
// everything else waits for a click in the page (the click that opened the presenter is none).
// Opened in a tab of its own, a page is left to the browser.
// Bundled into core/studio/quiet.js (one classic script) by scripts/build-overlay.mjs.
import { PRESENTER } from '#studio/shared/enums.js';

const AUTOPLAY = 'autoplay';
const presents = window.name === PRESENTER;
/** The person used the presented page (overlay/media.js says it: a click that places a comment is none). */
let acted = false;
const loud = () => presents && acted;
const mayPlay = (/** @type {HTMLMediaElement} */ el) => loud() || (presents && (el.muted || el.volume === 0));

/** What the browser itself answers when a page may not play yet. */
const refused = () => Promise.reject(new DOMException('dfw Studio: nothing plays here before a click.', 'NotAllowedError'));

function quietElements() {
  const media = HTMLMediaElement.prototype;
  const { play } = media;
  media.play = function () {
    return mayPlay(this) ? play.call(this) : refused();
  };
  const own = Object.getOwnPropertyDescriptor(media, AUTOPLAY);
  Object.defineProperty(media, AUTOPLAY, {
    ...own,
    set(/** @type {boolean} */ on) {
      own?.set?.call(this, on && mayPlay(this));
    },
  });
  const calm = (/** @type {Node} */ n) => {
    if (n.nodeType !== 1) return;
    const el = /** @type {Element} */ (n);
    for (const m of [el, ...el.querySelectorAll('audio, video')])
      if (m instanceof HTMLMediaElement && m.hasAttribute(AUTOPLAY) && !mayPlay(m)) m.removeAttribute(AUTOPLAY);
  };
  // Runs before the element has any data, so it has not begun.
  new MutationObserver((changes) => {
    for (const c of changes) {
      if (c.type === 'attributes') calm(c.target);
      else c.addedNodes.forEach(calm);
    }
  }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: [AUTOPLAY] });
  // The browser's own controls do not call play(), and a film that plays can be given its sound.
  const stop = (/** @type {Event} */ e) => {
    const el = e.target;
    if (!(el instanceof HTMLMediaElement) || el.paused || mayPlay(el)) return;
    el.pause();
    if (!presents && el instanceof HTMLVideoElement) el.load(); // shows its poster again
  };
  for (const type of ['play', 'playing', 'volumechange']) document.addEventListener(type, stop, true);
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

if (window.parent !== window && !window.__dfwQuiet) {
  quietElements();
  quietContexts();
  window.__dfwQuiet = {
    acted() {
      if (loud() || !presents) return;
      acted = true;
      for (const context of waiting) context.resume();
      waiting.clear();
    },
  };
}
