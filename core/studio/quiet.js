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

  // core/studio/shared/page.js
  function presented() {
    try {
      for (let w = (
        /** @type {Window} */
        window
      ); ; w = w.parent) {
        if (w.name === PRESENTER) return true;
        if (w === w.parent) return false;
      }
    } catch {
      return false;
    }
  }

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

  // core/studio/quiet/figures.js
  var LOST = "data-dfw-lost";
  var COPIES = 120;
  var COPY_MS = 500;
  var DRAWS = [
    "clear",
    "drawArrays",
    "drawElements",
    "drawArraysInstanced",
    "drawElementsInstanced",
    "drawRangeElements",
    "blitFramebuffer"
  ];
  var figures = /* @__PURE__ */ new WeakMap();
  var sheet = new CSSStyleSheet();
  var count = 0;
  function drawn(context) {
    const { canvas } = context;
    if (!(canvas instanceof HTMLCanvasElement) || context.isContextLost()) return;
    let figure = figures.get(canvas);
    if (!figure) {
      figure = { picture: document.createElement("canvas"), drew: 0, copied: 0, copies: 0, due: false, url: "", n: ++count };
      figures.set(canvas, figure);
      canvas.addEventListener("webglcontextlost", () => standIn(canvas));
      canvas.addEventListener("webglcontextrestored", () => canvas.removeAttribute(LOST));
    }
    const now = performance.now();
    if (now - figure.drew >= COPY_MS) figure.copies = 0;
    figure.drew = now;
    if (figure.due || figure.copies >= COPIES && now - figure.copied < COPY_MS) return;
    figure.copies++;
    figure.copied = now;
    figure.due = true;
    const { picture } = figure;
    queueMicrotask(() => {
      figure.due = false;
      if (context.isContextLost() || !canvas.width || !canvas.height) return;
      [picture.width, picture.height] = [canvas.width, canvas.height];
      picture.getContext("2d")?.drawImage(canvas, 0, 0);
    });
  }
  function standIn(canvas) {
    const figure = figures.get(canvas);
    figure?.picture.toBlob((blob) => {
      if (!blob) return;
      if (figure.url) URL.revokeObjectURL(figure.url);
      figure.url = URL.createObjectURL(blob);
      const root = (
        /** @type {Document | ShadowRoot} */
        canvas.getRootNode()
      );
      if (!root.adoptedStyleSheets?.includes(sheet)) root.adoptedStyleSheets?.push(sheet);
      sheet.insertRule(
        `canvas[${LOST}="${figure.n}"]{background:url("${figure.url}") 0 0/100% 100% no-repeat!important;object-position:-99999px 0!important}`,
        sheet.cssRules.length
      );
      canvas.setAttribute(LOST, String(figure.n));
    });
  }
  function watch(type) {
    for (const name of DRAWS) {
      const draw2 = type && Object.getOwnPropertyDescriptor(type.prototype, name);
      if (!draw2) continue;
      Object.defineProperty(type.prototype, name, {
        ...draw2,
        value(...args) {
          draw2.value.apply(this, args);
          drawn(this);
        }
      });
    }
  }
  function keepFigures() {
    watch(window.WebGLRenderingContext);
    watch(window.WebGL2RenderingContext);
  }

  // core/studio/quiet/hold.js
  var EVERY_MS = 1e3;
  var SHORT_MS = 250;
  var BURST = 180;
  var BURST_MS = 3e3;
  var FIRST_ID = 2 ** 30;
  var own = {
    requestAnimationFrame: window.requestAnimationFrame?.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame?.bind(window),
    setTimeout: window.setTimeout.bind(window),
    clearTimeout: window.clearTimeout.bind(window),
    setInterval: window.setInterval.bind(window),
    clearInterval: window.clearInterval.bind(window)
  };
  var holding = false;
  var lastId = FIRST_ID;
  function run(work) {
    try {
      work();
    } catch (e) {
      reportError(e);
    }
  }
  function turns(again) {
    let left = BURST;
    let began = 0;
    let asked = false;
    let ticks = false;
    const refill = () => {
      left = BURST;
      began = 0;
    };
    const tick = () => {
      ticks = asked;
      if (!asked) refill();
      else {
        asked = false;
        own.setTimeout(tick, EVERY_MS);
        again();
      }
    };
    return {
      refill,
      /** Whether the one who asks may go now. */
      take() {
        asked = true;
        if (!ticks) {
          ticks = true;
          own.setTimeout(tick, EVERY_MS);
        }
        const now = window.performance.now();
        began || (began = now);
        if (left) left--;
        else if (now - began > BURST_MS) return false;
        return true;
      }
    };
  }
  var frames = /* @__PURE__ */ new Map();
  var drawing = 0;
  var draw = () => {
    if (frames.size) drawing || (drawing = own.requestAnimationFrame(onFrame));
  };
  var frameTurns = turns(draw);
  function onFrame(now) {
    drawing = 0;
    for (const id of [...frames.keys()]) {
      const callback = frames.get(id);
      frames.delete(id);
      if (callback) run(() => callback(now));
    }
  }
  function requestFrame(callback) {
    if (typeof callback !== "function") return own.requestAnimationFrame(callback);
    frames.set(++lastId, callback);
    if (!drawing && (!holding || frameTurns.take())) draw();
    return lastId;
  }
  var timers = /* @__PURE__ */ new Map();
  var due = /* @__PURE__ */ new Set();
  var start = (t) => {
    t.timer = /** @type {any} */
    (t.repeats ? own.setInterval : own.setTimeout)(() => onTime(t), t.delay);
  };
  function onTime(t) {
    if (holding && (!timerTurns.take() || due.size)) {
      if (t.repeats) own.clearInterval(t.timer);
      due.add(t);
      return;
    }
    if (!t.repeats) timers.delete(t.id);
    t.work();
  }
  function runDue() {
    for (const t of [...due]) {
      if (!due.delete(t)) continue;
      if (t.repeats) start(t);
      else timers.delete(t.id);
      run(t.work);
    }
  }
  var timerTurns = turns(runDue);
  var setter = (repeats) => function(work, delay, ...args) {
    if (typeof work !== "function" || Number(delay) >= SHORT_MS) return (repeats ? own.setInterval : own.setTimeout)(work, delay, ...args);
    const t = { id: ++lastId, work: () => work.apply(window, args), delay, repeats, timer: 0 };
    timers.set(t.id, t);
    start(t);
    return t.id;
  };
  function clear(id) {
    const t = timers.get(Number(id));
    if (!t) return own.clearTimeout(id);
    own.clearTimeout(t.timer);
    timers.delete(t.id);
    due.delete(t);
  }
  function holdLoops() {
    const cancelFrame = (id) => void frames.delete(Number(id));
    Object.assign(window, {
      requestAnimationFrame: requestFrame,
      cancelAnimationFrame: cancelFrame,
      webkitRequestAnimationFrame: requestFrame,
      webkitCancelAnimationFrame: cancelFrame,
      setTimeout: setter(false),
      setInterval: setter(true),
      clearTimeout: clear,
      clearInterval: clear
    });
    return {
      own,
      /** Whether the loops of the page are held from now on. */
      hold(on) {
        if (holding === on) return;
        holding = on;
        frameTurns.refill();
        timerTurns.refill();
        if (on) return;
        draw();
        runDue();
      }
    };
  }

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
      if (el.shadowRoot) watch2(el.shadowRoot);
    }
  }
  function watch2(root) {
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
    const own2 = Object.getOwnPropertyDescriptor(media, AUTOPLAY);
    Object.defineProperty(media, AUTOPLAY, {
      ...own2,
      set(on) {
        own2?.set?.call(this, on && mayStart(this));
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
      watch2(root);
      return root;
    };
    watch2(document);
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
    const inCanvas = !presented();
    if (inCanvas) keepFigures();
    window.__dfwQuiet = {
      ...inCanvas ? holdLoops() : {},
      acted() {
        if (loud() || !presents) return;
        acted = true;
        for (const context of waiting) context.resume();
        waiting.clear();
      }
    };
  }
})();
