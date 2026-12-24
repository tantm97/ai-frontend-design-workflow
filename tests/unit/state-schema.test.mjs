// core/schemas/state.schema.json describes what dfw writes to .dfw/state.json (change
// state-schema-matches-code): every state in the golden recordings fits it. That its lists of
// phases, modes and gates are the ones in the code is a unit test of native/src/workflow/state.rs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import { GOLDEN, MINIMAL_STATE, REPO, STATE_0_6 } from '../golden/harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const STATE_FILE = '.dfw/state.json';
const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/state.schema.json'), 'utf8'));

/**
 * A golden case that starts from a state dfw never writes and shows what a command makes of it:
 * `dfw reopen` adds 1 to a `design.version` of 2.5 that a hand wrote.
 */
const HAND_WRITTEN = ['hot/hot-workflow-commands-reopen-pause-and-resume-27ac4e5d.json: $.design.version: number is not integer'];

/** Every state a recorded command wrote: `{ from, state }`. */
function recordedStates() {
  /** @type {{ from: string, state: any }[]} */
  const out = [];
  const collect = (/** @type {any} */ value, /** @type {string} */ from) => {
    if (value === null || typeof value !== 'object') return;
    for (const [key, inner] of Object.entries(value)) {
      if (key === STATE_FILE && typeof inner === 'string') {
        const state = JSON.parse(inner);
        // The file of 0.6 a test started from, which no command of it saved: dfw did not write it.
        if (!isDeepStrictEqual(state, STATE_0_6)) out.push({ from, state });
      } else collect(inner, from);
    }
  };
  for (const file of fs.readdirSync(GOLDEN, { recursive: true, encoding: 'utf8' }).sort())
    if (file.endsWith('.json') && file.includes(path.sep))
      collect(JSON.parse(fs.readFileSync(path.join(GOLDEN, file), 'utf8')), file.split(path.sep).join('/'));
  return out;
}

/** MINIMAL_STATE changed by `edit`. */
function changed(/** @type {(state: any) => void} */ edit) {
  const state = structuredClone(MINIMAL_STATE);
  edit(state);
  return state;
}

test('state schema: every state in the golden recordings fits it', () => {
  const states = recordedStates();
  assert.ok(states.length > 50, `only ${states.length} recorded states found: did the recordings change shape?`);
  const bad = states.flatMap(({ from, state }) => schemaProblems(schema, state).map((p) => `${from}: ${p}`));
  assert.deepEqual(bad, HAND_WRITTEN);
  assert.deepEqual(schemaProblems(schema, MINIMAL_STATE), []);
});

test('state schema: the recordings show every phase and an approval of every gate', () => {
  const states = recordedStates().map((r) => r.state);
  const phases = new Set(states.map((s) => s.phase));
  assert.deepEqual(
    schema.properties.phase.enum.filter((/** @type {string} */ p) => !phases.has(p)),
    [],
    'phases no recorded state is in',
  );
  const gates = Object.keys(schema.properties.gates.properties);
  assert.deepEqual(
    gates.filter((g) => !states.some((s) => s.gates[g]?.approvedAt)),
    [],
    'gates no recorded state approves',
  );
});

test('state schema: a state dfw does not write is refused', () => {
  /** @type {[string, (state: any) => void][]} */
  const wrong = [
    ['$.phase', (s) => (s.phase = 'stack')],
    ['$.mode', (s) => (s.mode = 'new')],
    ['$.gates.G9', (s) => (s.gates.G9 = null)],
    ['$.gates.DS.approvedAt', (s) => (s.gates.DS = {})],
    ['$.gates.DS', (s) => (s.gates.DS = 5)],
    ['$.design.version', (s) => (s.design.version = 1.5)],
    ['$.design.version', (s) => (s.design.version = 0)],
    ['$.design.locked', (s) => (s.design.locked = 'yes')],
    ['$.design.approved', (s) => delete s.design.approved],
    ['$.product', (s) => delete s.product],
    ['$.waived.G1', (s) => (s.waived.G1 = true)],
    ['$.history[0].event', (s) => delete s.history[0].event],
    ['$.gates.G3', (s) => (s.gates.G3 = null)],
    ['$.schema', (s) => (s.schema = 1)],
  ];
  for (const [at, edit] of wrong) {
    const problems = schemaProblems(schema, changed(edit));
    assert.equal(problems.length, 1, `${at}: ${problems.join('; ')}`);
    assert.ok(problems[0].startsWith(`${at}: `), problems[0]);
  }
});

test('state schema: the checker fails on a word it does not know', () => {
  assert.throws(() => schemaProblems({ properties: { a: { pattern: 'x' } } }, { a: 'x' }), /does not know "pattern"/);
  assert.throws(() => schemaProblems({ $ref: '#/$defs/none' }, 1), /names nothing in \$defs/);
});
