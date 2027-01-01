// @ts-check
// The Flow page: the lines between the screens with their texts, what lights up under the pointer, for
// the selected screen and after a walk, and the bar above the map (Play, the links every screen shares,
// the broken ones). Where everything stands comes from flow-layout.js.
import { esc } from './model.js';
import { labelText, planFlow, spreadLabels } from './flow-layout.js';
import { $, $$, S, currentPage, post, screenById, ui, view } from './state.js';
import { MSG } from '#studio/shared/protocol.js';
import { TEXT } from '#studio/shared/text.js';

const NS = 'http://www.w3.org/2000/svg';
/** The pointer rests this long on a screen before its lines light up: moving over the map does not flicker. */
const HOVER_MS = 70;
/** The size of the text of a lit line: on the screen, and the most in world pixels (zoomed far out). */
const LIT_PX = 11;
const LIT_MAX = 280;

/** @typedef {{ line: import('./flow-layout.js').Line, way: SVGGElement, label: HTMLElement | null }} Drawn */
/** @typedef {{ screen?: string | null, line?: number }} Over what the pointer is on: a screen or one line */
/** The lines on the page now. @type {Drawn[]} */
let drawn = [];
/** @type {Over | null} */
let over = null;
/** The layer of the texts of the lit lines, above the frames, and the corner of the map in the world. @type {HTMLElement | null} */
let litBox = null;
/** @type {number[]} */
let corner = [0, 0];

const nameOf = (/** @type {string} */ id) => screenById(id)?.title || id;
/** The Flow section of the page shown, if it is the Flow page. */
const flowSection = () => S.sections?.find((/** @type {any} */ s) => s.map);
/** Its map. @returns {import('./flow-layout.js').FlowMap | undefined} */
export const shownMap = () => flowSection()?.map;

/** The map of the frames of the Flow page (all of one size). */
export function flowMap(/** @type {any[]} */ frames) {
  const screens = frames.map((f) => ({ id: f.screen.id }));
  return planFlow(screens, S.manifest.flows || [], { w: frames[0]?.w || 0, h: frames[0]?.h || 0 });
}

const arrow = (/** @type {string} */ id) =>
  `<marker id="${id}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 1L10 5L0 9z"/></marker>`;

/** One line: what is seen, and a wider way for the pointer with the whole text. */
function drawLine(/** @type {import('./flow-layout.js').Line} */ line, /** @type {number} */ i, /** @type {number[]} */ [x0, y0]) {
  const way = document.createElementNS(NS, 'g');
  way.setAttribute('class', line.back ? 'way back' : 'way');
  way.dataset.line = String(i);
  const hint = esc(TEXT.flowLine(nameOf(line.from), nameOf(line.to), line.labels));
  way.innerHTML = `<path class="hit" d="${line.d}"><title>${hint}</title></path><path class="line" d="${line.d}"/>`;
  /** @type {HTMLElement | null} */
  let label = null;
  if (line.label) {
    const { x, y, w, h, end } = line.label;
    label = document.createElement('div');
    label.className = end ? 'flow-label end' : 'flow-label';
    label.style.cssText = `left:${x0 + x}px;top:${y0 + y}px;width:${w}px;height:${h}px`;
    label.innerHTML = `<span data-line="${i}" title="${hint}">${esc(labelText(line.labels))}</span>`;
  }
  return { line, way, label };
}

/**
 * Draw the lines, labels and headings of the Flow page (world coordinates, so they pan and zoom with
 * the canvas); nothing on another page.
 * @param {HTMLElement} deco the layer below the frames
 * @param {HTMLElement} box the layer of the frames
 */
