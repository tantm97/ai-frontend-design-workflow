// `dfw status --json` as other tools read it: the contract of core/schemas/status.schema.json, the same facts as the text, and what a state or a
// project that cannot be read leaves of it.
// Run: node --test tests/golden/status.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { run, assertSame, skipReason, suite, dfw, lockDesign, MINIMAL_STATE, NOW, REPO, STATE_0_6 } from './harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const test = suite('status');
const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/status.schema.json'), 'utf8'));

function same(args, opts) {
  const r = run(args, opts);
  assertSame(r, { stderr: true });
  return r.native;
}

/** The object `dfw status --json` prints; it fits the schema. */
function status(opts, ...flags) {
  const r = same(['status', '--json', ...flags], opts);
  assert.equal(r.code, 0, r.stderr);
  const json = JSON.parse(r.stdout);
  assert.deepEqual(schemaProblems(schema, json), []);
  return { json, stderr: r.stderr };
}

/** The same facts from the text output. */
function printed(opts) {
  const { stdout } = same(['status'], opts);
  const gates = /^gates: (.+)$/m.exec(stdout)?.[1].split(' ');
  return {
    gates: gates && Object.fromEntries(gates.map((g) => g.split('='))),
    phase: / phase=(\S+)$/m.exec(stdout)?.[1],
    mode: / mode=(\S+) /.exec(stdout)?.[1],
    next: /^next: (.+)$/m.exec(stdout)?.[1] ?? null,
  };
}

const PHASES = ['discovery', 'direction', 'system', 'concepts', 'verify', 'audit', 'done'];
const MODES = ['design', 'existing-project', 'ui-refinement', 'quick-change', 'review-only'];
const GATE = { approvedAt: NOW, note: 'ok' };
const entry = (version) => ({ version, hash: 'a'.repeat(64), at: NOW });
const APPROVED = { version: 1, status: 'approved', locked: true, approved: [entry('v1')] };
const st = (over) => ({ ...MINIMAL_STATE, ...over });
const OPEN = { G1: 'open', DS: 'open', G2: 'open', G4: 'open' };

