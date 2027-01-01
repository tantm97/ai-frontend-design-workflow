// The Studio's page model (core/studio/app/model.js): which frames a page shows, in which rows,
// for the toolbar's breakpoint and state choices; and the small filters around comments and pins.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  canReply,
  commentLabel,
  designFolder,
  esc,
  frameCount,
  frameSrc,
  agentSays,
  ideaAnswer,
  ideaScreens,
  ideasOf,
  inFilter,
  isAnswered,
  isUndecided,
  layerParents,
  layoutScope,
  linkedVariant,
  own,
  pageModel,
  pageOfScreen,
  partOf,
  pinsOf,
  primaryVariant,
  shotName,
  statusLabel,
  targetName,
} from '../../core/studio/app/model.js';

const manifest = {
  breakpoints: [
    { id: 'desktop', label: 'Desktop', width: 1440, height: 900 },
    { id: 'mobile', label: 'Mobile', width: 390, height: 844 },
  ],
  states: ['empty', 'error'],
  screens: [
    {
      id: 'home',
      title: 'Home',
      variants: [
        { id: 'a', label: 'A', file: 'screens/home/a.html' },
        { id: 'b', label: 'B', file: 'screens/home/b.html' },
      ],
    },
    { id: 'detail', title: 'Detail', variants: [{ id: 'a', file: 'screens/detail/a.html' }], states: ['loading'] },
  ],
  flows: [{ from: 'home', to: 'detail' }],
};
const ctx = (over = {}) => ({ manifest, activeBps: null, activeStates: null, fullHeight: true, theme: '', ...over });
const page = { id: 'screens', title: 'Screens', screens: ['home', 'detail'] };
const titles = (m) => m.rows.map((r) => r.title);
const keys = (r) => r.frames.map((f) => f.key);

test('studio-app-model: auto rows: one per breakpoint, then variants, then states', () => {
  const m = pageModel(ctx(), page);
  assert.deepEqual(titles(m), ['Desktop 1440', 'Mobile 390', 'Variants', 'States (empty · error · loading)']);
  assert.deepEqual(keys(m.rows[0]), ['home::a::desktop', 'detail::a::desktop']);
  assert.deepEqual(keys(m.rows[2]), ['home::b::desktop']);
  assert.deepEqual(keys(m.rows[3]), ['home::a::desktop::empty', 'home::a::desktop::error', 'detail::a::desktop::loading']);
  assert.equal(m.rows[0].frames[0].title, 'D · Home · A');
  assert.equal(frameCount(ctx(), page), 8);
});

const idea = (id, status, recommended) => ({
  id,
  label: id.toUpperCase(),
  file: `screens/_directions/${id}.html`,
  ...(recommended ? { recommended } : {}),
  idea: { sentence: id, ...(status ? { status } : {}) },
});

test('studio-app-model: the chosen idea is the main one, one set aside never while another is left', () => {
  const main = (...variants) => primaryVariant({ id: 's', variants }).id;
  assert.equal(main(idea('a'), idea('b', undefined, true)), 'b');
  assert.equal(main(idea('a', 'chosen'), idea('b', 'set-aside', true)), 'a');
  assert.equal(main(idea('a', 'set-aside', true), idea('b')), 'b');
  assert.equal(main(idea('a', 'set-aside'), idea('b', 'set-aside', true)), 'a');
  assert.ok(isUndecided({ id: 's', variants: [idea('a'), idea('b')] }));
  assert.ok(!isUndecided({ id: 's', variants: [idea('a'), idea('b', 'set-aside')] }), 'one left is no question');
  assert.ok(!isUndecided({ id: 's', variants: [idea('a'), idea('b'), idea('c', 'chosen')] }));
});

