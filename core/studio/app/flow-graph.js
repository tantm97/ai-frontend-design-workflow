// @ts-check
// The Flow page as a graph: which links belong to the navigation every screen shares, which screens
// hang together, how many steps each is from the start, and in which row it stands. Functions of
// values only (javascript.md J3); flow-layout.js draws the result, tests/unit/studio-app-flow.test.mjs
// checks both.

/**
 * @typedef {{ id: string, entry?: boolean }} FlowScreen
 * @typedef {{ from: string, to: string, label?: string, labels?: string[] }} Flow
 * @typedef {{ from: string, to: string, labels: string[] }} Link a pair of screens with the texts of its links
 * @typedef {{ to: string, label: string }} SharedLink
 * @typedef {{ links: SharedLink[], from: string[], of: number }} Shared the shared links, the screens that have them, and how many screens have links
 * @typedef {{ cols: string[][], col: Map<string, number>, row: Map<string, number>, rows: number, links: Link[], start: string }} Group
 *   Screens that hang together, from `start`: `cols` lists them by steps from the start.
 */

/** A link on fewer screens than this is drawn from each of them. */
const SHARED_MIN = 4;
/** Two links are of one navigation when this part of the screens that have them is the same. */
const SAME_SCREENS = 0.8;

/** The text of a control without counts and signs: "Orders (3)" and "Orders" are the same entry. */
const textKey = (/** @type {string} */ label) =>
  label
    .toLowerCase()
    .replace(/[^\p{L}]+/gu, ' ')
    .trim();
const labelsOf = (/** @type {Flow} */ f) => (f.labels?.length ? f.labels : f.label ? [f.label] : []);

/**
 * Take the shared navigation out of the links: a control with the same text and target on at least
 * half of the screens, or several such controls that stand together on the same screens (the menu of
 * an app, which a sign-in page or a wizard does not have). Every other link stays, also another
 * control that leads to the same screen.
 * @param {FlowScreen[]} screens
 * @param {Flow[]} flows
 * @returns {{ shared: Shared, links: Link[] }}
 */
export function splitShared(screens, flows) {
  const ids = new Set(screens.map((s) => s.id));
  const known = flows.filter((f) => f.from !== f.to && ids.has(f.from) && ids.has(f.to));
  const linked = new Set(known.flatMap((f) => [f.from, f.to]));
  /** @type {Map<string, { to: string, label: string, from: Set<string> }>} */
  const controls = new Map();
  const keyOf = (/** @type {string} */ to, /** @type {string} */ label) => `${textKey(label)}\n${to}`;
  for (const f of known)
    for (const label of labelsOf(f)) {
      const k = keyOf(f.to, label);
      const c = controls.get(k) || { to: f.to, label, from: new Set() };
      controls.set(k, c.from.add(f.from) && c);
    }
  const often = [...controls].filter(([, c]) => c.from.size >= SHARED_MIN);
  const together = (/** @type {{ to: string, from: Set<string> }} */ a, /** @type {{ to: string, from: Set<string> }} */ b) => {
    // The menu on "Orders" does not link to itself: a screen that is a target counts as one that has it.
    const other = new Set([...b.from, b.to]);
    const both = [...a.from].filter((id) => other.has(id)).length;
    return both >= SAME_SCREENS * Math.max(a.from.size, b.from.size);
  };
  const menu = new Map(
    often.filter(([k, c]) => c.from.size * 2 >= linked.size || often.some(([j, d]) => j !== k && d.to !== c.to && together(c, d))),
  );
  const links = [];
  for (const f of known) {
    const all = labelsOf(f);
    const labels = all.filter((label) => !menu.has(keyOf(f.to, label)));
    if (labels.length || !all.length) links.push({ from: f.from, to: f.to, labels });
  }
  // In the order of the menu: what stands before the other on most screens (no screen links to itself).
  /** @type {Map<string, string[]>} */
  const order = new Map();
  for (const f of known) order.set(f.from, [...(order.get(f.from) || []), f.to]);
  const before = (/** @type {{ to: string }} */ a, /** @type {{ to: string }} */ b) =>
    [...order.values()].reduce(
      (n, tos) => (tos.includes(a.to) && tos.includes(b.to) ? n + Math.sign(tos.indexOf(a.to) - tos.indexOf(b.to)) : n),
      0,
    );
  const shared = [...menu.values()].sort(before);
  const from = [...linked].filter((id) => shared.some((c) => c.from.has(id)));
  /** @type {SharedLink[]} */
  const out = [];
  for (const c of shared) if (!out.some((o) => o.to === c.to)) out.push({ to: c.to, label: c.label });
  return { shared: { links: out, from, of: linked.size }, links };
}

