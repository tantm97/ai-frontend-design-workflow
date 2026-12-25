// core/schemas/status.schema.json is what other tools may build on: every `dfw status --json` in the golden recordings fits it, and its lists of
// words are those of the state and the tracking file. That the lists are the ones in the code is tested beside those two schemas.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { GOLDEN, REPO } from '../golden/harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const read = (/** @type {string} */ name) => JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas', `${name}.schema.json`), 'utf8'));
const schema = read('status');

/** Every status a recorded command printed as JSON: `{ from, status }`. */
function recorded() {
  /** @type {{ from: string, status: any }[]} */
  const out = [];
  const collect = (/** @type {any} */ value, /** @type {string} */ from) => {
    if (typeof value === 'string' && value.startsWith('{') && value.includes('"canvas": ')) {
      const status = JSON.parse(value);
      if ('comments' in status && 'state' in status) out.push({ from, status });
    } else if (value !== null && typeof value === 'object') for (const inner of Object.values(value)) collect(inner, from);
  };
  for (const file of fs.readdirSync(GOLDEN, { recursive: true, encoding: 'utf8' }).sort())
    if (file.endsWith('.json') && file.includes(path.sep)) collect(JSON.parse(fs.readFileSync(path.join(GOLDEN, file), 'utf8')), file);
  return out;
}
const all = recorded();

test('status schema: every status in the golden recordings fits it', () => {
  assert.ok(all.length > 50, `only ${all.length} recorded: did the recordings change shape?`);
  assert.deepEqual(
    all.flatMap(({ from, status }) => schemaProblems(schema, status).map((p) => `${from}: ${p}`)),
    [],
  );
});

test('status schema: the recordings show every phase, mode, gate word and kind of design', () => {
  const seen = (/** @type {(s: any) => any} */ pick) => new Set(all.map(({ status }) => pick(status)));
  assert.deepEqual(
    [...schema.properties.phase.enum].filter((p) => !seen((s) => s.phase).has(p)),
    [],
  );
  assert.deepEqual(
    [...schema.properties.mode.enum].filter((m) => !seen((s) => s.mode).has(m)),
    [],
  );
  assert.deepEqual(
    [...schema.$defs.gate.enum].filter((w) => !seen((s) => s.gates.DS).has(w)),
    [],
  );
  assert.deepEqual([...seen((s) => s.design && s.design.status)].sort(), ['approved', 'draft', null]);
  assert.ok(
    all.some(({ status }) => status.design?.open.length),
    'a design that is open for some screens',
  );
  assert.ok(
    all.some(({ status }) => status.screens),
    'the screens',
  );
});

test('status schema: its words are those of the state and the tracking file', () => {
  const state = read('state').properties;
  assert.deepEqual(schema.properties.phase.enum, [...state.phase.enum, null]);
  assert.deepEqual(schema.properties.mode.enum, [...state.mode.enum, null]);
  assert.deepEqual(schema.$defs.design.properties.status.enum, [...state.design.properties.status.enum, null]);
  assert.deepEqual(Object.keys(schema.properties.gates.properties), Object.keys(state.gates.properties));
  const mark = read('tracking').properties.screens.additionalProperties.properties;
  assert.deepEqual(schema.$defs.screen.properties.status.enum, [...mark.implementation.properties.status.enum, null]);
  assert.deepEqual(schema.$defs.screen.properties.links.required, Object.keys(mark.links.properties));
});

test('status schema: a status without one of its keys, or with a wrong word, is refused; a new key is not', () => {
  const good = all.find(({ status }) => status.screens?.length && status.design)?.status;
  assert.ok(good);
  assert.deepEqual(schemaProblems(schema, { ...good, later: 1 }), []);
  for (const key of schema.required) {
    const { [key]: _gone, ...rest } = good;
    assert.equal(schemaProblems(schema, rest).length, 1, key);
  }
  for (const wrong of [{ gates: { ...good.gates, G2: 'yes' } }, { schema: 2 }, { design: { ...good.design, approved: 3 } }, { next: 1 }])
    assert.equal(schemaProblems(schema, { ...good, ...wrong }).length, 1, JSON.stringify(wrong));
});