export function drawFlow(deco, box) {
  for (const el of $$('.flow, .flow-label, .flow-heading', deco)) el.remove();
  litBox?.remove();
  litBox = null;
  drawn = [];
  over = null;
  const sec = flowSection();
  const first = sec?.rows[0].frames[0];
  if (!first) return;
  const { map } = sec;
  // The corner of the map: where its first frame stands, less the place of that frame on the map.
  corner = [first.x - map.frames[0].x, first.y - map.frames[0].y];
  for (const el of [deco, box]) el.style.setProperty('--flow-k', String(map.k));
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('class', 'flow');
  svg.style.cssText = `left:${corner[0]}px;top:${corner[1]}px`;
  svg.setAttribute('width', String(map.w));
  svg.setAttribute('height', String(map.h));
  svg.innerHTML = `<defs>${arrow('flow-arrow')}${arrow('flow-arrow-on')}</defs>`;
  deco.append(svg);
  drawn = map.lines.map((/** @type {import('./flow-layout.js').Line} */ line, /** @type {number} */ i) => drawLine(line, i, corner));
  for (const d of drawn) {
    svg.append(d.way);
    if (d.label) deco.append(d.label);
  }
  for (const h of map.headings) {
    const el = document.createElement('h2');
    el.className = 'flow-heading';
    el.style.cssText = `left:${corner[0] + h.x}px;top:${corner[1] + h.y}px`;
    el.textContent = h.group ? TEXT.flowGroup : TEXT.flowAlone;
    deco.append(el);
  }
  litBox = document.createElement('div');
  box.after(litBox);
  map.frames.forEach((/** @type {{ menu: boolean }} */ place, /** @type {number} */ i) => {
    const title = $('.frame-title', sec.rows[0].frames[i].el);
    if (place.menu) title.dataset.note = TEXT.flowFromMenu;
    else delete title.dataset.note;
  });
  lightFlow();
}

/** The texts of the lit lines: in full and at a size that can be read at every zoom, above the frames. */
export function placeLitLabels() {
  const map = shownMap();
  if (!map || !litBox) return;
  const on = drawn.filter((d) => d.way.classList.contains('on') && d.line.labels.length).map((d) => d.line);
  const em = Math.min(LIT_PX / S.cam.z, LIT_MAX * map.k);
  litBox.innerHTML = spreadLabels(on, em, map.k)
    .map(
      (b, i) =>
        `<span class="flow-lit" style="left:${corner[0] + b.x}px;top:${corner[1] + b.y}px;height:${b.h}px;font-size:${em}px">${esc(labelText(on[i].labels))}</span>`,
    )
    .join('');
}

/** A screen that was scrolled to show what is selected in it shows its top again when that is gone. */
export function restFlow() {
  for (const f of S.frames.values()) if (f.crop && f.loaded && f.key !== S.sel?.key) post(f, { type: MSG.TO_TOP });
}

/** Light the lines of what the pointer is on, else of the last walk, else of the selected screen; the others fade. */
function lightFlow() {
  if (!shownMap()) return;
  /** @type {string[]} */
  const walk = (!over && S.walk) || [];
  const screen = over ? over.screen : walk.length ? null : S.frames.get(S.selKey)?.screen?.id;
  const steps = new Set(walk.slice(1).map((id, i) => `${walk[i]}\n${id}`));
  const lit = new Set(walk);
  drawn.forEach((d, i) => {
    const { from, to } = d.line;
    const on = over?.line === i || from === screen || to === screen || steps.has(`${from}\n${to}`);
    d.way.classList.toggle('on', on);
    d.label?.classList.toggle('on', on);
    if (!on) return;
    d.way.parentNode?.append(d.way); // above the lines it crosses
    lit.add(from).add(to);
  });
  placeLitLabels();
  $('.page-canvas:not([hidden]) .page-deco')?.classList.toggle('lighting', !!(over || walk.length || screen));
  for (const f of S.frames.values()) {
    f.el.classList.toggle('lit', lit.has(f.screen?.id));
    // The number of every time the walk came here, before the name.
    const at = walk.flatMap((id, i) => (id === f.screen?.id ? [i + 1] : []));
    const title = $('.frame-title', f.el);
    if (at.length) title.dataset.step = at.join(', ');
    else delete title.dataset.step;
  }
}

