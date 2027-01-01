// @ts-check
// The map of the Flow page, as numbers: where each screen stands and the way of every line. Screens
// stand in a grid, columns by steps from the start (flow-graph.js). Lines run only in the lanes between
// columns and between rows, each at a place of its own, so none goes through a screen or lies on
// another. A link on leaves at the right and arrives at the left; a link back leaves and arrives below.
// Functions of values only (javascript.md J3), tested in tests/unit/studio-app-flow.test.mjs.
import { groupScreens, splitShared } from './flow-graph.js';

/**
 * @typedef {import('./flow-graph.js').Group} Group
 * @typedef {[number, number]} Point
 * @typedef {{ x: number, y: number, w: number, h: number, end: boolean }} Label the room of a label, and whether its text ends at the right edge
 * @typedef {{ from: string, to: string, labels: string[], back: boolean, points: Point[], d: string, label: Label | null }} Line
 * @typedef {{ x: number, y: number, group: boolean }} Heading above a group of its own (`group`), or above the screens without links
 * @typedef {{ frames: { x: number, y: number, menu: boolean }[], lines: Line[], headings: Heading[],
 *   shared: import('./flow-graph.js').Shared[], start: string | null, w: number, h: number, k: number }} FlowMap
 *   `frames` in the order of the screens (`menu`: no line leads to it, only a menu does); `start` is where a walk begins; `k` the part of the measures that is used
 */

/** Measures for a screen 1440 wide, in world pixels; a narrower screen takes a part of them (`k`). */
const M = {
  TITLE: 220, // the name above a screen (app.css .frame.crop .frame-title)
  NOTE: 95, // the line under the name of a screen that only the menu leads to
  HEADING: 190,
  FONT: 92, // the largest a label gets (app.css .flow-label)
  LABEL_H: 126,
  LABEL_MIN: 170,
  LABEL_MAX: 860,
  LABEL_GAP: 40,
  PORT: 138, // between two labelled lines at the side of a screen
  PITCH: 48, // between two lines of a lane
  ARROW: 110,
  EDGE: 56, // between a screen and the first line beside or below it
  ROW: 110, // between a row, or the last line below it, and the names of the next
  LANE_MIN: 300,
  GROUP: 260,
  CORNER: 40,
};

/** What a label shows: the first text, and how many more controls lead to the same screen. */
export const labelText = (/** @type {string[]} */ labels) => (labels.length > 1 ? `${labels[0]} +${labels.length - 1}` : labels[0] || '');

/** The value under a key, made on first use. @template K, V @param {Map<K, V>} map @param {K} key @param {() => V} make */
function at(map, key, make) {
  let v = map.get(key);
  if (v === undefined) map.set(key, (v = make()));
  return v;
}

/**
 * `n` places at a side, as parts of the port distance around the middle. At the right the whole numbers
 * come first (they have room for a label), then halves, quarters; at the left always places that no
 * place at the right can have, so the ends of two lines in one lane never lie on one height.
 * @param {number} n
 * @param {number} reach how far from the middle a place may be
 * @param {boolean} left
 */
function ports(n, reach, left) {
  for (let step = left ? 3 : 1; ; step *= 2) {
    const all = [];
    const most = Math.floor(reach * step);
    for (let i = -most; i <= most; i++) if (!left || i % 3) all.push(i / step);
    if (all.length < n && step < 400) continue;
    // The n nearest the middle, in order; an even number has the odd one below.
    const near = [...all].sort((a, b) => Math.abs(a) - Math.abs(b) || b - a).slice(0, n);
    return near.sort((a, b) => a - b);
  }
}

/**
 * The line of a link and how it runs:
 * - 'side': to the next columns (or within one column) in the lane beside the source, then straight on
 * - 'late': straight on in the row of the source, and the lane before the target
 * - 'over': through a lane between two rows, because screens stand in both rows
 * - 'back': to an earlier column, below the screens
 * @typedef {{ from: string, to: string, labels: string[], c1: number, r1: number, c2: number, r2: number,
 *   way: 'side' | 'late' | 'over' | 'back', straight: boolean, gap: number, gap2: number, lane: number, lane2: number,
 *   y1: number, y2: number, x1: number, x2: number, v1: number, v2: number,
 *   tag: 'start' | 'end' | '' }} Route `tag` says where the label is: beside the source, before the target, or only when the line is lit
 */

