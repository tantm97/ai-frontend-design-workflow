// The golden harness (tests/golden/harness.mjs) and a program that ends before it has read its stdin.
import test from 'node:test';
import assert from 'node:assert/strict';
import { runWith } from '../golden/harness.mjs';

// More than a pipe holds: writing it fails for certain when the program does not read.
const stdin = 'x'.repeat(1 << 20);
const program = (script, opts) => runWith(process.execPath, ['-e', script], [], { stdin, ...opts });
const REFUSES = 'process.stderr.write("refused"); process.exitCode = 1;';

test('stdin that is not read is an error', () => {
  assert.throws(() => program(REFUSES), { syscall: `spawnSync ${process.execPath}` });
});

test('a case that says so keeps the answer of a program that does not read', () => {
  const r = program(REFUSES, { unread: true });
  assert.deepEqual([r.code, r.stderr], [1, 'refused']);
});

test('no other error passes for unread stdin', () => {
  const waits = 'process.stdin.resume(); setInterval(() => {}, 1000);';
  assert.throws(() => program(waits, { unread: true, timeout: 500 }), { code: 'ETIMEDOUT' });
});
