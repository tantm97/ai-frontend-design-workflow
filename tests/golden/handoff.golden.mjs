// `dfw handoff --screens`: one generated file per screen, only from what is approved. The handoff of a version is in misc.golden.mjs.
// Run: node --test tests/golden/handoff.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { run, assertSame, skipReason, suite, dfw, lockDesign, MINIMAL_STATE } from './harness.mjs';

const test = suite('handoff');

function same(args, opts) {
  const r = run(args, opts);
  assertSame(r, { stderr: true });
  return r.native;
}

const FOLDER = 'design/handoff/screens';
const HAND_WRITTEN = '# Handoff v1\n\nWhat a person wrote.\n';
const state = { ...MINIMAL_STATE, phase: 'done' };
const write = (root, rel, text) => {
  fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
  fs.writeFileSync(path.join(root, rel), typeof text === 'string' ? text : JSON.stringify(text, null, 2));
};
const master = (name, body) => `<dfw-component name="${name}"><template>${body}</template></dfw-component>`;
const screen = (id, over = {}) => ({ id, title: `The ${id}`, variants: [{ id: 'a', file: `screens/${id}/a.html` }], ...over });

/** `cart` uses `badge`; every other screen `card`, which uses `button`. Approved as v1, then `steps`: a function or a dfw command. */
const project =
  (screens, ...steps) =>
  (root) => {
    fs.rmSync(path.join(root, 'design'), { recursive: true });
    write(root, 'design/design.json', { breakpoints: [{ id: 'mobile', width: 390 }], themes: ['dark'], screens });
    write(root, 'design/tokens/tokens.json', '{}');
    write(root, 'design/system/components/card.html', master('card', '<section><dfw-use c="button"></dfw-use></section>'));
    write(root, 'design/system/components/button.html', master('button', '<button style="color: var(--color-ink)"></button>'));
    write(root, 'design/system/components/badge.html', master('badge', '<b></b>'));
    for (const { id, variants } of screens)
      for (const { file } of variants) write(root, `design/${file}`, `<dfw-use c="${id === 'cart' ? 'badge' : 'card'}"></dfw-use>`);
    write(root, 'design/handoff/v1.md', HAND_WRITTEN);
    lockDesign(root, 'v1');
    for (const step of steps)
      if (Array.isArray(step)) dfw(root, ...step);
      else step(root);
  };
const two = [screen('checkout', { route: '/checkout', states: ['empty', 'error'] }), screen('cart')];
const append = (rel) => (root) => fs.appendFileSync(path.join(root, rel), ' \n');
const BOTH = ['handoff', '--screens', 'checkout,cart'];

