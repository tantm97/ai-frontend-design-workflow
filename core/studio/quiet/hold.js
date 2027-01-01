// @ts-check
// Slows what the scripts of a page do again and again (requestAnimationFrame loops, short timers)
// while its frame rests in the canvas: many frames are seen at once, and each loop costs the
// Studio's own thread. Nothing is lost: what a page asks for once runs at once, and a loop goes on
// about once a second. overlay/motion.js says when a frame rests.

/** What is held runs again after this long. */
const EVERY_MS = 1000;
/** A timer shorter than this can be a loop that draws; a longer one is left alone. */
const SHORT_MS = 250;
/** Animation frames, and short timers, that a page has at once before they are held. */
const FRAMES = 4;
const TIMERS = 20;
/** Our numbers start above those the browser gives for the timers that are left to it. */
const FIRST_ID = 2 ** 30;

/** The browser's own functions, for the Studio's scripts in the page. */
const own = {
  requestAnimationFrame: window.requestAnimationFrame?.bind(window),
  cancelAnimationFrame: window.cancelAnimationFrame?.bind(window),
  setTimeout: window.setTimeout.bind(window),
  clearTimeout: window.clearTimeout.bind(window),
  setInterval: window.setInterval.bind(window),
  clearInterval: window.clearInterval.bind(window),
};

let holding = false;
let lastId = FIRST_ID;

/** Run `work`; an error of it is told like any other of the page, and stops nothing else. */
function run(/** @type {() => void} */ work) {
  try {
    work();
  } catch (e) {
    reportError(e);
  }
}

/**
 * `most` turns at once; then none until a whole second went by without one asked for. Every second
 * in between, `again` runs what was held.
 * @param {number} most
 * @param {() => void} again
 */
function turns(most, again) {
  let left = most;
  let asked = false;
  let ticks = false;
  const tick = () => {
    ticks = asked;
    if (!asked) left = most;
    else {
      asked = false;
      own.setTimeout(tick, EVERY_MS);
      again();
    }
  };
  return {
    /** Whether the one who asks may go now. */
    take() {
      asked = true;
      if (!ticks) {
        ticks = true;
        own.setTimeout(tick, EVERY_MS);
      }
      if (!left) return false;
      left--;
      return true;
    },
  };
}

/** @type {Map<number, FrameRequestCallback>} the callbacks that wait for a frame, in their order */
const frames = new Map();
let drawing = 0;
const draw = () => {
  if (frames.size) drawing ||= own.requestAnimationFrame(onFrame);
};
const frameTurns = turns(FRAMES, draw);

function onFrame(/** @type {number} */ now) {
  drawing = 0;
  for (const id of [...frames.keys()]) {
    const callback = frames.get(id); // one before it can cancel it
    frames.delete(id);
    if (callback) run(() => callback(now));
  }
}

function requestFrame(/** @type {FrameRequestCallback} */ callback) {
  if (typeof callback !== 'function') return own.requestAnimationFrame(callback); // the browser's own error
  frames.set(++lastId, callback);
  if (!drawing && (!holding || frameTurns.take())) draw();
  return lastId;
}

/**
 * @typedef {{ id: number, work: () => void, delay: number, repeats: boolean, timer: number }} Timer
 * @type {Map<number, Timer>}
 */
const timers = new Map();
/** @type {Set<Timer>} timers whose time has come while the frame rests */
const due = new Set();

const start = (/** @type {Timer} */ t) => {
  t.timer = /** @type {any} */ ((t.repeats ? own.setInterval : own.setTimeout)(() => onTime(t), t.delay));
};

function onTime(/** @type {Timer} */ t) {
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
    if (!due.delete(t)) continue; // one before it has cleared it
    if (t.repeats) start(t);
    else timers.delete(t.id);
    run(t.work);
  }
}
const timerTurns = turns(TIMERS, runDue);

const setter = (/** @type {boolean} */ repeats) =>
  function (/** @type {any} */ work, /** @type {any} */ delay, /** @type {any[]} */ ...args) {
    if (typeof work !== 'function' || Number(delay) >= SHORT_MS) return (repeats ? own.setInterval : own.setTimeout)(work, delay, ...args);
    const t = { id: ++lastId, work: () => work.apply(window, args), delay, repeats, timer: 0 };
    timers.set(t.id, t);
    start(t);
    return t.id;
  };

function clear(/** @type {any} */ id) {
  const t = timers.get(Number(id));
  if (!t) return own.clearTimeout(id);
  own.clearTimeout(t.timer);
  timers.delete(t.id);
  due.delete(t);
}

/** Take the place of the browser's functions, before any script of the page has seen them. */
export function holdLoops() {
  const cancelFrame = (/** @type {any} */ id) => void frames.delete(Number(id));
  Object.assign(window, {
    requestAnimationFrame: requestFrame,
    cancelAnimationFrame: cancelFrame,
    webkitRequestAnimationFrame: requestFrame,
    webkitCancelAnimationFrame: cancelFrame,
    setTimeout: setter(false),
    setInterval: setter(true),
    clearTimeout: clear,
    clearInterval: clear,
  });
  return {
    own,
    /** Whether the loops of the page are held from now on. */
    hold(/** @type {boolean} */ on) {
      if (holding === on) return;
      holding = on;
      if (on) return;
      draw();
      runDue();
    },
  };
}