/** Which way each link of a group goes, by what stands in between. */
function routesOf(/** @type {Group} */ g) {
  const taken = new Set([...g.col].map(([id, c]) => `${c}:${g.row.get(id)}`));
  const free = (/** @type {number} */ r, /** @type {number} */ a, /** @type {number} */ b) => {
    for (let c = a + 1; c < b; c++) if (taken.has(`${c}:${r}`)) return false;
    return true;
  };
  /** How many lines each lane between rows has so far. */
  const load = new Map();
  return g.links.map((l) => {
    const num = (/** @type {Map<string, number>} */ m, /** @type {string} */ id) => /** @type {number} */ (m.get(id));
    const [c1, r1, c2, r2] = [num(g.col, l.from), num(g.row, l.from), num(g.col, l.to), num(g.row, l.to)];
    const unset = { straight: false, gap: 0, gap2: 0, lane: 0, lane2: 0, y1: 0, y2: 0, x1: 0, x2: 0, v1: 0, v2: 0 };
    /** @type {Route} */
    const e = { ...l, c1, r1, c2, r2, ...unset, way: 'side', tag: '' };
    if (c2 < c1) {
      e.way = 'back';
      e.gap = r1 + 1;
      e.gap2 = r2 + 1;
    } else if (c1 === c2 || free(r2, c1, c2)) e.straight = c1 !== c2 && r1 === r2;
    else if (free(r1, c1, c2)) e.way = 'late';
    else {
      e.way = 'over';
      const lanes = r2 > r1 ? [r2, r1 + 1] : r2 < r1 ? [r2 + 1, r1] : [r1, r1 + 1];
      e.gap = lanes.reduce((a, b) => ((load.get(b) || 0) < (load.get(a) || 0) ? b : a));
      load.set(e.gap, (load.get(e.gap) || 0) + 1);
    }
    return e;
  });
}

/** The height of each line at the sides of the screens, relative to their middle. */
function placePorts(/** @type {Route[]} */ routes, /** @type {number} */ reach) {
  /** @type {Map<string, { key: number, set: (place: number) => void, e: Route, from: boolean }[]>} */
  const right = new Map();
  /** @type {typeof right} */
  const left = new Map();
  for (const e of routes) {
    if (e.way === 'back') continue;
    // Sorted by where the line goes to (or comes from), lines at one side do not cross.
    const towards = e.way === 'over' ? e.gap - 0.5 : e.r2;
    at(right, e.from, () => []).push({ key: towards - e.r1, set: (s) => (e.y1 = s), e, from: true });
    if (e.c1 === e.c2) at(right, e.to, () => []).push({ key: e.r1 - e.r2, set: (s) => (e.y2 = s), e, from: false });
    else if (!e.straight) {
      const origin = e.way === 'over' ? e.gap - 0.5 : e.r1;
      at(left, e.to, () => []).push({ key: origin - e.r2, set: (s) => (e.y2 = s), e, from: false });
    }
  }
  for (const [side, isLeft] of /** @type {const} */ ([
    [right, false],
    [left, true],
  ]))
    for (const list of side.values()) {
      const places = ports(list.length, reach, isLeft);
      list.sort((a, b) => a.key - b.key).forEach((p, i) => p.set(places[i]));
    }
  for (const e of routes) if (e.straight) e.y2 = e.y1;
  // A label stands beside the source while every line there has a whole place; a screen that leads to
  // many others has its labels before the targets, where nothing else arrives close by.
  for (const list of right.values()) {
    const whole = list.every((p) => Number.isInteger(p.from ? p.e.y1 : p.e.y2));
    for (const { e, from } of list) if (from && whole && e.labels.length) e.tag = 'start';
  }
  for (const e of routes) {
    if (e.tag || !e.labels.length || e.way === 'back' || e.c1 === e.c2) continue;
    const others = routes.filter((o) => o !== e && o.to === e.to && o.way !== 'back' && o.c1 !== o.c2);
    if (others.every((o) => Math.abs(o.y2 - e.y2) > (o.tag === 'end' ? 0.9 : 0.5))) e.tag = 'end';
  }
}

/** @typedef {{ a: number, b: number, set: (lane: number) => void, label: boolean }} Run a part of a line in a lane between rows, from `a` to `b` in columns */