describe('handoff --screens', { skip: skipReason() }, () => {
  test('one file per screen, with what it uses; the lock and the handoff of the version stay', () => {
    const r = same(BOTH, { state, setup: project(two) });
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual(Object.keys(r.files).sort(), [`${FOLDER}/cart.md`, `${FOLDER}/checkout.md`]);
    const [cart, checkout] = [r.files[`${FOLDER}/cart.md`], r.files[`${FOLDER}/checkout.md`]];
    assert.ok(checkout.includes('components/card.html') && checkout.includes('components/button.html') && !checkout.includes('badge'));
    assert.ok(cart.includes('components/badge.html') && !cart.includes('button.html'));
    assert.equal(same(['verify-snapshot'], { state, setup: project(two, BOTH) }).code, 0);
    const json = same([...BOTH, '--json'], { state, setup: project(two) });
    assert.deepEqual(JSON.parse(json.stdout).screens[0], { id: 'checkout', version: 'v1', file: `${FOLDER}/checkout.md` });
  });

  test('--app: the screens of that app', () => {
    const app = (root) => {
      const file = path.join(root, 'design/design.json');
      const pages = [
        { id: 'shop', app: 'shop', screens: ['cart'] },
        { id: 'admin', app: 'admin', screens: ['cart', 'checkout'] },
      ];
      fs.writeFileSync(file, JSON.stringify({ ...JSON.parse(fs.readFileSync(file, 'utf8')), pages }, null, 2));
      lockDesign(root, 'v1');
    };
    const setup = project(two, app);
    assert.deepEqual(Object.keys(same(['handoff', '--app', 'shop'], { state, setup }).files), [`${FOLDER}/cart.md`]);
    const admin = same(['handoff', '--app', 'admin'], { state, setup });
    assert.deepEqual(admin.files, same(BOTH, { state, setup }).files);
    for (const [args, message] of [
      [['--app', 'tv'], /Apps: "shop", "admin"\./],
      [['--app', 'shop', '--screens', 'cart'], /not both/],
      [['v1', '--app', 'shop'], /Unexpected word "v1"/],
    ]) {
      const r = same(['handoff', ...args], { state, setup });
      assert.deepEqual([r.code, r.files], [1, {}], args.join(' '));
      assert.match(r.stderr, message);
    }
  });

  test('written again: the same bytes, whatever the stack is; an edited one is replaced', () => {
    const stack = ['stack', 'set', '--json', '{"framework":{"name":"React"}}'];
    const again = same(BOTH, { state, setup: project(two, BOTH, stack) });
    assert.deepEqual([again.code, again.files], [0, {}]);
    const edited = same(BOTH, { state, setup: project(two, BOTH, append(`${FOLDER}/cart.md`)) });
    assert.deepEqual(Object.keys(edited.files), [`${FOLDER}/cart.md`]);
  });

  test('ids: like a version, in folders, twice in the list', () => {
    const screens = [screen('v1'), screen('orders'), screen('orders/list')];
    const r = same(['handoff', '--screens', 'v1, orders/list,orders,v1'], { state, setup: project(screens) });
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual(Object.keys(r.files).sort(), [`${FOLDER}/orders.md`, `${FOLDER}/orders/list.md`, `${FOLDER}/v1.md`]);
  });

  test('a design that is being changed: only the screens that are as approved', () => {
    const draft = (root) => {
      const file = path.join(root, '.dfw/state.json');
      const s = JSON.parse(fs.readFileSync(file, 'utf8'));
      s.design = { ...s.design, version: 2, status: 'draft', locked: false };
      fs.writeFileSync(file, JSON.stringify(s));
    };
    const setup = project(two, draft, append('design/screens/checkout/a.html'));
    const cart = same(['handoff', '--screens', 'cart'], { state, setup });
    assert.match(cart.files[`${FOLDER}/cart.md`], /from design v1 /);
    const both = same(BOTH, { state, setup });
    assert.deepEqual([both.code, both.files], [1, {}]);
    assert.match(both.stderr, /checkout: design\/screens\/checkout\/a\.html/);
  });

  test('refused, and nothing is written', () => {
    const CHECKOUT = ['handoff', '--screens', 'checkout'];
    const without = (rel) => (root) => fs.rmSync(path.join(root, rel));
    /** @type {[string[], any, RegExp][]} */
    const cases = [
      [['handoff', '--screens', 'items'], () => {}, /No design is approved yet \(G2\)/],
      [['handoff', '--screens', 'checkout,chekout'], project(two), /No screen "chekout"/],
      [CHECKOUT, project(two, append('design/system/components/button.html')), /components\/button\.html/],
      [CHECKOUT, project(two, append('design/tokens/tokens.json')), /tokens\.json/],
      [CHECKOUT, project(two, append('design/design.json')), /design\/design\.json/],
      [CHECKOUT, project(two, without('design/approval.lock.json')), /The lock of design v1/],
      [['handoff', '--screens', 'cart'], project([screen('Cart'), screen('cart')]), /differ only in letter case/],
      [['handoff', '--screens', 'cart'], project([screen('cart'), screen('cart')]), /has the screen "cart" twice/],
      [['handoff', '--screens'], project(two), /Usage: dfw handoff --screens/],
      [['handoff', '--screens='], project(two), /Usage: dfw handoff --screens/],
      [['handoff', 'v1', '--screens', 'cart'], project(two), /Unexpected word "v1"/],
      [[...CHECKOUT, '--label', 'x'], project(two), /Unknown option --label/],
      [[...CHECKOUT, '--screens', 'cart'], project(two), /given twice/],
      [[...CHECKOUT, '--json', 'cart'], project(two), /--json takes no value/],
    ];
    for (const [args, setup, message] of cases) {
      const r = same(args, { state, setup });
      assert.deepEqual([r.code, r.files], [1, {}], args.join(' '));
      assert.match(r.stderr, message);
    }
  });

  test('an id that is a path', () => {
    for (const id of ['../../README', '/tmp/x', 'a\\b', 'con', '.x']) {
      const odd = { id, variants: [{ id: 'a', file: 'screens/odd/a.html' }] };
      const r = same(['handoff', '--screens', `cart,${id}`], { state, setup: project([screen('cart'), odd]) });
      assert.deepEqual([r.code, r.files], [1, {}], id);
      assert.match(r.stderr, /cannot be the name of a file/);
    }
  });

  test('a link in the place of a folder or of the file is refused, also when it stays in the project', () => {
    if (process.platform === 'win32') return;
    const screens = [screen('cart'), screen('orders/list')];
    const KEPT = 'design/assets/keep.md';
    /** Where the link is, and what it leads to. */
    const links = [
      ['design/handoff', 'assets'],
      [FOLDER, '../assets'],
      [FOLDER, '../../../outside'],
      [`${FOLDER}/orders`, '../v1.md'],
      [`${FOLDER}/orders`, '../../assets'],
      [`${FOLDER}/cart.md`, '../v1.md'],
      [`${FOLDER}/cart.md`, '../../../NOTES.md'],
      [`${FOLDER}/cart.md`, '../../assets/new.md'],
    ];
    for (const [place, target] of links) {
      const link = (root) => {
        fs.mkdirSync(path.join(root, '..', 'outside'), { recursive: true });
        write(root, KEPT, 'kept');
        lockDesign(root, 'v1');
        fs.rmSync(path.join(root, place), { recursive: true, force: true });
        fs.mkdirSync(path.dirname(path.join(root, place)), { recursive: true });
        fs.symlinkSync(target, path.join(root, place));
      };
      let left = {};
      const read = (root) => {
        const notes = path.join(root, 'NOTES.md');
        fs.writeFileSync(notes, 'mine');
        assert.throws(() => dfw(root, 'handoff', '--screens', 'cart,orders/list'), `${place} -> ${target}`);
        left = { notes: fs.readFileSync(notes, 'utf8'), outside: fs.readdirSync(path.join(root, '..', 'outside')) };
      };
      const r = same(['handoff', '--screens', 'cart,orders/list'], { state, setup: project(screens, link, read) });
      assert.deepEqual([r.code, r.files, left], [1, {}, { notes: 'mine', outside: [] }], `${place} -> ${target}`);
      assert.ok(r.stderr.includes(`${place} is a symbolic link`), r.stderr);
    }
  });

  test('breakpoints: those of the design, never those of the settings', () => {
    const bare = (root) => {
      const file = path.join(root, 'design/design.json');
      const { breakpoints, ...design } = JSON.parse(fs.readFileSync(file, 'utf8'));
      assert.ok(breakpoints);
      write(root, 'design/design.json', design);
      lockDesign(root, 'v1');
    };
    const own = (root) => write(root, '.dfw/config.local.json', { studio: { breakpoints: [{ id: 'watch', width: 111 }] } });
    const r = same(['handoff', '--screens', 'cart'], { state, setup: project(two, bare, own) });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.files[`${FOLDER}/cart.md`], /^- Breakpoints: none are approved/m);
  });

  test('an archived screen and an exploration are not handed over', () => {
    const screens = [screen('cart'), screen('old', { archived: true }), screen('_idea')];
    for (const id of ['old', '_idea']) {
      const r = same(['handoff', '--screens', `cart,${id}`], { state, setup: project(screens) });
      assert.deepEqual([r.code, r.files], [1, {}], id);
      assert.ok(r.stderr.includes(`"${id}" is archived or an exploration`), r.stderr);
    }
  });
});
