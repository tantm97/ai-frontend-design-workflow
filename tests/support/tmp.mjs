// @ts-check
// A temporary folder of a test that is gone when the process of the test file ends, whatever
// became of the test: the suites run often, and folders nobody removes pile up by the thousand.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** @type {string[]} */
const made = [];
process.on('exit', () => {
  for (const dir of made) {
    try {
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
    } catch {
      // Windows keeps a file that a process still holds open; the result of the tests stands.
    }
  }
});

/**
 * A new, empty folder in the system's temporary folder, by its real path (macOS reaches it through
 * a symbolic link). `prefix` begins with `dfw-`, so a folder that is left over can be told.
 * @param {string} prefix
 */
export function tmpDir(prefix) {
  const dir = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), prefix)));
  made.push(dir);
  return dir;
}
