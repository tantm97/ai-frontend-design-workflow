// GENERATED from core/studio/rest/ by scripts/build-overlay.mjs: edit the modules there, then run npm run build:overlay.
var dfwRest = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

  // core/studio/rest/main.js
  var main_exports = {};
  __export(main_exports, {
    atRest: () => atRest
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

  // core/studio/shared/still.js
  var MOVES = "animate, animateTransform, animateMotion, animateColor, set";
  var KEYFRAMES = /@(-webkit-)?keyframes\b/i;
  var SVG = "http://www.w3.org/2000/svg";
  var REACHED = /^\s*([+-]?[\d.:]+(h|min|s|ms)?|[\w-]+\.(begin|end)([+-][\d.]+(h|min|s|ms)?)?)\s*$/;
  var ENDED = "*,*::before,*::after{animation-delay:-3600000s!important;animation-play-state:paused!important}";
  function leave(el) {
    const href = el.getAttribute("href") || el.getAttribute("xlink:href");
    const target = (
      /** @type {SVGElement | null} */
      /** @type {Element | null} */
      href ? el.ownerDocument.getElementById(href.slice(1)) : el.parentElement
    );
    const name = el.getAttribute("attributeName");
    if (!target || !name || !(el.getAttribute("begin") || "0").split(";").some((b) => REACHED.test(b))) return;
    const values = (el.getAttribute("values") || "").split(";").filter((v) => v.trim());
    const endless = [el.getAttribute("repeatCount"), el.getAttribute("repeatDur")].includes("indefinite");
    const stays = el.getAttribute("fill") === "freeze" || el.localName === "set" && !/\d/.test(el.getAttribute("dur") || "");
    let value = null;
    if (endless) value = el.getAttribute("from") ?? values[0];
    else if (stays) value = el.getAttribute("to") ?? values.at(-1);
    if (value == null) return;
    value = value.trim();
    if (el.localName === "animateTransform") {
      value = `${el.getAttribute("type") || "translate"}(${value})`;
      if (el.getAttribute("additive") === "sum") value = `${target.getAttribute(name) || ""} ${value}`.trim();
    }
    target.setAttribute(name, value);
    target.style?.setProperty(name, value, "important");
  }
  function stillSvg(source, Parser = DOMParser) {
    const doc = new Parser().parseFromString(source, "image/svg+xml");
    const root = doc.documentElement;
    if (!root || root.localName !== "svg" || doc.querySelector("parsererror")) return null;
    const moves = [...doc.querySelectorAll(MOVES)];
    const styled = KEYFRAMES.test(source);
    if (!moves.length && !styled) return null;
    for (const el of moves) leave(el);
    for (const el of moves) el.remove();
    if (styled) {
      const style = doc.createElementNS(SVG, "style");
      style.textContent = ENDED;
      root.append(style);
    }
    return root.outerHTML;
  }
  function isOwnSvg(src) {
    if (/^data:image\/svg/i.test(src)) return true;
    try {
      const url = new URL(src, location.href);
      return url.origin === location.origin && /\.svg$/i.test(url.pathname);
    } catch {
      return false;
    }
  }
  var textAt = (src) => new Promise((done) => {
    const asked = new XMLHttpRequest();
    asked.timeout = 2e3;
    asked.onloadend = () => done(asked.status === 200 || asked.status === 0 ? asked.responseText || "" : "");
    try {
      asked.open(METHOD.GET, src);
      asked.send();
    } catch {
      done("");
    }
  });
  async function stillCopy(src) {
    const still = stillSvg(await textAt(src));
    if (!still) return null;
    const url = URL.createObjectURL(new Blob([still], { type: "image/svg+xml" }));
    const image = new Image();
    image.src = url;
    try {
      await image.decode();
      return url;
    } catch {
      URL.revokeObjectURL(url);
      return null;
    }
  }
  function endOf(el) {
    try {
      const all = el.getStartTime() + el.getSimpleDuration() * (Number(el.getAttribute("repeatCount") || "1") || 0);
      return Number.isFinite(all) ? all : 0;
    } catch {
      return 0;
    }
  }
  function endSvg(svg) {
    if (!(svg instanceof SVGSVGElement) || svg.ownerSVGElement) return;
    const moves = (
      /** @type {SVGAnimationElement[]} */
      [...svg.querySelectorAll(MOVES)]
    );
    if (!moves.length) return;
    svg.pauseAnimations();
    svg.setCurrentTime(Math.max(1e-3, svg.getCurrentTime(), ...moves.map(endOf)));
    if (svg.getCurrentTime() === 0) moves.forEach(leave);
  }

  // core/studio/rest/main.js
  var PATIENCE = 2e3;
  var MARK = "data-dfw-rest";
  var PARTS = ["", "::before", "::after"];
  var ADDRESS = /url\("((?:[^"\\]|\\.)*)"\)/g;
  var once = (el, type) => new Promise((done) => {
    el.addEventListener(type, done, { once: true });
    el.addEventListener("error", done, { once: true });
    setTimeout(done, PATIENCE);
  });
  var frame = () => new Promise((done) => {
    requestAnimationFrame(done);
    setTimeout(done, 100);
  });
  async function shown(src) {
    const picture = new Image();
    picture.src = src;
    await Promise.race([picture.decode().catch(() => {
    }), new Promise((done) => setTimeout(done, PATIENCE))]);
  }
  async function atStart(el) {
    el.autoplay = false;
    el.pause();
    const named = el.currentSrc || el.getAttribute("src") || el.querySelector("source");
    if (!named || el.error || el.networkState === HTMLMediaElement.NETWORK_NO_SOURCE) return;
    const film = el instanceof HTMLVideoElement ? el : null;
    const again = !el.srcObject && !/^blob:/i.test(el.currentSrc);
    if (film && again && (el.played.length || el.currentTime > 0)) {
      if (!film.poster && el.preload === "none") el.preload = "auto";
      el.load();
    } else if (el.currentTime > 0) el.currentTime = 0;
    if (film?.poster) await shown(film.poster);
    if (el.preload === "none") return;
    if (film && !film.poster && el.readyState < 2) await once(el, "loadeddata");
    else if (el.readyState < 1) await once(el, "loadedmetadata");
  }
  var undo = () => {
  };
  async function drawings(all) {
    const copies = /* @__PURE__ */ new Map();
    const copyOf = (src) => {
      if (!isOwnSvg(src)) return Promise.resolve(null);
      const copy = copies.get(src) || stillCopy(src);
      copies.set(src, copy);
      return copy;
    };
    const found = [];
    for (const el of all) {
      const rules = [];
      if (el instanceof HTMLImageElement) {
        const src = el.currentSrc || el.src;
        if (isOwnSvg(src)) rules.push(copyOf(src).then((url) => url ? `{content:url("${url}")!important}` : ""));
      }
      for (const part of PARTS) {
        const own = getComputedStyle(el, part || null).backgroundImage;
        const names = [...own.matchAll(ADDRESS)].map((m) => m[1]).filter(isOwnSvg);
        if (!names.length) continue;
        const rule = Promise.all(names.map(copyOf)).then((urls) => {
          if (!urls.some(Boolean)) return "";
          const value = names.reduce((text, name, i) => urls[i] ? text.replace(name, String(urls[i])) : text, own);
          return `${part}{background-image:${value}!important}`;
        });
        rules.push(rule);
      }
      if (rules.length) found.push({ el, rules });
    }
    const sheet = new CSSStyleSheet();
    const roots = /* @__PURE__ */ new Set();
    let n = 0;
    for (const { el, rules } of found) {
      const ready = (await Promise.all(rules)).filter(Boolean);
      if (!ready.length) continue;
      el.setAttribute(MARK, String(++n));
      for (const rule of ready) sheet.insertRule(`[${MARK}="${n}"]${rule}`);
      roots.add(
        /** @type {Document | ShadowRoot} */
        el.getRootNode()
      );
    }
    for (const root of roots) root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
    undo = () => {
      for (const root of roots) root.adoptedStyleSheets = root.adoptedStyleSheets.filter((s) => s !== sheet);
      for (const { el } of found) el.removeAttribute(MARK);
      for (const copy of copies.values()) copy.then((url) => url && URL.revokeObjectURL(url));
    };
    return n > 0;
  }
  function* elements(root) {
    const roots = [root];
    for (const r of roots) {
      for (const el of r.querySelectorAll("*")) {
        if (el.shadowRoot) roots.push(el.shadowRoot);
        yield el;
      }
    }
  }
  async function rest() {
    undo();
    const all = [...elements(document)];
    for (const el of all) if (el.localName === "svg") endSvg(el);
    const media = all.filter((el) => el instanceof HTMLMediaElement);
    const [changed] = await Promise.all([drawings(all), ...media.map(atStart)]);
    if (!changed && !media.length) return;
    const controlled = media.filter((el) => el.controls);
    for (const el of controlled) el.controls = false;
    for (let i = 0; i < 2; i++) await frame();
    for (const el of controlled) el.controls = true;
    for (let i = 0; i < 2; i++) await frame();
  }
  var page = (
    /** @type {{ __dfwRest?: () => Promise<void> }} */
    /** @type {unknown} */
    window
  );
  var atRest = () => (page.__dfwRest || (page.__dfwRest = rest))();
  return __toCommonJS(main_exports);
})();
