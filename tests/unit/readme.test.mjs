// README.md stays in step with the product: every public command of the binary's command table
// is named there as `dfw <command>`, and every repository file or folder that it or a page of guide/
// names exists. README.vi.md is the same page in Vietnamese: the same sections, links and commands.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { COMMAND_NAMES, commandNames } from '../support/commands.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const README = 'README.md';
const README_VI = 'README.vi.md';
const GUIDE = 'guide';
/** A path in these pages is a repository path when it starts with one of these folders. */
const REPO_ROOTS = ['core', 'native', 'adapters', 'overlays', 'registry', 'scripts', 'tests', 'media', 'plugins', '.github', GUIDE];
/** README names workflow references by their path inside the skill. */
const SKILL_REFERENCES = { prefix: 'references/', dir: 'core/workflow/references/' };
/** Placeholders and globs in a path (`<version>`, `vN`, `**`): not a real file. */
const PLACEHOLDER = /[<>*]/;

const read = (/** @type {string} */ rel) => fs.readFileSync(path.join(REPO, rel), 'utf8');

/** Commands of `names` that `readme` never writes as `dfw <name>`. */
export function missingCommands(/** @type {string} */ readme, /** @type {string[]} */ names) {
  return names.filter((n) => !new RegExp(`\\bdfw ${n.replace(/[-]/g, '\\-')}(?![\\w-])`).test(readme));
}

/** The repository paths `readme` names in backticks or as a relative link target. */
export function repoPaths(/** @type {string} */ readme) {
  const found = [...readme.matchAll(/`([^`\s]+)`/g), ...readme.matchAll(/\]\(([^)\s#:]+)\)/g)].map((m) => m[1]);
  const out = new Set();
  for (const raw of found) {
    if (PLACEHOLDER.test(raw)) continue;
    const rel = raw.startsWith(SKILL_REFERENCES.prefix) ? SKILL_REFERENCES.dir + raw.slice(SKILL_REFERENCES.prefix.length) : raw;
    if (REPO_ROOTS.some((root) => rel === root || rel === `${root}/` || rel.startsWith(`${root}/`)) || /^[A-Z_]+\.md$/.test(rel))
      out.add(rel);
  }
  return [...out];
}

test('README names every public command of the command table', () => {
  const names = commandNames(read(COMMAND_NAMES));
  assert.ok(names.length > 40, `only ${names.length} commands read from ${COMMAND_NAMES}`);
  assert.deepEqual(missingCommands(read(README), names), []);
});

/** The addresses of the films in a page. */
const films = (/** @type {string} */ readme) => readme.match(/^https:\/\/github\.com\/user-attachments\/assets\/\S+$/gm) ?? [];

/** What a translation must keep: the headings, links, commands, tables, bullets and bold parts; sample texts and comments may differ. */
export function skeleton(/** @type {string} */ readme) {
  const text = readme.replace(/^```[\s\S]*?^```$/gm, '');
  return {
    headings: [...text.matchAll(/^(#+) /gm)].map((m) => m[1]),
    links: [...text.matchAll(/\]\(([^)\s]+)\)/g)].map((m) => m[1]).filter((target) => !/^README(\.vi)?\.md$/.test(target)),
    code: [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1].replace(/--reason "[^"]*"/, '--reason')).sort(),
    rows: text.match(/^\|/gm)?.length ?? 0,
    bullets: text.match(/^ *- /gm)?.length ?? 0,
    bold: text.match(/\*\*[^*]+\*\*/g)?.length ?? 0,
    films: films(readme).length,
    shell: [...readme.matchAll(/^```bash\n([\s\S]*?)^```$/gm)].map((m) => m[1].replace(/ +#.*$/gm, '')),
  };
}

test('the Vietnamese README has the sections, links, commands and tables of the English one', () => {
  assert.deepEqual(skeleton(read(README_VI)), skeleton(read(README)));
  const english = films(read(README));
  assert.deepEqual(
    films(read(README_VI)).filter((film) => english.includes(film)),
    [],
    'the Vietnamese page shows the Vietnamese films',
  );
});

/** The link targets of `page` (a repository path) that point into the repository, as [file, heading]. */
export function pageLinks(/** @type {string} */ page, /** @type {string} */ text) {
  return [...text.matchAll(/\]\(([^)\s]+)\)/g)]
    .map((m) => m[1])
    .filter((target) => !/^[a-z]+:/.test(target))
    .map((target) => {
      const [file, heading = ''] = target.split('#');
      return [file ? path.posix.join(path.posix.dirname(page), file) : page, heading];
    });
}

/** The anchors GitHub gives the headings of `text`. */
const anchors = (/** @type {string} */ text) =>
  [...text.matchAll(/^#+ (.+)$/gm)].map((m) =>
    m[1]
      .toLowerCase()
      .replace(/[^\p{L}\p{N}_\- ]/gu, '')
      .replaceAll(' ', '-'),
  );

const pages = () => [README, README_VI, ...fs.readdirSync(path.join(REPO, GUIDE)).map((name) => `${GUIDE}/${name}`)];

test('every link between README and the pages of the guide leads somewhere', () => {
  const dead = pages().flatMap((page) =>
    pageLinks(page, read(page))
      .filter(([file, heading]) => !fs.existsSync(path.join(REPO, file)) || (heading && !anchors(read(file)).includes(heading)))
      .map(([file, heading]) => `${page}: ${file}#${heading}`),
  );
  assert.deepEqual(dead, []);
});

test('README links every page of the guide', () => {
  const linked = pageLinks(README, read(README)).map(([file]) => file);
  assert.deepEqual(
    pages().filter((page) => page !== README && !linked.includes(page)),
    [],
  );
});

test('every repository path README and the guide name exists', () => {
  const paths = [...new Set(pages().flatMap((page) => repoPaths(read(page))))];
  assert.ok(paths.length > 20, `only ${paths.length} paths found`);
  assert.deepEqual(
    paths.filter((p) => !fs.existsSync(path.join(REPO, p))),
    [],
  );
});

test('the README checks catch a missing command and a missing file', () => {
  assert.deepEqual(missingCommands('run `dfw status` and dfw verify-snapshotx', ['status', 'verify-snapshot']), ['verify-snapshot']);
  assert.deepEqual(missingCommands('`dfw type scale`', ['type']), []);
  assert.deepEqual(repoPaths('see `core/nope.md`, `design/x`, `core/<v>/a`, [g](media/demo.gif), `references/a.md`'), [
    'core/nope.md',
    'core/workflow/references/a.md',
    'media/demo.gif',
  ]);
});

test('the link check reads relative links and headings', () => {
  assert.deepEqual(pageLinks('guide/a.md', '[x](../README.md#telemetry) [y](b.md) [z](#here) [w](https://example.com/#a)'), [
    ['README.md', 'telemetry'],
    ['guide/b.md', ''],
    ['guide/a.md', 'here'],
  ]);
  assert.deepEqual(anchors('# What `dfw` does, and why\n'), ['what-dfw-does-and-why']);
});
