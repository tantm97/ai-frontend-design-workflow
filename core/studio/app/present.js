// @ts-check
// Present mode: one frame full-window as a clickable prototype (links and data-dfw-goto navigate),
// with breakpoint, state and theme pickers, pins and comments.
import {
  esc,
  frameSrc,
  ideaAnswer,
  ideaMark,
  ideasOf,
  isChosen,
  linkedVariant,
  mainVariant,
  pageOfScreen,
  statesOf,
  waitsForAgent,
} from './model.js';
import { $, ALL, P, PKEY, S, post, screenById, store, toast, ui, viewContext } from './state.js';
import { selectFrame, setPage } from './frames.js';
import { zoomToRect } from './canvas.js';
import { updateHud } from './hud.js';
import { closePop, pinsFor, renderPins, syncPins } from './pins.js';
import { closeComposer } from './comments.js';
import { MSG } from '#studio/shared/protocol.js';
import { PATH } from '#studio/shared/paths.js';
import { IDEA_ASK, MODE } from '#studio/shared/enums.js';
import { TEXT } from '#studio/shared/text.js';

/** @param {string} href */
function screenForHref(href) {
  const path = decodeURIComponent(String(href).split('?')[0]).replace(/^\/design\//, '');
  for (const s of S.manifest.screens || []) for (const v of s.variants || []) if (v.file === path) return { s, v };
  return null;
}

/**
 * The screen and variant a link (href) or a data-dfw-goto ("screen" or "screen/variant") points at.
 * @param {{ href?: string, goto?: string }} d
 * @param {any} from the variant the link is in
 */
export function resolveGoto(d, from) {
  const [sid, vid] = String(d.goto || '').split('/');
  const s = screenById(sid);
  const named = vid && s?.variants?.find((/** @type {any} */ x) => x.id === vid);
  const to = d.href ? screenForHref(d.href) : s && { s, v: named || mainVariant(viewContext(), s) };
  return to && { s: to.s, v: linkedVariant(viewContext(), to.s, to.v, from) };
}

/** Frames of the current canvas in layout order (prev/next in the presenter). */
const presentList = () => [...S.frames.values()];

/** Present a frame (the selected one, else the first). */
export function openPresent(/** @type {any} */ f) {
  f = f || S.frames.get(S.sel?.key || S.selKey) || presentList()[0];
  if (!f) return toast(TEXT.nothingToPresent);
  P.open = true;
  P.mode = MODE.PRESENT;
  P.system = !!f.system;
  P.screen = f.screen;
  P.variant = f.variant;
  P.bp = f.bp || S.manifest.breakpoints[0];
  P.state = f.state;
  P.file = f.file || null;
  P.key0 = f.key;
  closeComposer();
  $('#present').hidden = false;
  document.body.classList.add('presenting');
  loadPresent();
}

export function closePresent() {
  if (!P.open) return;
  closeComposer();
  closePop();
  ui.endPlay();
  P.open = false;
  P.loaded = false;
  P.pinRects = [];
  // Its page goes: what plays in it would be heard on.
  S.byWin.delete(P.iframe?.contentWindow);
  P.iframe?.remove();
  P.iframe = null;
  $('#present').hidden = true;
  document.body.classList.remove('presenting');
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  if (S.hover?.key === PKEY) S.hover = null;
  if (S.sel?.key === PKEY) S.sel = null;
  renderPins();
}

/** URL of what the presenter shows. */
export function presentSrc() {
  if (P.system) return PATH.SYSTEM_PAGE;
  return frameSrc(P.file, P.state, S.theme);
}

/** (Re)load the presenter's iframe. */
export function loadPresent() {
  ui.playLoads();
  P.loaded = false;
  P.pinRects = [];
  const old = P.iframe;
  const iframe = document.createElement('iframe');
  iframe.id = 'p-frame';
  iframe.name = PKEY;
  iframe.title = TEXT.label.prototype;
  iframe.src = presentSrc();
  if (old) {
    S.byWin.delete(old.contentWindow);
    old.replaceWith(iframe);
  } else $('#p-wrap').append(iframe);
  P.iframe = iframe;
  S.byWin.set(iframe.contentWindow, P);
  layoutPresent();
  renderPresentBar();
  renderPins();
}

/** Scale the presented frame to the stage width ("Fit width") or show it at 100%. */
export function layoutPresent() {
  if (!P.open) return;
  const stage = $('#p-stage');
  const sw = stage.clientWidth;
  const sh = stage.clientHeight;
  const w = P.system ? 1440 : P.bp.width;
  P.scale = P.fit ? Math.min(1, (sw - 48) / w) : 1;
  const wrap = $('#p-wrap');
  wrap.style.width = `${Math.round(w * P.scale)}px`;
  wrap.style.height = `${sh}px`;
  P.iframe.style.width = `${w}px`;
  P.iframe.style.height = `${Math.round(sh / P.scale)}px`;
  P.iframe.style.transform = P.scale === 1 ? '' : `scale(${P.scale})`;
  $('#p-fit').textContent = P.fit ? TEXT.fitWidth : TEXT.zoom(1);
  $('#p-fit').setAttribute('aria-pressed', String(P.fit));
  updateHud();
}

/** Does canvas frame f show what the presenter shows now? (ids, not objects: a live reload rebuilds them) */
const presentMatches = (/** @type {any} */ f) =>
  f.system
    ? P.system
    : !P.system &&
      f.screen?.id === P.screen?.id &&
      f.variant?.id === P.variant?.id &&
      f.bp?.id === P.bp?.id &&
      (f.state || null) === (P.state || null);

function presentIndex() {
  const list = presentList();
  // The same screen can sit on several rows (sections, All pages): the key decides, attributes only
  // when the user switched breakpoint/state in the presenter bar.
  const k = list.findIndex((f) => f.key === P.key0);
  if (k >= 0 && presentMatches(list[k])) return k;
  const i = list.findIndex(presentMatches);
  return i >= 0 ? i : k;
}

export function renderPresentBar() {
  const list = presentList();
  const i = presentIndex();
  // A live reload built the screens anew: what was chosen meanwhile is in the new one.
  if (P.screen) {
    P.screen = screenById(P.screen.id) || P.screen;
    P.variant = P.screen.variants?.find((/** @type {any} */ v) => v.id === P.variant?.id) || P.variant;
  }
  const s = P.screen;
  $('#p-title').textContent = P.system
    ? TEXT.label.designSystem
    : s
      ? `${s.title || s.id}${(s.variants || []).length > 1 ? ` · ${P.variant?.label || P.variant?.id}` : ''}`
      : P.file || '';
  $('#p-count').textContent = i >= 0 ? `${i + 1} / ${list.length}` : `– / ${list.length}`;
  const bpSel = $('#p-bp');
  bpSel.innerHTML = S.manifest.breakpoints
    .map(
      (/** @type {any} */ b) =>
        `<option value="${esc(b.id)}" ${b.id === P.bp?.id ? 'selected' : ''}>${esc(b.label || b.id)} ${esc(b.width)}</option>`,
    )
    .join('');
  bpSel.disabled = P.system;
  const states = s ? statesOf(S.manifest, s) : [];
  $('#p-state').innerHTML =
    `<option value="">${TEXT.label.default}</option>` +
    states.map((x) => `<option ${x === P.state ? 'selected' : ''}>${esc(x)}</option>`).join('');
  $('#p-state').disabled = !states.length || P.system;
  const ideas = P.system ? [] : ideasOf(s);
  $('#p-idea-wrap').hidden = ideas.length < 2;
  $('#p-idea').innerHTML = ideas
    .map(
      (v) =>
        `<option value="${esc(v.id)}" ${v.id === P.variant?.id ? 'selected' : ''}>${esc(TEXT.ideaOption(v.label || v.id, ideaMark(v)))}</option>`,
    )
    .join('');
  const idea = ideas.find((v) => v.id === P.variant?.id);
  // Sent already, and with the agent: the same answer again would say nothing new.
  const sent = idea && ideaAnswer(S.comments, s.id);
  const mine = sent && sent.target.idea === IDEA_ASK.CHOOSE && sent.variant === idea.id && waitsForAgent(sent);
  $('#p-choose').hidden = !idea || isChosen(idea) || !!mine;
  const themes = S.manifest.themes || [];
  $('#p-theme-wrap').hidden = !themes.length;
  $('#p-theme').innerHTML =
    `<option value="">${TEXT.label.default}</option>` +
    themes.map((/** @type {string} */ t) => `<option ${t === S.theme ? 'selected' : ''}>${esc(t)}</option>`).join('');
  $('#p-open').href = presentSrc();
  $('#p-comment').setAttribute('aria-pressed', String(P.mode === MODE.COMMENT));
  $('#p-pins').setAttribute('aria-pressed', String(P.pins));
}

/** Previous (-1) or next (+1) frame of the canvas, wrapping. */
export function presentStep(/** @type {number} */ dir) {
  const list = presentList();
  if (!list.length) return;
  closePop();
  const i = presentIndex();
  const f = list[(Math.max(0, i) + dir + list.length) % list.length];
  P.system = !!f.system;
  P.screen = f.screen;
  P.variant = f.variant;
  P.bp = f.bp || P.bp;
  P.state = f.state;
  P.file = f.file || null;
  P.key0 = f.key;
  loadPresent();
}

/** 'present' (click through the prototype) or 'comment'. */
export function setPresentMode(/** @type {string} */ mode) {
  P.mode = mode;
  if (mode !== MODE.COMMENT) closeComposer();
  if (mode !== MODE.COMMENT && !P.pins) closePop();
  if (P.loaded) post(P, { type: MSG.PINS, pins: pinsFor(P) });
  if (P.loaded) post(P, { type: MSG.MODE, mode });
  renderPresentBar();
}

export function togglePresentPins() {
  P.pins = !P.pins;
  store.set('ppins', P.pins);
  if (!P.pins) closePop();
  renderPresentBar();
  syncPins();
}

/**
 * Prototype navigation from a frame (link to another design file or data-dfw-goto): the presenter
 * follows it; on the canvas the target screen's frame is selected and shown.
 * @param {any} f
 * @param {{ href?: string, goto?: string }} d
 */
export function handleGoto(f, d) {
  const t = resolveGoto(d, f.variant);
  if (f.present) {
    if (!t) {
      if (d.href) {
        P.screen = null;
        P.variant = null;
        P.file = decodeURIComponent(d.href.split('?')[0]).replace(/^\/design\//, '');
        P.state = null;
        P.system = false;
        return loadPresent();
      }
      return toast(TEXT.noScreen(d.goto));
    }
    P.system = false;
    P.screen = t.s;
    P.variant = t.v;
    P.file = t.v.file;
    P.state = null;
    return loadPresent();
  }
  // On the canvas: jump to the target screen's frame (same breakpoint when possible).
  if (!t) return toast(TEXT.linkNotAScreen(d.href || d.goto));
  const pick = () => {
    ui.showIdea(t.s.id, t.v.id);
    const cands = [...S.frames.values()].filter((x) => x.screen?.id === t.s.id && !x.state);
    return cands.find((x) => x.variant.id === t.v.id && x.bp?.id === f.bp?.id) || cands.find((x) => x.variant.id === t.v.id) || cands[0];
  };
  let target = pick();
  if (!target && S.page !== ALL) {
    const page = pageOfScreen(S.pages, t.s.id);
    if (page) {
      setPage(page.id);
      target = pick();
    }
  }
  if (!target) return toast(TEXT.screenNotShown(t.s.title || t.s.id));
  selectFrame(target.key);
  zoomToRect([target.x, target.y, target.w, target.h], { max: S.cam.z > 0.5 ? S.cam.z : 0.5 });
  flash(target);
}

/** Flash a frame's outline (after jumping to it). */
export function flash(/** @type {any} */ f) {
  f.el.classList.remove('flash');
  void f.el.offsetWidth;
  f.el.classList.add('flash');
}

export function toggleFullscreen() {
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  else document.documentElement.requestFullscreen?.().catch(() => toast(TEXT.noFullscreen));
}

/** Keep the presenter's position in the frame list after a breakpoint or state change. */
function syncPresentKey() {
  const f = presentList().find(presentMatches);
  if (f) P.key0 = f.key;
}

/** The presenter bar's buttons and pickers. */
export function initPresent() {
  $('#p-close').onclick = closePresent;
  $('#p-prev').onclick = () => presentStep(-1);
  $('#p-next').onclick = () => presentStep(1);
  $('#p-fit').onclick = () => {
    P.fit = !P.fit;
    store.set('pfit', P.fit);
    layoutPresent();
  };
  $('#p-full').onclick = toggleFullscreen;
  $('#p-comment').onclick = () => setPresentMode(P.mode === MODE.COMMENT ? MODE.PRESENT : MODE.COMMENT);
  $('#p-pins').onclick = () => togglePresentPins();
  $('#p-bp').onchange = (/** @type {any} */ e) => {
    P.bp = S.manifest.breakpoints.find((/** @type {any} */ b) => b.id === e.target.value) || P.bp;
    syncPresentKey();
    loadPresent();
  };
  $('#p-state').onchange = (/** @type {any} */ e) => {
    P.state = e.target.value || null;
    syncPresentKey();
    loadPresent();
  };
  $('#p-idea').onchange = (/** @type {any} */ e) => {
    P.variant = ideasOf(P.screen).find((v) => v.id === e.target.value) || P.variant;
    P.file = P.variant.file;
    syncPresentKey();
    loadPresent();
  };
  $('#p-choose').onclick = () => {
    const { screen, variant } = P;
    closePresent();
    ui.startChoice(screen.id, variant.id);
  };
  $('#p-theme').onchange = (/** @type {any} */ e) => {
    S.theme = e.target.value;
    store.set('theme', S.theme);
    loadPresent();
  };
  $('#present-btn').onclick = () => openPresent();
  $('#p-stage').addEventListener('scroll', updateHud);
}
