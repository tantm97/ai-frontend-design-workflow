// The map of the Flow page (core/studio/app/flow-graph.js, flow-layout.js): which links are shared
// navigation, the steps from the start, and a drawing where no line crosses a screen, no two lines lie
// on each other and no two labels overlap, for generated designs up to 40 screens.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { groupScreens, splitShared, textKey } from '../../core/studio/app/flow-graph.js';
import { labelText, planFlow, spreadLabels } from '../../core/studio/app/flow-layout.js';

const DESKTOP = { w: 1440, h: 900 };
const PHONE = { w: 390, h: 844 };
const ids = (...list) => list.map((id) => ({ id }));
const link = (from, to, ...labels) => ({ from, to, label: labels[0], ...(labels.length > 1 ? { labels } : {}) });

/** A shop with an app menu on five screens, a sign-in and a help group outside of it. */
const MENU = ['home', 'orders', 'order', 'people', 'settings'];
const SHOP = ids('sign-in', ...MENU, 'help', 'answer', 'offline');
const SHOP_FLOWS = [
  link('sign-in', 'home', 'Sign in'),
  link('home', 'orders', 'Orders', 'All open orders'),
  ...MENU.flatMap((from) =>
    [
      ['home', 'Home'],
      ['orders', 'Orders'],
      ['settings', 'Settings'],
    ]
      .filter(([to]) => to !== from && !(from === 'home' && to === 'orders'))
      .map(([to, label]) => link(from, to, label)),
  ),
  link('orders', 'order', 'Tea', 'Coffee', 'Cups'),
  link('order', 'people', 'Ann'),
  link('help', 'answer', 'Read'),
  link('answer', 'help', 'Back'),
];

/** Numbers that look random and are the same in every run (mulberry32). */
function random(seed) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A design of `n` screens: a tree of steps with links back, across and far on. */
function generated(n, seed) {
  const next = random(seed);
  const pick = (k) => Math.floor(next() * k);
  const screens = Array.from({ length: n }, (_, i) => ({ id: `s${i}` }));
  const pairs = new Map();
  const add = (a, b) => a !== b && pairs.set(`${a}>${b}`, link(`s${a}`, `s${b}`, `Go to ${'the place '.repeat(pick(4))}${b}`));
  for (let i = 1; i < n; i++) if (next() > 0.08) add(pick(Math.min(i, 2 + pick(n))), i);
  for (let i = 0; i < n * 0.8; i++) add(pick(n), pick(n));
  return { screens, flows: [...pairs.values()] };
}

const hits = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
/** A part of a line as a rectangle without width. */
const parts = (line) =>
  line.points.slice(1).map(([x, y], i) => {
    const [u, v] = line.points[i];
    return { x: Math.min(x, u), y: Math.min(y, v), w: Math.abs(x - u), h: Math.abs(y - v) };
  });