test('studio-app-model: the Idea switch shows one idea at every breakpoint, else the others in a row of their own', () => {
  const ideas = {
    ...manifest,
    states: [],
    screens: [...manifest.screens, { id: '_d', title: 'Directions', variants: [idea('a'), idea('b', 'chosen'), idea('c', 'set-aside')] }],
  };
  const explorations = { id: 'explorations', title: 'Explorations', screens: ['_d'] };
  const all = pageModel(ctx({ manifest: ideas }), explorations);
  assert.deepEqual(titles(all), ['Desktop 1440', 'Mobile 390', 'Ideas']);
  assert.deepEqual(keys(all.rows[0]), ['_d::b::desktop']);
  assert.equal(all.rows[0].frames[0].title, 'D · Directions · B · Chosen');
  assert.equal(all.rows[2].frames[1].title, 'D · Directions · C · Not chosen');
  const one = ctx({ manifest: ideas, ideas: { _d: 'c' } });
  assert.deepEqual(pageModel(one, explorations).rows.map(keys), [['_d::c::desktop'], ['_d::c::mobile']]);
  assert.equal(frameCount(one, explorations), 2);
  const gone = pageModel(ctx({ manifest: ideas, ideas: { _d: 'gone' } }), explorations);
  assert.deepEqual(titles(gone), titles(all), 'an idea that is gone filters nothing');
  assert.deepEqual(
    ideaScreens(ideas, null).map((s) => s.id),
    ['_d'],
  );
  assert.deepEqual(ideaScreens(ideas, ['home']), []);
});

test('studio-app-model: variants of an older design are no ideas', () => {
  const old = {
    id: '_directions',
    variants: [
      { id: 'a', label: 'A', file: 'a.html', mode: 'layout' },
      { id: 'b', file: 'b.html', idea: 'text' },
    ],
  };
  assert.deepEqual(ideasOf(old), []);
  assert.deepEqual(ideasOf(null), []);
  assert.ok(!isUndecided(old));
});

test('studio-app-model: the newest answer about the ideas of a screen counts while it is with the agent', () => {
  const answer = (id, variant, status = 'open') => ({ id, screen: '_d', variant, status, target: { idea: 'choose' } });
  const comments = [answer('1', 'a'), answer('2', 'b'), { id: '3', screen: '_d', status: 'open', target: {} }];
  assert.equal(ideaAnswer(comments, '_d').id, '2');
  assert.equal(ideaAnswer(comments, 'home'), null);
  assert.equal(ideaAnswer([answer('1', 'a'), answer('2', 'b', 'resolved')], '_d'), null, 'an older answer does not come back');
});

test('studio-app-model: all the agent wrote since the person spoke is its answer', () => {
  const by = (who, message, status) => ({ by: who, message, status });
  const c = (...thread) => ({ status: 'acknowledged', thread });
  assert.equal(
    agentSays(c(by('claude', 'old'), by('user', 'hm'), by('claude', 'Two blues.'), by('claude', 'Which one?'))),
    'Two blues.\n\nWhich one?',
  );
  assert.equal(agentSays(c(by('claude', 'On it', 'acknowledged'), by('claude', 'Which one?'))), 'Which one?');
  assert.equal(agentSays(c(by('claude', 'Which one?'), by('user', 'The first'))), '');
});

test('studio-app-model: a state the variant does not design gets no frame (it would repeat the default)', () => {
  const designed = structuredClone(manifest);
  designed.screens[0].variants[0].designedStates = ['error']; // home A designs error, not empty
  designed.screens[1].variants[0].designedStates = []; // detail designs none of its states
  const m = pageModel({ ...ctx(), manifest: designed }, page);
  assert.deepEqual(titles(m), ['Desktop 1440', 'Mobile 390', 'Variants', 'States (error)']);
  assert.deepEqual(keys(m.rows[3]), ['home::a::desktop::error']);
  // Declared sections follow the same rule.
  const sec = pageModel({ ...ctx(), manifest: designed }, { ...page, sections: [{ kind: 'states', screens: ['home', 'detail'] }] });
  assert.deepEqual(keys(sec.rows[0]), ['home::a::desktop::error']);
});

