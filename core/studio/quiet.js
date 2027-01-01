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
  var SHOWN = Object.freeze({ DRAFT: "draft", ANSWERED: "answered" });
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
    COMMENT: "comment",
    /** Select a step of the path, or the component an element is part of (`data-i`: its layer). */
    STEP: "step"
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

  // core/studio/shared/paths.js
  var PATH = Object.freeze({
    /** The files of the design, its pages among them. */
    DESIGN_BASE: "/design/",
    /** The Design System page shown in its own frame. */
    SYSTEM_PAGE: "/__dfw/system.html",
    /** Server-Sent Events: `design`, `presence`, `comments`. */
    EVENTS: "/__dfw/events",
    MANIFEST: "/__dfw/api/manifest",
    STATE: "/__dfw/api/state",
    TOKENS: "/__dfw/api/tokens",
    COMPONENTS: "/__dfw/api/components",
    /** The addresses of the design's moving pictures (GET). */
    MOVING: "/__dfw/api/moving",
    COMMENTS: "/__dfw/api/comments",
    /** Hand every draft comment to the agent (POST). */
    COMMENTS_SEND: "/__dfw/api/comments/send",
    /** Whether a `dfw comments wait` listens for this project (GET). */
    LISTENING: "/__dfw/api/listening",
    SESSIONS: "/__dfw/api/sessions",
    SHOOT: "/__dfw/api/shoot",
    EDIT: "/__dfw/api/edit",
    UNDO: "/__dfw/api/undo"
  });
  var METHOD = Object.freeze({ GET: "GET", POST: "POST", PATCH: "PATCH" });

  // core/studio/shared/press.js
  var pressed = (el) => el.controls && (navigator.userActivation?.isActive ?? el.matches(":focus"));

  // core/studio/quiet/main.js
  var AUTOPLAY = "autoplay";
  var presents = window.name === PRESENTER;
  var acted = false;
  var loud = () => presents && acted;
  var mayPlay = (el) => loud() || presents && (el.muted || el.volume === 0);
  var refused = () => Promise.reject(new DOMException("dfw Studio: nothing plays here before a click.", "NotAllowedError"));
  var known = /* @__PURE__ */ new WeakSet();
  var scripted = /* @__PURE__ */ new WeakMap();
  function stop(e) {
    const el = (
      /** @type {HTMLMediaElement} */
      e.currentTarget
    );
    const told = e.type === "volumechange" ? scripted.get(el) || 0 : 0;
    if (told) scripted.set(el, told - 1);
    if (el.paused || mayPlay(el)) return;
    if (presents && !told && pressed(el)) return window.__dfwQuiet?.acted();
    el.pause();
    if (!presents && el instanceof HTMLVideoElement) el.load();
  }
  function listen(el) {
    if (known.has(el)) return;
    known.add(el);
    for (const type of ["play", "playing", "volumechange"]) el.addEventListener(type, stop);
  }
  function mayStart(el) {
    if (!(el instanceof HTMLMediaElement)) return true;
    listen(el);
    return mayPlay(el);
  }
  function calm(n) {
    if (n.nodeType !== 1 && n.nodeType !== 11) return;
    const top = (
      /** @type {Element} */
      n
    );
    for (const el of [top, ...top.querySelectorAll("*")]) {
      if (!mayStart(el) && el.hasAttribute(AUTOPLAY)) el.removeAttribute(AUTOPLAY);
      if (el.shadowRoot) watch(el.shadowRoot);
    }
  }
  function watch(root) {
    if (known.has(root)) return;
    known.add(root);
    new MutationObserver((changes) => {
      for (const c of changes) {
        if (c.type === "attributes") calm(c.target);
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
    const isAutoplay = (name) => String(name).toLowerCase() === AUTOPLAY;
    media.play = function() {
      return mayStart(this) ? play.call(this) : refused();
    };
    const own = Object.getOwnPropertyDescriptor(media, AUTOPLAY);
    Object.defineProperty(media, AUTOPLAY, {
      ...own,
      set(on) {
        own?.set?.call(this, on && mayStart(this));
      }
    });
    for (const name of ["muted", "volume"]) {
      const sound = Object.getOwnPropertyDescriptor(media, name);
      Object.defineProperty(media, name, {
        ...sound,
        set(value) {
          listen(this);
          const before = sound?.get?.call(this);
          sound?.set?.call(this, value);
          if (sound?.get?.call(this) !== before) scripted.set(this, (scripted.get(this) || 0) + 1);
        }
      });
    }
    element.setAttribute = function(name, value) {
      if (!isAutoplay(name) || mayStart(this)) setAttribute.call(this, name, value);
    };
    element.toggleAttribute = function(name, force) {
      const adds = force ?? !this.hasAttribute(name);
      if (isAutoplay(name) && adds && !mayStart(this)) return false;
      return toggleAttribute.call(this, name, adds);
    };
    const inner = Object.getOwnPropertyDescriptor(element, "innerHTML");
    Object.defineProperty(element, "innerHTML", {
      ...inner,
      set(html) {
        inner?.set?.call(this, html);
        calm(this);
      }
    });
    Node.prototype.cloneNode = function(deep) {
      const copy = cloneNode.call(this, deep);
      calm(copy);
      return copy;
    };
    element.attachShadow = function(init) {
      const root = attachShadow.call(this, init);
      watch(root);
      return root;
    };
    watch(document);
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
