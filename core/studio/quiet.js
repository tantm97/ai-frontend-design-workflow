// GENERATED from core/studio/quiet/ by scripts/build-overlay.mjs: edit the modules there, then run npm run build:overlay.
(() => {
  // core/studio/shared/enums.js
  var MODE = Object.freeze({
    SELECT: "select",
    HAND: "hand",
    COMMENT: "comment",
    INTERACT: "interact",
    /** Presenter only: click through the prototype. */
    PRESENT: "present"
  });
  var PRESENTER = "__present";
  var STATUS = Object.freeze({
    OPEN: "open",
    ACKNOWLEDGED: "acknowledged",
    REOPENED: "reopened",
    FIXED: "fixed",
    RESOLVED: "resolved",
    DISMISSED: "dismissed"
  });
  var COMMENT_FILTER = Object.freeze({ ACTIVE: "active", FIXED: "fixed", CLOSED: "closed", ALL: "all" });
  var PIN_FILTER = Object.freeze({ ACTIVE: "active", ALL: "all", OFF: "off" });
  var TAB = Object.freeze({ INSPECT: "inspect", COMMENTS: "comments" });
  var SECTION_KIND = Object.freeze({ BREAKPOINT: "breakpoint", VARIANTS: "variants", STATES: "states", CUSTOM: "custom" });
  var IDEA_STATUS = Object.freeze({ CHOSEN: "chosen", SET_ASIDE: "set-aside" });
  var IDEA_ASK = Object.freeze({ CHOOSE: "choose", OTHER: "other" });
  var IDEA_VIEW = Object.freeze({ COMPARE: "compare", CANVAS: "canvas" });
  var UI_ACTION = Object.freeze({
    MASTER: "master",
    EDIT_TEXT: "edit-text",
    LAYOUT_RESET: "layout-reset",
    COMMENT: "comment"
  });
  var INSTANCE_FIELD = Object.freeze({ VARIANT: "variant", SIZE: "size", PROP: "prop" });
  var EDIT_OP = Object.freeze({
    TEXT: "text",
    PROP: "prop",
    VARIANT: "variant",
    SIZE: "size",
    SPACING: "spacing",
    LAYOUT: "layout",
    MOVE: "move"
  });
  var LAYOUT_PROP = Object.freeze({ GRID_COLUMN: "grid-column", WIDTH: "width", MIN_HEIGHT: "min-height" });
  var LAYOUT_KEY = Object.freeze({ RESET: "reset" });
  var DROP = Object.freeze({ BEFORE: "before", AFTER: "after", INSIDE: "inside" });
  var PHASE = Object.freeze({ START: "start", MOVE: "move", END: "end", DOWN: "down", UP: "up" });
  var AGENT_PHASE = Object.freeze({ EDITING: "editing", CHANGED: "changed" });
  var NAV_DIR = Object.freeze({ UP: "up", DOWN: "down", LEFT: "left", RIGHT: "right" });
  var LISTENER = Object.freeze({ LISTENING: "listening", WORKING: "working", OFF: "off" });
  var KEY = Object.freeze({
    ESCAPE: "Escape",
    ENTER: "Enter",
    SPACE: " ",
    UP: "ArrowUp",
    DOWN: "ArrowDown",
    LEFT: "ArrowLeft",
    RIGHT: "ArrowRight",
    HOME: "Home",
    END: "End",
    HELP: "?",
    TAB: "Tab"
  });

  // core/studio/quiet/main.js
  var AUTOPLAY = "autoplay";
  var presents = window.name === PRESENTER;
  var acted = false;
  var loud = () => presents && acted;
  var mayPlay = (el) => loud() || presents && (el.muted || el.volume === 0);
  var refused = () => Promise.reject(new DOMException("dfw Studio: nothing plays here before a click.", "NotAllowedError"));
  function quietElements() {
    const media = HTMLMediaElement.prototype;
    const { play } = media;
    media.play = function() {
      return mayPlay(this) ? play.call(this) : refused();
    };
    const own = Object.getOwnPropertyDescriptor(media, AUTOPLAY);
    Object.defineProperty(media, AUTOPLAY, {
      ...own,
      set(on) {
        own?.set?.call(this, on && mayPlay(this));
      }
    });
    const calm = (n) => {
      if (n.nodeType !== 1) return;
      const el = (
        /** @type {Element} */
        n
      );
      for (const m of [el, ...el.querySelectorAll("audio, video")])
        if (m instanceof HTMLMediaElement && m.hasAttribute(AUTOPLAY) && !mayPlay(m)) m.removeAttribute(AUTOPLAY);
    };
    new MutationObserver((changes) => {
      for (const c of changes) {
        if (c.type === "attributes") calm(c.target);
        else c.addedNodes.forEach(calm);
      }
    }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: [AUTOPLAY] });
    const stop = (e) => {
      const el = e.target;
      if (!(el instanceof HTMLMediaElement) || el.paused || mayPlay(el)) return;
      el.pause();
      if (!presents && el instanceof HTMLVideoElement) el.load();
    };
    for (const type of ["play", "playing", "volumechange"]) document.addEventListener(type, stop, true);
  }
  var waiting = /* @__PURE__ */ new Set();
  var quiet = (Base) => class extends Base {
    constructor(options) {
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
      return new Promise(() => {
      });
    }
  };
  function quietContexts() {
    const win = (
      /** @type {any} */
      window
    );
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
      }
    };
  }
})();
