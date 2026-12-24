// core/schemas/approval-lock.schema.json describes what `dfw approve G2` writes: every lock in the golden recordings fits it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { GOLDEN, REPO } from '../golden/harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const LOCK = 'design/approval.lock.json';
const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/approval-lock.schema.json'), 'utf8'));

/** Every lock a recorded command wrote. */
function recordedLocks() {
  /** @type {any[]} */
  const out = [];
  const collect = (/** @type {any} */ value) => {
    if (value === null || typeof value !== 'object') return;
    for (const [key, inner] of Object.entries(value))
      if (key === LOCK && typeof inner === 'string') out.push(JSON.parse(inner));
      else collect(inner);
  };
  for (const file of fs.readdirSync(GOLDEN, { recursive: true, encoding: 'utf8' }))
    if (file.endsWith('.json') && file.includes(path.sep)) collect(JSON.parse(fs.readFileSync(path.join(GOLDEN, file), 'utf8')));
  return out;
}

test('lock schema: every lock in the golden recordings fits it', () => {
  const locks = recordedLocks();
  assert.ok(locks.length > 5, `only ${locks.length} recorded locks found: did the recordings change shape?`);
  assert.deepEqual(
    locks.flatMap((lock) => schemaProblems(schema, lock)),
    [],
  );
});

test('lock schema: a lock without git ids is refused', () => {
  const lock = structuredClone(recordedLocks()[0]);
  delete lock.files[0].blob;
  assert.equal(schemaProblems(schema, lock).length, 1);
});