test('studio-app-model: the toolbar choices filter breakpoints and states', () => {
  const m = pageModel(ctx({ activeBps: ['mobile'], activeStates: ['error'] }), page);
  assert.deepEqual(titles(m), ['Mobile 390', 'Variants', 'States (error)']);
  assert.deepEqual(keys(m.rows[2]), ['home::a::mobile::error']);
});

test('studio-app-model: the Flow page is one window per screen, all of one size', () => {
  const flow = { ...page, id: 'flow', title: 'Flow', flow: true };
  const m = pageModel(ctx(), flow);
  assert.equal(m.flow, true);
  assert.match(m.description, /Shown at Desktop 1440\./);
  const frames = m.rows.flatMap((r) => r.frames);
  assert.deepEqual(
    frames.map((f) => [f.key, f.title, f.h, f.auto, f.crop]),
    [
      ['home::a::desktop', 'Home', 900, false, true],
      ['detail::a::desktop', 'Detail', 900, false, true],
    ],
  );
  // A comment or a link opens a screen where it is whole, on the Flow page only when no other page has it.
  assert.equal(pageOfScreen([flow, page], 'home').id, 'screens');
  assert.equal(pageOfScreen([flow], 'home').id, 'flow');
  assert.equal(pageOfScreen([flow, page], 'none'), undefined);
});

test('studio-app-model: declared sections, refs and page notes', () => {
  const m = pageModel(ctx(), {
    ...page,
    notes: [{ title: 'Why', items: ['Because'] }],
    sections: [
      { kind: 'variants', screens: ['home/b'], title: 'Options' },
      { states: ['empty'], screens: ['home'] },
      { breakpoint: 'mobile' },
    ],
  });
  assert.deepEqual(titles(m), ['Options', 'States', 'Mobile 390']);
  assert.deepEqual(keys(m.rows[0]), ['home::b::desktop']);
  assert.deepEqual(keys(m.rows[1]), ['home::a::desktop::empty']);
  assert.equal(m.rows[0].notes[0].title, 'Why', 'page notes go on the first row');
});

test('studio-app-model: the system page is one Design System frame', () => {
  const m = pageModel(ctx(), { id: 'system', title: 'Design System', system: true });
  assert.equal(m.rows[0].frames[0].src, '/__dfw/system.html');
});

test('studio-app-model: frame URLs carry the theme and state', () => {
  assert.equal(frameSrc('screens/home/a.html', null, ''), '/design/screens/home/a.html');
  assert.equal(frameSrc('screens/home/a.html', 'empty', 'dark'), '/design/screens/home/a.html?theme=dark&state=empty');
});

test('studio-app-model: layout edits at the widest breakpoint are the base rule, narrower ones a media rule', () => {
  assert.deepEqual(layoutScope(manifest.breakpoints, { bp: manifest.breakpoints[0] }), { maxWidth: 0, scope: '' });
  assert.deepEqual(layoutScope(manifest.breakpoints, { bp: manifest.breakpoints[1] }), { maxWidth: 390, scope: '≤390px' });
  assert.deepEqual(layoutScope(manifest.breakpoints, null), { maxWidth: 0, scope: '' });
});

test('studio-app-model: comment filters, labels and the pins of a frame', () => {
  const comments = [
    { id: 'fb_001', status: 'open', screen: 'home', variant: 'a', target: { dfwId: 'home.cta' } },
    { id: 'fb_002', status: 'resolved', screen: 'home', variant: 'a' },
    { id: 'fb_003', status: 'fixed', screen: 'home', variant: 'a', state: 'empty' },
    { id: 'fb_004', status: 'open', screen: 'system' },
  ];
  assert.deepEqual(
    comments.filter((c) => inFilter('active', c)).map((c) => c.id),
    ['fb_001', 'fb_004'],
  );
  assert.deepEqual(
    comments.filter((c) => inFilter('closed', c)).map((c) => c.id),
    ['fb_002'],
  );
  assert.equal(statusLabel('fixed'), 'Fixed · please verify');
  const home = { screen: { id: 'home' }, variant: { id: 'a' }, state: null };
  assert.deepEqual(pinsOf(comments, home, ['open', 'fixed']), [
    { id: 'fb_001', n: 1, selector: undefined, dfwId: 'home.cta', text: undefined, exact: undefined, instance: undefined, status: 'open' },
  ]);
  assert.deepEqual(
    pinsOf(comments, { system: true }, ['open']).map((p) => p.id),
    ['fb_004'],
  );
});

