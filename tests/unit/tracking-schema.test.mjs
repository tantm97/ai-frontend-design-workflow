// core/schemas/tracking.schema.json describes what `dfw screen link|unlink|mark` write: every file in the golden recordings fits it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { GOLDEN, REPO } from '../golden/harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const TRACKING = 'design/tracking.json';
const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/tracking.schema.json'), 'utf8'));

/** Every tracking file a recorded command wrote. */
function recordedFiles() {
  /** @type {any[]} */
  const out = [];
  const collect = (/** @type {any} */ value) => {
    if (value === null || typeof value !== 'object') return;
    for (const [key, inner] of Object.entries(value))
      if (key === TRACKING && typeof inner === 'string') out.push(JSON.parse(inner));
      else collect(inner);
  };
  for (const file of fs.readdirSync(GOLDEN, { recursive: true, encoding: 'utf8' }))
    if (file.endsWith('.json') && file.includes(path.sep)) collect(JSON.parse(fs.readFileSync(path.join(GOLDEN, file), 'utf8')));
  return out;
}

test('tracking schema: every tracking file in the golden recordings fits it', () => {
  const files = recordedFiles();
  assert.ok(files.length > 3, `only ${files.length} recorded files found: did the recordings change shape?`);
  assert.deepEqual(
    files.flatMap((file) => schemaProblems(schema, file)),
    [],
  );
});

test('tracking schema: a list of tickets that is a text is refused', () => {
  const file = { schema: 1, screens: { cart: { links: { tickets: 'T-1' } } } };
  assert.equal(schemaProblems(schema, file).length, 1);
});

test('tracking schema: a comparison has all its facts, and a share is no percentage', () => {
  const check = { version: 'v1', at: '2026-01-01T00:00:00.000Z', designHash: 'x', route: '/cart', differs: 0.5 };
  const problems = (/** @type {object} */ change) =>
    schemaProblems(schema, { schema: 1, screens: { cart: { check: { ...check, ...change } } } });
  assert.deepEqual(problems({}), []);
  assert.deepEqual(problems({ notSeenAt: '2026-01-02T00:00:00.000Z' }), []);
  for (const wrong of [{ route: undefined }, { differs: '0.5' }, { differs: 50 }, { notSeenAt: 1 }])
    assert.equal(problems(wrong).length, 1, JSON.stringify(wrong));
});