/** Everything that is wrong with a map, in words. */
function faults(map, { w, h }) {
  const out = [];
  const frames = map.frames.map((f) => ({ ...f, w, h }));
  const names = frames.map((f) => ({ x: f.x, y: f.y - 220 * map.k, w, h: 220 * map.k }));
  const lines = map.lines.map((l) => ({ l, name: `${l.from}>${l.to}`, parts: parts(l) }));
  const labels = map.lines.filter((l) => l.label).map((l) => ({ name: `${l.from}>${l.to}`, ...l.label }));
  frames.forEach((f, i) => frames.slice(i + 1).forEach((g) => hits(f, g) && out.push('two screens overlap')));
  for (const { name, parts } of lines)
    for (const p of parts) {
      if (p.w && p.h) out.push(`${name} is not level or upright`);
      // The ends touch their screens; inside is anything more than a hair.
      if (
        frames.some((f) =>
          hits({ x: p.x - 0.01, y: p.y - 0.01, w: p.w + 0.02, h: p.h + 0.02 }, { x: f.x + 1, y: f.y + 1, w: w - 2, h: h - 2 }),
        )
      )
        out.push(`${name} runs through a screen`);
      if (names.some((f) => hits({ ...p, w: p.w || 0.01, h: p.h || 0.01 }, f))) out.push(`${name} runs through a name`);
    }
  lines.forEach((a, i) =>
    lines.slice(i + 1).forEach((b) => {
      for (const p of a.parts)
        for (const q of b.parts) {
          const level = !p.h && !q.h && Math.abs(p.y - q.y) < 2 && p.x < q.x + q.w && q.x < p.x + p.w;
          const upright = !p.w && !q.w && Math.abs(p.x - q.x) < 2 && p.y < q.y + q.h && q.y < p.y + p.h;
          if (level || upright) out.push(`${a.name} lies on ${b.name}`);
        }
    }),
  );
  labels.forEach((a, i) => {
    if (frames.some((f) => hits(a, f))) out.push(`the label of ${a.name} lies on a screen`);
    if (names.some((f) => hits(a, f))) out.push(`the label of ${a.name} lies on a name`);
    for (const b of labels.slice(i + 1)) if (hits(a, b)) out.push(`the labels of ${a.name} and ${b.name} overlap`);
    for (const l of lines)
      if (l.name !== a.name && l.parts.some((p) => hits({ ...p, w: p.w || 0.01, h: p.h || 0.01 }, a)))
        out.push(`${l.name} runs through the label of ${a.name}`);
  });
  return [...new Set(out)];
}

test('studio-app-flow: the menu of the app is shared, other links to the same screens stay', () => {
  const { shared: menus, links } = splitShared(SHOP, SHOP_FLOWS);
  assert.equal(menus.length, 1);
  const [shared] = menus;
  assert.deepEqual(shared.links, [
    { to: 'home', label: 'Home' },
    { to: 'orders', label: 'Orders' },
    { to: 'settings', label: 'Settings' },
  ]);
  assert.deepEqual([shared.from.sort(), shared.of], [[...MENU].sort(), 8]);
  assert.deepEqual(
    links.map((l) => [l.from, l.to, labelText(l.labels)]),
    [
      ['sign-in', 'home', 'Sign in'],
      ['home', 'orders', 'All open orders'],
      ['orders', 'order', 'Tea +2'],
      ['order', 'people', 'Ann'],
      ['help', 'answer', 'Read'],
      ['answer', 'help', 'Back'],
    ],
  );
  // Three screens that all link to each other are no menu, and a count in the text changes nothing.
  const three = ids('a', 'b', 'c');
  const all = three.flatMap((x) => three.filter((y) => y !== x).map((y) => link(x.id, y.id, y.id)));
  assert.equal(splitShared(three, all).shared.length, 0);
  const counted = ['a', 'b', 'c', 'd', 'e'].map((id, i) => link(id, 'inbox', `Inbox (${i})`));
  assert.deepEqual(splitShared(ids('a', 'b', 'c', 'd', 'e', 'inbox'), counted).shared[0].links, [{ to: 'inbox', label: 'Inbox (0)' }]);
});

/** The control on every one of the screens. */
const onEach = (froms, to, label) => froms.map((from) => link(from, to, label));

test('studio-app-flow: a step that several screens have is no menu', () => {
  const shared = (screens, flows) => splitShared(screens, flows).shared.flatMap((m) => m.links.map((l) => l.label));
  const items = ['tea', 'coffee', 'cup', 'pot'];
  const shop = [
    link('home', 'list', 'Shop'),
    ...items.map((i) => link('list', i, i)),
    ...onEach(items, 'cart', 'Add to cart'),
    link('cart', 'pay', 'Pay'),
  ];
  assert.deepEqual(shared(ids('home', 'list', ...items, 'cart', 'pay'), shop), []);
  // Two such steps stand together as the controls of a menu do, but neither target has them.
  assert.deepEqual(shared(ids('home', 'list', ...items, 'cart', 'pay'), [...shop, ...onEach(items, 'list', 'Back')]), []);
  // Beside a real menu on the same four products: the menu is shared, the step is not; "Sign out" on all of them is.
  const menu = [
    ['home', 'Home'],
    ['list', 'Teas'],
    ['out', 'Sign out'],
  ].flatMap(([to, label]) =>
    onEach(
      ['home', 'list', ...items].filter((x) => x !== to),
      to,
      label,
    ),
  );
  assert.deepEqual(shared(ids('home', 'list', ...items, 'cart', 'pay', 'out'), [...shop, ...menu]), ['Home', 'Teas', 'Sign out']);
  const steps = ['one', 'two', 'three', 'four'];
  const wizard = [
    link('home', 'one', 'New'),
    ...steps.slice(1).map((to, i) => link(steps[i], to, 'Next')),
    ...onEach(steps, 'home', 'Cancel'),
  ];
  assert.deepEqual(shared(ids('home', ...steps), wizard), []);
  assert.equal(splitShared(ids('home', ...steps), wizard).links.length, 8);
});