/** The steps from the start to every screen that can be reached, over `next`. */
function stepsFrom(/** @type {string} */ start, /** @type {Map<string, string[]>} */ next) {
  const steps = new Map([[start, 0]]);
  for (const id of steps.keys())
    for (const to of next.get(id) || []) if (!steps.has(to)) steps.set(to, /** @type {number} */ (steps.get(id)) + 1);
  return steps;
}

/**
 * The screen a group starts with: one marked `entry`, else the first in the order of the design from
 * which at least half of the group can be reached (an error page that leads home is no start).
 * @param {FlowScreen[]} group
 * @param {Map<string, string[]>} next
 */
function startOf(group, next) {
  const marked = group.find((s) => s.entry === true);
  if (marked) return marked.id;
  const reach = group.map((s) => stepsFrom(s.id, next).size);
  const most = Math.max(...reach);
  return group[reach.findIndex((n) => n * 2 >= most)].id;
}

/**
 * The screens that hang together, each group with the columns of its screens; the largest first when
 * none holds the start of the design. Screens without a link are not in a group.
 * @param {FlowScreen[]} screens
 * @param {Flow[]} flows every link, the shared navigation too: it says how far a screen is
 * @param {Link[]} links the links that are drawn
 * @returns {{ groups: Group[], alone: string[] }}
 */
export function groupScreens(screens, flows, links) {
  /** @type {Map<string, string[]>} */
  const next = new Map(screens.map((s) => [s.id, []]));
  /** @type {Map<string, string[]>} */
  const near = new Map(screens.map((s) => [s.id, []]));
  for (const f of flows) {
    if (f.from === f.to || !next.has(f.from) || !next.has(f.to)) continue;
    next.get(f.from)?.push(f.to);
    near.get(f.from)?.push(f.to);
    near.get(f.to)?.push(f.from);
  }
  const alone = screens.filter((s) => !near.get(s.id)?.length).map((s) => s.id);
  const placed = new Set(alone);
  const groups = [];
  for (const s of screens) {
    if (placed.has(s.id)) continue;
    const ids = stepsFrom(s.id, near);
    for (const id of ids.keys()) placed.add(id);
    const members = screens.filter((x) => ids.has(x.id));
    groups.push(placeGroup(members, next, links));
  }
  const first = groups.findIndex((g) => g.cols[0].some((id) => screens.some((s) => s.id === id && s.entry === true)));
  if (first > 0) groups.unshift(...groups.splice(first, 1));
  return { groups, alone };
}

/** Columns by steps from the start, then rows. */
function placeGroup(/** @type {FlowScreen[]} */ members, /** @type {Map<string, string[]>} */ next, /** @type {Link[]} */ all) {
  /** @type {Map<string, number>} */
  const col = new Map();
  const start = startOf(members, next);
  let rest = members;
  while (rest.length) {
    // What the start does not reach (an error page that leads home) starts at the left edge too.
    const steps = stepsFrom(startOf(rest, next), next);
    for (const [id, n] of steps) if (!col.has(id)) col.set(id, n);
    rest = rest.filter((s) => !col.has(s.id));
  }
  /** @type {string[][]} */
  const cols = Array.from({ length: Math.max(...col.values()) + 1 }, () => []);
  for (const s of members) cols[/** @type {number} */ (col.get(s.id))].push(s.id);
  const links = all.filter((l) => col.has(l.from));
  return placeRows(
    cols.filter((c) => c.length),
    links,
    start,
  );
}

/**
 * Rows: a screen stands beside the one that leads to it when there is room, its siblings below; then
 * screens of a column change places while that makes the lines shorter or cross less.
 * @param {string[][]} cols
 * @param {Link[]} links
 * @param {string} start
 * @returns {Group}
 */