/** The lines in the lanes between rows: short ones next to the screens, two in one lane only when they do not meet. */
function placeLanes(/** @type {Route[]} */ routes, /** @type {number} */ rows) {
  const gaps = Array.from({ length: rows + 1 }, () => ({ back: /** @type {Run[]} */ ([]), on: /** @type {Run[]} */ ([]) }));
  for (const e of routes) {
    const label = e.labels.length > 0;
    // Within a column: 0 is the left edge of its screen, 0.3 where links back leave, 0.4 where they arrive, 0.6 the lane beside it.
    if (e.way === 'over') gaps[e.gap].on.push({ a: e.c1 + 0.6, b: e.c2, set: (n) => (e.lane = n), label: false });
    else if (e.way === 'back' && e.r1 === e.r2) gaps[e.gap].back.push({ a: e.c2 + 0.4, b: e.c1 + 0.3, set: (n) => (e.lane = n), label });
    else if (e.way === 'back') {
      gaps[e.gap].back.push({ a: e.c2 + 0.6, b: e.c1 + 0.3, set: (n) => (e.lane = n), label });
      gaps[e.gap2].back.push({ a: e.c2 + 0.4, b: e.c2 + 1, set: (n) => (e.lane2 = n), label: false });
    }
  }
  return gaps.map(({ back, on }) => {
    /** @type {{ runs: Run[], label: boolean }[]} */
    const lanes = [];
    for (const [runs, first] of /** @type {[Run[], number][]} */ ([
      [back, 0],
      [on, -1],
    ])) {
      const from = first < 0 ? lanes.length : first;
      for (const run of runs.sort((p, q) => p.b - p.a - (q.b - q.a))) {
        let n = from;
        while (lanes[n]?.runs.some((o) => o.a < run.b + 0.05 && run.a < o.b + 0.05)) n++;
        if (!lanes[n]) lanes.push({ runs: [], label: false });
        lanes[n].runs.push(run);
        lanes[n].label ||= run.label;
        run.set(n);
      }
    }
    return lanes.map((l) => l.label);
  });
}

/**
 * A vertical part of a line in the lane beside a column, from `y1` to `y2`; `in1` and `in2` say where the
 * line goes on at each end: -1 to the left, 1 to the right.
 * @typedef {{ y1: number, y2: number, in1: number, in2: number, set: (x: number) => void, track: number }} Rise
 */

const spans = (/** @type {Rise} */ s, /** @type {number} */ y) => y > Math.min(s.y1, s.y2) && y < Math.max(s.y1, s.y2);
/** How often two vertical parts cross when `a` stands left of `b`. */
const crossings = (/** @type {Rise} */ a, /** @type {Rise} */ b) =>
  Number(a.in1 > 0 && spans(b, a.y1)) +
  Number(a.in2 > 0 && spans(b, a.y2)) +
  Number(b.in1 < 0 && spans(a, b.y1)) +
  Number(b.in2 < 0 && spans(a, b.y2));

/** Give the vertical parts of one lane their place from left to right, with few crossings; the number of places. */
function placeRises(/** @type {Rise[]} */ rises, /** @type {number} */ space) {
  rises.sort((a, b) => Number(a.y2 < a.y1) - Number(b.y2 < b.y1) || (a.y2 < a.y1 ? a.y1 - b.y1 : b.y1 - a.y1));
  for (let pass = 0, moved = true; moved && pass < rises.length; pass++) {
    moved = false;
    for (let i = 1; i < rises.length; i++)
      if (crossings(rises[i], rises[i - 1]) < crossings(rises[i - 1], rises[i])) {
        rises.splice(i - 1, 2, rises[i], rises[i - 1]);
        moved = true;
      }
  }
  let tracks = 0;
  rises.forEach((s, i) => {
    s.track = 0;
    for (const o of rises.slice(0, i))
      if (Math.min(s.y1, s.y2) < Math.max(o.y1, o.y2) + space && Math.min(o.y1, o.y2) < Math.max(s.y1, s.y2) + space && s.track <= o.track)
        s.track = o.track + 1;
    tracks = Math.max(tracks, s.track + 1);
  });
  return tracks;
}

/** The width a label needs at its largest, within the limits. */
const labelWidth = (/** @type {string[]} */ labels) =>
  labels.length ? Math.min(M.LABEL_MAX, Math.max(M.LABEL_MIN, (labelText(labels).length * 0.56 + 0.6) * M.FONT)) : 0;

/**
 * Where the texts of lit lines stand in full, at the font size `em` (world pixels): at their own place,
 * moved down as far as another one takes the room. A line without a label of its own has its text where
 * it leaves. In the order of `lines`.
 * @param {Line[]} lines
 * @param {number} em
 * @param {number} k
 * @returns {Label[]}
 */