/** The bar above the map; hidden on every other page. */
export function renderFlowBar() {
  const bar = $('#flow-bar');
  const map = currentPage()?.flow ? shownMap() : undefined;
  if (bar.hidden === !!map) view.rect = null; // the canvas below it starts somewhere else
  bar.hidden = !map;
  if (!map) return;
  const button = (/** @type {string} */ id, /** @type {string} */ cls, /** @type {string} */ text) =>
    `<button type="button" class="${cls}" data-play="${esc(id)}" title="${esc(TEXT.playHint(nameOf(id)))}">` +
    `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 3v10l8-5z" fill="currentColor"/></svg>${text}</button>`;
  const selected = S.frames.get(S.selKey)?.screen?.id;
  const play = map.start ? button(map.start, 'flow-play', TEXT.play) : '';
  const here = selected ? button(selected, 'flow-play quiet', TEXT.playFromHere) : '';
  const focused = bar.contains(document.activeElement) && /** @type {HTMLElement} */ (document.activeElement).dataset;
  const broken = $('details', bar)?.open;
  bar.innerHTML = `<div class="flow-plays">${play}${here}</div>${map.shared.map(sharedHtml).join('')}${brokenHtml()}`;
  if (broken && $('details', bar)) $('details', bar).open = true;
  // The button that was used is a new one now.
  if (focused)
    [...$$('button', bar)]
      .find((b) => b.dataset.screen === focused.screen && b.dataset.play === focused.play)
      ?.focus({ preventScroll: true });
  restFlow();
  lightFlow();
}

function sharedHtml(/** @type {import('./flow-graph.js').Shared} */ shared) {
  const items = shared.links.map((l) => {
    const name = nameOf(l.to);
    return `<li><button type="button" data-screen="${esc(l.to)}" title="${esc(TEXT.flowSharedHint(l.label, name))}">${esc(name)}</button></li>`;
  });
  return `<div class="flow-shared"><span>${esc(TEXT.flowShared(shared.from.length, shared.of))}</span><ul>${items.join('')}</ul></div>`;
}

function brokenHtml() {
  const list = S.manifest.brokenLinks || [];
  if (!list.length) return '';
  const items = list.map(
    (/** @type {{ from: string, to: string, label?: string }} */ b) =>
      `<li><button type="button" data-screen="${esc(b.from)}">${esc(nameOf(b.from))}</button>: ` +
      `${esc(TEXT.flowBrokenLink(b.label || ''))} <code>${esc(b.to)}</code>, ${TEXT.flowNoScreen}</li>`,
  );
  return `<details class="flow-broken"><summary>${TEXT.flowBroken(list.length)}</summary><ul>${items.join('')}</ul></details>`;
}

/** @type {ReturnType<typeof setTimeout> | undefined} */
let overT;
function setOver(/** @type {Over | null} */ next) {
  clearTimeout(overT);
  if (next?.screen === over?.screen && next?.line === over?.line) return;
  overT = setTimeout(() => {
    over = next;
    lightFlow();
  }, HOVER_MS);
}

/** The closest element with a data attribute around what an event hit. */
const around = (/** @type {Event} */ e, /** @type {string} */ selector) =>
  /** @type {HTMLElement | null} */ (/** @type {Element} */ (e.target).closest?.(selector) ?? null);

/** Pointer over the map and the bar; clicks in the bar. */
export function initFlow() {
  const canvas = $('#viewport');
  canvas.addEventListener('pointerover', (/** @type {PointerEvent} */ e) => {
    if (!shownMap() || S.panning) return;
    const line = around(e, '[data-line]')?.dataset.line;
    const screen = S.frames.get(around(e, '.frame')?.dataset.key)?.screen?.id;
    setOver(line ? { line: Number(line) } : screen ? { screen } : null);
  });
  canvas.addEventListener('pointerleave', () => shownMap() && setOver(null));
  const bar = $('#flow-bar');
  const nameAt = (/** @type {Event} */ e) => around(e, '[data-screen]')?.dataset.screen;
  bar.addEventListener('pointerover', (/** @type {Event} */ e) => {
    const screen = nameAt(e);
    setOver(screen ? { screen } : null);
  });
  bar.addEventListener('pointerleave', () => setOver(null));
  bar.addEventListener('click', (/** @type {MouseEvent} */ e) => {
    const from = around(e, '[data-play]')?.dataset.play;
    if (from) return ui.playFrom(from);
    const screen = nameAt(e);
    const f = screen && [...S.frames.values()].find((x) => x.screen?.id === screen);
    if (!f) return;
    ui.selectFrame(f.key);
    ui.zoomToSelection();
  });
}
