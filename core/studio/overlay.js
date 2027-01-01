// GENERATED from core/studio/overlay/ by scripts/build-overlay.mjs: edit the modules there, then run npm run build:overlay.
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

  // core/studio/overlay/state.js
  var st = {
    /** Studio tool: 'select', 'hand', 'comment', 'interact' or 'present'. */
    mode: (
      /** @type {import('../shared/enums.js').Mode} */
      MODE.SELECT
    ),
    /** The canvas zoom this frame is drawn at (the Studio sends it): 1 / zoom is one screen pixel here. */
    zoom: 1,
    /** @type {HTMLElement | null} */
    hoverEl: null,
    /** @type {{ x: number, y: number, exact: boolean } | null} the last pointer point in this frame (null: outside) */
    pointer: null,
    /** @type {HTMLElement | null} */
    selected: null,
    /** @type {{ el: HTMLElement, id: string, orig: string } | null} text edit in progress */
    editing: null,
    /** A middle-button drag pans the Studio canvas. */
    midPan: false,
    /** @type {TokenVar[]} */
    tokenVars: [],
    /** @type {{ key: string, maps: Record<string, Map<string, string[]>> } | null} */
    tokenCache: null,
    /** @type {HTMLElement[]} layer index -> element */
    layerEls: [],
    /** @type {Map<Element, { node: any, parent: HTMLElement | null }>} */
    layerNode: /* @__PURE__ */ new Map(),
    /** @type {({ id: string } & import('./target.js').Target)[]} comment pins of this frame */
    pins: [],
    /** @type {Map<string, HTMLElement | null>} the element of each pin, as it was last looked up */
    pinEls: /* @__PURE__ */ new Map(),
    /** @type {{ el: HTMLElement, word: string, box: DOMRect }[]} the marks on films, sounds and moving pictures (media.js), and what each is about */
    marks: [],
    /** Layout edits on (a design file) and the breakpoint scope they apply at. */
    layoutCfg: { enabled: false, scope: "" },
    /** @type {any} drag to reorder in progress: { el, x, y, active, drop, prevOpacity, prevPointer } */
    drag: null,
    /** @type {any} resize in progress: { el, axis, rect, x, y, grab, moved, pick, prop, list, prev } */
    resize: null,
    /** The click that ends a drag or a resize must not re-select (reset on the next mousedown). */
    suppressClick: false,
    /** @type {{ key: string, n: number, list: { name: string, var: string, px: number }[] } | null} */
    lengthCache: null
  };
  var post = (type, data = {}) => parent.postMessage({ type, ...data }, "/");
  var notWired = (name) => () => {
    throw new Error(`ui.${name} is not wired (app start-up)`);
  };
  var ui = {
    /** @type {(...args: any[]) => any} */
    editTarget: notWired("editTarget"),
    // edit.js
    /** @type {(...args: any[]) => any} */
    placeHandles: notWired("placeHandles")
    // layout.js
  };

  // core/studio/shared/text.js
  var plural = (n) => n === 1 ? "" : "s";
  var TEXT = Object.freeze({
    // Comments
    draftSaved: (n) => `Draft #${n} saved · press Send to AI when you are done.`,
    draftLabel: "Draft · not sent yet",
    sendButton: (drafts) => drafts ? `Send to AI (${drafts})` : "Send to AI",
    sentListening: (n) => `Sent ${n} comment${plural(n)} to the AI.`,
    sentWorking: (n) => `Sent ${n} comment${plural(n)}. The AI is still working on earlier comments; it gets these when it is done.`,
    sentQueued: "Saved and queued. The AI is not listening right now; it gets them with your next message.",
    noDrafts: "No drafts to send.",
    /** Markup: `<b>` names the state (studio-ui.md U1). */
    listeningHtml: "<b>The AI is listening.</b> Sent comments wake it at once.",
    workingHtml: "<b>The AI is working on your comments.</b> It listens again when it is done; new comments wait for it.",
    notListeningHtml: "<b>The AI is not listening.</b> Your comments are saved. Ask the AI to listen to Studio comments (or send any message) and they reach it at once.",
    /** What the Copy button puts on the clipboard, for the user to paste to the agent. */
    listenRequest: "Listen to my Studio comments.",
    copiedRequest: "Copied. Paste it to the AI.",
    copyFailed: (text) => `Could not copy. Send the AI: ${text}`,
    sentLabel: "Sent · waiting for the AI",
    answeredLabel: "Answered · your turn",
    receivedLabel: "Received by the AI",
    replyButton: "Reply",
    replyPlaceholder: "Your answer (sent to the AI at once)",
    agentWorking: (n) => `The AI is working on #${n}.`,
    agentFixed: (n) => `The AI fixed #${n}: please verify (Comments → To verify).`,
    agentAnswered: (n) => `The AI answered #${n}: your turn (Comments → To verify).`,
    newRound: "New review round started.",
    screenNotOnPage: "That screen is not on any page.",
    frameNotVisible: "That frame is not visible (check breakpoints and States).",
    statusLabel: Object.freeze({
      [STATUS.OPEN]: "Open · waiting for the AI",
      [STATUS.ACKNOWLEDGED]: "AI is working",
      [STATUS.REOPENED]: "Reopened · waiting for the AI",
      [STATUS.FIXED]: "Fixed · please verify",
      [STATUS.RESOLVED]: "Resolved",
      [STATUS.DISMISSED]: "Dismissed"
    }),
    resolveButton: "Looks right · resolve",
    settlesButton: "That settles it · resolve",
    settledInStudio: "The answer settles it.",
    reopenButton: "Not yet · reopen",
    dismissButton: "Dismiss",
    reopenAgainButton: "Reopen",
    verifiedInStudio: "Verified in studio.",
    reasonPlaceholder: "Why? (sent to the AI)",
    reasonSend: "Send",
    composerTarget: (where, target) => `${where} → ${target}`,
    // Ideas
    ideasTitle: "Which idea is the right one?",
    ideasChosenTitle: "The ideas",
    ideasLead: "Each one works in its own way. Try them, then choose one. Colours and type come after that, for the idea you choose.",
    ideasChosenLead: "You chose one. The others stay here, and you can still take another.",
    ideaKind: Object.freeze({ familiar: "Close to the usual", different: "Another way", bold: "Bold" }),
    ideaRecommended: "Recommended",
    ideaChosen: "Chosen",
    ideaNotChosen: "Not chosen",
    ideasNotChosen: (n) => `Not chosen (${n})`,
    ideasNew: (n) => n === 1 ? "1 new idea" : `${n} new ideas`,
    ideaSpecial: "What is special",
    ideaCost: "What it costs",
    ideaFits: "For whom",
    ideaChoose: "Choose this one",
    ideaTry: "Try it",
    ideaTryHint: (name) => `Try ${name} full-window`,
    ideaChooseHint: (name) => `Choose ${name}`,
    ideaNoteLabel: "Something to change, or to take from another idea? (optional)",
    ideaOtherTitle: "None of them yet?",
    ideaOtherChosenTitle: "Something else after all?",
    ideaOtherLead: "Combine two, or ask for other ones.",
    ideaOtherButton: "Ask for something else",
    ideaOtherLabel: "What do you like, and what is missing?",
    ideaOtherPlaceholder: "The room of the first with the talk of the second. Or: three other ones, calmer.",
    ideaSend: "Send to AI",
    /** The comment the AI gets; `note` is what the user wrote. */
    ideaChoice: (name, note) => `I choose the idea "${name}".${note ? ` ${note}` : ""}`,
    ideaOther: (note) => `About the ideas: ${note}`,
    ideaSent: (status) => `Your choice. ${status}`,
    ideaAsked: (status) => `Your answer. ${status}`,
    ideaAnswered: "The AI answered: read it below what you sent.",
    ideaAgentSays: "The AI says",
    ideaReplyLabel: "Your reply",
    ideaCompare: "Side by side",
    ideaCanvas: "All on the canvas",
    ideaOption: (name, status) => status ? `${name} (${status})` : name,
    themesLater: "Themes come after the idea: looks for the one you choose",
    ideasRow: "Ideas",
    ideasSub: (at) => `The other ideas at ${at}`,
    // Canvas and toolbar
    zoom: (z) => `${Math.round(z * 100)}%`,
    dims: (w, h) => `${Math.round(w)} × ${Math.round(h)}`,
    /** @param {boolean} all @param {string[]} on */
    fitWidth: "Fit width",
    allBreakpoints: "All breakpoints",
    breakpointCount: (n) => `${n} breakpoints`,
    manifestInferred: "manifest inferred",
    /** The product name when design.json names none. */
    defaultProduct: "Design Studio",
    // Canvas rows; `at` is a breakpoint name and width ("Desktop 1440")
    flowAt: (at) => `Shown at ${at}.`,
    atBreakpoint: (at) => `at ${at}`,
    variantsSub: (at) => `Alternatives at ${at}`,
    statesRow: (names) => `States (${names})`,
    statesSummary: (all, on) => `States: ${all ? "all" : !on.length ? "off" : on.length <= 2 ? on.join(", ") : on.length}`,
    // Pins
    pinTitle: (n, status) => `Comment #${n} · ${status}`,
    pinLabel: (n, text) => `Comment ${n}: ${text}`,
    pinsHidden: "Comment pins hidden (Shift+C shows them).",
    pinsAll: "Showing every pin, closed comments too.",
    pinsActive: "Showing pins of open and to-verify comments.",
    pinsMenu: Object.freeze({ active: "Pins: open", all: "Pins: all", off: "Pins: off" }),
    // Agent presence
    agentLabel: (editing, what, more) => `AI ${editing ? "is editing" : "changed"} ${what}${more}`.trim(),
    agentWholeFrame: "this frame",
    // Present
    nothingToPresent: "Nothing to present on this page.",
    noScreen: (id) => `No screen "${id}".`,
    linkNotAScreen: (to) => `Link target is not a screen in design.json: ${to}`,
    screenNotShown: (name) => `${name} is not shown with the current breakpoints.`,
    noFullscreen: "Fullscreen is not available here.",
    // Flow page
    flowGroup: "On its own: no link from the screens above",
    flowAlone: "Without links",
    /** What stands before the shared links: the screens that have them. */
    flowShared: (n, of) => n >= of ? "From every screen" : `From ${n} of ${of} screens`,
    flowSharedHint: (label, screen) => `${label ? `“${label}” leads` : "Leads"} to ${screen}. Not drawn from each screen.`,
    /** Under the name of a screen no line leads to. */
    flowFromMenu: "from the menu",
    flowBroken: (n) => `${n} broken link${plural(n)}`,
    flowBrokenLink: (label) => label ? `“${label}” leads to` : "leads to",
    flowNoScreen: "no such screen",
    flowLine: (from, to, labels) => [`${from} → ${to}`, ...labels].join("\n"),
    // Play
    play: "Play",
    playHint: (name) => `Click through the design from ${name}`,
    playFromHere: "Play from here",
    playHere: "You are here",
    playPlaces: (n) => `Go to (${n})`,
    playNoPlaces: "No link leads on",
    playSeen: "seen",
    playAuto: "Walk by itself",
    playPause: "Pause",
    playEnd: "The walk ends here: no link leads to a screen it has not seen.",
    // Screenshots
    shootCount: (n) => `${n} frame${plural(n)} · shown breakpoints/states`,
    allScreens: "All screens",
    shootButton: (n) => `Screenshot ${n}`,
    noScreenToShoot: "No screen to screenshot.",
    shooting: (n) => `Screenshotting ${n} screen${plural(n)}…`,
    shot: (ok, all, dir, failed) => `${ok}/${all} PNG saved${dir ? ` in ${dir}` : ""}${failed ? ` · failed: ${failed}` : ""}`,
    shootNeedsNewServer: 'Screenshot needs a newer Studio server: run "dfw studio stop" then "dfw studio start", and reload.',
    shootFailed: (why) => `Screenshot failed: ${why}`,
    // Edits
    saved: (label, file, line) => `${label ? `${label}. ` : ""}Saved to ${file}:${line}  (⌘Z to undo)`,
    noChange: "No change.",
    undid: (op, file) => `Undid ${op} edit in ${file}.`,
    onlyTextOnly: "Only text-only elements can be edited in place.",
    noText: "This element has no text to edit.",
    needsIdToEdit: "Give this element a data-dfw-id to edit it in place, or leave a comment.",
    // Layout edits (inside a frame)
    widthHandle: "Drag to resize the width (snaps to grid columns, size tokens or percentages). Alt+Shift+Left/Right. Double-click: back to auto",
    minHeightHandle: "Drag to set a min-height (snaps to spacing/size tokens). Alt+Shift+Up/Down. Double-click: back to auto",
    noSizeTokens: "No size tokens to snap to.",
    needsIdToMove: "Select an element with a data-dfw-id to move or resize it.",
    onlyFlexGridChildren: "Only children of a flex or grid container can be reordered.",
    alreadyFirst: "Already the first item.",
    alreadyLast: "Already the last item.",
    spanOf: (span, of) => `span ${span} / ${of}`,
    tokenSize: (name, px) => `${name} · ${px}px`,
    movedInto: (id) => `Moved into ${id}`,
    moved: (position, id) => `Moved ${position} ${id}`,
    resetToAuto: (prop) => prop ? `${prop} reset to auto` : "Size reset to auto",
    alreadyAt: (label) => `Already ${label}.`,
    elementNotFound: (what) => `Element ${what} not found in this frame.`,
    layoutConflict: (id, prop, by) => `Saved, but ${id} did not change: ${by ? `"${by}"` : "another rule"} still sets ${prop}${by === "style attribute" ? "" : " with higher priority"}. Remove ${prop} there (or ask the AI), then resize again.`,
    // Live review (in the running app)
    liveToggleTitle: (shortcut) => `Comment on an element${shortcut ? ` (${shortcut})` : ""}`,
    liveSent: (n) => `Sent to AI · comment #${n}`,
    liveNotSent: (why) => `Not sent: ${why}`,
    liveBarLabel: "dfw review",
    liveCommentLabel: "Comment for the AI",
    liveCommentPlaceholder: "What should change?",
    noSourceMap: (tag) => `${tag} (no source map: dfw inspector setup)`,
    /** Modifier key names of a shortcut label, on a Mac and elsewhere. */
    keyNames: Object.freeze({
      mac: Object.freeze({ ctrl: "Ctrl", alt: "Option", shift: "Shift", meta: "Cmd" }),
      other: Object.freeze({ ctrl: "Ctrl", alt: "Alt", shift: "Shift", meta: "Meta" })
    }),
    // Comments list and pins
    nothingHere: "Nothing here.",
    showOnCanvas: (n) => `Show comment #${n} on the canvas`,
    areaTarget: "(area)",
    openComments: "Open comments",
    // Frames and pages
    frameTitleHint: (title) => `${title} (double-click to present)`,
    openInNewTab: "Open in new tab",
    // Layers
    layersNoSelection: "Select a frame or an element to see its layers.",
    layersLoading: "Loading layers…",
    layersNone: "No layers (add data-dfw-id to elements).",
    /** A whole page, by the name of its shell. */
    wholePage: (name) => name ? `${name}, the whole page` : "the whole page",
    outOfSight: (name) => `${name} (scrolled out of sight)`,
    commentOn: (name, within) => within ? `${name}, in ${within}` : name,
    partOf: (name) => `part of ${name}`,
    stackLabel: "Select",
    selectIt: (name) => `Select ${name}`,
    pathLabel: "Where the selection is",
    // Inspector (markup: the caller puts it in innerHTML as is)
    inspectorHelpHtml: "Click a frame title to select a frame, click inside a frame to select an element, a click on the empty ground selects nothing. Double-click text to edit it. Press <kbd>?</kbd> for shortcuts.",
    /** @type {(folder: string) => string} */
    systemFrameHtml: (folder) => `Generated from ${folder}/system/ and the tokens. Edit masters in <code>${folder}/system/components/</code>.`,
    /** @param {string} scopeHtml the breakpoint scope, already escaped, or '' */
    layoutHelpHtml: (scopeHtml) => `Layout: drag to reorder among flex/grid siblings or into an empty flex/grid container (<kbd>Alt</kbd>+arrows); drag the handles to resize (<kbd>Alt</kbd><kbd>Shift</kbd>+arrows), snapped to grid columns or tokens${scopeHtml ? `. Resizes here apply at ${scopeHtml}` : ""}. Double-click a handle or press <kbd>Alt</kbd><kbd>Shift</kbd><kbd>0</kbd> to reset.`,
    layoutResetTitle: (scope) => `Remove this element's Studio layout rule${scope ? ` at ${scope}` : ""} (back to the screen's own layout)`,
    layoutReset: (scope) => `Reset size to auto${scope ? ` (${scope})` : ""}`,
    editText: "Edit text",
    orDoubleClick: "or double-click it",
    goToMaster: "Go to master",
    inside: "inside",
    emptyValue: "(empty)",
    /** The marks on what plays or moves in a frame (overlay/media.js). */
    media: Object.freeze({ sound: "Sound", film: "Film", moving: "Moving picture" }),
    /** Short labels: field names, menu rows, buttons. */
    label: Object.freeze({
      designSystem: "Design System",
      prototype: "Prototype",
      variants: "Variants",
      states: "States",
      frame: "Frame",
      screen: "Screen",
      variant: "Variant",
      breakpoint: "Breakpoint",
      state: "State",
      file: "File",
      element: "Element",
      tag: "Tag",
      size: "Size",
      role: "Role",
      component: "Component",
      none: "none",
      default: "default",
      all: "All",
      allPages: "All pages",
      close: "Close",
      comment: "Comment",
      cancel: "Cancel"
    })
  });

  // core/studio/overlay/target.js
  var NAMED = "[data-dfw-id],[data-dfw-component]";
  var CONTROL = 'button,a[href],summary,[role="button"],[role="link"],[role="tab"],[role="menuitem"],[role="option"],[role="switch"]';
  var FIELD = "input,select,textarea";
  var WORDS = "span,b,i,em,strong,small,br,svg,svg *";
  var PLAIN = /* @__PURE__ */ new Set(["DIV", "SPAN", "B", "I", "EM", "STRONG", "SMALL"]);
  var CONTENT = /* @__PURE__ */ new Set([
    "IMG",
    "PICTURE",
    "VIDEO",
    "CANVAS",
    "IFRAME",
    "INPUT",
    "TEXTAREA",
    "SELECT",
    "BUTTON",
    "PROGRESS",
    "METER",
    "HR",
    "svg"
  ]);
  var REGION = /* @__PURE__ */ new Set(["HEADER", "NAV", "MAIN", "ASIDE", "FOOTER", "SECTION", "ARTICLE"]);
  var isUi = (el) => el && el.closest && el.closest("[data-dfw-ui]");
  var isTool = (el) => !!(el && el.closest && el.closest("[data-dfw-tool]"));
  var OUT_OF_FLOW = /absolute|fixed/;
  var isNamed = (el) => el.matches(NAMED);
  var isPage = (el) => el === document.body || el === document.documentElement;
  var ownText = (el) => [...el.childNodes].some((n) => n.nodeType === 3 && /\S/.test(n.nodeValue || ""));
  var isPainted = (el) => {
    const cs = getComputedStyle(el);
    const clear = /^(transparent|rgba\(.*, 0\))$/.test(cs.backgroundColor);
    return !clear || cs.backgroundImage !== "none" || cs.boxShadow !== "none" || parseFloat(cs.borderTopWidth) + parseFloat(cs.borderLeftWidth) > 0;
  };
  function controlOf(el) {
    const control = el.parentElement?.closest(CONTROL);
    if (!control || control.querySelector(`:not(${WORDS})`)) return null;
    const named = el.closest(NAMED);
    return named && named !== control && control.contains(named) ? null : control;
  }
  function isLayer(el) {
    if (isNamed(el)) return true;
    if (
      /** @type {any} */
      el.ownerSVGElement || controlOf(el)
    ) return false;
    return !PLAIN.has(el.tagName) || el.hasAttribute("role") || ownText(el) || isPainted(el);
  }
  function meaning(el) {
    let n = el;
    while (n && !isPage(n) && !isLayer(n)) n = n.parentElement;
    return n && !isPage(n) ? (
      /** @type {HTMLElement} */
      n
    ) : null;
  }
  function isOpaque(el, top) {
    let filled = false;
    for (let n = (
      /** @type {Element | null} */
      el
    ); n; n = n === top ? null : n.parentElement) {
      const cs = getComputedStyle(n);
      if (cs.opacity !== "1" || cs.mixBlendMode !== "normal") return false;
      filled || (filled = !/^(transparent|rgba)|\//.test(cs.backgroundColor));
    }
    return filled;
  }
  var isLarge = (r) => r.width > 1 && r.height > 1;
  function showsNothing(el) {
    if (isPainted(el) || CONTENT.has(el.tagName) && el.tagName !== "BUTTON") return false;
    const shown = (n) => {
      const cs = getComputedStyle(n);
      return cs.visibility === "visible" && cs.opacity !== "0" && cs.clipPath === "none" && isLarge(n.getBoundingClientRect());
    };
    const holds = (n) => [...n.children].some((c) => shown(c) && (CONTENT.has(c.tagName) || isPainted(c) || ownText(c) || holds(c)));
    if (holds(el)) return false;
    const box = el.getBoundingClientRect();
    return [...el.childNodes].every((n) => {
      if (n.nodeType !== 3 || !/\S/.test(n.nodeValue || "")) return true;
      const range = document.createRange();
      range.selectNode(n);
      const r = range.getBoundingClientRect();
      return !isLarge(r) || r.right <= box.left || r.left >= box.right || r.bottom <= box.top || r.top >= box.bottom;
    });
  }
  function isStretched(el) {
    if (!el.matches(CONTROL) || !el.parentElement || !OUT_OF_FLOW.test(getComputedStyle(el).position)) return false;
    const [a, b] = [el, el.parentElement].map((n) => n.getBoundingClientRect());
    return a.width >= b.width * 0.9 && a.height >= b.height * 0.9 && showsNothing(el);
  }
  function isVeil(el, below) {
    if (isStretched(el)) return below.some((b) => !!meant(b));
    if (PLAIN.has(el.tagName) && !isLayer(el) && !controlOf(el))
      return below.some((b) => !b.contains(el) && (CONTENT.has(b.tagName) || ownText(b) || isPainted(b)));
    const hidden = el.closest('[aria-hidden="true"]');
    const decoration = hidden && OUT_OF_FLOW.test(getComputedStyle(hidden).position) ? hidden : null;
    const empty = !el.childElementCount && !ownText(el) && !CONTENT.has(el.tagName) && !/** @type {any} */
    el.ownerSVGElement;
    const veil = decoration || (empty && !isNamed(el) ? el : null);
    return !!veil && !isOpaque(el, veil) && below.some((b) => !b.contains(veil) && !veil.contains(b));
  }
  var coversPage = (el) => {
    const r = el.getBoundingClientRect();
    const fills = r.width >= innerWidth - 1 && r.height >= Math.max(innerHeight, document.documentElement.scrollHeight) - 1;
    return fills && !OUT_OF_FLOW.test(getComputedStyle(el).position);
  };
  var isWhole = (el) => isPage(el) || coversPage(el);
  function isGround(el) {
    if (isWhole(el)) return true;
    if (!REGION.has(el.tagName) || isNamed(el) || ownText(el) || isPainted(el)) return false;
    const around = meaning(el.parentElement);
    return !around || isGround(around);
  }
  var wholePage = () => (
    /** @type {HTMLElement} */
    [...document.body.querySelectorAll(NAMED)].find(coversPage) || document.body
  );
  var rectOf = (el) => {
    const r = el.getBoundingClientRect();
    return [r.left, r.top, r.width, r.height];
  };
  function seenOf(el) {
    const b = el.getBoundingClientRect();
    let [x0, y0, x1, y1] = [Math.max(0, b.left), Math.max(0, b.top), Math.min(innerWidth, b.right), Math.min(innerHeight, b.bottom)];
    let position = getComputedStyle(el).position;
    for (let a = el.parentElement; a && !isPage(a); a = a.parentElement) {
      const cs = getComputedStyle(a);
      if (cs.display === "contents") continue;
      const holds = cs.transform !== "none" || cs.filter !== "none" || /paint|layout|strict|content/.test(cs.contain);
      if (!holds && OUT_OF_FLOW.test(position) && (/fixed/.test(position) || cs.position === "static")) continue;
      position = cs.position;
      const r = a.getBoundingClientRect();
      if (cs.overflowX !== "visible") [x0, x1] = [Math.max(x0, r.left + a.clientLeft), Math.min(x1, r.left + a.clientLeft + a.clientWidth)];
      if (cs.overflowY !== "visible") [y0, y1] = [Math.max(y0, r.top + a.clientTop), Math.min(y1, r.top + a.clientTop + a.clientHeight)];
    }
    return x1 > x0 && y1 > y0 ? [x0, y0, x1 - x0, y1 - y0] : null;
  }
  var spotOf = (el) => {
    const [x, y] = rectOf(el);
    return seenOf(el) || [Math.min(Math.max(0, x), innerWidth), Math.min(Math.max(0, y), innerHeight), 0, 0];
  };
  var stackAt = (x, y) => document.elementsFromPoint(x, y).filter((n) => !isUi(n) && !isTool(n) && !isPage(n));
  var meant = (el) => {
    const layer2 = meaning(el);
    return layer2 && !isGround(layer2) ? layer2 : null;
  };
  var seenFirst = (stack) => stack.find((n, i) => !isVeil(n, stack.slice(i + 1)));
  function mutedControl(root, x, y) {
    const holds = (c) => {
      if (isTool(c)) return false;
      const r = c.getBoundingClientRect();
      if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) return false;
      const cs = getComputedStyle(c);
      if (cs.pointerEvents !== "none" || cs.visibility !== "visible" || cs.opacity === "0") return false;
      const seen = seenOf(c);
      return !!seen && x >= seen[0] && x < seen[0] + seen[2] && y >= seen[1] && y < seen[1] + seen[3];
    };
    return (
      /** @type {HTMLElement | null} */
      [...root.querySelectorAll(`${CONTROL},${FIELD}`)].findLast(holds) || null
    );
  }
  var markedAt = (x, y) => st.marks.find(({ box }) => x >= box.left && x < box.right && y >= box.top && y < box.bottom)?.el || null;
  function pickAt(x, y, exact2) {
    if (isTool(document.elementFromPoint(x, y))) return null;
    const marked = markedAt(x, y);
    if (marked) return marked;
    const stack = stackAt(x, y);
    if (exact2) return mutedControl(stack[0] || document.body, x, y) || /** @type {HTMLElement | null} */
    (stack[0] || null);
    const top = seenFirst(stack);
    const el = top ? meant(top) : null;
    return mutedControl(el || document.body, x, y) || el;
  }
  function meaningsAt(x, y) {
    const all = [markedAt(x, y), mutedControl(document.body, x, y), ...stackAt(x, y).map(meaning)];
    return [...new Set(all.filter((el) => el !== null))];
  }
  var short = (s, max = 24) => s.length > max ? `${s.slice(0, max - 1).trimEnd()}…` : s;
  function labelOf(el) {
    if (el.dataset.dfwComponent) return `${el.dataset.dfwComponent}${el.dataset.dfwVariant ? ` · ${el.dataset.dfwVariant}` : ""}`;
    if (el.dataset.dfwId) return el.dataset.dfwId;
    const part = /__([a-z][a-z0-9]*(?:-[a-z0-9]+)*)(?=\s|--|$)/i.exec(el.getAttribute("class") || "");
    if (part) return part[1].replace(/-/g, " ");
    const tag = el.tagName.toLowerCase();
    const words = el.getAttribute("aria-label") || el.getAttribute("alt") || (el.childElementCount ? "" : el.textContent) || "";
    return /\S/.test(words) ? `${tag} “${short(words.replace(/\s+/g, " ").trim())}”` : tag;
  }
  var nameOf = (el) => isWhole(el) ? TEXT.wholePage(isPage(el) ? "" : labelOf(el)) : labelOf(el);
  var boxOf = (el) => ({
    rect: rectOf(el),
    seen: seenOf(el),
    label: nameOf(el),
    comp: !!el.dataset.dfwComponent
  });
  var byId = (id) => `[data-dfw-id="${id.replace(/["\\]/g, "\\$&")}"]`;
  function allOf(selector) {
    try {
      return (
        /** @type {HTMLElement[]} */
        selector ? [...document.querySelectorAll(selector)] : []
      );
    } catch {
      return [];
    }
  }
  function onlyOne(selector) {
    const found2 = allOf(selector);
    return found2.length === 1 ? found2[0] : null;
  }
  var textOf = (el) => (el.innerText || el.value || "").replace(/\s+/g, " ").trim().slice(0, 160);
  function foundBy(d) {
    const inId = (el) => !d.dfwId || el.closest("[data-dfw-id]")?.getAttribute("data-dfw-id") === d.dfwId;
    const says = (el) => !!d.text && textOf(el) === d.text;
    const at = allOf(d.selector).filter(inId);
    if (at.length === 1 && (!d.text || says(at[0]))) return at[0];
    const kind = (d.selector || "").split(" > ").at(-1)?.replace(/:nth-of-type\(\d+\)$/, "");
    const alike = d.text ? allOf(kind).filter((el) => inId(el) && says(el)) : [];
    if (alike.length === 1) return alike[0];
    if (at.length === 1) {
      const count2 = / of (\d+)$/.exec(d.instance || "");
      return !count2 || !d.dfwId || allOf(byId(d.dfwId)).length === Number(count2[1]) ? at[0] : null;
    }
    if (at.length) return at.find(says) || at[0];
    return d.dfwId && !d.exact ? onlyOne(byId(d.dfwId)) : null;
  }
  var meantBy = (d) => foundBy(d) || onlyOne(/\[data-dfw-id="(?:[^"\\]|\\.)*"\]/.exec(d.selector || "")?.[0]);
  function ownSelector(el) {
    const ids = [el.dataset?.dfwId && byId(el.dataset.dfwId), el.id && `#${CSS.escape(el.id)}`];
    return ids.find((s) => s && onlyOne(s) === el) || null;
  }
  function cssPath(el) {
    const parts2 = [];
    for (let n = el; n; n = n.parentElement) {
      const start = isPage(n) ? n.localName : ownSelector(n);
      if (start) return [start, ...parts2].join(" > ");
      const same = n.parentElement ? [...n.parentElement.children].filter((c) => c.localName === n.localName) : [];
      parts2.unshift(CSS.escape(n.localName) + (same.length > 1 ? `:nth-of-type(${same.indexOf(n) + 1})` : ""));
    }
    return parts2.join(" > ");
  }
  function instanceOf(el) {
    const named = el.closest("[data-dfw-id]");
    const all = named ? [...document.querySelectorAll(byId(named.dataset.dfwId))] : [];
    return all.length > 1 ? `${all.indexOf(named) + 1} of ${all.length}` : null;
  }
  var IMPLICIT_ROLE = {
    BUTTON: "button",
    A: "link",
    INPUT: "textbox",
    SELECT: "combobox",
    TEXTAREA: "textbox",
    NAV: "navigation",
    HEADER: "banner",
    FOOTER: "contentinfo",
    MAIN: "main",
    FORM: "form",
    TABLE: "table",
    IMG: "img",
    H1: "heading",
    H2: "heading",
    H3: "heading",
    H4: "heading",
    DIALOG: "dialog",
    UL: "list",
    OL: "list",
    LI: "listitem",
    SECTION: "region",
    ASIDE: "complementary"
  };
  function a11y(el) {
    let role = el.getAttribute("role") || IMPLICIT_ROLE[el.tagName] || null;
    if (el.tagName === "INPUT") {
      const t = (el.getAttribute("type") || "text").toLowerCase();
      role = { checkbox: "checkbox", radio: "radio", search: "searchbox", button: "button", submit: "button", range: "slider" }[t] || role;
    }
    let name = el.getAttribute("aria-label") || el.getAttribute("alt") || el.getAttribute("title") || "";
    if (!name && el.getAttribute("aria-labelledby"))
      name = el.getAttribute("aria-labelledby").split(/\s+/).map((id) => document.getElementById(id)?.textContent || "").join(" ");
    if (!name && el.id) name = document.querySelector(`label[for="${CSS.escape(el.id)}"]`)?.textContent || "";
    if (!name && el.getAttribute("placeholder")) name = el.getAttribute("placeholder");
    if (!name) name = el.textContent || "";
    return { role, name: name.replace(/\s+/g, " ").trim().slice(0, 120) };
  }
  function info(el) {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    const instance = el.closest("[data-dfw-component]");
    const selector = cssPath(el);
    return {
      dfwId: el.dataset?.dfwId || el.closest("[data-dfw-id]")?.dataset.dfwId || null,
      exact: !el.dataset?.dfwId || selector !== byId(el.dataset.dfwId),
      instance: instanceOf(el),
      whole: isWhole(el),
      selector,
      tag: el.tagName.toLowerCase(),
      component: instance?.dataset.dfwComponent || null,
      variant: instance?.dataset.dfwVariant || null,
      bbox: [Math.round(r.left + scrollX), Math.round(r.top + scrollY), Math.round(r.width), Math.round(r.height)],
      viewportBbox: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
      a11y: a11y(el),
      text: textOf(el),
      styles: {
        color: cs.color,
        background: cs.backgroundColor,
        font: `${cs.fontWeight} ${cs.fontSize}/${cs.lineHeight} ${cs.fontFamily.split(",")[0]}`,
        padding: cs.padding,
        radius: cs.borderRadius
      },
      scroll: [Math.round(scrollX), Math.round(scrollY)]
    };
  }

  // core/studio/overlay/clock.js
  var own = globalThis.window?.__dfwQuiet?.own ?? globalThis;
  var setTimeout2 = (work, ms) => own.setTimeout(work, ms);
  var clearTimeout = (id) => own.clearTimeout(id);
  var requestAnimationFrame = (work) => own.requestAnimationFrame(work);
  var cancelAnimationFrame = (id) => own.cancelAnimationFrame(id);

  // core/studio/overlay/fields.js
  var EDITABLE_FIELD = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
  var isTypingTarget = (t) => !!t && (t.isContentEditable === true || typeof t.closest === "function" && !!t.closest(EDITABLE_FIELD));

  // core/studio/overlay/layers.js
  var MAX_LAYERS = 8e3;
  function buildLayers() {
    st.layerEls = [];
    st.layerNode = /* @__PURE__ */ new Map();
    const walk = (el, out, parentNode) => {
      for (
        const c of
        /** @type {HTMLCollectionOf<HTMLElement>} */
        el.children
      ) {
        if (isUi(c) || isTool(c) || /^(SCRIPT|STYLE|TEMPLATE|LINK|META|NOSCRIPT)$/.test(c.tagName)) continue;
        if (st.layerEls.length > MAX_LAYERS) return;
        if (isLayer(c)) {
          const node = {
            i: st.layerEls.length,
            id: c.dataset.dfwId || null,
            comp: c.dataset.dfwComponent || null,
            variant: c.dataset.dfwVariant || null,
            size: c.dataset.dfwSize || null,
            tag: c.tagName.toLowerCase(),
            name: labelOf(c),
            hidden: c.getClientRects().length === 0,
            children: []
          };
          st.layerEls.push(c);
          st.layerNode.set(c, { node, parent: parentNode });
          out.push(node);
          if (node.tag !== "svg") walk(c, node.children, c);
        } else walk(c, out, parentNode);
      }
    };
    const tree = [];
    if (document.body) walk(document.body, tree, null);
    return tree;
  }
  function needLayers(el) {
    if (!st.layerEls.length || !st.layerNode.has(el) && isLayer(el)) buildLayers();
  }
  function pathTo(el) {
    needLayers(el);
    const steps = [];
    for (let n = st.layerNode.has(el) ? el : layerAncestor(el); n; n = st.layerNode.get(n).parent)
      steps.unshift({ i: st.layerNode.get(n).node.i, label: labelOf(n), comp: n.dataset.dfwComponent || null, id: n.dataset.dfwId || null });
    if (!st.layerNode.has(el) && el !== document.body) steps.push({ i: null, label: labelOf(el), comp: null, id: null });
    return steps;
  }
  function layerAncestor(el) {
    for (let n = el.parentElement; n && n !== document.body; n = n.parentElement) if (st.layerNode.has(n)) return n;
    return null;
  }
  function navLayer(dir) {
    const selected = st.selected;
    needLayers(selected);
    const cur = st.layerNode.has(selected) ? selected : layerAncestor(selected);
    if (!cur) return null;
    const meta = st.layerNode.get(cur);
    const sibs = meta.parent ? st.layerNode.get(meta.parent).node.children : [...st.layerNode.values()].filter((x) => !x.parent).map((x) => x.node);
    const idx = sibs.findIndex((n) => st.layerEls[n.i] === cur);
    let next2 = null;
    if (dir === NAV_DIR.UP) next2 = cur !== selected ? cur : meta.parent;
    else if (dir === NAV_DIR.DOWN) next2 = meta.node.children[0] ? st.layerEls[meta.node.children[0].i] : null;
    else if (dir === NAV_DIR.LEFT) next2 = sibs[idx - 1] ? st.layerEls[sibs[idx - 1].i] : null;
    else if (dir === NAV_DIR.RIGHT) next2 = sibs[idx + 1] ? st.layerEls[sibs[idx + 1].i] : null;
    return next2;
  }

  // core/studio/overlay/tokens.js
  var BASE = { color: "rgb(1, 2, 3)", paddingLeft: "0px", fontWeight: "100", boxShadow: "none", fontSize: "3.3px" };
  function buildTokenCache() {
    const box = document.createElement("div");
    box.setAttribute("data-dfw-ui", "");
    box.style.cssText = `position:absolute;left:-99999px;top:0;visibility:hidden;pointer-events:none;color:${BASE.color};font-size:${BASE.fontSize};font-weight:${BASE.fontWeight};`;
    const probes = st.tokenVars.map((t) => {
      const d = document.createElement("div");
      const v = `var(${t.var})`;
      d.style.cssText = `color:${v};padding-left:${v};font-weight:${v};box-shadow:${v};font-size:${v};`;
      box.append(d);
      return d;
    });
    (document.body || document.documentElement).append(box);
    const maps = { color: /* @__PURE__ */ new Map(), length: /* @__PURE__ */ new Map(), fontWeight: /* @__PURE__ */ new Map(), shadow: /* @__PURE__ */ new Map(), fontSize: /* @__PURE__ */ new Map() };
    const add = (m, k, name) => (m.get(k) || m.set(k, []).get(k)).push(name);
    probes.forEach((d, i) => {
      const cs = getComputedStyle(d);
      const name = st.tokenVars[i].name;
      if (cs.color !== BASE.color) add(maps.color, cs.color, name);
      if (cs.paddingLeft !== BASE.paddingLeft) add(maps.length, cs.paddingLeft, name);
      if (cs.fontWeight !== BASE.fontWeight) add(maps.fontWeight, cs.fontWeight, name);
      if (cs.boxShadow !== BASE.boxShadow) add(maps.shadow, cs.boxShadow, name);
      if (cs.fontSize !== BASE.fontSize) add(maps.fontSize, cs.fontSize, name);
    });
    box.remove();
    return { key: `${document.documentElement.dataset.theme || ""}`, maps };
  }
  function lineHeightMap(fontSize) {
    const m = /* @__PURE__ */ new Map();
    const box = document.createElement("div");
    box.setAttribute("data-dfw-ui", "");
    box.style.cssText = `position:absolute;left:-99999px;top:0;visibility:hidden;font-size:${fontSize};line-height:1.111;`;
    const base = document.createElement("div");
    box.append(base);
    const cand = st.tokenVars.filter((t) => /lead|line/i.test(t.name));
    const probes = cand.map((t) => {
      const d = document.createElement("div");
      d.style.lineHeight = `var(${t.var})`;
      box.append(d);
      return d;
    });
    (document.body || document.documentElement).append(box);
    const b = getComputedStyle(base).lineHeight;
    probes.forEach((d, i) => {
      const v = getComputedStyle(d).lineHeight;
      if (v !== b) (m.get(v) || m.set(v, []).get(v)).push(cand[i].name);
    });
    box.remove();
    return m;
  }
  var semanticFirst = (names) => [...names].sort((a, b) => Number(/\.\d/.test(a)) - Number(/\.\d/.test(b)) || a.length - b.length);
  var FAMILY = {
    padding: /^space\b|spacing/i,
    gap: /^space\b|spacing/i,
    margin: /^space\b|spacing/i,
    "border-radius": /radius|rounded/i,
    "font-size": /font|text|size/i,
    "font-weight": /weight|font/i,
    "line-height": /lead|line/i,
    "box-shadow": /shadow|elevation/i
  };
  function match(group, value, map) {
    const names = map.get(value) || [];
    const fam = FAMILY[group];
    const ok = fam ? names.filter((n) => fam.test(n)) : names;
    return semanticFirst(ok);
  }
  function inspect(el) {
    if (!st.tokenCache || st.tokenCache.key !== `${document.documentElement.dataset.theme || ""}`) st.tokenCache = buildTokenCache();
    const M = st.tokenCache.maps;
    const cs = getComputedStyle(el);
    const rows = [];
    const row = (group, prop, value, map) => rows.push({ group, prop, value, tokens: match(group, value, map) });
    const transparent = (c) => c === "rgba(0, 0, 0, 0)" || c === "transparent";
    row("color", "color", cs.color, M.color);
    if (!transparent(cs.backgroundColor)) row("background-color", "background-color", cs.backgroundColor, M.color);
    if (parseFloat(cs.borderTopWidth) > 0 && cs.borderTopStyle !== "none" && !transparent(cs.borderTopColor))
      row("border-color", "border-color", cs.borderTopColor, M.color);
    row("font-size", "font-size", cs.fontSize, M.fontSize);
    row("font-weight", "font-weight", cs.fontWeight, M.fontWeight);
    if (cs.lineHeight !== "normal") row("line-height", "line-height", cs.lineHeight, lineHeightMap(cs.fontSize));
    const sides = (group, names) => {
      const v = names.map((n) => cs.getPropertyValue(n));
      if (v.every((x) => x === "0px" || x === "auto")) return;
      if (v.every((x) => x === v[0])) return row(group, group, v[0], M.length);
      if (v[0] === v[2] && v[1] === v[3] && group !== "border-radius") {
        if (v[0] !== "0px") row(group, `${group}-block`, v[0], M.length);
        if (v[1] !== "0px") row(group, `${group}-inline`, v[1], M.length);
        return;
      }
      names.forEach((n, i) => v[i] !== "0px" && v[i] !== "auto" && row(group, n, v[i], M.length));
    };
    sides("padding", ["padding-top", "padding-right", "padding-bottom", "padding-left"]);
    if (/flex|grid/.test(cs.display)) {
      const rg = cs.rowGap;
      const cg = cs.columnGap;
      if (rg === cg) {
        if (rg !== "normal" && rg !== "0px") row("gap", "gap", rg, M.length);
      } else {
        if (rg !== "normal" && rg !== "0px") row("gap", "row-gap", rg, M.length);
        if (cg !== "normal" && cg !== "0px") row("gap", "column-gap", cg, M.length);
      }
    }
    sides("margin", ["margin-top", "margin-right", "margin-bottom", "margin-left"]);
    sides("border-radius", ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"]);
    if (cs.boxShadow !== "none") row("box-shadow", "box-shadow", cs.boxShadow, M.shadow);
    return rows;
  }

  // core/studio/shared/protocol.js
  var MSG = Object.freeze({
    // to frame
    /** to frame: the tool changed `{ mode }`. */
    MODE: "dfw:mode",
    /** to frame: the design tokens `{ vars }`, for the inspector's token names. */
    TOKENS: "dfw:tokens",
    /** to frame: the comment pins of this frame `{ pins }`. */
    PINS: "dfw:pins",
    /** to frame: whether drag/resize editing is on `{ enabled, scope }`. */
    LAYOUT: "dfw:layout",
    /** to frame: a key for the layout editor `{ key, shift }`. */
    LAYOUT_KEY: "dfw:layout-key",
    /** to frame: check a saved layout edit `{ id, ... }`. */
    LAYOUT_VERIFY: "dfw:layout-verify",
    /** to frame: hover the layer at index `{ i }`. */
    LAYER_HOVER: "dfw:layer-hover",
    /** to frame: the camera moved under a still pointer; hover again at the last pointer point p * k + (dx, dy) `{ k, dx, dy }`. */
    HOVER_SHIFT: "dfw:hover-shift",
    /** to frame: the canvas zoom changed `{ z }`; handles and drag distances keep their size on the screen. */
    ZOOM: "dfw:zoom",
    /** to frame: the part of a tall frame that is on screen, in its own pixels `{ top, height }`. */
    VIEW: "dfw:view",
    /** to frame: whether the page moves `{ on }`; else it rests once it has arrived. */
    MOTION: "dfw:motion",
    /** to frame: select the layer at index `{ i }`. */
    LAYER_SELECT: "dfw:layer-select",
    /** to frame: select an element `{ dfwId, selector, keep }`; `keep`: the one selected now while it is there, and nothing when it is gone. */
    SELECT_ID: "dfw:select-id",
    /** to frame: drop the selection. */
    CLEAR_SELECTION: "dfw:clear-selection",
    /** to frame: re-read the source and patch the page in place `{ files, agent }`. */
    SOFT_RELOAD: "dfw:soft-reload",
    /** to frame: start editing the selected text. */
    EDIT: "dfw:edit",
    /** to frame: mark places that lead on by their index, and the one a walk takes next `{ on, next }`. */
    MARK: "dfw:mark",
    /** to frame: scroll to the place with this index, when it is out of view `{ i }`. */
    SHOW_PLACE: "dfw:show-place",
    /** to frame: scroll back to the top. */
    TO_TOP: "dfw:to-top",
    // both ways
    /**
     * to frame: move the selection `{ dir, leave, tab }`; with `leave`, nothing is selected when there is no way on.
     * To studio, after a `tab`: there is no sibling that way `{ dir }`, so the focus leaves the canvas.
     */
    NAV: "dfw:nav",
    /** to frame: send the layer tree; to studio: the tree `{ tree, selected }`. */
    LAYERS: "dfw:layers",
    /** to frame: where the agent is about to edit `{ dfwId | component, fallback }`; to studio: its box `{ rect, label }`. */
    PRESENCE: "dfw:presence",
    /** to frame: send the places that lead on; to studio: `{ places: [{ goto | href, label }] }` in the order of the page. */
    PLACES: "dfw:places",
    // to studio
    /** to studio: the overlay is ready (after a load or a soft reload). */
    READY: "dfw:ready",
    /** to studio: the document height `{ h }`. */
    SIZE: "dfw:size",
    /** to studio: what a soft reload changed `{ agent, count, items }`. */
    CHANGED: "dfw:changed",
    /** to studio: the hovered element `{ rect, seen, label, comp }`; `seen` is the part of `rect` that is not scrolled or cut away (null: none). */
    HOVER: "dfw:hover",
    /** to studio: an element was clicked `{ target, rect, seen, label, path, whole, own, comment, ... }`; `target` is null on the page's ground. */
    SELECT: "dfw:select",
    /** to studio: a right click `{ x, y, items }`: the elements that lie over each other there, top first, by layer index. */
    STACK: "dfw:stack",
    /** to studio: the selected element moved `{ rect, seen, label }`. */
    SEL_RECT: "dfw:sel-rect",
    /** to studio: where the pins are drawn `{ pins }`. */
    PIN_RECTS: "dfw:pin-rects",
    /** to studio: a wheel over the frame `{ dx, dy, dm, ctrl, shift, x, y }`. */
    WHEEL: "dfw:wheel",
    /** to studio: a pan gesture `{ phase, sx, sy }`. */
    PAN: "dfw:pan",
    /** to studio: a key pressed in the frame (Studio shortcuts). */
    KEY: "dfw:key",
    /** to studio: a link inside the frame leads to an element of it `{ rect }`. */
    REVEAL: "dfw:reveal",
    /** to studio: a prototype link `{ to }`. */
    GOTO: "dfw:goto",
    /** to studio: somebody clicks or types in the presented page. */
    TOUCHED: "dfw:touched",
    /** to studio: edited text to save `{ id, text }`. */
    EDIT_TEXT: "dfw:edit-text",
    /** to studio: a drag/resize result to save. */
    LAYOUT_OP: "dfw:layout-op",
    /** to studio: a layout edit conflicts with the source. */
    LAYOUT_CONFLICT: "dfw:layout-conflict",
    /** to studio: show a short message `{ message }`. */
    TOAST: "dfw:toast",
    /** to studio: the frame took the keyboard focus. */
    FOCUS: "dfw:focus"
  });
  var SSE = Object.freeze({
    /** Design files changed `{ files }`. */
    DESIGN: "design",
    /** The agent is about to edit `{ file, dfwId }`. */
    PRESENCE: "presence",
    /** Review comments changed. */
    COMMENTS: "comments"
  });
  var PAGE_EVENT = Object.freeze({ VIEW: "dfw:view", PATCHED: "dfw:patched" });

  // core/studio/overlay/select.js
  function propsOf(el) {
    if (!el.dataset.dfwComponent || !el.dataset.dfwProps) return null;
    try {
      const v = JSON.parse(el.dataset.dfwProps);
      return v && typeof v === "object" && !Array.isArray(v) ? v : null;
    } catch {
      return null;
    }
  }
  function selPayload(el, withInspect) {
    const t = ui.editTarget(el);
    const path = pathTo(el);
    return {
      target: info(el),
      ...boxOf(el),
      path,
      whole: isWhole(el),
      layer: st.layerNode.get(el)?.node.i ?? null,
      own: {
        id: el.dataset.dfwId || null,
        comp: el.dataset.dfwComponent || null,
        variant: el.dataset.dfwVariant || null,
        size: el.dataset.dfwSize || null,
        props: propsOf(el)
      },
      textEditable: !t.error,
      inspect: withInspect ? inspect(el) : null
    };
  }
  function unfold(el) {
    const own2 = el.closest("summary")?.parentElement;
    for (let d = el.closest("details"); d; d = d.parentElement?.closest("details") || null) if (d !== own2) d.open = true;
  }
  function shownOf(el) {
    let shown = el;
    for (let d = el.closest("details"); d; d = d.parentElement?.closest("details") || null) {
      const title = d.querySelector(":scope > summary");
      if (!d.open && title && !title.contains(shown)) shown = title;
    }
    return shown;
  }
  function select(el, { inspectIt = true, scroll = false } = {}) {
    st.selected = el;
    ui.placeHandles();
    if (!el) return post(MSG.SELECT, { target: null });
    if (scroll) {
      unfold(el);
      el.scrollIntoView({ block: "nearest" });
    }
    post(MSG.SELECT, { comment: st.mode === MODE.COMMENT, ...selPayload(el, inspectIt && st.mode !== MODE.COMMENT) });
  }
  function reportSelection() {
    if (st.selected && st.selected.isConnected) post(MSG.SEL_RECT, boxOf(st.selected));
    ui.placeHandles();
  }
  function reportPins({ moved = false } = {}) {
    const out = [];
    for (const p of st.pins) {
      const before = moved && st.pinEls.get(p.id);
      const el = before && before.isConnected ? before : meantBy(p);
      st.pinEls.set(p.id, el);
      if (!el || !el.getClientRects().length) continue;
      const shown = shownOf(el);
      out.push({ id: p.id, rect: spotOf(shown), away: !seenOf(shown) });
    }
    post(MSG.PIN_RECTS, { pins: out });
  }
  function reportSize() {
    const d = document.documentElement;
    post(MSG.SIZE, { h: Math.max(d.scrollHeight, document.body ? document.body.scrollHeight : 0), title: document.title });
  }

  // core/studio/overlay/layout.js
  var FLOW = /^(inline-)?(flex|grid)$/;
  var isFlow = (el) => !!el && el.nodeType === 1 && FLOW.test(getComputedStyle(el).display);
  var isGrid = (el) => /grid$/.test(getComputedStyle(el).display);
  var idKids = (c) => (
    /** @type {HTMLElement[]} */
    [...c.children].filter(
      (x) => x.dataset && x.dataset.dfwId && !x.hasAttribute("data-dfw-ui") && x.getClientRects().length
    )
  );
  var canLayout = (el) => st.layoutCfg.enabled && st.mode === MODE.SELECT && !st.editing && el && el.isConnected && !!el.dataset.dfwId && el !== document.body;
  var canMove = (el) => canLayout(el) && isFlow(el.parentElement);
  var carrierOf = (el) => {
    const carrier = (
      /** @type {HTMLElement | null} */
      el.closest("[data-dfw-id]")
    );
    return canMove(carrier) ? carrier : null;
  };
  var PERCENTS = [25, 33.333, 50, 66.667, 75, 100];
  var HANDLE = "background:#fff;border:0 solid #0d99ff;pointer-events:auto;";
  var HANDLE_PX = 10;
  var EDGE_PX = 12;
  var RESIZE_START_PX = 3;
  var MOVE_START_PX = 5;
  var REPLACED = /^(img|svg|video|canvas|iframe|object|embed)$/i;
  var screenDist = (e, from) => Math.hypot(e.clientX - from.x, e.clientY - from.y) * st.zoom;
  function gripStart(edge, length, size, limit) {
    const start = edge - Math.min(size / 2, length / 4);
    if (edge > limit + 1) return start;
    return Math.max(Math.min(start, limit - size), edge - length / 2);
  }
  function canResize(el, axis) {
    const cs = getComputedStyle(el);
    if (cs.display === "inline" && !REPLACED.test(el.tagName)) return false;
    const p = el.parentElement;
    if (axis !== "x" || !isFlow(p) || /^(absolute|fixed)$/.test(cs.position)) return true;
    if (isGrid(p)) return snapOptions(el, axis).list.length > 1;
    return !getComputedStyle(p).flexDirection.startsWith("row") || cs.flexBasis === "auto";
  }
  var parts = null;
  function ui2() {
    if (parts) return parts;
    const root = document.createElement("div");
    root.setAttribute("data-dfw-ui", "");
    root.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483646;";
    const mk = (css) => {
      const d = document.createElement("div");
      d.setAttribute("data-dfw-ui", "");
      d.style.cssText = `position:fixed;display:none;box-sizing:border-box;${css}`;
      root.append(d);
      return d;
    };
    const eX = mk("pointer-events:auto;cursor:ew-resize;");
    const eY = mk("pointer-events:auto;cursor:ns-resize;");
    eX.dataset.dfwEdge = "x";
    eY.dataset.dfwEdge = "y";
    const hX = mk(`${HANDLE}cursor:ew-resize;`);
    const hY = mk(`${HANDLE}cursor:ns-resize;`);
    hX.dataset.dfwHandle = "x";
    hY.dataset.dfwHandle = "y";
    hX.title = TEXT.widthHandle;
    hY.title = TEXT.minHeightHandle;
    const line = mk("background:#0d99ff;border-radius:2px;");
    const zone = mk("border:2px dashed #0d99ff;background:rgba(13,153,255,.12);border-radius:4px;");
    const badge = mk(
      "transform-origin:0 0;padding:2px 6px;border-radius:4px;background:#0d99ff;color:#fff;font:600 11px/16px system-ui,sans-serif;white-space:nowrap;"
    );
    parts = { ui: root, hX, hY, eX, eY, line, zone, badge };
    return parts;
  }
  var mountUi = () => !ui2().ui.isConnected && (document.body || document.documentElement).append(ui2().ui);
  var setBox = (el, [left, top, width, height]) => Object.assign(el.style, { left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
  function placeHandles() {
    const { hX, hY, eX, eY } = ui2();
    const show = !st.drag?.active && !st.resize?.moved && st.selected && canLayout(st.selected) && st.selected.getClientRects().length;
    const showX = show && canResize(st.selected, "x");
    const showY = show && canResize(st.selected, "y");
    hX.style.display = eX.style.display = showX ? "block" : "none";
    hY.style.display = eY.style.display = showY ? "block" : "none";
    if (!showX && !showY) return;
    mountUi();
    const r = st.selected.getBoundingClientRect();
    const seen = seenOf(st.selected);
    if (!seen) return void (hX.style.display = hY.style.display = eX.style.display = eY.style.display = "none");
    const [left, top, width, height] = seen;
    const [right, bottom] = [left + width, top + height];
    const maxX = right < r.right ? right : innerWidth;
    const maxY = bottom < r.bottom ? bottom : innerHeight;
    const h = HANDLE_PX / st.zoom;
    const band = EDGE_PX / st.zoom;
    for (const el of [hX, hY]) el.style.borderWidth = el.style.borderRadius = `${2 / st.zoom}px`;
    setBox(hX, [gripStart(right, width, h, maxX), top + height / 2 - h / 2, h, h]);
    setBox(hY, [left + width / 2 - h / 2, gripStart(bottom, height, h, maxY), h, h]);
    setBox(eX, [gripStart(right, width, band, maxX), top, band, height]);
    setBox(eY, [left, gripStart(bottom, height, band, maxY), width, band]);
  }
  function showBadge(text, x, y) {
    const { badge } = ui2();
    mountUi();
    badge.textContent = text;
    badge.style.display = "block";
    const k = 1 / st.zoom;
    badge.style.transform = `scale(${k})`;
    badge.style.left = `${Math.min(x + 12 * k, innerWidth - (badge.offsetWidth + 4) * k)}px`;
    badge.style.top = `${Math.max(4 * k, y - 28 * k)}px`;
  }
  var hideFeedback = () => {
    const { line, zone, badge } = ui2();
    line.style.display = "none";
    zone.style.display = "none";
    badge.style.display = "none";
  };
  var scoped = (t) => st.layoutCfg.scope ? `${t} · ${st.layoutCfg.scope}` : t;
  function tokenLengths() {
    const key = document.documentElement.dataset.theme || "";
    if (st.lengthCache && st.lengthCache.key === key && st.lengthCache.n === st.tokenVars.length) return st.lengthCache.list;
    const box = document.createElement("div");
    box.setAttribute("data-dfw-ui", "");
    box.style.cssText = "position:absolute;left:-99999px;top:0;visibility:hidden;";
    const cand = st.tokenVars.filter((t) => /^(space|size)\./.test(t.name) && t.type !== "typography");
    const probes = cand.map((t) => {
      const d = document.createElement("div");
      d.style.cssText = `width:var(${t.var});height:0;`;
      box.append(d);
      return d;
    });
    (document.body || document.documentElement).append(box);
    const list = probes.map((d, i) => ({ name: cand[i].name, var: cand[i].var, px: d.getBoundingClientRect().width })).filter((t) => t.px > 0);
    box.remove();
    list.sort((a, b) => a.px - b.px || Number(/\.\d/.test(a.name)) - Number(/\.\d/.test(b.name)));
    st.lengthCache = { key, n: st.tokenVars.length, list };
    return list;
  }
  function snapOptions(el, axis) {
    const p = el.parentElement;
    if (axis === "x" && isGrid(p)) {
      const cs = getComputedStyle(p);
      const tracks = cs.gridTemplateColumns.split(/\s+/).filter((t) => /px$/.test(t)).map(parseFloat);
      const gap = parseFloat(cs.columnGap) || 0;
      const n = Math.max(1, tracks.length);
      const track = tracks.length ? tracks.reduce((a, b) => a + b, 0) / tracks.length : p.clientWidth;
      return {
        prop: LAYOUT_PROP.GRID_COLUMN,
        list: Array.from({ length: n }, (_, i) => ({
          value: `span ${i + 1}`,
          css: `span ${i + 1}`,
          label: TEXT.spanOf(i + 1, n),
          px: (i + 1) * track + i * gap
        }))
      };
    }
    const toks = tokenLengths();
    if (axis === "x") {
      const pcs = getComputedStyle(p);
      const inner = p.clientWidth - parseFloat(pcs.paddingLeft) - parseFloat(pcs.paddingRight);
      const pct = PERCENTS.map((v) => ({ value: `${v}%`, css: `${v}%`, label: `${Math.round(v)}%`, px: inner * v / 100 }));
      const sizes = toks.filter((t) => t.name.startsWith("size.") && t.px <= inner).map((t) => ({ value: t.name, css: `var(${t.var})`, label: TEXT.tokenSize(t.name, Math.round(t.px)), px: t.px }));
      return { prop: LAYOUT_PROP.WIDTH, list: [...pct, ...sizes].sort((a, b) => a.px - b.px) };
    }
    return {
      prop: LAYOUT_PROP.MIN_HEIGHT,
      list: toks.map((t) => ({ value: t.name, css: `var(${t.var})`, label: TEXT.tokenSize(t.name, Math.round(t.px)), px: t.px }))
    };
  }
  var nearest = (list, px) => list.reduce((best, o) => Math.abs(o.px - px) < Math.abs(best.px - px) ? o : best, list[0]);
  var styleProp = { [LAYOUT_PROP.GRID_COLUMN]: "gridColumn", [LAYOUT_PROP.WIDTH]: "width", [LAYOUT_PROP.MIN_HEIGHT]: "minHeight" };
  function startResize(axis, e) {
    const el = st.selected;
    const opts = snapOptions(el, axis);
    if (!opts.list.length) return post(MSG.TOAST, { message: TEXT.noSizeTokens });
    const rect = el.getBoundingClientRect();
    st.resize = {
      el,
      axis,
      rect,
      x: e.clientX,
      y: e.clientY,
      // The press is a little beside the edge: the size follows the edge, not the pointer.
      grab: axis === "x" ? e.clientX - rect.right : e.clientY - rect.bottom,
      moved: false,
      ...opts,
      pick: null,
      prev: el.style[styleProp[opts.prop]]
    };
    placeHandles();
  }
  function moveResize(e) {
    const r = st.resize;
    if (!r.moved && screenDist(e, r) < RESIZE_START_PX) return;
    if (!r.moved) {
      r.moved = true;
      placeHandles();
    }
    const px = (r.axis === "x" ? e.clientX - r.rect.left : e.clientY - r.rect.top) - r.grab;
    const o = nearest(r.list, px);
    if (o !== r.pick) {
      r.pick = o;
      r.el.style[styleProp[r.prop]] = o.css;
      reportSelection();
    }
    showBadge(scoped(r.prop === LAYOUT_PROP.GRID_COLUMN ? o.label : `${r.prop} ${o.label}`), e.clientX, e.clientY);
  }
  function endResize(commit) {
    const r = st.resize;
    st.resize = null;
    hideFeedback();
    if (r.moved) st.suppressClick = true;
    if (commit && r.moved && r.pick)
      post(MSG.LAYOUT_OP, { op: EDIT_OP.LAYOUT, id: r.el.dataset.dfwId, prop: r.prop, value: r.pick.value, label: r.pick.label });
    else r.el.style[styleProp[r.prop]] = r.prev;
    placeHandles();
    reportSelection();
  }
  var isEmptyBox = (n) => n.dataset && n.dataset.dfwId && isFlow(n) && ![...n.children].some((k) => !k.hasAttribute("data-dfw-ui")) && !n.textContent.trim();
  function dropAt(x, y) {
    const d = st.drag.el;
    let n = (
      /** @type {any} */
      document.elementFromPoint(x, y)
    );
    let c = null;
    const home = d.parentElement;
    for (let e = n; e && e !== home && e !== document.documentElement; e = e.parentElement) {
      if (isUi(e) || d.contains(e)) break;
      if (isEmptyBox(e)) return { ref: e, position: DROP.INSIDE, r: e.getBoundingClientRect() };
      if (isFlow(e) && idKids(e).length) break;
    }
    const hr = home.getBoundingClientRect();
    if (x >= hr.left && x <= hr.right && y >= hr.top && y <= hr.bottom) c = home;
    for (; !c && n && n !== document.documentElement; n = n.parentElement) {
      if (isUi(n) || d.contains(n)) return null;
      if (isFlow(n) && idKids(n).some((k2) => k2 !== d)) c = n;
    }
    if (!c) return null;
    const kids = idKids(c).filter((k2) => k2 !== d);
    if (!kids.length) return null;
    const dist = (r2) => Math.hypot(Math.max(r2.left - x, 0, x - r2.right), Math.max(r2.top - y, 0, y - r2.bottom));
    let best = null;
    for (const k2 of kids) {
      const r2 = k2.getBoundingClientRect();
      const dd = dist(r2);
      if (!best || dd < best.dd) best = { k: k2, r: r2, dd };
    }
    const { k, r } = best;
    let horizontal;
    if (isGrid(c)) horizontal = y >= r.top && y <= r.bottom;
    else horizontal = getComputedStyle(c).flexDirection.startsWith("row");
    const before = horizontal ? x < r.left + r.width / 2 : y < r.top + r.height / 2;
    return { ref: k, position: before ? DROP.BEFORE : DROP.AFTER, vertical: horizontal, r };
  }
  function armDrag(el, e) {
    st.drag = { el, x: e.clientX, y: e.clientY, active: false };
  }
  function moveDrag(e) {
    const drag = st.drag;
    const { line, zone } = ui2();
    if (!drag.active) {
      if (screenDist(e, drag) < MOVE_START_PX) return;
      drag.active = true;
      drag.prevOpacity = drag.el.style.opacity;
      drag.prevPointer = drag.el.style.pointerEvents;
      drag.el.style.opacity = "0.4";
      drag.el.style.pointerEvents = "none";
      placeHandles();
      post(MSG.HOVER, boxOf(drag.el));
    }
    const t = drag.drop = dropAt(e.clientX, e.clientY);
    mountUi();
    if (!t) {
      line.style.display = zone.style.display = "none";
      return showBadge("Drop next to a sibling in a flex or grid container, or into an empty one", e.clientX, e.clientY);
    }
    const { r } = t;
    const k = 1 / st.zoom;
    if (t.position === DROP.INSIDE) {
      line.style.display = "none";
      Object.assign(zone.style, {
        left: `${r.left}px`,
        top: `${r.top}px`,
        width: `${r.width}px`,
        height: `${Math.max(r.height, 8 * k)}px`,
        borderWidth: `${2 * k}px`,
        display: "block"
      });
      return showBadge(`Into ${t.ref.dataset.dfwId}`, e.clientX, e.clientY);
    }
    zone.style.display = "none";
    const edge = t.position === DROP.BEFORE ? t.vertical ? r.left : r.top : t.vertical ? r.right : r.bottom;
    Object.assign(
      line.style,
      t.vertical ? { left: `${edge - 2 * k}px`, top: `${r.top}px`, width: `${3 * k}px`, height: `${r.height}px` } : { left: `${r.left}px`, top: `${edge - 2 * k}px`, width: `${r.width}px`, height: `${3 * k}px` }
    );
    line.style.display = "block";
    showBadge(`${t.position === DROP.BEFORE ? "Before" : "After"} ${t.ref.dataset.dfwId}`, e.clientX, e.clientY);
  }
  function endDrag(commit) {
    const g = st.drag;
    st.drag = null;
    hideFeedback();
    if (!g?.active) return placeHandles();
    g.el.style.opacity = g.prevOpacity;
    g.el.style.pointerEvents = g.prevPointer;
    st.hoverEl = null;
    post(MSG.HOVER, { rect: null });
    st.suppressClick = true;
    const t = g.drop;
    if (commit && t && t.position === DROP.INSIDE) {
      t.ref.append(g.el);
      post(MSG.LAYOUT_OP, {
        op: EDIT_OP.MOVE,
        id: g.el.dataset.dfwId,
        ref: t.ref.dataset.dfwId,
        position: DROP.INSIDE,
        label: TEXT.movedInto(t.ref.dataset.dfwId)
      });
    } else if (commit && t) {
      const next2 = t.position === DROP.BEFORE ? t.ref : t.ref.nextSibling;
      if (next2 !== g.el && !(t.position === DROP.BEFORE && g.el.nextElementSibling === t.ref) && !(t.position === DROP.AFTER && t.ref.nextElementSibling === g.el)) {
        t.ref.parentElement.insertBefore(g.el, next2);
        post(MSG.LAYOUT_OP, {
          op: EDIT_OP.MOVE,
          id: g.el.dataset.dfwId,
          ref: t.ref.dataset.dfwId,
          position: t.position,
          label: TEXT.moved(t.position, t.ref.dataset.dfwId)
        });
      }
    }
    placeHandles();
    reportSelection();
  }
  function resetLayout(el, prop = null) {
    for (const p of prop ? [prop] : Object.keys(styleProp)) el.style[styleProp[p]] = "";
    reportSelection();
    placeHandles();
    post(MSG.LAYOUT_OP, {
      op: EDIT_OP.LAYOUT,
      id: el.dataset.dfwId,
      prop,
      value: null,
      label: TEXT.resetToAuto(prop)
    });
  }
  function layoutKey(key, shift) {
    const el = st.selected;
    if (!canLayout(el)) return post(MSG.TOAST, { message: TEXT.needsIdToMove });
    if (key === LAYOUT_KEY.RESET) return resetLayout(el);
    const back = key === KEY.LEFT || key === KEY.UP;
    if (!shift) {
      if (!canMove(el)) return post(MSG.TOAST, { message: TEXT.onlyFlexGridChildren });
      const sibs = idKids(el.parentElement);
      const i = sibs.indexOf(el);
      const ref = sibs[back ? i - 1 : i + 1];
      if (!ref) return post(MSG.TOAST, { message: back ? TEXT.alreadyFirst : TEXT.alreadyLast });
      const position = back ? DROP.BEFORE : DROP.AFTER;
      ref.parentElement.insertBefore(el, back ? ref : ref.nextSibling);
      reportSelection();
      return post(MSG.LAYOUT_OP, {
        op: EDIT_OP.MOVE,
        id: el.dataset.dfwId,
        ref: ref.dataset.dfwId,
        position,
        label: TEXT.moved(position, ref.dataset.dfwId)
      });
    }
    const axis = key === KEY.LEFT || key === KEY.RIGHT ? "x" : "y";
    const { prop, list } = snapOptions(el, axis);
    if (!list.length) return post(MSG.TOAST, { message: TEXT.noSizeTokens });
    let cur;
    if (prop === LAYOUT_PROP.GRID_COLUMN) {
      const m = /span\s+(\d+)/.exec(getComputedStyle(el).gridColumnEnd) || /span\s+(\d+)/.exec(getComputedStyle(el).gridColumnStart);
      cur = list.findIndex((o2) => o2.value === `span ${m ? m[1] : 1}`);
    } else {
      const now = axis === "x" ? el.getBoundingClientRect().width : parseFloat(getComputedStyle(el).minHeight) || 0;
      cur = list.indexOf(nearest(list, now));
      if (axis === "y" && !now) cur = -1;
    }
    const o = list[Math.max(0, Math.min(list.length - 1, cur + (back ? -1 : 1)))];
    if (cur >= 0 && o === list[cur]) return post(MSG.TOAST, { message: TEXT.alreadyAt(o.label) });
    el.style[styleProp[prop]] = o.css;
    reportSelection();
    post(MSG.LAYOUT_OP, { op: EDIT_OP.LAYOUT, id: el.dataset.dfwId, prop, value: o.value, label: o.label });
  }

  // core/studio/overlay/edit.js
  var norm = (s) => (s || "").replace(/\s+/g, " ").trim();
  function editTarget(el) {
    if (!el || el.children.length) return { error: TEXT.onlyTextOnly };
    if (/^(INPUT|TEXTAREA|SELECT|IMG|SVG|svg)$/.test(el.tagName) || !norm(el.textContent)) return { error: TEXT.noText };
    if (el.dataset.dfwId) return { el, id: el.dataset.dfwId };
    const host = el.closest("[data-dfw-id]");
    if (host && host.dataset.dfwComponent && norm(host.textContent) === norm(el.textContent)) return { el, id: host.dataset.dfwId };
    return { error: TEXT.needsIdToEdit };
  }
  function startEdit(el) {
    const t = editTarget(el);
    if (t.error) return post(MSG.TOAST, { message: t.error });
    st.editing = { el: t.el, id: t.id, orig: t.el.textContent };
    t.el.setAttribute("contenteditable", "plaintext-only");
    t.el.focus();
    const range = document.createRange();
    range.selectNodeContents(t.el);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    t.el.addEventListener("blur", onEditBlur);
    placeHandles();
  }
  function onEditBlur() {
    endEdit(true);
  }
  function endEdit(save) {
    if (!st.editing) return;
    const { el, id, orig } = st.editing;
    st.editing = null;
    el.removeEventListener("blur", onEditBlur);
    el.removeAttribute("contenteditable");
    const text = el.textContent;
    if (!save) el.textContent = orig;
    getSelection()?.removeAllRanges();
    if (save && norm(text) !== norm(orig)) post(MSG.EDIT_TEXT, { id, text: norm(text) });
    reportSelection();
  }

  // core/studio/shared/press.js
  var pressed = (el) => el.controls && (navigator.userActivation?.isActive ?? el.matches(":focus"));
  var isPlayer = (e) => {
    const el = e.composedPath()[0];
    return el instanceof HTMLMediaElement && el.controls;
  };

  // core/studio/overlay/events.js
  var capture = { capture: true };
  var PLAYER_KEYS = [KEY.SPACE, KEY.LEFT, KEY.RIGHT, KEY.UP, KEY.DOWN, KEY.HOME, KEY.END];
  var interactive = () => st.mode === MODE.SELECT || st.mode === MODE.COMMENT;
  var inEdit = (t) => st.editing && st.editing.el.contains(
    /** @type {Node} */
    t
  );
  var exact = (e) => e.metaKey || e.ctrlKey || e.altKey;
  var takes = (x, y, only) => pickAt(x, y, only) || (st.mode === MODE.COMMENT ? wholePage() : null);
  var hoverBox = (el) => {
    const box = boxOf(el);
    const word = st.marks.find((m) => m.el === el)?.word;
    return word ? { ...box, label: `${word} · ${box.label}` } : box;
  };
  var targetOf = (e) => {
    const t = (
      /** @type {HTMLElement} */
      e.target
    );
    return t.dataset?.dfwEdge ? document.elementsFromPoint(e.clientX, e.clientY).find((n) => !isUi(n)) || t : t;
  };
  var raf = 0;
  function onMouseMove(e) {
    st.pointer = { x: e.clientX, y: e.clientY, exact: exact(e) };
    if (st.midPan) return post(MSG.PAN, { phase: PHASE.MOVE, sx: e.screenX, sy: e.screenY });
    if (st.resize || st.drag) {
      if (!(e.buttons & 1)) return st.resize ? endResize(false) : endDrag(false);
      return st.resize ? moveResize(e) : moveDrag(e);
    }
    if (!interactive() || st.editing) return;
    const t = takes(e.clientX, e.clientY, exact(e));
    if (t === st.hoverEl) return;
    st.hoverEl = t;
    cancelAnimationFrame(raf);
    raf = requestAnimationFrame(() => post(MSG.HOVER, t ? hoverBox(t) : { rect: null }));
  }
  function shiftHover({ k, dx, dy }) {
    const p = st.pointer;
    if (!p || !interactive() || st.editing || st.resize || st.drag) return;
    const x = p.x * k + dx;
    const y = p.y * k + dy;
    const inside = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight;
    st.pointer = inside ? { ...p, x, y } : null;
    const t = inside ? takes(x, y, p.exact) : null;
    if (t === st.hoverEl) return;
    st.hoverEl = t;
    cancelAnimationFrame(raf);
    post(MSG.HOVER, t ? hoverBox(t) : { rect: null });
  }
  function onMouseDown(e) {
    const t = (
      /** @type {HTMLElement} */
      e.target
    );
    if (e.button === 1 && st.mode !== MODE.PRESENT) {
      e.preventDefault();
      st.midPan = true;
      return post(MSG.PAN, { phase: PHASE.START, sx: e.screenX, sy: e.screenY });
    }
    st.suppressClick = false;
    if (inEdit(t)) return;
    if (isTool(t)) return post(MSG.FOCUS);
    if (st.editing) endEdit(true);
    if (interactive() && !isUi(t)) {
      e.preventDefault();
      e.stopPropagation();
    }
    post(MSG.FOCUS);
    if (e.button !== 0 || st.mode !== MODE.SELECT) return;
    const axis = t.dataset && (t.dataset.dfwHandle || t.dataset.dfwEdge);
    if (axis && canLayout(st.selected)) {
      e.preventDefault();
      e.stopPropagation();
      return startResize(axis, e);
    }
    const carrier = st.selected?.contains(t) && !exact(e) ? carrierOf(st.selected) : null;
    if (carrier) armDrag(carrier, e);
  }
  function onMouseUp(e) {
    if (st.midPan) {
      st.midPan = false;
      e.preventDefault();
      post(MSG.PAN, { phase: PHASE.END });
    }
    if (st.resize) endResize(true);
    else if (st.drag) endDrag(true);
  }
  function onClick(e) {
    if (st.suppressClick) {
      st.suppressClick = false;
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    const at = targetOf(e);
    if (inEdit(at) || isUi(at)) return;
    if (isTool(at) || !interactive()) {
      if (innerLink(e)) return;
      if (isTool(at)) return;
    }
    if (!interactive()) return prototypeClick(e);
    e.preventDefault();
    e.stopPropagation();
    const title = at.closest("summary");
    if (title && st.mode === MODE.SELECT && document.querySelector("script[data-dfw-page]") && !title.closest("[data-dfw-component]"))
      title.parentElement.open = !title.parentElement.open;
    select(takes(e.clientX, e.clientY, exact(e)));
  }
  function onContextMenu(e) {
    if (!interactive() || st.editing || isTool(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    buildLayers();
    const items = meaningsAt(e.clientX, e.clientY).map((el) => ({ i: st.layerNode.get(el)?.node.i, label: labelOf(el) }));
    post(MSG.STACK, { x: e.clientX, y: e.clientY, items: items.filter((it) => it.i != null) });
  }
  function onDblClick(e) {
    if (st.mode !== MODE.SELECT || inEdit(e.target) || isTool(e.target)) return;
    e.preventDefault();
    e.stopPropagation();
    const t = (
      /** @type {HTMLElement} */
      targetOf(e)
    );
    if (t.dataset && t.dataset.dfwHandle && canLayout(st.selected))
      return resetLayout(st.selected, snapOptions(st.selected, t.dataset.dfwHandle).prop);
    const words = (
      /** @type {HTMLElement | undefined} */
      seenFirst(stackAt(e.clientX, e.clientY))
    );
    if (words && !words.children.length && norm(words.textContent)) {
      select(words, { inspectIt: true });
      startEdit(words);
    } else select(takes(e.clientX, e.clientY, false));
  }
  var fwd = (e, type) => post(MSG.KEY, { phase: type, key: e.key, code: e.code, meta: e.metaKey, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey });
  function onKeyDown(e) {
    if ((st.resize || st.drag) && e.key === KEY.ESCAPE) {
      e.preventDefault();
      return st.resize ? endResize(false) : endDrag(false);
    }
    if (st.editing) {
      if (e.key === KEY.ENTER && !e.shiftKey) {
        e.preventDefault();
        endEdit(true);
      } else if (e.key === KEY.ESCAPE) {
        e.preventDefault();
        endEdit(false);
      }
      return;
    }
    const target = (
      /** @type {any} */
      e.target
    );
    const typing = isTypingTarget(target);
    if (isTool(target) && (typing || e.key === KEY.TAB || e.key === KEY.ENTER)) return;
    if (st.mode === MODE.PRESENT || st.mode === MODE.INTERACT) {
      if (typing) return e.key === KEY.ESCAPE && fwd(e, PHASE.DOWN);
      if (isPlayer(e) && PLAYER_KEYS.includes(e.key)) return;
      if (st.mode === MODE.PRESENT && (e.key === KEY.LEFT || e.key === KEY.RIGHT) && !e.metaKey && !e.ctrlKey) e.preventDefault();
      if (st.mode === MODE.INTERACT && e.key === KEY.SPACE) e.preventDefault();
      return fwd(e, PHASE.DOWN);
    }
    if (typing && !interactive()) return;
    if (
      /** @type {string[]} */
      [KEY.SPACE, KEY.UP, KEY.DOWN, KEY.LEFT, KEY.RIGHT, KEY.TAB].includes(e.key) || e.metaKey || e.ctrlKey
    ) {
      if (!(e.metaKey && ["c", "v", "x", "a", "r", "q", "w", "t"].includes(e.key.toLowerCase()))) e.preventDefault();
    }
    fwd(e, PHASE.DOWN);
  }
  function innerLink(e) {
    if (st.mode === MODE.PRESENT) return false;
    const a = (
      /** @type {any} */
      e.target.closest?.('a[href^="#"]')
    );
    const to = a && document.getElementById(decodeURIComponent(a.hash.slice(1)));
    if (!to) return false;
    e.preventDefault();
    unfold(to);
    post(MSG.REVEAL, { rect: rectOf(to) });
    return true;
  }
  function scrollsInTool(e) {
    const target = (
      /** @type {any} */
      e.target
    );
    if (!isTool(target)) return false;
    for (let el = target; el && isTool(el); el = el.parentElement) {
      const room = e.deltaY < 0 ? el.scrollTop : el.scrollHeight - el.clientHeight - el.scrollTop;
      if (room > 1 && /auto|scroll/.test(getComputedStyle(el).overflowY)) return true;
    }
    return false;
  }
  function prototypeClick(e) {
    const target = (
      /** @type {any} */
      e.target
    );
    const goto = target.closest && target.closest("[data-dfw-goto]");
    if (goto) {
      e.preventDefault();
      e.stopPropagation();
      return post(MSG.GOTO, { goto: goto.getAttribute("data-dfw-goto") });
    }
    const a = target.closest && target.closest("a[href]");
    if (!a || e.defaultPrevented) return;
    const href = a.getAttribute("href");
    if (!href || href.startsWith("#") || /^(javascript|mailto|tel):/i.test(href)) return;
    const url = new URL(href, location.href);
    e.preventDefault();
    if (url.origin !== location.origin) return void window.open(url.href, "_blank", "noopener");
    post(MSG.GOTO, { href: url.pathname + url.search });
  }
  function listenInput() {
    document.addEventListener("mousemove", onMouseMove, capture);
    document.addEventListener("mouseleave", () => {
      st.hoverEl = null;
      st.pointer = null;
      post(MSG.HOVER, { rect: null });
    });
    document.addEventListener("mousedown", onMouseDown, capture);
    document.addEventListener("mouseup", onMouseUp, capture);
    document.addEventListener("auxclick", (e) => e.button === 1 && e.preventDefault(), capture);
    document.addEventListener("click", onClick, capture);
    document.addEventListener("dblclick", onDblClick, capture);
    document.addEventListener("contextmenu", onContextMenu, capture);
    document.addEventListener("submit", (e) => e.cancelable && e.preventDefault(), capture);
    addEventListener(
      "wheel",
      (e) => {
        if (st.mode === MODE.PRESENT) return;
        if (!e.ctrlKey && !e.metaKey && scrollsInTool(e)) return;
        e.preventDefault();
        post(MSG.WHEEL, {
          dx: e.deltaX,
          dy: e.deltaY,
          dm: e.deltaMode,
          ctrl: e.ctrlKey || e.metaKey,
          shift: e.shiftKey,
          x: e.clientX,
          y: e.clientY
        });
      },
      { passive: false, capture: true }
    );
    document.addEventListener("keydown", onKeyDown, capture);
    document.addEventListener("keyup", (e) => !st.editing && st.mode !== MODE.PRESENT && e.key === KEY.SPACE && fwd(e, PHASE.UP), capture);
    addEventListener(
      "scroll",
      () => {
        reportSelection();
        if (st.pins.length) reportPins({ moved: true });
        if (st.hoverEl) post(MSG.HOVER, hoverBox(st.hoverEl));
      },
      true
    );
  }

  // core/studio/overlay/morph.js
  var keyOf = (n) => n.nodeType === 1 ? (
    /** @type {Element} */
    n.getAttribute("data-dfw-id") || /** @type {Element} */
    n.id || null
  ) : null;
  var sameKind = (a, b) => a.nodeType === b.nodeType && a.nodeName === b.nodeName;
  var sheetPath = (href) => {
    try {
      return new URL(href, location.href).pathname;
    } catch {
      return href;
    }
  };
  var NO_NAMES = /* @__PURE__ */ new Set();
  var OWN = "data-dfw-own";
  var ownNames = (el) => el.hasAttribute(OWN) ? new Set((el.getAttribute(OWN) || "").split(" ")) : NO_NAMES;
  var ROOT_OWNED = /* @__PURE__ */ new Set(["data-theme", "data-state", "style"]);
  var STILL = "data-dfw-still";
  var hasScript = (n) => n.nodeType === 1 && (n.nodeName === "SCRIPT" || /** @type {Element} */
  n.querySelector("script"));
  function syncAttrs(from, to, changed, keepNames = ownNames(to)) {
    if (from.nodeName === "LINK" && sheetPath(from.getAttribute("href") || "") === sheetPath(to.getAttribute("href") || "")) return;
    let diff = false;
    for (const a of [...from.attributes]) {
      if (a.name === "contenteditable" || a.name === STILL || keepNames.has(a.name) || to.hasAttribute(a.name)) continue;
      from.removeAttribute(a.name);
      diff = true;
    }
    for (const a of [...to.attributes]) {
      if (keepNames.has(a.name) || from.getAttribute(a.name) === a.value) continue;
      from.setAttribute(a.name, a.value);
      diff = true;
    }
    if (diff) changed.add(from);
  }
  function morph(from, to, changed, keep = null) {
    if (keep && from === keep) return;
    syncAttrs(from, to, changed);
    const olds = [...from.childNodes].filter((n) => !(n.nodeType === 1 && /** @type {Element} */
    n.hasAttribute("data-dfw-ui")));
    const keyed = /* @__PURE__ */ new Map();
    for (const o of olds) {
      const k = keyOf(o);
      if (k && !keyed.has(k)) keyed.set(k, o);
    }
    const used = /* @__PURE__ */ new Set();
    const plan = [];
    let i = 0;
    for (const n of [...to.childNodes]) {
      const k = keyOf(n);
      let match2 = null;
      if (k) {
        const o = keyed.get(k);
        if (o && !used.has(o) && sameKind(o, n)) match2 = o;
      } else {
        while (i < olds.length && used.has(olds[i])) i++;
        for (let j = i; j < Math.min(olds.length, i + 8) && !match2; j++)
          if (!used.has(olds[j]) && !keyOf(olds[j]) && olds[j].isEqualNode(n)) match2 = olds[j];
        if (!match2 && olds[i] && sameKind(olds[i], n) && !keyOf(olds[i])) match2 = olds[i];
      }
      if (match2) used.add(match2);
      plan.push([n, match2]);
    }
    for (const o of olds) {
      if (used.has(o)) continue;
      if (hasScript(o)) throw new Error("script removed");
      o.remove();
      if (o.nodeType === 1 || (o.nodeValue || "").trim()) changed.add(from);
    }
    let prev = null;
    for (const [n, match2] of plan) {
      const want = prev ? prev.nextSibling : from.firstChild;
      let node = match2;
      if (!node) {
        if (hasScript(n)) throw new Error("script added");
        node = /** @type {ChildNode} */
        from.ownerDocument.importNode(n, true);
        from.insertBefore(node, want);
        if (node.nodeType === 1) changed.add(node);
        else if ((node.nodeValue || "").trim()) changed.add(from);
      } else {
        if (node !== want) from.insertBefore(node, want);
        if (node.nodeType !== 1) {
          if (node.nodeValue !== n.nodeValue) {
            node.nodeValue = n.nodeValue;
            if (node.nodeType === 3) changed.add(from);
          }
        } else if (node.nodeName === "SCRIPT") {
          if (
            /** @type {Element} */
            node.outerHTML !== /** @type {Element} */
            n.outerHTML
          ) throw new Error("script changed");
        } else if (!node.isEqualNode(n)) morph(
          /** @type {Element} */
          node,
          /** @type {Element} */
          n,
          changed,
          keep
        );
      }
      prev = node;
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
    const asked2 = new XMLHttpRequest();
    asked2.timeout = 2e3;
    asked2.onloadend = () => done(asked2.status === 200 || asked2.status === 0 ? asked2.responseText || "" : "");
    try {
      asked2.open(METHOD.GET, src);
      asked2.send();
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
  function roots() {
    const all = [document];
    for (const root of all) for (const el of root.querySelectorAll("*")) if (el.shadowRoot) all.push(el.shadowRoot);
    return all;
  }

  // core/studio/overlay/media.js
  var capture2 = { capture: true };
  var SCRIPTED = /\bnew\s+(?:Audio|(?:webkit)?AudioContext)\b|\bspeechSynthesis\b/;
  var CAN_MOVE = /\.(gif|a?png|webp|avif|svg)$/i;
  var GAP = 6;
  var layer = null;
  var marks = [];
  var moving = null;
  var pathOf = (src) => {
    try {
      const url = new URL(src, location.href);
      return url.origin === location.origin ? decodeURIComponent(url.pathname) : "";
    } catch {
      return "";
    }
  };
  async function movingPictures() {
    try {
      const res = await fetch(PATH.MOVING, { cache: "no-store" });
      return new Set(
        /** @type {string[]} */
        res.ok ? await res.json() : []
      );
    } catch {
      return /* @__PURE__ */ new Set();
    }
  }
  var MEDIA = "img, svg, audio, video";
  function everything(name) {
    return roots().flatMap((root) => (
      /** @type {any[]} */
      [...root.querySelectorAll(name)]
    ));
  }
  async function found() {
    const out = [];
    const seen = (el) => el.getClientRects().length > 0;
    let hidden = [...document.scripts].some((s) => !s.src && SCRIPTED.test(s.textContent || ""));
    for (const el of [...everything("video"), ...everything("audio")]) {
      if (el.nodeName === "VIDEO" && seen(el)) out.push({ el, text: TEXT.media.film });
      else if (seen(el)) out.push({ el, text: TEXT.media.sound });
      else hidden = true;
    }
    if (hidden) out.push({ el: null, text: TEXT.media.sound });
    const pictures = everything("img").filter((i) => seen(i) && CAN_MOVE.test(pathOf(i.currentSrc || i.src)));
    if (!pictures.length) return out;
    const names = await (moving || (moving = movingPictures()));
    for (const el of pictures) if (names.has(pathOf(el.currentSrc || el.src))) out.push({ el, text: TEXT.media.moving });
    return out;
  }
  var stills = /* @__PURE__ */ new Map();
  var sheet = new CSSStyleSheet();
  var count = 0;
  async function firstFrame(img) {
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [img.naturalWidth, img.naturalHeight];
    canvas.getContext("2d")?.drawImage(img, 0, 0);
    const blob = await new Promise((done) => canvas.toBlob(done));
    if (!blob) return "";
    const url = URL.createObjectURL(blob);
    const ready2 = new Image();
    ready2.src = url;
    await ready2.decode();
    return url;
  }
  function rules() {
    const all = [...stills.values()].filter((still) => still.url);
    sheet.replaceSync(all.map(({ n, url }) => `img[${STILL}="${n}"]{content:url("${url}")!important}`).join("\n"));
  }
  function tidy() {
    const used = new Set(everything("img").map((img) => img.getAttribute(STILL)));
    for (const [src, still] of stills) {
      if (!still.url || used.has(String(still.n))) continue;
      URL.revokeObjectURL(still.url);
      stills.delete(src);
    }
    rules();
  }
  async function hold(pictures) {
    for (const img of pictures) {
      const src = img.currentSrc || img.src;
      if (!img.complete || !img.naturalWidth) {
        img.addEventListener("load", markMedia, { once: true });
        continue;
      }
      const make = () => isOwnSvg(src) ? stillCopy(src) : firstFrame(img);
      const still = stills.get(src) || { n: ++count, copy: make().then((url) => url || "", () => ""), url: "" };
      stills.set(src, still);
      still.url = await still.copy;
      if (!still.url || (img.currentSrc || img.src) !== src) continue;
      img.setAttribute(STILL, String(still.n));
      const root = (
        /** @type {Document | ShadowRoot} */
        img.getRootNode()
      );
      if (!root.adoptedStyleSheets.includes(sheet)) root.adoptedStyleSheets.push(sheet);
      rules();
    }
    tidy();
  }
  function holderOf(el) {
    let at = el;
    for (let root = at.getRootNode(); root instanceof ShadowRoot; root = at.getRootNode()) at = root.host;
    return (
      /** @type {HTMLElement} */
      at
    );
  }
  var SIGNS = {
    [TEXT.media.sound]: "M3 6v4h2.5L9 13V3L5.5 6zM11 5.5a3.5 3.5 0 0 1 0 5z",
    [TEXT.media.film]: "M4.5 2.5v11L13 8z",
    [TEXT.media.moving]: "M2 4h9v8H2zM12 5.5h1V12h-1zM14 7h1v4h-1z"
  };
  var ROOM = { width: 160, height: 90 };
  var SIGN = 14;
  function placeMarks() {
    const taken = [];
    st.marks = [];
    for (const m of marks) {
      const away = !!m.el && !seenOf(m.el);
      m.mark.style.visibility = away ? "hidden" : "";
      if (away) continue;
      const r = m.el ? m.el.getBoundingClientRect() : null;
      let scale = Math.min(1 / st.zoom, 2.5);
      if (m.sign && r) scale = Math.min(scale, Math.max(0.7, Math.min(r.width, r.height) / 3 / SIGN));
      const gap = m.sign ? 2 : GAP;
      const box = new DOMRect((r?.left ?? 0) + gap, (r?.top ?? 0) + gap, m.width * scale, m.height * scale);
      const meets = (o) => box.left < o.right && o.left < box.right && box.top < o.bottom && o.top < box.bottom;
      for (let other = taken.find(meets); other; other = taken.find(meets)) box.x = other.right + 2;
      taken.push(box);
      if (m.el) st.marks.push({ el: holderOf(m.el), word: m.text, box });
      m.mark.style.transform = `translate(${box.x}px, ${box.y}px) scale(${scale})`;
    }
  }
  async function mark() {
    for (const svg of everything("svg")) endSvg(svg);
    const list = await found();
    layer?.remove();
    layer = null;
    marks = [];
    st.marks = [];
    hold(
      /** @type {HTMLImageElement[]} */
      list.filter((m) => m.text === TEXT.media.moving).flatMap((m) => m.el || [])
    );
    if (!list.length) return;
    layer = document.createElement("div");
    layer.setAttribute("data-dfw-ui", "");
    layer.style.cssText = "position:fixed;inset:0;overflow:hidden;pointer-events:none;z-index:2147483645;";
    for (const { el, text } of list) {
      const r = el?.getBoundingClientRect();
      const sign = Boolean(!r || r.width < ROOM.width || r.height < ROOM.height);
      const m = document.createElement("div");
      m.setAttribute("data-dfw-ui", "");
      m.dataset.dfwMedia = text;
      m.title = text;
      m.style.cssText = "position:fixed;left:0;top:0;transform-origin:0 0;border-radius:4px;background:rgba(20,20,20,.82);color:#fff;font:600 11px/16px system-ui,sans-serif;letter-spacing:0;text-transform:none;white-space:nowrap;" + (sign ? `width:${SIGN}px;height:${SIGN}px;` : "padding:1px 6px;");
      if (sign)
        m.innerHTML = `<svg viewBox="0 0 16 16" width="${SIGN}" height="${SIGN}" style="display:block"><path fill="currentColor" d="${SIGNS[text]}"/></svg>`;
      else m.textContent = text;
      layer.append(m);
      marks.push({ el, text, mark: m, sign, width: 0, height: 0 });
    }
    document.documentElement.append(layer);
    for (const m of marks) [m.width, m.height] = [m.mark.offsetWidth, m.mark.offsetHeight];
    placeMarks();
  }
  var soon;
  function markMedia() {
    if (window.name === PRESENTER) return;
    clearTimeout(soon);
    soon = setTimeout2(mark, 120);
  }
  function onChange(changes) {
    const ours = (n) => n.nodeType !== 1 || /** @type {Element} */
    n.hasAttribute("data-dfw-ui");
    const plays = (n) => !ours(n) && /** @type {Element} */
    n.matches(`${MEDIA}, :has(${MEDIA})`);
    let again = false;
    for (const { type, target, addedNodes } of changes) {
      if (type === "childList") again || (again = [...addedNodes].some(plays));
      else if (target.nodeName === "IMG" || target.nodeName === "SOURCE") {
        const holder = (
          /** @type {Element} */
          target
        );
        (target.nodeName === "IMG" ? holder : holder.parentElement?.querySelector("img"))?.removeAttribute(STILL);
        again = true;
      }
    }
    if (again) markMedia();
  }
  function onAct(e) {
    if (e.isTrusted && st.mode === MODE.PRESENT) window.__dfwQuiet?.acted();
  }
  function listenMedia() {
    for (const type of ["pointerdown", "keydown"]) document.addEventListener(type, onAct, capture2);
    addEventListener("scroll", () => marks.length && placeMarks(), true);
    for (const type of ["load", "resize"]) addEventListener(type, markMedia);
    if (window.name === PRESENTER) return;
    new MutationObserver(onChange).observe(document, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["src", "srcset"]
    });
  }

  // core/studio/overlay/motion.js
  var ARRIVAL_MS = 2e3;
  var RESIZE_MS = 600;
  var LOAD_MS = 6e3;
  var LOOK_MS = 1e3;
  var SELDOM_MS = 5e3;
  var SLOW_MS = 10;
  var LONG_MS = 1e4;
  var asked = false;
  var free = Infinity;
  var held = /* @__PURE__ */ new Map();
  var look = LOOK_MS;
  var next;
  function isEndless(a) {
    const rate = a.playbackRate;
    if (!rate || a.playState !== "running" || a.timeline !== document.timeline) return false;
    const at = Number(a.currentTime ?? 0);
    const way = rate > 0 ? Number(a.effect?.getComputedTiming().endTime ?? 0) - at : at;
    return way / Math.abs(rate) > LONG_MS;
  }
  function stand() {
    for (const a of held.keys()) if (a.playbackRate !== 0 || a.playState === "idle") held.delete(a);
    const from = performance.now();
    const running = roots().flatMap((root) => root.getAnimations());
    for (const a of running) {
      if (held.has(a) || !isEndless(a)) continue;
      held.set(a, a.playbackRate);
      a.playbackRate = 0;
    }
    look = performance.now() - from > SLOW_MS ? SELDOM_MS : LOOK_MS;
  }
  function go() {
    for (const [a, rate] of held) if (a.playbackRate === 0 && a.playState !== "idle") a.playbackRate = rate;
    held.clear();
  }
  function settle() {
    clearTimeout(next);
    const left = free - performance.now();
    const moves = asked || left > 0;
    window.__dfwQuiet?.hold?.(!moves);
    if (moves) go();
    else stand();
    for (let i = 0; i < window.frames.length; i++) {
      try {
        window.frames[i].__dfwMotion?.ask(moves);
      } catch {
      }
    }
    if (asked) return;
    if (!moves) next = setTimeout2(settle, look);
    else if (left < Infinity) next = setTimeout2(settle, left);
  }
  function letMove(ms) {
    if (free === Infinity) return;
    free = Math.max(free, performance.now() + ms);
    settle();
  }
  var arrived = () => {
    if (free !== Infinity) return;
    free = performance.now() + ARRIVAL_MS;
    try {
      asked || (asked = Boolean(window.parent.__dfwMotion?.asked()));
    } catch {
    }
    settle();
  };
  var updated = () => letMove(ARRIVAL_MS);
  function ask(on) {
    if (asked === on) return;
    asked = on;
    settle();
  }
  function listenMotion() {
    if (presented()) return;
    window.__dfwMotion = { ask, asked: () => asked };
    addEventListener("resize", () => letMove(RESIZE_MS));
    if (document.readyState === "complete") return arrived();
    addEventListener("load", arrived);
    setTimeout2(arrived, LOAD_MS);
  }

  // core/studio/overlay/verify.js
  function rulesOf(rules2, pick, out = []) {
    for (
      const r of
      /** @type {any[]} */
      [...rules2]
    ) {
      if (r.cssRules && !r.selectorText) {
        if (!r.media || matchMedia(r.media.mediaText).matches) rulesOf(r.cssRules, pick, out);
      } else if (r.selectorText && pick(r)) out.push(r);
    }
    return out;
  }
  function knownProp(prop) {
    return Object.hasOwn(styleProp, prop);
  }
  function verifyLayout(d) {
    const el = (
      /** @type {HTMLElement | null} */
      document.querySelector(`[data-dfw-id="${CSS.escape(d.id)}"]`)
    );
    const sheet2 = (
      /** @type {HTMLStyleElement | null} */
      document.querySelector("style[data-dfw-layout]")?.sheet
    );
    if (!el || !sheet2 || !knownProp(d.prop)) return;
    const own2 = rulesOf(sheet2.cssRules, (r) => r.style.getPropertyValue(d.prop) && el.matches(r.selectorText));
    if (!own2.length) return;
    const read = () => (d.prop === LAYOUT_PROP.GRID_COLUMN ? ["gridColumnStart", "gridColumnEnd"] : [styleProp[d.prop]]).map((k) => getComputedStyle(el)[k]).join(" / ");
    const prev = el.style.getPropertyValue(d.prop);
    const prevPrio = el.style.getPropertyPriority(d.prop);
    const now = read();
    el.style.setProperty(d.prop, own2.at(-1).style.getPropertyValue(d.prop), "important");
    const ideal = read();
    el.style.setProperty(d.prop, prev, prevPrio);
    if (now === ideal) return;
    const by = conflictFor(el, d.prop, sheet2);
    post(MSG.LAYOUT_CONFLICT, { id: d.id, prop: d.prop, selector: by });
    post(MSG.TOAST, {
      message: TEXT.layoutConflict(d.id, d.prop, by)
    });
  }
  var LONGHANDS = {
    [LAYOUT_PROP.GRID_COLUMN]: ["grid-column", "grid-column-start", "grid-column-end", "grid-area"],
    [LAYOUT_PROP.WIDTH]: ["width"],
    [LAYOUT_PROP.MIN_HEIGHT]: ["min-height"]
  };
  function specificity(sel) {
    const s = sel.replace(/:where\([^)]*\)/g, "").replace(/:(?:not|is|has)\(/g, "(").replace(/"[^"]*"|'[^']*'/g, "");
    return [
      (s.match(/#[\w-]/g) || []).length,
      (s.match(/\.[\w-]|\[|:(?!:)[\w-]/g) || []).length,
      (s.replace(/[#.:][\w-]+|\[[^\]]*\]/g, " ").match(/(^|[\s>+~(,])[a-z][\w-]*/gi) || []).length
    ];
  }
  function conflictFor(el, prop, dfwSheet) {
    const names = LONGHANDS[prop];
    if (names.some((n) => el.style.getPropertyValue(n))) return "style attribute";
    const hits = [];
    const matches = (x) => {
      try {
        return el.matches(x);
      } catch {
        return false;
      }
    };
    for (const sh of document.styleSheets) {
      if (sh === dfwSheet) continue;
      let rules2 = [];
      try {
        rules2 = rulesOf(sh.cssRules, (r) => names.some((n) => r.style.getPropertyValue(n)));
      } catch {
      }
      for (const r of rules2) {
        const sel = r.selectorText.split(",").map((x) => x.trim()).find(matches);
        const n = names.find((x) => r.style.getPropertyValue(x));
        if (sel) hits.push({ sel, imp: r.style.getPropertyPriority(n) === "important", sp: specificity(sel) });
      }
    }
    hits.sort((a, b) => Number(b.imp) - Number(a.imp) || b.sp[0] - a.sp[0] || b.sp[1] - a.sp[1] || b.sp[2] - a.sp[2]);
    return hits[0]?.sel || null;
  }

  // core/studio/overlay/update.js
  var ready = (soft) => {
    reportSize();
    markMedia();
    post(MSG.READY, { href: location.pathname + location.search, title: document.title, soft: soft === true });
  };
  function swapSheets(files) {
    for (
      const link of
      /** @type {HTMLLinkElement[]} */
      [...document.querySelectorAll('link[rel~="stylesheet"][href]')]
    ) {
      const p = sheetPath(link.getAttribute("href"));
      if (!files.some((f) => p.endsWith(`/${f}`))) continue;
      const next2 = (
        /** @type {HTMLLinkElement} */
        link.cloneNode()
      );
      next2.setAttribute("href", `${p}?v=${Date.now()}`);
      const done = () => {
        link.remove();
        document.dispatchEvent(new CustomEvent(PAGE_EVENT.PATCHED));
        reportSize();
        reportSelection();
        if (st.pins.length) reportPins();
      };
      next2.addEventListener("load", done);
      next2.addEventListener("error", done);
      link.after(next2);
    }
  }
  async function softReload(d) {
    try {
      const res = await fetch(location.href, { cache: "no-store" });
      if (!res.ok) throw new Error(String(res.status));
      const doc = new DOMParser().parseFromString(await res.text(), "text/html");
      if ([...doc.scripts].some((s) => !s.hasAttribute("data-dfw-overlay") && !s.hasAttribute("data-dfw-page")))
        throw new Error("page script");
      const changed = /* @__PURE__ */ new Set();
      const keep = st.editing ? st.editing.el : null;
      syncAttrs(document.documentElement, doc.documentElement, changed, ROOT_OWNED);
      morph(document.head, doc.head, changed, keep);
      morph(document.body, doc.body, changed, keep);
      swapSheets(d.files || []);
      document.dispatchEvent(new CustomEvent(PAGE_EVENT.PATCHED));
      st.hoverEl = null;
      st.layerEls = [];
      st.layerNode = /* @__PURE__ */ new Map();
      st.tokenCache = null;
      if (st.selected && !st.selected.isConnected) st.selected = null;
      ready(true);
      updated();
      const els = (
        /** @type {HTMLElement[]} */
        [...changed].filter(
          (el) => el.nodeType === 1 && el.isConnected && el !== document.documentElement && el !== document.body && !document.head.contains(el) && !isUi(el) && el.getClientRects().length
        )
      );
      const tops = els.filter((el) => !els.some((o) => o !== el && o.contains(el)));
      post(MSG.CHANGED, {
        agent: !!d.agent,
        count: tops.length,
        items: tops.slice(0, 4).map((el) => ({ rect: rectOf(el), label: labelOf(meaning(el) || el) }))
      });
    } catch {
      location.reload();
    }
  }

  // core/studio/overlay/places.js
  var MARK = "data-dfw-place";
  var LABEL_MAX = 60;
  var places = [];
  var listening = false;
  function leadsTo(el) {
    const goto = el.getAttribute("data-dfw-goto");
    if (goto !== null) return goto.trim() ? { goto } : null;
    const href = el.getAttribute("href") || "";
    if (el.closest("[data-dfw-goto]") || !href || href.startsWith("#") || /^(javascript|mailto|tel):/i.test(href)) return null;
    try {
      const url = new URL(href, location.href);
      return url.origin === location.origin ? { href: url.pathname + url.search } : null;
    } catch {
      return null;
    }
  }
  var labelOf2 = (el) => (el.innerText || el.getAttribute("aria-label") || el.title || el.querySelector("img")?.alt || "").replace(/\s+/g, " ").trim().slice(0, LABEL_MAX);
  function sendPlaces() {
    const found2 = (
      /** @type {HTMLElement[]} */
      [...document.querySelectorAll("[data-dfw-goto], a[href]")].filter((el) => el.checkVisibility?.({ visibilityProperty: true }) ?? el.getClientRects().length > 0).flatMap((el) => {
        const to = leadsTo(el);
        return to ? [{ el, place: { ...to, label: labelOf2(el) } }] : [];
      })
    );
    places = found2.map((f) => f.el);
    post(MSG.PLACES, { places: found2.map((f) => f.place) });
    if (listening) return;
    listening = true;
    document.addEventListener("click", () => setTimeout(sendPlaces, 250), { capture: true });
    for (const type of ["pointerdown", "keydown"]) document.addEventListener(type, () => post(MSG.TOUCHED, {}), { capture: true });
    const onPlayer = (e) => pressed(
      /** @type {HTMLMediaElement} */
      e.target
    ) && post(MSG.TOUCHED, {});
    for (const type of ["play", "pause", "volumechange"]) document.addEventListener(type, onPlayer, { capture: true });
  }
  var STYLE = `[${MARK}]{outline:2px dashed #0d99ff!important;outline-offset:0!important}
[${MARK}=next]{outline:3px solid #0d99ff!important;outline-offset:2px!important;animation:dfw-place 1.2s ease-in-out infinite}
@keyframes dfw-place{50%{outline-color:#0d99ff66}}
@media(prefers-reduced-motion:reduce){[${MARK}=next]{animation:none}}`;
  function markPlaces({ on, next: next2 }) {
    for (const el of document.querySelectorAll(`[${MARK}]`)) el.removeAttribute(MARK);
    for (const i of on) places[i]?.setAttribute(MARK, i === next2 ? "next" : "");
    if (!document.getElementById("dfw-places")) {
      const style = document.createElement("style");
      style.id = "dfw-places";
      style.setAttribute("data-dfw-ui", "");
      style.textContent = STYLE;
      document.head.append(style);
    }
  }
  function showPlace({ i }) {
    const r = places[i]?.getBoundingClientRect();
    if (!r || r.top >= 0 && r.bottom <= innerHeight) return;
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    places[i].scrollIntoView({ block: "center", behavior: still ? "auto" : "smooth" });
  }

  // core/studio/overlay/messages.js
  var interactive2 = () => st.mode === MODE.SELECT || st.mode === MODE.COMMENT;
  var reach = null;
  function reachControls(on) {
    if (!reach) {
      reach = new CSSStyleSheet();
      reach.replaceSync(":is(button, input, select, textarea):disabled, ::-webkit-media-controls { pointer-events: none !important; }");
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, reach];
    }
    reach.disabled = !on;
  }
  var placeOf = (d) => (
    /** @type {HTMLElement | null} */
    d.dfwId && document.querySelector(byId(d.dfwId)) || d.component && document.querySelector(`[data-dfw-component="${CSS.escape(d.component)}"]`) || null
  );
  var ON = {
    [MSG.MODE]: (d) => {
      st.mode = d.mode;
      reachControls(interactive2());
      if (!interactive2()) {
        st.hoverEl = null;
        post(MSG.HOVER, { rect: null });
      }
      document.documentElement.style.cursor = st.mode === MODE.COMMENT ? "crosshair" : "";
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
      st.layoutCfg = { enabled: !!d.enabled, scope: d.scope || "" };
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
    [MSG.LAYERS]: () => post(MSG.LAYERS, { tree: buildLayers(), selected: st.selected ? st.layerNode.get(st.selected)?.node.i ?? null : null }),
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
      const el = d.keep && st.selected?.isConnected && st.selected || (d.keep ? foundBy(d) : meantBy(d));
      if (el) {
        if (!d.keep) unfold(el);
        return select(el, { scroll: !!d.scroll });
      }
      if (d.required) post(MSG.TOAST, { message: TEXT.elementNotFound(d.dfwId || d.selector) });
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
        el && el.getClientRects().length ? { rect: rectOf(el), label: labelOf(el) } : { rect: null, fallback: !!d.fallback }
      );
    },
    [MSG.EDIT]: () => {
      if (st.selected) startEdit(st.selected);
    },
    [MSG.NAV]: (d) => {
      if (!st.selected?.isConnected) return select(null);
      const next2 = navLayer(d.dir);
      if (next2) select(next2, { scroll: true });
      else if (d.leave) select(null);
      else if (d.tab) post(MSG.NAV, { dir: d.dir });
    }
  };
  function listenStudio() {
    addEventListener("message", (e) => {
      if (e.source !== parent || e.origin !== location.origin) return;
      const d = e.data || {};
      if (Object.hasOwn(ON, d.type)) ON[d.type](d);
    });
  }

  // core/studio/overlay/main.js
  Object.assign(ui, { editTarget, placeHandles });
  function main() {
    if (window.__dfwOverlay) return;
    window.__dfwOverlay = true;
    const LIVE = Boolean(document.currentScript && document.currentScript.hasAttribute("data-dfw-live"));
    const params = new URLSearchParams(location.search);
    if (!LIVE && params.get("theme")) document.documentElement.dataset.theme = params.get("theme");
    if (!LIVE && params.get("state")) document.documentElement.dataset.state = params.get("state");
    if (window.parent === window && !LIVE) return;
    if (LIVE) {
      window.__dfwTargetInfo = info;
      return;
    }
    listenInput();
    listenStudio();
    listenMedia();
    listenMotion();
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ready);
    else ready();
    addEventListener("load", reportSize);
    const moved = () => {
      reportSize();
      reportSelection();
      if (st.pins.length) reportPins();
    };
    if (document.fonts) document.fonts.ready.then(moved);
    if (window.ResizeObserver && document.documentElement) {
      let t;
      new ResizeObserver(() => {
        clearTimeout(t);
        t = setTimeout2(moved, 100);
      }).observe(document.documentElement);
    }
  }
  main();
})();