export function spreadLabels(lines, em, k) {
  const h = em * 1.5;
  const boxes = lines.map(({ label, labels, points, back }) => {
    const w = (labelText(labels).length * 0.62 + 1) * em;
    const at = label || { x: points[0][0] + (back ? -1 : 1) * M.LABEL_GAP * k, y: points[back ? 1 : 0][1], w: 0, h: 0, end: back };
    return { x: at.end ? at.x + at.w - w : at.x, y: at.y + (at.h - h) / 2, w, h, end: at.end };
  });
  /** @type {Label[]} */
  const placed = [];
  for (const box of [...boxes].sort((a, b) => a.y - b.y)) {
    for (let hit; (hit = placed.find((o) => box.x < o.x + o.w && o.x < box.x + box.w && box.y < o.y + o.h && o.y < box.y + h));)
      box.y = hit.y + hit.h;
    placed.push(box);
  }
  return boxes;
}

/** An SVG path along points, with round corners. */
function pathOf(/** @type {Point[]} */ points, /** @type {number} */ radius) {
  let d = `M${points[0][0]} ${points[0][1]}`;
  for (let i = 1; i < points.length - 1; i++) {
    const [p, q, s] = [points[i - 1], points[i], points[i + 1]];
    const before = Math.hypot(q[0] - p[0], q[1] - p[1]);
    const after = Math.hypot(s[0] - q[0], s[1] - q[1]);
    const r = Math.min(radius, before / 2, after / 2);
    const near = (/** @type {Point} */ o, /** @type {number} */ len) => [
      q[0] + ((o[0] - q[0]) * r) / len,
      q[1] + ((o[1] - q[1]) * r) / len,
    ];
    const [a, b] = [near(p, before || 1), near(s, after || 1)];
    d += `L${round(a[0])} ${round(a[1])}Q${round(q[0])} ${round(q[1])} ${round(b[0])} ${round(b[1])}`;
  }
  const end = points[points.length - 1];
  return `${d}L${round(end[0])} ${round(end[1])}`;
}
const round = (/** @type {number} */ n) => Math.round(n * 10) / 10;

/** Points without repeats and without stops on a straight way. */
function tidy(/** @type {Point[]} */ points) {
  /** @type {Point[]} */
  const out = [];
  for (const p of points) {
    const q = out.at(-1);
    if (q && q[0] === p[0] && q[1] === p[1]) continue;
    const o = out.at(-2);
    if (q && o && ((o[0] === q[0] && q[0] === p[0]) || (o[1] === q[1] && q[1] === p[1]))) out.pop();
    out.push(p);
  }
  return out;
}

/**
 * One group: the places of its screens and its lines, from (0, 0).
 * @param {Group} g
 * @param {number} w
 * @param {number} h
 * @param {number} k
 * @param {Set<string>} noted the screens with a line under their name
 */
