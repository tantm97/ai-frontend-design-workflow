// The links and the implementation status of screens: dfw screen link|unlink|mark, dfw status --screens,
// and dfw approve G4, which stands on them.
// Run: node --test tests/golden/tracking.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { run, assertSame, skipReason, suite, dfw, lockDesign, MINIMAL_STATE, NOW } from './harness.mjs';

const test = suite('tracking');

function same(args, opts) {
  const r = run(args, opts);
  assertSame(r, { stderr: true });
  return r.native;
}

const FILE = 'design/tracking.json';
/** What a command wrote, without the ignore file of dfw's cache. */
const written = (r) => Object.keys(r.files).filter((f) => f !== '.dfw/cache/.gitignore');
const VERIFIED = ['screen', 'mark', 'items', '--status', 'verified'];
const LINK = ['screen', 'link', 'items', '--ticket', 'T-1,T-2', '--requirement', 'REQ-9', '--change', 'add-items'];
const G4 = ['approve', 'G4', '--note', 'ok'];
const state = { ...MINIMAL_STATE, phase: 'verify' };
const edit = (root) => fs.appendFileSync(path.join(root, 'design/screens/items/a.html'), '<!-- edited -->\n');
/** A project whose design is approved as v1 and then went through `steps`: a function, or a dfw command. */
const approved =
  (...steps) =>
  (root) => {
    lockDesign(root, 'v1');
    for (const step of steps)
      if (Array.isArray(step)) dfw(root, ...step);
      else step(root);
  };

describe('tracking', { skip: skipReason() }, () => {
  test('link and unlink: while the design is locked, once each, sorted', () => {
    const linked = same(LINK, { state, setup: approved() });
    assert.equal(linked.code, 0, linked.stderr);
    assert.deepEqual(written(linked), [FILE]);
    assert.deepEqual(written(same(LINK, { state, setup: approved(LINK) })), [], 'nothing new, nothing written');
    const left = same(['screen', 'unlink', 'items', '--ticket', 'T-2', '--json'], { state, setup: approved(LINK) });
    assert.deepEqual(JSON.parse(left.stdout).screens[0].links.tickets, ['T-1']);
    assert.equal(same(['verify-snapshot'], { state, setup: approved(LINK) }).code, 0);
  });

  test('mark: every status, and what it needs', () => {
    for (const status of ['in-progress', 'implemented', 'verified']) {
      const r = same(['screen', 'mark', 'items', '--status', status, '--route', '/items'], { state, setup: approved() });
      assert.equal(r.code, 0, r.stderr);
      assert.equal('version' in JSON.parse(r.files[FILE]).screens.items.implementation, status !== 'in-progress');
    }
    assert.equal(same(['screen', 'mark', 'items', '--status', 'none'], { state, setup: approved(VERIFIED) }).code, 0);
    const refused = [
      [VERIFIED, {}, /No design is approved yet \(G2\)/],
      [VERIFIED, { state, setup: approved(edit) }, /design\/screens\/items\/a\.html/],
      [VERIFIED, { state, setup: approved((root) => fs.rmSync(path.join(root, 'design/approval.lock.json'))) }, /The lock of design v1/],
    ];
    for (const [args, opts, message] of refused) {
      const r = same(args, opts);
      assert.equal(r.code, 1);
      assert.match(r.stderr, message);
      assert.deepEqual(written(r), []);
    }
  });

  test('what the command line refuses', () => {
    for (const args of [
      ['screen'],
      ['screen', 'link'],
      ['screen', 'link', 'items'],
      ['screen', 'link', 'items', '--ticket', ','],
      ['screen', 'link', 'items', '--tickets', 'T-1'],
      ['screen', 'link', 'items', 'more', '--ticket', 'T-1'],
      ['screen', 'link', 'items', '--ticket', 'T-1', '--ticket', 'T-2'],
      ['screen', 'link', 'items,itmes', '--ticket', 'T-1'],
      ['screen', 'link', '__proto__', '--ticket', 'T-1'],
      ['screen', 'mark', 'items'],
      ['screen', 'mark', 'items', '--status', 'done'],
      ['screen', 'mark', 'items', '--status', 'none', '--route', '/x'],
      ['status', '--screens', 'items'],
      ['status', '--screens', '--ticket', 'x'],
    ]) {
      const r = same(args, { state, setup: approved() });
      assert.equal(r.code, 1, args.join(' '));
      assert.deepEqual(written(r), []);
    }
  });

  test('status --screens: not started, linked, verified, stale, not in the design', () => {
    const other = (root) => {
      const file = path.join(root, FILE);
      const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
      doc.screens.gone = { links: { tickets: ['T-7'] } };
      fs.writeFileSync(file, JSON.stringify(doc));
    };
    const cases = [
      [[], /items +not started/],
      [[LINK], /not started +requirements: REQ-9; tickets: T-1, T-2; changes: add-items/],
      [[LINK, VERIFIED], /items +verified at v1 +requirements/],
      [[VERIFIED, edit], /its design has changed since/],
      [[LINK, other], /in design\/tracking\.json but not in design\/design\.json: gone/],
    ];
    for (const [steps, line] of cases) {
      const setup = approved(...steps);
      const r = same(['status', '--screens'], { state, setup });
      assert.match(r.stdout, line);
      assert.deepEqual(written(r), []);
      const json = JSON.parse(same(['status', '--screens', '--json'], { state, setup }).stdout);
      assert.equal(json.screens.length, 1);
      assert.ok(!('screens' in JSON.parse(run(['status', '--json'], { state, setup }).native.stdout)));
    }
    const broken = same(['status', '--screens'], { state, setup: (root) => fs.writeFileSync(path.join(root, FILE), '<<<<<<< HEAD\n{') });
    assert.equal(broken.code, 1);
  });

  test('approve G4: every screen verified, or the user accepts it', () => {
    for (const steps of [[], [VERIFIED, edit], [['screen', 'mark', 'items', '--status', 'implemented']]]) {
      const r = same(G4, { state, setup: approved(...steps) });
      assert.equal(r.code, 1);
      assert.match(r.stderr, /^G4 blocked: 1 screen\(s\).*\n {2}items: /);
      assert.deepEqual(written(r), []);
    }
    const accepted = same([...G4, '--accept-unverified'], { state, setup: approved() });
    assert.equal(accepted.code, 0, accepted.stderr);
    const log = accepted.files['.dfw/decisions.jsonl'].trim().split('\n').map(JSON.parse);
    const entry = log.find((d) => d.topic === 'gate:G4:accepted-unverified');
    assert.deepEqual([entry.level, entry.flag, entry.screens, entry.note], [1, '--accept-unverified', ['items'], 'ok']);
    const passed = same(G4, { state, setup: approved(VERIFIED) });
    assert.equal(passed.code, 0, passed.stderr);
    assert.ok(!passed.files['.dfw/decisions.jsonl'].includes('accepted-unverified'));
    assert.equal(JSON.parse(passed.files['.dfw/state.json']).gates.G4.approvedAt, NOW);
  });
});
