// @ts-check
// Play: the clickable prototype (present.js) as a walk through the Flow page. It marks the places of a
// screen that lead on, keeps the path walked so far to go back on, lists where one can go, and can walk
// by itself. The path stays lit on the Flow page afterwards.
import { esc, primaryVariant } from './model.js';
import { $, P, S, currentPage, post, screenById, toast } from './state.js';
import { textKey } from './flow-graph.js';
import { renderFlowBar, shownMap } from './flow.js';
import { handleGoto, loadPresent, openPresent, resolveGoto } from './present.js';
import { KEY, MODE } from '#studio/shared/enums.js';
import { MSG } from '#studio/shared/protocol.js';
import { TEXT } from '#studio/shared/text.js';

/** How long a walk that runs by itself shows a screen, its next place marked. */
const STEP_MS = 2000;
/** And how long its top, before a place further down is brought into view. */
const TOP_MS = 700;

/**
 * @typedef {{ screen: any, variant: any, file: string | null }} Step
 * @typedef {{ i: number, label: string, goto?: string, href?: string, to: { s: any, v: any }, shared: boolean }} Place
 */
/** @type {Step[]} */
let path = [];
/** Files of every screen seen since the start, also those one went back from. @type {Set<string | null>} */
let seen = new Set();
/** @type {Place[]} */
let places = [];
/** The place a walk takes next. @type {Place | null} */
let next = null;
let auto = false;
/** The next screen is the walk's own step, not a click of the user. */
let stepping = false;
/** The next place of this screen was brought into view. */
let showed = false;
/** What was chosen in the bar is gone: the focus goes to the current step. */
let refocus = false;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let topTimer;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let timer;

const titleOf = (/** @type {Step} */ s) => s.screen?.title || s.screen?.id || s.file || '';

/** Open Play at a screen (the start of the map when none is given). */
export function playFrom(/** @type {string | undefined} */ id) {
  const frames = [...S.frames.values()];
  const start = id || shownMap()?.start;
  const f = frames.find((x) => x.screen?.id === start) || frames[0];
  if (!f) return toast(TEXT.nothingToPresent);
  path = [];
  seen = new Set();
  auto = false;
  P.play = true;
  openPresent(f);
  $('#play-auto').focus({ preventScroll: true });
}

function stopTimers() {
  clearTimeout(timer);
  clearTimeout(topTimer);
}

/** The walk waits: somebody uses the page or the bar. */
export function pauseWalk() {
  if (!auto) return;
  auto = false;
  stopTimers();
  renderPlay();
}

/** The presenter is about to load: a new screen is the next step of the path. */
export function playLoads() {
  $('#play-bar').hidden = !P.play;
  $('#present').classList.toggle('playing', P.play);
  if (!P.play) return;
  stopTimers();
  places = [];
  next = null;
  showed = false;
  if (path.at(-1)?.file !== P.file) {
    // The user went on alone: the walk waits.
    if (!stepping) auto = false;
    path.push({ screen: P.screen, variant: P.variant, file: P.file });
  }
  stepping = false;
  seen.add(P.file);
  renderPlay();
}

/** The presenter closes: the path stays lit on the Flow page. */
export function endPlay() {
  if (!P.play) return;
  stopTimers();
  P.play = false;
  auto = false;
  S.walk = path.map((s) => s.screen?.id).filter(Boolean);
  renderFlowBar();
  $('#flow-bar [data-play]')?.focus({ preventScroll: true });
}

/** The presented screen is ready: ask it for the places that lead on. */
export function askPlaces() {
  if (P.play) post(P, { type: MSG.PLACES });
}

/** The places of the screen shown, as its overlay found them. */
export function onPlaces(/** @type {{ label: string, goto?: string, href?: string }[]} */ found) {
  if (!P.play) return;
  const key = (/** @type {string} */ to, /** @type {string} */ label) => `${to}\n${textKey(label)}`;
  const shared = new Set(shownMap()?.shared.flatMap((m) => m.links.map((l) => key(l.to, l.label))));
  // As on the map: no archived screen and no exploration.
  const onMap = currentPage()?.screens || [];
  places = found.flatMap((p, i) => {
    const to = resolveGoto(p, P.variant);
    return to?.v && onMap.includes(to.s.id) && to.v.file !== P.file ? [{ ...p, i, to, shared: shared.has(key(to.s.id, p.label)) }] : [];
  });
  // What belongs to this screen before the menu that every screen has; only a screen not seen yet.
  const fresh = places.filter((p) => !seen.has(p.to.v.file));
  next = fresh.find((p) => !p.shared) || fresh[0] || null;
  post(P, { type: MSG.MARK, on: places.map((p) => p.i), next: next?.i ?? null });
  renderPlay();
  schedule();
}