test('studio-app-model: layer parents, shot names, escaping', () => {
  const tree = [
    { i: 0, children: [{ i: 1, children: [{ i: 2, children: [] }] }] },
    { i: 3, children: [] },
  ];
  assert.deepEqual(
    [...layerParents(tree)],
    [
      [0, null],
      [1, 0],
      [2, 1],
      [3, null],
    ],
  );
  const f = { screen: { id: 'home' }, variant: { id: 'a' }, bp: { id: 'desktop' }, state: 'empty' };
  assert.equal(shotName(f, 'dark'), 'home__a__desktop__dark__empty');
  assert.equal(shotName({ system: true }, ''), 'design-system');
  assert.equal(shotName({ file: 'screens/x.html' }, ''), 'screens__x');
  assert.equal(esc(`<img src=x onerror="a('b')">&`), '&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt;&amp;');
});

test('studio-app-model: statusLabel reads own keys only, so an unknown status comes back as its own text', () => {
  assert.equal(statusLabel('open'), 'Open · waiting for the AI');
  // Inherited keys of a plain object are not labels: 'constructor' gave the Object function before.
  for (const k of ['constructor', 'toString', '__proto__', 'hasOwnProperty']) assert.equal(statusLabel(k), k);
  assert.equal(statusLabel(undefined), '');
  assert.equal(typeof statusLabel('valueOf'), 'string');
  // The label is text; markup from a status is escaped where it reaches innerHTML.
  assert.equal(esc(statusLabel('<img src=x onerror=alert(1)>')), '&lt;img src=x onerror=alert(1)&gt;');
});

test('studio-app-model: a sent comment says whether the agent received it; a draft and other statuses keep their words', () => {
  assert.equal(commentLabel({ status: 'open', draft: true, delivered: false }), 'Draft · not sent yet');
  assert.equal(commentLabel({ status: 'open', delivered: false }), 'Sent · waiting for the AI');
  assert.equal(commentLabel({ status: 'reopened', delivered: true }), 'Received by the AI');
  assert.equal(commentLabel({ status: 'acknowledged', delivered: true }), 'AI is working');
  assert.equal(commentLabel({ status: 'open' }), 'Open · waiting for the AI', 'an older server sends no delivery');
  assert.equal(commentLabel({ status: 'open', delivered: 'yes' }), 'Open · waiting for the AI', 'only a boolean counts');
});

test('studio-app-model: an answered comment is the person’s turn, by the same cases as the Rust rule', () => {
  const cases = JSON.parse(readFileSync(new URL('../fixtures/answered-comments.json', import.meta.url), 'utf8'));
  for (const { why, answered, comment } of cases) {
    assert.equal(isAnswered(comment), answered, why);
    assert.equal(inFilter('fixed', comment), answered || comment.status === 'fixed', why);
    assert.equal(inFilter('active', comment), !answered && ['open', 'acknowledged', 'reopened'].includes(comment.status), why);
    assert.equal(commentLabel(comment) === 'Answered · your turn', answered, why);
  }
  const replied = { status: 'acknowledged', thread: [{ by: 'user', message: 'The dark one.' }] };
  assert.equal(commentLabel({ ...replied, delivered: false }), 'Sent · waiting for the AI');
  assert.equal(commentLabel({ ...replied, delivered: true }), 'AI is working');
});