describe('status --json', { skip: skipReason() }, () => {
  test('every phase and mode, a draft and an approved design: what the text says', () => {
    const states = [
      ...PHASES.flatMap((phase) => [st({ phase }), st({ phase, design: APPROVED, gates: { G1: GATE, DS: GATE, G2: GATE, G4: null } })]),
      ...MODES.map((mode) => st({ mode, phase: 'concepts', waived: { G1: `waived by mode ${mode}`, DS: `waived by mode ${mode}` } })),
      st({ phase: 'done', design: APPROVED, gates: { G1: GATE, DS: GATE, G2: GATE, G4: GATE }, active: false }),
    ];
    for (const state of states) {
      const { json } = status({ state });
      const text = printed({ state });
      assert.deepEqual({ gates: json.gates, phase: json.phase, mode: json.mode, next: json.next }, text);
      assert.equal(json.active, state.active);
      assert.deepEqual(json.design, {
        version: 1,
        status: state.design.status,
        locked: state.design.locked,
        approved: state.design === APPROVED ? 'v1' : null,
        open: [],
      });
    }
  });

  test('in a code repository: .dfw/link.json leads to the design project, and a hook does not read it', () => {
    const state = st({ phase: 'concepts' });
    const linked = (text) => ({
      state: null,
      setup: (root) => {
        const design = path.join(path.dirname(root), 'shop-design', '.dfw');
        fs.mkdirSync(design, { recursive: true });
        fs.writeFileSync(path.join(design, 'state.json'), JSON.stringify(state));
        fs.mkdirSync(path.join(root, '.dfw'), { recursive: true });
        fs.writeFileSync(path.join(root, '.dfw', 'link.json'), text);
      },
    });
    const opts = linked('{ "schema": 1, "design": "../shop-design" }');
    const { json, stderr } = status(opts);
    assert.equal(json.phase, 'concepts');
    assert.equal(stderr, 'design project: <tmp>/shop-design (from .dfw/link.json)\n');
    assert.equal(printed(opts).phase, 'concepts');
    for (const args of [['handoff', '--screens', 'home'], ['init'], ['pause'], ['check']]) same(args, opts);
    for (const text of ['{ nope', '{ "schema": 2, "design": "../shop-design" }', '{ "schema": 1, "design": "/srv/shop" }']) {
      const broken = linked(text);
      assert.equal(same(['status'], broken).code, 1);
      const stdin = (file) => JSON.stringify({ tool_name: 'Write', tool_input: { file_path: file } });
      const write = { ...broken, stdin: stdin('design/screens/home/index.html') };
      assert.deepEqual(same(['hook', 'pre-tool-use'], write), same(['hook', 'pre-tool-use'], { state: null, stdin: write.stdin }));
    }
  });

  test('no workflow', () => {
    const { json } = status({ state: null });
    assert.deepEqual([json.phase, json.mode, json.active, json.design, json.next], [null, null, null, null, null]);
    assert.deepEqual(json.gates, OPEN);
  });

  test('the next version is a draft, open for one screen', () => {
    const open = { screens: ['checkout'], shared: false, files: [], folders: [], manifest: 'x' };
    const design = { version: 4, status: 'draft', locked: true, approved: [entry('v1'), entry('v3')], open };
    const { json } = status({ state: st({ phase: 'concepts', design, gates: { ...MINIMAL_STATE.gates, G2: GATE } }) });
    assert.deepEqual(json.design, { version: 4, status: 'draft', locked: true, approved: 'v3', open: ['checkout'] });
    assert.equal(json.gates.G2, 'open');
  });

  test('a state of 0.6 has the names of today', () => {
    const { json } = status({ state: { ...STATE_0_6, mode: 'design-only', phase: 'implement' } });
    assert.ok(MODES.includes(json.mode) && PHASES.includes(json.phase), `${json.mode} ${json.phase}`);
  });

  test('the screens: only when asked for, and only then can the tracking file be in the way', () => {
    const state = st({ phase: 'verify', design: APPROVED });
    const tracked = (root) => {
      lockDesign(root, 'v1');
      dfw(root, 'screen', 'link', 'items', '--ticket', 'SHOP-41');
      dfw(root, 'screen', 'mark', 'items', '--status', 'in-progress');
    };
    const { json } = status({ state, setup: tracked }, '--screens');
    assert.deepEqual([json.screens.length, json.screens[0].links.tickets, json.screensNotInDesign], [1, ['SHOP-41'], []]);
    const broken = (root) => fs.writeFileSync(path.join(root, 'design/tracking.json'), '<<<<<<< HEAD\n{');
    assert.ok(!('screens' in status({ state, setup: broken }).json));
    const r = same(['status', '--json', '--screens'], { state, setup: broken });
    assert.deepEqual([r.code, r.stdout], [1, '']);
    assert.match(r.stderr, /design\/tracking\.json/);
  });

  test('the screens of one app, and those of none', () => {
    const labelled = (root) => {
      const file = path.join(root, 'design/design.json');
      const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
      const screen = (id) => ({ ...doc.screens[0], id });
      doc.screens = ['login', 'users', 'home', 'about'].map(screen);
      doc.pages = [
        { id: 'admin-users', app: 'admin', screens: ['users', 'login'] },
        { id: 'phone', app: 'mobile', screens: ['login', 'home'] },
        { id: 'info', screens: ['about'] },
      ];
      fs.writeFileSync(file, JSON.stringify(doc, null, 2));
    };
    const wrong = (root) => {
      labelled(root);
      const file = path.join(root, 'design/design.json');
      fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace('"admin"', '7'));
    };
    const { json } = status({ setup: labelled }, '--app', 'admin');
    const ids = json.screens.map((s) => s.id);
    assert.deepEqual([json.app, ids, json.screensWithoutApp], ['admin', ['login', 'users'], ['about']]);
    const plain = status({ setup: labelled }, '--screens').json;
    assert.ok(plain.screens.length === 4 && !('app' in plain) && !('screensWithoutApp' in plain));
    const text = same(['status', '--app', 'mobile', '--screens'], { setup: labelled });
    assert.match(text.stdout, /^screens of "mobile": 2 [\s\S]*^on no page that names an app: about$/m);
    for (const [args, setup, message] of [
      [['--app', 'Admin'], labelled, /Apps: "admin", "mobile"\./],
      [['--app', 'admin'], () => {}, /No page names an app/],
      [['--app', 'mobile'], wrong, /"pages\.0\.app" must be the name of an app/],
      [['--app'], labelled, /--app needs a value/],
      [['--app', ' '], labelled, /--app needs a value/],
      [['--app', 'admin', '--ap', 'x'], labelled, /Unknown option --ap/],
    ]) {
      const r = same(['status', ...args], { setup });
      assert.deepEqual([r.code, r.stdout], [1, ''], args.join(' '));
      assert.match(r.stderr, message);
    }
  });

  test('a project that starts from a document of requirements', () => {
    const files = (root) => {
      fs.mkdirSync(path.join(root, 'docs'));
      fs.writeFileSync(path.join(root, 'docs/prd.md'), '# Shop\n');
      fs.writeFileSync(path.join(root, 'empty.md'), '');
      fs.mkdirSync(path.join(root, '../beside'));
      fs.writeFileSync(path.join(root, '../beside/prd.md'), '# Shop\n');
    };
    const from = (...args) => same(['init', '--from', ...args], { state: null, setup: files });
    const file = (r) => JSON.parse(r.files['.dfw/config.json']).requirements;
    assert.deepEqual(file(from('docs/prd.md', '--product', 'Shop')), { file: 'docs/prd.md' });
    assert.deepEqual(file(from('../beside/prd.md', '--mode', 'existing-project')), { file: '../beside/prd.md' });
    for (const [args, message] of [
      [['docs/none.md'], /^No file /],
      [['docs'], /is not a file/],
      [['empty.md'], /is empty/],
      [[], /--from needs a value/],
      [['docs/prd.md', '--from', 'empty.md'], /--from is given twice/],
      [['docs/prd.md', '--mod', 'design'], /^Unknown option --mod/],
      [['docs/prd.md', 'more.md'], /^Unexpected word "more\.md"/],
    ]) {
      const r = from(...args);
      assert.deepEqual([r.code, r.files], [1, {}], args.join(' '));
      assert.match(r.stderr, message);
    }
    const named = (value, name = 'config.json') => ({
      setup: (root) => {
        files(root);
        fs.writeFileSync(path.join(root, '.dfw', name), JSON.stringify({ schema: 1, requirements: { file: value } }));
      },
    });
    for (const [value, found, line] of [
      ['docs/prd.md', true, 'docs/prd.md'],
      ['../beside/prd.md', true, '../beside/prd.md (outside the project)'],
      ['docs/moved.md', false, 'docs/moved.md (not found)'],
    ]) {
      const { json } = status(named(value));
      assert.deepEqual(json.requirements, { file: value, found });
      assert.ok(json.next.includes(`"${value}"`));
      const { stdout } = same(['status'], named(value));
      assert.ok(stdout.split('\n').includes(`requirements: ${line}`), stdout);
    }
    const odd = 'a.md, then run "x".md';
    assert.ok(status(named(odd)).json.next.includes(JSON.stringify(odd)));
    for (const args of [['/etc/passwd'], ['docs/prd.md', '--local']]) {
      const r = same(['config', 'set', 'requirements.file', ...args], { setup: files });
      assert.deepEqual([r.code, r.files], [1, {}], args.join(' '));
    }
    for (const opts of [named('/srv/prd.md'), named(7), named('docs/prd.md', 'config.local.json')]) {
      const { json, stderr } = status(opts);
      assert.ok(!('requirements' in json));
      assert.match(stderr, /^dfw: ignored requirements\.file in /);
    }
  });

  test('what cannot be read is null, with the reason on stderr', () => {
    const noFile = (rel) => (root) => {
      fs.rmSync(path.join(root, rel), { recursive: true, force: true });
      fs.mkdirSync(path.join(root, rel), { recursive: true });
    };
    const system = st({ phase: 'system' });
    const masters = status({ state: system, setup: noFile('design/system/components/broken.html') });
    const handoff = status({ state: st({ phase: 'concepts', design: APPROVED }), setup: noFile('design/handoff/v1.md') });
    for (const { json, stderr } of [masters, handoff]) {
      assert.equal(json.next, null);
      assert.match(stderr, /^dfw status: no "next": .+\n$/);
    }
  });

  test('a state edited by hand: no wrong value under a key of the contract', () => {
    const { gates: _gates, ...rest } = MINIMAL_STATE;
    const { json } = status({ state: { ...rest, phase: ['concepts'], mode: 'mine', active: 'no', waived: 'DS' } });
    assert.deepEqual([json.phase, json.mode, json.active, json.next, json.gates], [null, null, true, null, OPEN]);
    const designs = [
      [3, null],
      [
        { version: 2.5, status: 'open', locked: '0', approved: [{ version: '../../x' }], open: { screens: 'all' } },
        { version: null, status: null, locked: true, approved: null, open: [] },
      ],
      [
        { version: '4', status: 'draft', locked: true, approved: 'v1', open: { screens: ['a', 7] } },
        { version: null, status: 'draft', locked: true, approved: null, open: [] },
      ],
    ];
    for (const [design, want] of designs) assert.deepEqual(status({ state: st({ design }) }).json.design, want);
    const product = 'x",\n"phase": "done';
    assert.equal(status({ state: st({ product }) }).json.phase, 'discovery');
  });
});