const go = (/** @type {Place | null} */ p) => p && handleGoto(P, p);

/** While it walks by itself: go on after a while, but not while the user writes a comment. */
function schedule() {
  stopTimers();
  if (!auto) return;
  if (!next) {
    auto = false;
    renderPlay();
    return toast(TEXT.playEnd);
  }
  const { i } = next;
  if (!showed)
    topTimer = setTimeout(() => {
      showed = true;
      post(P, { type: MSG.SHOW_PLACE, i });
    }, TOP_MS);
  timer = setTimeout(() => {
    if (P.mode !== MODE.PRESENT || !$('#composer').hidden) return schedule();
    stepping = true;
    go(next);
  }, STEP_MS);
}

/** Back to a step of the path; what came after it is forgotten. */
function backTo(/** @type {number} */ i) {
  const step = path[i];
  if (!step || i === path.length - 1) return;
  auto = false;
  refocus = true;
  path = path.slice(0, i + 1);
  // A design that was changed meanwhile has new objects for its screens.
  P.screen = step.screen && (screenById(step.screen.id) || step.screen);
  P.variant = P.screen && (P.screen.variants.find((/** @type {any} */ v) => v.id === step.variant?.id) || primaryVariant(P.screen));
  P.file = P.variant?.file || step.file;
  P.state = null;
  loadPresent();
}

/** Esc closes the open list first; true when it did. */
export function closePlaces() {
  const menu = $('#play-places');
  const was = P.play && menu.open;
  menu.open = false;
  return was;
}

/** ← goes back, → takes the next place. */
export function playKey(/** @type {string} */ key) {
  if (key === KEY.LEFT) backTo(path.length - 2);
  else go(next);
}

function renderPlay() {
  $('#play-back').disabled = $('#play-restart').disabled = path.length < 2;
  const button = $('#play-auto');
  button.setAttribute('aria-pressed', String(auto));
  $('span', button).textContent = auto ? TEXT.playPause : TEXT.playAuto;
  const list = $('#play-path');
  const last = path.length - 1;
  // The places of a screen arrive after it: the step that has the focus is drawn again.
  refocus ||= !!document.activeElement?.matches('#play-path [aria-current]');
  list.innerHTML = path
    .map((s, i) =>
      i === last
        ? `<li aria-current="step" tabindex="-1" title="${TEXT.playHere}"><b>${esc(titleOf(s))}</b></li>`
        : `<li><button type="button" data-step="${i}">${esc(titleOf(s))}</button></li>`,
    )
    .join('');
  list.scrollLeft = list.scrollWidth;
  const now = path[last] ? titleOf(path[last]) : '';
  if ($('#play-now').textContent !== now) $('#play-now').textContent = now;
  // Back keeps the focus while there is a step to go back to.
  const held = document.activeElement?.closest('#play-back:not(:disabled)');
  if (refocus && !held) $('[aria-current]', list).focus({ preventScroll: true });
  refocus = false;
  const menu = $('#play-places');
  $('summary', menu).textContent = places.length ? TEXT.playPlaces(places.length) : TEXT.playNoPlaces;
  menu.classList.toggle('none', !places.length);
  if (!places.length) menu.open = false;
  const row = (/** @type {Place} */ p) => {
    const old = seen.has(p.to.v.file) ? `<i>${TEXT.playSeen}</i>` : '';
    return `<li><button type="button" data-place="${p.i}"><b>${esc(p.to.s.title || p.to.s.id)}</b><span>${esc(p.label)}</span>${old}</button></li>`;
  };
  $('ul', menu).innerHTML = [...places.filter((p) => !p.shared), ...places.filter((p) => p.shared)].map(row).join('');
}

/** The buttons of the path bar. */
export function initPlay() {
  const at = (/** @type {Event} */ e, /** @type {string} */ selector) =>
    /** @type {HTMLElement | null} */ (/** @type {HTMLElement} */ (e.target).closest(selector))?.dataset;
  $('#play-back').onclick = () => backTo(path.length - 2);
  $('#play-restart').onclick = () => {
    seen = new Set(); // a new walk sees everything again
    backTo(0);
  };
  $('#play-path').onclick = (/** @type {Event} */ e) => backTo(Number(at(e, '[data-step]')?.step ?? -1));
  $('#play-auto').onclick = () => {
    auto = !auto;
    renderPlay();
    schedule();
  };
  $('#play-places').ontoggle = () => $('#play-places').open && pauseWalk();
  $('#play-places').onclick = (/** @type {Event} */ e) => {
    const i = at(e, '[data-place]')?.place;
    if (i === undefined) return;
    $('#play-places').open = false;
    refocus = true;
    go(places.find((p) => p.i === Number(i)) || null);
  };
}
