// dfw reopen for some screens: what is open, who refuses the rest, and what G2 then compares.
// Run: node --test tests/golden/reopen.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { run, assertSame, skipReason, suite, commitAll, dfw, lockDesign, MINIMAL_STATE } from './harness.mjs';

const test = suite('reopen');

function same(args, opts) {
  const r = run(args, { state, ...opts });
  assertSame(r, { stderr: true });
  return r.native;
}

const state = { ...MINIMAL_STATE, phase: 'done' };
const ITEMS = 'design/screens/items/a.html';
const CART = 'design/screens/cart/a.html';
const MANIFEST = 'design/design.json';
const LOG = 'design/CHANGELOG.md';
const OPEN = ['reopen', '--screens', 'cart', '--reason', 'new step'];
const WIDER = ['reopen', '--shared', '--reason', 'accent'];
const APPROVE = ['approve', 'G2', '--note', 'ok', '--accept-findings', '--accept-unverified'];

const file = (root, rel) => path.join(root, rel);
const json = (root, rel) => JSON.parse(fs.readFileSync(file(root, rel), 'utf8'));
const append = (rel) => (root) => fs.appendFileSync(file(root, rel), '<!-- edited -->\n');
const manifest = (change) => (root) => {
  const doc = json(root, MANIFEST);
  change(doc);
  fs.writeFileSync(file(root, MANIFEST), JSON.stringify(doc, null, 2));
};
const retitle = (i) => manifest((doc) => (doc.screens[i].title += '!'));
/** Two screens, approved as v1 and committed; then `steps`: a function, or a dfw command. */
const approved =
  (...steps) =>
  (root) => {
    fs.mkdirSync(path.dirname(file(root, CART)), { recursive: true });
    fs.writeFileSync(file(root, CART), fs.readFileSync(file(root, ITEMS), 'utf8').replaceAll('items', 'cart').replaceAll('Items', 'Cart'));
    manifest((doc) => {
      doc.pages[0].screens.push('cart');
      doc.screens.push({ id: 'cart', title: 'Cart', variants: [{ id: 'a', file: 'screens/cart/a.html' }] });
    })(root);
    lockDesign(root, 'v1');
    commitAll(root);
    for (const step of steps)
      if (Array.isArray(step)) dfw(root, ...step);
      else step(root);
  };
const stateOf = (r) => JSON.parse(r.files['.dfw/state.json']);

