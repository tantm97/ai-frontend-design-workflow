// @ts-check
// A fake GitHub release for install.sh: a folder holding one binary under its release name and a
// SHA256SUMS that names it, and a fake `curl` that answers any URL with the file of that name from
// the folder. Nothing is downloaded. Used by tests/unit/install-sh.test.mjs,
// tests/smoke/user-flow.test.mjs and the release workflow's Linux containers.
//
// From a workflow step (no test runner):
//   node tests/support/fake-release.mjs <release dir> <fakebin dir> <binary> <asset name>
// writes the release and the fake curl; put <fakebin dir> first on PATH and run install.sh with
// DFW_VERSION set.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** A path an sh script can hold as text: forward slashes (Git Bash reads C:/x as C:\x). */
export const shPath = (/** @type {string} */ p) => p.replaceAll('\\', '/');

/**
 * The release asset install.sh asks for: dfw-<version>-<os>-<arch>[.exe].
 * @param {{ version: string, os: string, arch: string }} target os: darwin, linux or win32
 */
export function assetName({ version, os, arch }) {
  return `dfw-${version}-${os}-${arch}${os === 'win32' ? '.exe' : ''}`;
}

/**
 * Writes `binary` as `name` into `release`, with a SHA256SUMS line for it. Returns the checksum.
 * @param {string} release
 * @param {string} name
 * @param {Buffer} binary
 */
export function writeRelease(release, name, binary) {
  fs.mkdirSync(release, { recursive: true });
  fs.writeFileSync(path.join(release, name), binary);
  const sum = crypto.createHash('sha256').update(binary).digest('hex');
  fs.writeFileSync(path.join(release, 'SHA256SUMS'), `${sum}  ${name}\n`);
  return sum;
}

/**
 * A fake `curl -fsSL <url>` in `bin` that prints the file named like the URL's last part from
 * `release`; a file that is not there is a 404, as curl reports it.
 * @param {string} bin
 * @param {string} release
 */
export function writeFakeCurl(bin, release) {
  fs.mkdirSync(bin, { recursive: true });
  const body = `#!/bin/sh
for a; do u=$a; done
f="${shPath(release)}/$(basename "$u")"
[ -f "$f" ] || { echo "curl: (22) The requested URL returned error: 404" >&2; exit 22; }
cat "$f"
`;
  fs.writeFileSync(path.join(bin, 'curl'), body, { mode: 0o755 });
}

const self = fileURLToPath(import.meta.url);
if (process.argv[1] && path.resolve(process.argv[1]) === self) {
  const [release, bin, binary, name] = process.argv.slice(2);
  if (!release || !bin || !binary || !name) {
    console.error('usage: node tests/support/fake-release.mjs <release dir> <fakebin dir> <binary> <asset name>');
    process.exit(2);
  }
  writeRelease(release, name, fs.readFileSync(binary));
  writeFakeCurl(bin, release);
}