function layoutGroup(g, w, h, k, noted) {
  const routes = routesOf(g);
  placePorts(routes, (h / 2 - 60 * k) / (M.PORT * k));
  const lanes = placeLanes(routes, g.rows);

  // Heights: the lanes above a row, the names of its screens, the screens.
  const rowY = [];
  /** @type {number[][]} */
  const laneY = [];
  let y = 0;
  lanes.forEach((gap, r) => {
    const own = [];
    if (gap.length) y += (r ? M.ROW : 0) * k;
    for (const label of gap) {
      const size = (label ? M.PORT : M.PITCH) * k;
      own.push(y + size / 2);
      y += size;
    }
    laneY.push(own);
    if (r === g.rows) return;
    const note = [...g.row].some(([id, n]) => n === r && noted.has(id));
    y += ((r ? M.ROW : 0) + M.TITLE + (note ? M.NOTE : 0)) * k;
    rowY.push(y);
    y += h;
  });
  const middle = (/** @type {number} */ r) => rowY[r] + h / 2;
  for (const e of routes) {
    e.y1 = middle(e.r1) + e.y1 * M.PORT * k;
    e.y2 = middle(e.r2) + e.y2 * M.PORT * k;
  }

  // Widths: each lane beside a column has room for its labels, then its lines, then the arrows.
  const cols = g.cols.length;
  /** @type {Rise[][]} */
  const rises = Array.from({ length: cols }, () => []);
  const rise = (/** @type {number} */ c, /** @type {Omit<Rise, 'track'>} */ s) => rises[c].push({ ...s, track: 0 });
  for (const e of routes) {
    const over = laneY[e.gap]?.[e.lane];
    if (e.way === 'side' && !e.straight) rise(e.c1, { y1: e.y1, y2: e.y2, in1: -1, in2: e.c1 === e.c2 ? -1 : 1, set: (x) => (e.v1 = x) });
    else if (e.way === 'late') rise(e.c2 - 1, { y1: e.y1, y2: e.y2, in1: -1, in2: 1, set: (x) => (e.v1 = x) });
    else if (e.way === 'over') {
      rise(e.c1, { y1: e.y1, y2: over, in1: -1, in2: 1, set: (x) => (e.v1 = x) });
      rise(e.c2 - 1, { y1: over, y2: e.y2, in1: -1, in2: 1, set: (x) => (e.v2 = x) });
    } else if (e.way === 'back' && e.r1 !== e.r2)
      rise(e.c2, { y1: over, y2: laneY[e.gap2][e.lane2], in1: 1, in2: -1, set: (x) => (e.v1 = x) });
  }
  const colX = [];
  const labelW = [];
  let x = 0;
  for (let c = 0; c < cols; c++) {
    colX.push(x);
    x += w;
    const own = routes.filter((e) => e.way !== 'back' && e.c1 === c);
    const room = (/** @type {Route[]} */ list) => Math.max(0, ...list.map((e) => labelWidth(e.labels))) * k;
    const label = room(own.filter((e) => e.tag === 'start'));
    const late = room(routes.filter((e) => e.tag === 'end' && e.c2 === c + 1));
    labelW.push(label);
    const tracks = placeRises(rises[c], M.PITCH * 0.6 * k);
    const arrives = routes.some((e) => e.way === 'side' && e.c1 === c && e.c2 === c);
    const before = Math.max(label ? label + 2 * M.LABEL_GAP * k : M.EDGE * k, arrives ? M.ARROW * k : 0);
    for (const s of rises[c]) s.set(x + before + (s.track + 0.25) * M.PITCH * k);
    const used = before + tracks * M.PITCH * k;
    if (c < cols - 1) x += Math.max(M.LANE_MIN * k, used + late + (late ? M.LABEL_GAP : 0) * k + M.ARROW * k);
    else if (own.length || tracks) x += used;
  }
  placeBottom(routes, w, k, colX);

  /** @type {Line[]} */
  const lines = routes.map((e) => {
    const over = laneY[e.gap]?.[e.lane];
    const startX = colX[e.c1] + w;
    const back = e.way === 'back';
    /** @type {Point[]} */
    let points;
    /** @type {Label | null} */
    let label = null;
    if (back) {
      const low = rowY[e.r2] + h;
      points = [
        [e.x1, rowY[e.r1] + h],
        [e.x1, over],
      ];
      if (e.r1 !== e.r2) points.push([e.v1, over], [e.v1, laneY[e.gap2][e.lane2]], [e.x2, laneY[e.gap2][e.lane2]]);
      else points.push([e.x2, over]);
      points.push([e.x2, low]);
      const room = Math.min(labelWidth(e.labels) * k, e.x1 - colX[e.c1] - M.LABEL_GAP * k);
      if (e.labels.length)
        label = { x: e.x1 - M.LABEL_GAP * k - room, y: over - (M.LABEL_H * k) / 2, w: room, h: M.LABEL_H * k, end: true };
    } else {
      const endX = e.c1 === e.c2 ? colX[e.c2] + w : colX[e.c2];
      points = [[startX, e.y1]];
      if (e.way === 'over') points.push([e.v1, e.y1], [e.v1, over], [e.v2, over], [e.v2, e.y2]);
      else if (!e.straight) points.push([e.v1, e.y1], [e.v1, e.y2]);
      points.push([endX, e.y2]);
      const size = { w: labelW[e.c1], h: M.LABEL_H * k, end: false };
      if (e.tag === 'start') label = { x: startX + M.LABEL_GAP * k, y: e.y1 - size.h / 2, ...size };
      else if (e.tag === 'end') {
        const own = labelWidth(e.labels) * k;
        label = { ...size, x: endX - M.ARROW * k - own, y: e.y2 - size.h / 2, w: own, end: true };
      }
    }
    points = tidy(points);
    return { from: e.from, to: e.to, labels: e.labels, back, points, d: pathOf(points, M.CORNER * k), label };
  });
  const places = new Map([...g.col].map(([id, c]) => [id, { x: colX[c], y: rowY[/** @type {number} */ (g.row.get(id))] }]));
  return { places, lines, w: x, h: y };
}

