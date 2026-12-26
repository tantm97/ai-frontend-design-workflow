// The whole workflow in a project that has its design in ui/design and its documents in docs/, beside a
// design/ of the app: what every command writes. native/tests/places.rs compares both kinds of project.
// Run: node --test tests/golden/places.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { run, assertSame, skipReason, suite, dfw, git } from './harness.mjs';

const test = suite('places');
const G2 = ['approve', 'G2', '--note', 'ok', '--accept-findings', '--accept-unverified'];

/** What a user does, in order; a function is their own work between two commands. */
const STEPS = [
  ['config', 'set', 'paths.docs', 'docs'],
  ['config', 'set', 'paths.design', 'ui/design'],
  ['build'],
  ['approve', 'G1', '--note', 'ok'],
  ['approve', 'DS', '--note', 'ok', '--accept-findings'],
  G2,
  ['handoff'],
  ['handoff', '--screens', 'items'],
  ['screen', 'mark', 'items', '--status', 'implemented'],
  (root) => {
    git(root, 'add', '-A');
    git(root, 'commit', '-q', '-m', 'approved');
  },
  ['reopen', '--screens', 'items', '--reason', 'the title'],
  (root) => fs.appendFileSync(path.join(root, 'ui/design/screens/items/a.html'), '<!-- changed -->\n'),
  G2,
  ['phase', 'verify'],
  ['approve', 'G4', '--note', 'ok'],
];

/** The fixture with its design at the new place, and an app that has a `design/` of its own. */
const moved = (root) => {
  for (const dir of ['ui', 'docs']) fs.mkdirSync(path.join(root, dir));
  fs.renameSync(path.join(root, 'design'), path.join(root, 'ui', 'design'));
  for (const doc of ['PRODUCT.md', 'DESIGN.md'])
    if (fs.existsSync(path.join(root, doc))) fs.renameSync(path.join(root, doc), path.join(root, 'docs', doc));
  fs.mkdirSync(path.join(root, 'design'));
  fs.writeFileSync(path.join(root, 'design', 'app.ts'), 'export const app = true;\n');
  git(root, 'init', '-q', '-b', 'main');
};

describe('places', { skip: skipReason() }, () => {
  STEPS.forEach((args, i) => {
    if (!Array.isArray(args)) return;
    test(`${i + 1}: dfw ${args.join(' ')}`, () => {
      const setup = (root) => {
        moved(root);
        for (const step of STEPS.slice(0, i))
          if (Array.isArray(step)) dfw(root, ...step);
          else step(root);
      };
      const r = run(args, { setup, watch: ['.'] });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 0, r.native.stderr);
      const outside = Object.keys(r.native.files).filter((f) => !/^(\.dfw|ui\/design|docs)\//.test(f));
      assert.deepEqual(outside, [], 'written outside the places of the project');
    });
  });
});
