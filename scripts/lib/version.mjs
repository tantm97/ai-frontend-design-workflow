// The release version: written by hand in native/Cargo.toml only (contracts.md C14). `npm run build`
// writes it into the other files that carry it; `build.mjs --check` and `validate.mjs` fail when one
// of them has another. The plugin manifests and the marketplaces follow core/manifest.json (build.mjs).
import fs from 'node:fs';
import path from 'node:path';

const SOURCE = 'native/Cargo.toml';
/** `version` of the `[package]` table, before any other table. */
const PACKAGE_VERSION = /^\[package\]\n(?:(?!\[).*\n)*?version = "([^"]+)"$/m;

/**
 * Where each file has the version: the text before it, then the version itself, as two groups, so
 * that only the version is replaced and every other byte stays.
 * @type {{ file: string, place?: string, at: RegExp }[]}
 */
const COPIES = [
  { file: 'native/Cargo.lock', place: 'dfw', at: /(\[\[package\]\]\nname = "dfw"\nversion = ")([^"]*)/ },
  // The first `version` at the top level: two spaces of indent.
  { file: 'core/manifest.json', at: /(^ {2}"version": ")([^"]*)/m },
  { file: 'package.json', at: /(^ {2}"version": ")([^"]*)/m },
  { file: 'package-lock.json', at: /(^ {2}"version": ")([^"]*)/m },
  { file: 'package-lock.json', place: 'packages[""]', at: /(^ {4}"": \{\n(?: {6}.*\n)*? {6}"version": ")([^"]*)/m },
];

/** The release version, from native/Cargo.toml. */
export function releaseVersion(root) {
  const found = PACKAGE_VERSION.exec(fs.readFileSync(path.join(root, SOURCE), 'utf8'))?.[1];
  if (!found) throw new Error(`${SOURCE}: no version in [package]`);
  return found;
}

/**
 * The places whose version is not the one of native/Cargo.toml, as `file (place) version`.
 * @param {string} root
 * @returns {string[]}
 */
export function staleVersions(root) {
  const version = releaseVersion(root);
  return COPIES.flatMap(({ file, place, at }) => {
    const found = at.exec(fs.readFileSync(path.join(root, file), 'utf8'))?.[2];
    return found === version ? [] : [`${file}${place ? ` (${place})` : ''} ${found || '(none)'}`];
  });
}

/**
 * Writes the version of native/Cargo.toml into every other file that carries it. A file without a
 * version is an error: nothing is skipped in silence.
 * @param {string} root
 * @returns {string[]} the files that changed
 */
export function syncVersions(root) {
  const version = releaseVersion(root);
  const texts = new Map();
  for (const { file, place, at } of COPIES) {
    const text = texts.get(file) ?? fs.readFileSync(path.join(root, file), 'utf8');
    if (!at.test(text)) throw new Error(`${file}: no version${place ? ` of ${place}` : ''} to write`);
    texts.set(
      file,
      text.replace(at, (_, before) => before + version),
    );
  }
  const changed = [...texts].filter(([file, text]) => fs.readFileSync(path.join(root, file), 'utf8') !== text);
  for (const [file, text] of changed) fs.writeFileSync(path.join(root, file), text);
  return changed.map(([file]) => file);
}

/**
 * One release version everywhere (contracts.md C14).
 * @param {string} root
 * @returns {string | null} the error text, or null when every file has the version of native/Cargo.toml
 */
export function versionMismatch(root) {
  const stale = staleVersions(root);
  return stale.length
    ? `versions differ from ${SOURCE} ${releaseVersion(root)}: ${stale.join(', ')}. Run npm run build: it writes them; edit the version in ${SOURCE} only.`
    : null;
}
