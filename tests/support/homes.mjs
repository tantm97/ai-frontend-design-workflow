// @ts-check
// The variables that name a user home or a host's config folder, each with its folder under the
// test's user home ('': the user home itself), and the variables of the session that runs the tests.
// The same lists as native/tests/support/home.rs HOMES and SESSION, written as literal arrays:
// that file's test `the_homes_are_the_ones_the_golden_harness_moves` reads them and compares.

/** @type {ReadonlyArray<readonly [string, string]>} */
export const HOMES = [
  ['HOME', ''],
  ['USERPROFILE', ''],
  ['XDG_CONFIG_HOME', '.config'],
  ['CLAUDE_CONFIG_DIR', '.claude'],
  ['COPILOT_HOME', '.copilot'],
  ['CODEX_HOME', '.codex'],
];

/** dfw's own home, set apart: each test chooses where it is. */
export const DFW_HOME = 'DFW_HOME';

/** Variables of the session that runs the tests; a test that needs one sets it again. */
export const SESSION = [
  'DFW_HOST',
  'DFW_PROJECT_DIR',
  'CLAUDE_PROJECT_DIR',
  'DFW_NOW',
  'DFW_SESSION_ID',
  'CLAUDE_SESSION_ID',
  'CLAUDE_ENV_FILE',
];