test('studio-app-model: the user can reply on sent comments still with the agent', () => {
  assert.equal(canReply({ status: 'open' }), true);
  assert.equal(canReply({ status: 'acknowledged' }), true);
  assert.equal(canReply({ status: 'reopened' }), true);
  assert.equal(canReply({ status: 'open', draft: true }), false, 'a draft is the user’s own');
  for (const status of ['fixed', 'resolved', 'dismissed']) assert.equal(canReply({ status }), false, status);
});

test('studio-app-model: own returns a table value only for an own string key', () => {
  const table = { active: 1, off: 0 };
  assert.equal(own(table, 'active'), 1);
  assert.equal(own(table, 'off'), 0);
  assert.equal(own(table, 'constructor'), undefined);
  assert.equal(own(table, '__proto__'), undefined);
  assert.equal(own(table, null), undefined);
  assert.equal(own(table, ['active']), undefined, 'not coerced to a string');
});

test('studio-app-model: esc escapes markup and quotes in any value, numbers and null included', () => {
  assert.equal(esc(`<a href="x" title='y'>&</a>`), '&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;');
  assert.equal(esc(1440), '1440');
  assert.equal(esc('1440"><img src=x onerror=alert(1)>'), '1440&quot;&gt;&lt;img src=x onerror=alert(1)&gt;');
  assert.equal(esc(null), '');
  assert.equal(esc(undefined), '');
});

test("the page names files below the project's design folder, and asks for them at the route", () => {
  assert.equal(designFolder(manifest), 'design');
  const moved = { ...manifest, designFolder: 'ui/design' };
  assert.equal(designFolder(moved), 'ui/design');
  const page = pageModel(ctx({ manifest: moved }), { id: 'system', title: 'System', system: true });
  assert.match(page.description, /from ui\/design\/tokens and ui\/design\/system\/components/);
  assert.equal(frameSrc('screens/home/a.html', null, ''), '/design/screens/home/a.html');
});

test('studio-app-model: an element without an id is part of the nearest step that has one or is a component', () => {
  const path = [{ label: 'app-shell', comp: true }, { label: 'task-item', comp: true }, { label: 'div' }, { label: 'due date' }];
  assert.equal(partOf({ own: {}, path })?.label, 'task-item');
  assert.equal(partOf({ own: { id: 'home.due' }, path }), null, 'it stands for itself');
  assert.equal(partOf({ own: {}, path: [{ label: 'body' }] }), null);
});

test('studio-app-model: a comment is listed by the name it was written on, an older one by its id or selector', () => {
  assert.equal(targetName({ target: { label: 'due date, in task-item', dfwId: 'home.list' } }), 'due date, in task-item');
  assert.equal(targetName({ target: { dfwId: 'home.list', selector: 'ul' } }), 'home.list');
  assert.equal(targetName({ target: { selector: 'ul' } }), 'ul');
});

test('studio-app-model: a link to an idea set aside leads to the chosen one, but not from inside such an idea', () => {
  const v = (id, status) => ({ id, file: `${id}.html`, idea: status ? { status } : {} });
  const [aside, chosen, open] = [v('one', 'set-aside'), v('two', 'chosen'), v('three')];
  const room = { id: 'room', variants: [aside, chosen, open] };
  const plain = { id: 'a', file: 'a.html' };
  assert.equal(linkedVariant(ctx(), room, aside, plain), chosen);
  assert.equal(linkedVariant(ctx(), room, aside, null), chosen);
  assert.equal(linkedVariant(ctx(), room, open, plain), open);
  assert.equal(linkedVariant(ctx(), room, aside, v('x', 'set-aside')), aside);
  assert.equal(linkedVariant(ctx({ ideas: { room: 'one' } }), room, aside, plain), aside, 'the user looks at that one');
  assert.equal(linkedVariant(ctx(), { id: 'room', variants: [aside] }, aside, plain), aside, 'nothing else is left');
});
