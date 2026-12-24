// @ts-check
// The public command names of the binary, read from the Rust file that names every command once.
// The README test and the workflow text test compare what a text names with this list.
import assert from 'node:assert/strict';

/** The Rust file that names every command once (`pub mod command`). */
export const COMMAND_NAMES = 'native/src/core/word.rs';
const COMMAND_MODULE = 'pub mod command {';
/** Internal commands start with this and are never documented. */
const INTERNAL_PREFIX = '__';

/** The public command names of the `command` module of word.rs. */
export function commandNames(/** @type {string} */ rust) {
  const start = rust.indexOf(COMMAND_MODULE);
  assert.ok(start >= 0, `${COMMAND_NAMES} has no "${COMMAND_MODULE}"`);
  const body = rust.slice(start, rust.indexOf('\n}', start));
  return [...body.matchAll(/pub const \w+: &str = "([^"]+)";/g)].map((m) => m[1]).filter((n) => !n.startsWith(INTERNAL_PREFIX));
}