function placeRows(cols, links, start) {
  const col = new Map(cols.flatMap((ids, c) => ids.map((id) => /** @type {[string, number]} */ ([id, c]))));
  const colOf = (/** @type {string} */ id) => /** @type {number} */ (col.get(id));
  const most = Math.max(...cols.map((c) => c.length));
  // Straight main lines need more rows; a map that gets much taller than it is wide does without.
  const roomy = treeRows(cols, links, colOf, true);
  const row = Math.max(...roomy.values()) + 1 <= Math.max(most, cols.length) ? roomy : treeRows(cols, links, colOf, false);
  improveRows(cols, links, colOf, row);
  // A row nobody stands in any more closes.
  const used = [...new Set(row.values())].sort((a, b) => a - b);
  for (const [id, r] of row) row.set(id, used.indexOf(r));
  return { cols, col, row, rows: used.length, links, start };
}

/**
 * @param {string[][]} cols
 * @param {Link[]} links
 * @param {(id: string) => number} colOf
 * @param {boolean} roomy keep the first child of every screen beside it
 */
function treeRows(cols, links, colOf, roomy) {
  /** @type {Map<string, number>} */
  const row = new Map();
  const free = cols.map(() => 0);
  const childrenOf = (/** @type {string} */ id) => links.filter((l) => l.from === id && colOf(l.to) === colOf(id) + 1).map((l) => l.to);
  const place = (/** @type {string} */ id, /** @type {number} */ want) => {
    if (row.has(id)) return;
    const c = colOf(id);
    const children = childrenOf(id).filter((x) => !row.has(x));
    const at = Math.max(want, free[c], roomy && children.length ? free[c + 1] : 0);
    row.set(id, at);
    // eslint-disable-next-line no-restricted-syntax -- an array by a column number
    free[c] = at + 1;
    for (const x of children) place(x, at);
  };
  for (const ids of cols) for (const id of ids) place(id, 0);
  return row;
}

/**
 * Screens of a column change places (or move to an empty one) while that makes the map better: short
 * lines, few crossings between the same two columns, and not far from where the first try put them.
 * @param {string[][]} cols
 * @param {Link[]} links
 * @param {(id: string) => number} colOf
 * @param {Map<string, number>} row changed in place
 */
function improveRows(cols, links, colOf, row) {
  // Numbers instead of ids: this runs some hundred thousand times for 40 screens.
  const ids = [...row.keys()];
  const no = new Map(ids.map((id, i) => [id, i]));
  const at = Int32Array.from(row.values());
  const wish = Int32Array.from(at);
  /** Every line from left to right, a pair that leads both ways once. @type {Map<string, number[]>} */
  const pairs = new Map();
  for (const l of links) {
    const [a, b] = colOf(l.from) <= colOf(l.to) ? [l.from, l.to] : [l.to, l.from];
    pairs.set(`${a}\n${b}`, [Number(no.get(a)), Number(no.get(b)), colOf(a), colOf(b)]);
  }
  const lines = [...pairs.values()];
  /** The lines of each screen, and for each line those it can cross. */
  const own = ids.map((_, i) => lines.flatMap(([a, b], n) => (a === i || b === i ? [n] : [])));
  const meets = lines.map(([, , c, d]) => (c === d ? [] : lines.flatMap(([, , c2, d2], n) => (c2 === c && d2 === d ? [n] : []))));
  const costOf = (/** @type {number} */ i) => {
    let cost = 0.05 * Math.abs(at[i] - wish[i]);
    for (const n of own[i]) {
      const [a, b] = lines[n];
      if (at[a] !== at[b]) cost += 0.6 + 0.5 * Math.abs(at[a] - at[b]);
      for (const m of meets[n]) if ((at[a] - at[lines[m][0]]) * (at[b] - at[lines[m][1]]) < 0) cost += 1;
    }
    return cost;
  };
  const rows = Math.max(...at) + 1;
  for (let pass = 0, moved = true; moved && pass < 6; pass++) {
    moved = false;
    for (const col of cols) {
      const here = col.map((id) => Number(no.get(id)));
      for (const i of here)
        for (let r = 0; r < rows; r++) {
          const from = at[i];
          if (r === from) continue;
          const j = here.find((x) => at[x] === r);
          const swap = (/** @type {number} */ a, /** @type {number} */ b) => {
            at.fill(a, i, i + 1);
            if (j !== undefined) at.fill(b, j, j + 1);
          };
          const cost = () => costOf(i) + (j === undefined ? 0 : costOf(j));
          const before = cost();
          swap(r, from);
          if (cost() < before - 1e-6) moved = true;
          else swap(from, r);
        }
    }
  }
  ids.forEach((id, i) => row.set(id, at[i]));
}