describe('reopen', { skip: skipReason() }, () => {
  test('one screen: a new draft, the phase stays, the rest is locked', () => {
    const r = same(OPEN, { setup: approved() });
    assert.equal(r.code, 0, r.stderr);
    const { design, phase, gates } = stateOf(r);
    assert.deepEqual([design.version, design.status, design.locked, phase, gates.G2, gates.G4], [2, 'draft', true, 'done', null, null]);
    assert.deepEqual(design.open.files, [CART, MANIFEST]);
    assert.deepEqual(design.open.folders, ['design/screens/cart']);
    assert.match(r.stdout, /open only for cart/);
  });

  test('with the shared files: the other screens that use a component are named', () => {
    const r = same([...OPEN, '--shared'], { setup: approved() });
    assert.match(r.stdout, /button\.html: items/);
    assert.deepEqual(stateOf(r).design.open.folders, ['design/screens/cart', 'design/tokens', 'design/styles', 'design/system']);
  });

  test('the write gate: by file, from the state alone', () => {
    const hook = (rel, tool = 'Write') => ({
      setup: approved(OPEN),
      stdin: JSON.stringify({ tool_name: tool, tool_input: tool === 'Bash' ? { command: rel } : { file_path: rel } }),
    });
    const ask = (...args) => same(['hook', 'pre-tool-use'], hook(...args)).stdout;
    for (const rel of [CART, 'design/screens/cart/b.html', MANIFEST, 'src/app.ts']) assert.equal(ask(rel), '', rel);
    for (const rel of [
      ITEMS,
      'design/tokens/tokens.json',
      'design/system/components/button.html',
      'DESIGN.md',
      'design/screens/new/a.html',
      'design/assets/logo.svg',
    ])
      assert.match(ask(rel), /is locked: design v2 is open only for cart\..*dfw reopen --screens.*dfw reopen --shared/, rel);
    assert.equal(ask(`echo x > ${CART}`, 'Bash'), '');
    assert.match(ask(`echo x > ${ITEMS}`, 'Bash'), /open only for cart/);
    assert.match(ask('rm -rf design/screens', 'Bash'), /"deny"/);
    const broken = (root) => {
      const doc = json(root, '.dfw/state.json');
      doc.design.open.files = 'all';
      fs.writeFileSync(file(root, '.dfw/state.json'), JSON.stringify(doc));
    };
    const r = same(['hook', 'pre-tool-use'], { ...hook(CART), setup: approved(OPEN, broken) });
    assert.match(r.stdout, /approved and locked/);
  });

  test("dfw's own commands: shared files only with --shared, a new screen never", () => {
    const scale = ['type', 'scale', '--write'];
    const add = ['screen', 'add', 'help', '--page', 'stock'];
    for (const args of [scale, add]) assert.equal(same(args, { setup: approved(OPEN) }).code, 1);
    assert.equal(same(scale, { setup: approved(OPEN, WIDER) }).code, 0);
    assert.equal(same(add, { setup: approved(OPEN, WIDER) }).code, 1);
  });

  test('opened further: more screens, the shared files, all; the version stays', () => {
    const all = same(['reopen', '--reason', 'all of it'], { setup: approved(OPEN) });
    assert.deepEqual(
      [stateOf(all).design.version, stateOf(all).design.locked, stateOf(all).design.open, stateOf(all).phase],
      [2, false, undefined, 'concepts'],
    );
    const two = stateOf(same(['reopen', '--screens', 'items', '--reason', 'too'], { setup: approved(OPEN) })).design;
    assert.deepEqual([two.version, two.open.screens, two.open.files.includes(CART)], [2, ['cart', 'items'], true]);
    assert.equal(stateOf(same(WIDER, { setup: approved(OPEN) })).design.open.shared, true);
    const hidden = same(['reopen', '--screens', 'items', '--reason', 'too'], { setup: approved(OPEN, retitle(0)) });
    assert.match(hidden.stderr, /changed outside the entries of cart/);
  });

  test('the same again opens nothing and records nothing', () => {
    assert.deepEqual(same(OPEN, { setup: approved(OPEN) }).files, {});
  });

  test('G2 again after a stop at each write: approved, with one entry in the log', () => {
    const steps = [OPEN, append(CART)];
    const done = same(APPROVE, { setup: approved(...steps) });
    const writes = ['design/approval.lock.json', '.dfw/state.json', LOG];
    for (const f of writes) assert.ok(f in done.files, f);
    for (let n = 1; n <= writes.length; n++) {
      const stop = (root) => {
        for (const f of writes.slice(0, n)) fs.writeFileSync(file(root, f), done.files[f]);
      };
      const r = same(APPROVE, { setup: approved(...steps, stop) });
      // Once the state says approved there is nothing left to approve; the log is completed.
      assert.equal(r.code, n === 1 ? 0 : 1, r.stderr);
      if (n > 1) assert.match(r.stderr, /v2 is already approved/);
      const after = (f) => r.files[f] ?? done.files[f];
      if (n < writes.length) assert.equal(r.files[LOG], done.files[LOG], `stopped after ${writes[n - 1]}`);
      const { design } = JSON.parse(after('.dfw/state.json'));
      assert.deepEqual([design.status, design.version, design.approved.length, 'open' in design], ['approved', 2, 2, false]);
    }
    // Edited after the stop: that lock says nothing of this design.
    const lock = (root) => fs.writeFileSync(file(root, writes[0]), done.files[writes[0]]);
    const r = same(APPROVE, { setup: approved(...steps, lock, append(ITEMS)) });
    assert.match(r.stderr, /lock of the last approval/);
  });

  test('refused, and nothing written', () => {
    for (const [args, setup, message] of [
      [['reopen', '--screens', 'crat', '--reason', 'x'], approved(), /No screen "crat".*items, cart/],
      [['reopen', '--screens', '--reason', 'x'], approved(), /Usage: dfw reopen/],
      [['reopen', '--screens', 'cart'], approved(), /--reason/],
      [['reopen', '--screens', 'cart', '--reson', 'x'], approved(), /Unknown option --reson/],
      [['reopen', '--screens', 'cart', '--shared', 'yes', '--reason', 'x'], approved(), /--shared takes no value/],
      [WIDER, approved(), /Usage: dfw reopen/],
      [OPEN, approved(append(ITEMS)), /not as they were approved[^]*items/],
      [OPEN, approved(retitle(1)), /not as they were approved[^]*design\.json/],
      [[...APPROVE, '--prune'], approved(OPEN), /--prune/],
      [[...WIDER, '--accept-lost'], approved(OPEN), /a draft already/],
      [['screen', 'mark', 'cart', '--status', 'verified'], approved(OPEN, append(CART)), /Approve the change first/],
    ]) {
      const r = same(args, { setup });
      assert.equal(r.code, 1, args.join(' '));
      assert.match(r.stderr, message);
      assert.ok(!('.dfw/state.json' in r.files));
    }
  });

  test('G2: only the opened screen changed', () => {
    let before;
    const setup = approved(OPEN, append(CART), retitle(1), (root) => (before = json(root, 'design/approval.lock.json')));
    const r = same(APPROVE, { setup });
    assert.equal(r.code, 0, r.stderr);
    const lock = JSON.parse(r.files['design/approval.lock.json']);
    const hashes = (l) => Object.fromEntries(l.files.map((f) => [f.path, f.sha256]));
    const [was, is] = [hashes(before), hashes(lock)];
    assert.deepEqual(
      Object.keys(is).filter((f) => is[f] !== was[f]),
      ['design.json', 'screens/cart/a.html'],
    );
    assert.deepEqual(lock.changes, { since: 'v1', added: [], changed: ['design.json', 'screens/cart/a.html'], removed: [] });
    assert.ok(!r.files[LOG].includes('screens/items'));
    const { design } = stateOf(r);
    assert.deepEqual([design.status, design.locked, 'open' in design], ['approved', true, false]);
  });

  test('G2: something else changed too', () => {
    for (const [step, named] of [
      [append(ITEMS), /design\/screens\/items\/a\.html/],
      [retitle(0), /design\.json \(outside the entries of cart\)/],
      [(root) => fs.rmSync(file(root, 'design/system/components/button.html')), /button\.html/],
      [append('design/screens/extra.html'), /extra\.html/],
    ]) {
      const r = same(APPROVE, { setup: approved(OPEN, step) });
      assert.equal(r.code, 1);
      assert.match(r.stderr, /^G2 blocked: the design is open only for cart/);
      assert.match(r.stderr, named);
      // What the refusal offers is what the reopening then allows.
      assert.equal(/--screens <id>/.test(r.stderr), !/outside the entries/.test(r.stderr), r.stderr);
      assert.deepEqual(r.files, {});
    }
  });

  test('a dfw 0.7.0 that approves or reopens leaves the entry behind: it opens nothing', () => {
    const then = (change) => (root) => {
      const doc = json(root, '.dfw/state.json');
      change(doc.design);
      fs.writeFileSync(file(root, '.dfw/state.json'), JSON.stringify(doc, null, 2));
    };
    const old = approved(
      OPEN,
      then((design) => {
        design.status = 'approved';
      }),
    );
    const write = JSON.stringify({ tool_name: 'Write', tool_input: { file_path: CART } });
    assert.match(same(['hook', 'pre-tool-use'], { setup: old, stdin: write }).stdout, /"deny"/);
    assert.match(same(['status'], { setup: old }).stdout, /v2 approved \(locked\)/);
    const reopened = approved(
      OPEN,
      then((design) => {
        design.locked = false;
      }),
    );
    const r = same(['phase', 'concepts', '--force', '--reason', 'x'], { setup: reopened });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /v2 draft\n/);
  });

  const FOLLOW = ['reopen', '--screens', 'cart', '--catch-up', '--reason', 'larger button'];

  test('after the app: opened as without the flag, recorded, and nothing is approved', () => {
    const [plain, r] = [OPEN, FOLLOW].map((args) => same(args, { setup: approved() }));
    assert.deepEqual([r.code, r.stdout], [0, plain.stdout]);
    assert.deepEqual(stateOf(r).design, stateOf(plain).design);
    assert.deepEqual([stateOf(r).history.at(-1).catchUp, 'catchUp' in stateOf(plain).history.at(-1)], [['cart'], false]);
    assert.ok(Object.keys(r.files).every((f) => !f.startsWith('design/screens/')));
    assert.match(r.files[LOG], /The app was changed first; the design is to follow it for: cart\./);
    const setup = approved(FOLLOW, append(CART));
    for (const args of [
      ['phase', 'done'],
      ['phase', 'verify'],
      ['handoff', '--screens', 'cart'],
      ['screen', 'mark', 'cart', '--status', 'implemented'],
      ['screen', 'mark', 'cart', '--status', 'verified'],
      ['verify', '--screens', 'cart', '--url', 'http://127.0.0.1:9'],
    ])
      assert.equal(same(args, { setup }).code, 1, args.join(' '));
    assert.match(same(APPROVE, { setup: approved(FOLLOW, append(CART), append(ITEMS)) }).stderr, /items\/a\.html/);
    const strict = APPROVE.filter((a) => a !== '--accept-findings');
    const faulty = (root) => fs.appendFileSync(file(root, CART), '<p style="color:#ff0000">x</p>\n');
    assert.match(same(strict, { setup: approved(FOLLOW, faulty) }).stderr, /^G2 blocked: \d+ MUST finding/);
  });

  test('after the app: refused, and nothing written', () => {
    for (const [args, setup, message] of [
      [['reopen', '--catch-up', '--reason', 'x'], approved(), /--catch-up needs the screens/],
      [['reopen', '--shared', '--catch-up', '--reason', 'x'], approved(OPEN), /--catch-up needs the screens/],
      [['reopen', '--screens', 'cart', '--catch-up', 'yes', '--reason', 'x'], approved(), /--catch-up takes no value/],
      [['reopen', '--screens', 'crat', '--catch-up', '--reason', 'x'], approved(), /No screen "crat"/],
    ]) {
      const r = same(args, { setup });
      assert.equal(r.code, 1, args.join(' '));
      assert.match(r.stderr, message);
      assert.deepEqual(r.files, {});
    }
  });

  test('after the app: over MCP the user runs it', () => {
    const args = ['reopen', '--screens', 'items', '--catch-up', '--reason', 'x'];
    const r = same(args, { setup: approved(), env: { DFW_HOST: 'mcp' } });
    assert.equal(r.code, 1);
    assert.match(r.stderr, /Over MCP nobody is asked.*: dfw reopen --screens items --catch-up --reason x --root /);
    assert.deepEqual(r.files, {});
  });

  test('after the app: the question at G2, with a prompt and without', () => {
    const ask = (mode, ...steps) => {
      const input = { tool_name: 'Bash', permission_mode: mode, tool_input: { command: 'dfw approve G2 --note ok' } };
      return JSON.parse(same(['hook', 'pre-tool-use'], { setup: approved(...steps), stdin: JSON.stringify(input) }).stdout)
        .hookSpecificOutput;
    };
    const all = ['reopen', '--reason', 'a new screen too'];
    for (const steps of [[FOLLOW], [OPEN, FOLLOW], [FOLLOW, all]])
      for (const [mode, decision] of [
        ['default', 'ask'],
        ['bypassPermissions', 'deny'],
      ]) {
        const said = ask(mode, ...steps);
        assert.equal(said.permissionDecision, decision);
        assert.match(
          said.permissionDecisionReason,
          /Opened to follow the app: cart\. The pages as they are drawn now become the approved design, not the app itself/,
        );
      }
    assert.doesNotMatch(ask('default', OPEN).permissionDecisionReason, /follow the app/);
  });

  test('after the app: the status, also when all of it was opened later', () => {
    const items = ['reopen', '--screens', 'items', '--reason', 'too'];
    const status = (...steps) => JSON.parse(same(['status', '--json'], { setup: approved(...steps) }).stdout);
    const both = status(FOLLOW, items);
    assert.deepEqual([both.design.open, both.design.catchUp], [['cart', 'items'], ['cart']]);
    assert.match(both.next, /change the design of items, draw cart again after the app/);
    const all = status(FOLLOW, ['reopen', '--reason', 'all']);
    assert.deepEqual([all.design.open, all.design.catchUp], [[], ['cart']]);
    assert.ok(!('catchUp' in status(OPEN).design) && !('catchUp' in status(FOLLOW, append(CART), APPROVE).design));
  });

  test('after the app: the log names the screen when something of it changed', () => {
    const LINE = /^Caught up with the implementation: cart\.$/m;
    const items = ['reopen', '--screens', 'items', '--reason', 'too'];
    const master = append('design/system/components/button.html');
    for (const [steps, named] of [
      [[FOLLOW, append(CART)], true],
      [[FOLLOW, items, append(ITEMS)], false],
      [[FOLLOW, items, append(CART), append(ITEMS)], true],
      [[[...FOLLOW, '--shared'], master], true],
      [[[...FOLLOW, '--shared'], append('DESIGN.md')], false],
      [[OPEN, append(CART)], false],
    ]) {
      const r = same(APPROVE, { setup: approved(...steps) });
      assert.equal(r.code, 0, r.stderr);
      const { changes } = JSON.parse(r.files['design/approval.lock.json']);
      assert.deepEqual([changes.caughtUp, LINE.test(r.stdout), LINE.test(r.files[LOG])], [named ? ['cart'] : undefined, named, named]);
    }
  });

  test('in the modes for small work a round on open screens is the same', () => {
    for (const mode of ['quick-change', 'ui-refinement']) {
      const small = { ...state, mode, waived: { G1: mode, DS: mode } };
      const r = same(APPROVE, { state: small, setup: approved(OPEN, append(CART)) });
      assert.equal(r.code, 0, r.stderr);
      const { design, waived, phase } = stateOf(r);
      assert.deepEqual([design.status, design.locked, waived, phase], ['approved', true, small.waived, 'done']);
      const lock = JSON.parse(r.files['design/approval.lock.json']);
      assert.deepEqual(lock.changes.changed, ['screens/cart/a.html']);
    }
  });

  test('for other tools: the open screens in the status, and a handoff only of what is as approved', () => {
    const setup = approved(OPEN, append(CART));
    const { design, next } = JSON.parse(same(['status', '--json'], { setup }).stdout);
    assert.deepEqual([design.version, design.status, design.locked, design.approved, design.open], [2, 'draft', true, 'v1', ['cart']]);
    assert.match(next, /change the design of cart/);
    assert.equal(same(['handoff', '--screens', 'items'], { setup }).code, 0);
    const r = same(['handoff', '--screens', 'cart'], { setup });
    assert.equal(r.code, 1);
    assert.match(r.stderr, /cart: design\/screens\/cart\/a\.html\nApprove the change first/);
  });

  test('the marks of the screens: only the one that changed is stale', () => {
    const mark = ['screen', 'mark', 'items,cart', '--status', 'verified'];
    const r = same(['status', '--screens'], { setup: approved(mark, OPEN, append(CART), APPROVE) });
    assert.match(r.stdout, /items +verified at v1\n +cart +verified at v1, and its design has changed since/);
  });
});