test('studio-app-flow: two menus are two strips, a menu of icons without a text is one too', () => {
  const menu = (names, label = (x) => x) =>
    names.flatMap((from) => names.filter((to) => to !== from).map((to) => link(from, to, label(to))));
  const [a, b] = [
    ['a1', 'a2', 'a3', 'a4', 'a5', 'a6'],
    ['b1', 'b2', 'b3', 'b4', 'b5'],
  ];
  const { shared, links } = splitShared(ids(...b, ...a), [
    ...menu(b, (x) => `go ${x === 'b1' ? 'x' : x}`),
    ...menu(a),
    link('a1', 'b1', 'Admin'),
  ]);
  assert.deepEqual(
    shared.map((m) => [m.links.map((l) => l.to), m.from.length]),
    [
      [a, 6],
      [b, 5],
    ],
  );
  assert.deepEqual(links, [{ from: 'a1', to: 'b1', labels: ['Admin'] }]);
  const icons = splitShared(
    ids(...b),
    menu(b, () => undefined),
  );
  assert.deepEqual([icons.shared[0].links.length, icons.links.length], [5, 0]);
});

test('studio-app-flow: the text of a control is the same in the source and on the page', () => {
  assert.equal(textKey('Inbox (3)'), textKey('INBOX'));
  assert.equal(textKey('6 Open\njobs'), textKey('6Open jobs'));
  const long = 'The terms and conditions of this shop, and what they mean for you';
  assert.equal(textKey(long), textKey(long.slice(0, 40)));
  assert.notEqual(textKey('Orders'), textKey('Order'));
});

test('studio-app-flow: the texts of lit lines stand in full and never on each other', () => {
  const { screens, flows } = generated(40, 5);
  const map = planFlow(screens, flows, DESKTOP);
  for (const em of [11, 40, 11 / 0.07]) {
    const lit = map.lines.filter((l) => l.from === 's1' || l.to === 's1');
    const boxes = spreadLabels(lit, em, map.k);
    assert.equal(boxes.length, lit.length, 'also a line without a label of its own');
    boxes.forEach((x, i) => {
      assert.ok(x.w >= labelText(lit[i].labels).length * 0.5 * em, 'not shortened');
      for (const y of boxes.slice(i + 1)) assert.ok(!hits(x, y), `at ${em}`);
    });
  }
});

test('studio-app-flow: a screen that only the menu leads to is marked', () => {
  const map = planFlow(SHOP, SHOP_FLOWS, DESKTOP);
  assert.deepEqual(
    SHOP.filter((_, i) => map.frames[i].menu).map((s) => s.id),
    ['settings'],
  );
});