/** Where links back leave and arrive at the bottom: the nearer a lane, the nearer the two ports, so that they nest. */
function placeBottom(/** @type {Route[]} */ routes, /** @type {number} */ w, /** @type {number} */ k, /** @type {number[]} */ colX) {
  /** @type {Map<string, { lane: number, set: (x: number) => void }[]>} */
  const outs = new Map();
  /** @type {Map<string, { lane: number, set: (x: number) => void }[]>} */
  const ins = new Map();
  for (const e of routes) {
    if (e.way !== 'back') continue;
    at(outs, e.from, () => []).push({ lane: e.lane, set: (x) => (e.x1 = colX[e.c1] + x) });
    at(ins, e.to, () => []).push({ lane: e.r1 === e.r2 ? e.lane : e.lane2, set: (x) => (e.x2 = colX[e.c2] + x) });
  }
  // A label of a link back stands left of its port, below its own screen: a narrow screen has its ports further right.
  const first = Math.min(0.6, Math.max(0.34, ((0.75 * M.LABEL_MAX + M.LABEL_GAP) * k) / w));
  for (const list of outs.values()) {
    const step = Math.min(M.PITCH * k, (0.16 * w) / list.length);
    list.sort((a, b) => a.lane - b.lane).forEach((p, i) => p.set(first * w + i * step));
  }
  for (const list of ins.values()) {
    const step = Math.min(M.PITCH * k, ((0.94 - first - 0.2) * w) / list.length);
    list.sort((a, b) => a.lane - b.lane).forEach((p, i) => p.set(0.94 * w - i * step));
  }
}

/**
 * The whole map: the group of the start first, every other group below it in rows of its own, and the
 * screens without links at the end.
 * @param {import('./flow-graph.js').FlowScreen[]} screens
 * @param {import('./flow-graph.js').Flow[]} flows
 * @param {{ w: number, h: number }} size of every screen on the map
 * @returns {FlowMap}
 */
export function planFlow(screens, flows, { w, h }) {
  const k = Math.min(1, Math.max(0.5, w / 1440));
  const { shared, links } = splitShared(screens, flows);
  const { groups, alone } = groupScreens(screens, flows, links);
  /** @type {Map<string, { x: number, y: number }>} */
  const places = new Map();
  const noted = new Set(shared.flatMap((m) => m.links.map((l) => l.to)));
  for (const id of [...links.map((l) => l.to), ...groups.map((g) => g.start)]) noted.delete(id);
  /** @type {Line[]} */
  const lines = [];
  /** @type {Heading[]} */
  const headings = [];
  let width = 0;
  let y = 0;
  groups.forEach((g, i) => {
    if (i) {
      y += M.GROUP * k;
      headings.push({ x: 0, y, group: true });
      y += M.HEADING * k;
    }
    const part = layoutGroup(g, w, h, k, noted);
    for (const [id, p] of part.places) places.set(id, { x: p.x, y: p.y + y });
    for (const l of part.lines) lines.push(moveDown(l, y, k));
    width = Math.max(width, part.w);
    y += part.h;
  });
  if (alone.length) {
    if (groups.length) {
      y += M.GROUP * k;
      headings.push({ x: 0, y, group: false });
      y += M.HEADING * k;
    }
    const step = w + (M.LANE_MIN / 2) * k;
    const perRow = Math.max(4, Math.floor((width + step - w) / step));
    alone.forEach((id, i) => {
      const down = Math.floor(i / perRow) * (h + (M.ROW + M.TITLE) * k) + M.TITLE * k;
      places.set(id, { x: (i % perRow) * step, y: y + down });
      width = Math.max(width, (i % perRow) * step + w);
    });
    y += Math.ceil(alone.length / perRow) * (h + (M.ROW + M.TITLE) * k) - M.ROW * k;
  }
  return {
    frames: screens.map((s) => ({ ...(places.get(s.id) || { x: 0, y: 0 }), menu: noted.has(s.id) })),
    lines,
    headings,
    shared,
    start: groups[0]?.start ?? null,
    w: width,
    h: y,
    k,
  };
}

/** A line of a group that stands `dy` lower. */
function moveDown(/** @type {Line} */ l, /** @type {number} */ dy, /** @type {number} */ k) {
  const points = l.points.map(([x, y]) => /** @type {Point} */ ([x, y + dy]));
  return { ...l, points, d: pathOf(points, M.CORNER * k), label: l.label && { ...l.label, y: l.label.y + dy } };
}