test('studio-app-flow: columns are the steps from the start, groups and lonely screens stand apart', () => {
  const { links } = splitShared(SHOP, SHOP_FLOWS);
  const { groups, alone } = groupScreens(SHOP, SHOP_FLOWS, links);
  assert.deepEqual(alone, ['offline']);
  assert.deepEqual(
    groups.map((g) => g.cols),
    [
      [['sign-in'], ['home'], ['orders', 'settings'], ['order'], ['people']],
      [['help'], ['answer']],
    ],
  );
  // An error page that leads home is no start, and neither is a screen reached by a deep link (`entry`).
  const flows = [link('404', 'a', 'Home'), link('a', 'b', 'On'), link('b', 'c', 'On')];
  assert.deepEqual(groupScreens(ids('a', 'b', 'c', '404'), flows, flows).groups[0].cols, [['a', '404'], ['b'], ['c']]);
  const mail = [{ id: 'a' }, { id: 'b' }, { id: 'c', entry: true }];
  assert.equal(groupScreens(mail, flows, flows).groups[0].start, 'a');
  assert.equal(planFlow([mail[2], mail[0], mail[1]], flows, DESKTOP).start, 'a');
  // The largest group comes first, also when a side group stands first in the design.
  assert.equal(planFlow(ids('help', 'answer', 'a', 'b', 'c'), [link('help', 'answer', 'Read'), ...flows], DESKTOP).start, 'a');
});

test('studio-app-flow: a row of steps is one straight line, a link back runs below', () => {
  const flows = [link('a', 'b', 'Next'), link('b', 'c', 'Next'), link('c', 'b', 'Back'), link('a', 'gone', 'x')];
  const map = planFlow(ids('a', 'b', 'c'), flows, DESKTOP);
  assert.equal(new Set(map.frames.map((f) => f.y)).size, 1, 'one row');
  const [on, , back] = map.lines;
  assert.deepEqual([on.points.length, on.back, back.back], [2, false, true]);
  assert.equal(map.lines.length, 3, 'a link to a screen that is not there draws nothing');
  assert.ok(back.points[1][1] > map.frames[0].y + DESKTOP.h);
  assert.equal(map.headings.length, 0);
});

test('studio-app-flow: empty, one screen, the shop with its headings', () => {
  assert.deepEqual(planFlow([], [], DESKTOP).frames, []);
  assert.deepEqual(planFlow(ids('a'), [], DESKTOP).frames.length, 1);
  const map = planFlow(SHOP, SHOP_FLOWS, DESKTOP);
  assert.deepEqual(faults(map, DESKTOP), []);
  assert.deepEqual(
    map.headings.map((h) => h.group),
    [true, false],
  );
});

test('studio-app-flow: no line crosses a screen, a name, a label or lies on another, up to 40 screens', () => {
  for (const size of [DESKTOP, PHONE, { w: 834, h: 1112 }]) {
    let [shown, all] = [0, 0];
    for (let seed = 1; seed <= 60; seed++) {
      const { screens, flows } = generated(2 + ((seed * 7) % 39), seed);
      const map = planFlow(screens, flows, size);
      assert.deepEqual(faults(map, size), [], `seed ${seed}, ${screens.length} screens, ${size.w} wide`);
      shown += map.lines.filter((l) => l.label).length;
      all += map.lines.length;
    }
    // The others have no room of their own: their text is the hint of the line.
    assert.ok(shown >= all * 0.95, `${shown} of ${all} lines have a label, ${size.w} wide`);
  }
});

test('studio-app-flow: one screen that leads to thirty others, and thirty that lead to one', () => {
  const many = Array.from({ length: 30 }, (_, i) => ({ id: `x${i}` }));
  const out = many.map((s, i) => link('hub', s.id, `Tile ${'abcdefghij'[i % 10]}${'klm'[i % 3]}`));
  const back = many.map((s, i) => link(s.id, 'hub', `Close ${'abcdefghij'[i % 10]}${'klm'[i % 3]}`));
  const map = planFlow([{ id: 'hub' }, ...many], [...out, ...back], DESKTOP);
  assert.deepEqual(faults(map, DESKTOP), []);
  assert.equal(map.lines.filter((l) => l.label).length, 60, 'every line has its label');
});

test('studio-app-flow: 40 screens are laid out in under 50 ms', () => {
  const { screens, flows } = generated(40, 5);
  planFlow(screens, flows, DESKTOP); // once to warm up
  const times = Array.from({ length: 5 }, () => {
    const t = performance.now();
    planFlow(screens, flows, DESKTOP);
    return performance.now() - t;
  });
  assert.ok(Math.min(...times) < 50, `${Math.min(...times).toFixed(1)} ms`);
});
