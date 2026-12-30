#!/usr/bin/env node
// Writes the catalogue that Impeccable's `concept-seed` reads from disk under dfw, so that it asks no
// server: overlays/files/impeccable/{ideas,layouts}.txt -> overlays/files/impeccable/seeds/*.json.
//   node scripts/make-seeds.mjs           write the four files
//   node scripts/make-seeds.mjs --check   exit 1 when a file differs from what the texts give
// The engine drops the whole catalogue, without a word, when one entry breaks its rules
// (crates/context/src/catalog.rs upstream), so the rules are checked here and the first broken one stops.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

/** @typedef {Record<string, any>} Row */

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(REPO, 'overlays/files/impeccable');
const REVIEWED_AT = '2026-12-30T00:00:00.000Z';
/** @type {Record<string, string>} */
const MODES = { p: 'persuade', o: 'operate', r: 'read', e: 'experience' };
const SYSTEM = {
  p: 'Palette/material:',
  t: 'Type/composition:',
  n: 'Topology/navigation:',
  c: 'Controls/state:',
  r: 'Responsive/motion:',
};
const GRAMMAR = { s: 'Staging/hierarchy:', q: 'Sequence/attention:', c: 'Controls/state:', a: 'Adaptation:' };

/** The engine's hash of an idea: a review that carries another one is stale. */
const hashOf = (/** @type {Row} */ c) =>
  crypto
    .createHash('sha256')
    .update([c.form, c.lineage, JSON.stringify(c.tags), JSON.stringify(c.system ?? c.grammar), c.spark, c.webLeverage].join('\n'))
    .digest('hex')
    .slice(0, 12);

/** Reads a text into rows: `X|a|b` starts one, `key: value` adds to it. */
export function parseRows(/** @type {string} */ text) {
  /** @type {{ kind: string, cells: string[], fields: Record<string, string>, line: number }[]} */
  const rows = [];
  text.split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trim();
    if (!line || line.startsWith('#')) return;
    const start = line.match(/^([WFC])\|(.*)$/);
    if (start) {
      rows.push({ kind: start[1], cells: start[2].split('|').map((s) => s.trim()), fields: {}, line: i + 1 });
      return;
    }
    const field = line.match(/^([a-z]+): (.+)$/);
    const row = rows.at(-1);
    if (!field || !row) throw new Error(`line ${i + 1}: neither a row nor a "key: value" line`);
    if (row.fields[field[1]]) throw new Error(`line ${i + 1}: "${field[1]}" stands twice in one block`);
    row.fields[field[1]] = field[2].trim();
  });
  return rows;
}

function need(/** @type {boolean} */ ok, /** @type {number} */ line, /** @type {string} */ what) {
  if (!ok) throw new Error(`line ${line}: ${what}`);
}
const between = (/** @type {string | undefined} */ s, /** @type {number} */ min, /** @type {number} */ max) =>
  s !== undefined && s.length >= min && s.length <= max;

function rulesOf(/** @type {Record<string, string>} */ prefixes, /** @type {Record<string, string>} */ fields, /** @type {number} */ line) {
  return Object.entries(prefixes).map(([key, prefix]) => {
    const rule = `${prefix} ${fields[key] ?? ''}`;
    need(
      Boolean(fields[key]) && between(rule, 12, 180),
      line,
      `"${key}" is missing or, with its prefix, over 180 characters (${rule.length})`,
    );
    return rule;
  });
}

/** What ideas and layouts have in common. */
function entryOf(
  /** @type {string} */ id,
  /** @type {string} */ tags,
  /** @type {Record<string, string>} */ f,
  /** @type {number} */ line,
) {
  need(/^[a-z0-9]+(-[a-z0-9]+)*$/.test(id), line, `bad id "${id}"`);
  need(between(f.form, 40, 360) && f.form.includes(','), line, 'form: 40 to 360 characters, with a comma');
  need(!/\b(in the style of|styled like|copy of)\b/i.test(f.form), line, 'form names an imitation');
  need(between(f.lineage, 12, 200), line, 'lineage: 12 to 200 characters');
  need(between(f.spark, 80, 320), line, `spark: 80 to 320 characters (${f.spark?.length})`);
  need(between(f.web, 20, 240), line, 'web: 20 to 240 characters');
  const list = tags.split(',').map((s) => s.trim());
  need(list.length === 3 && list.every(Boolean), line, 'exactly three tags');
  return { id, form: f.form, lineage: f.lineage, tags: list, spark: f.spark, webLeverage: f.web };
}

const review = (/** @type {Row} */ entry, /** @type {Row} */ more = {}) => ({
  status: 'approved',
  reviewedBy: 'dfw-marketplace',
  reviewedAt: REVIEWED_AT,
  formHash: hashOf(entry),
  ...more,
});

function unique(/** @type {Row[]} */ rows, /** @type {string} */ what) {
  const seen = new Set();
  for (const r of rows) {
    if (seen.has(r.id)) throw new Error(`${what} "${r.id}" stands twice`);
    seen.add(r.id);
  }
}

export function ideaFiles(/** @type {string} */ text) {
  /** @type {Row[]} */ const wells = [];
  /** @type {Row[]} */ const families = [];
  /** @type {Row[]} */ const all = [];
  /** @type {Row} */ const reviews = {};
  for (const { kind, cells, fields, line } of parseRows(text)) {
    if (kind === 'W') {
      const [id, tier, label, description] = cells;
      need(['graphic', 'interaction', 'atmosphere'].includes(tier), line, `unknown tier "${tier}"`);
      need(between(description, 40, 400), line, 'a well needs a description of 40 characters or more');
      wells.push({ id, label, tier, description });
    } else if (kind === 'F') {
      const [id, well, label] = cells;
      need(
        wells.some((w) => w.id === well),
        line,
        `unknown well "${well}"`,
      );
      families.push({ id, label, well, concepts: [] });
    } else {
      const [id, strength, modes, tags] = cells;
      const family = families.at(-1);
      need(Boolean(family), line, 'an idea before the first family');
      need(['world', 'composition', 'dual'].includes(strength), line, `unknown strength "${strength}"`);
      const allowed = [...modes].map((m) => MODES[m]);
      need(allowed.length > 0 && allowed.every(Boolean) && new Set(allowed).size === allowed.length, line, `bad modes "${modes}"`);
      const avoid = (fields.avoid ?? '').split(' | ');
      need(
        avoid.length >= 2 && avoid.length <= 3 && avoid.every((a) => between(a, 12, 160)),
        line,
        'avoid: two or three of 12 to 160 characters',
      );
      const { spark, webLeverage, ...head } = entryOf(id, tags, fields, line);
      // Without these two the engine prints links to pictures on impeccable.style.
      const cards = { cardBoard: 'none', cardHero: 'none' };
      const idea = { ...head, strength, system: rulesOf(SYSTEM, fields, line), spark, webLeverage, avoid, ...cards };
      family?.concepts.push(idea);
      all.push(idea);
      reviews[id] = review(idea, allowed.length < 4 ? { allowedModes: allowed } : {});
    }
  }
  unique(wells, 'well');
  unique(families, 'family');
  unique(all, 'idea');
  const catalog = {
    schemaVersion: 7,
    catalogVersion: 'dfw-1',
    qualityBar: {
      principle:
        'An idea names a real thing whose look gives a palette, a voice in type, a way to move and a way to answer, and which still works when the picture of the thing is taken away.',
      rejectIf: [
        'It is a mood without a thing behind it.',
        'It is a kind of software, not something from the world.',
        'It gives a picture but no rule for navigation, dense data or controls.',
        'It repeats another idea with a new name.',
        'It needs a brand, a living artist or a sacred object to work.',
      ],
      reviewAxes: ['recognition', 'clarity', 'system', 'use of the web', 'honesty', 'breadth', 'access', 'respect'],
    },
    wells,
    families,
  };
  return { catalog, reviews: { schemaVersion: 2, reviews }, all };
}

export function layoutFiles(/** @type {string} */ text) {
  /** @type {Row[]} */ const families = [];
  /** @type {Row[]} */ const compositions = [];
  /** @type {Row} */ const reviews = {};
  for (const { kind, cells, fields, line } of parseRows(text)) {
    if (kind === 'F') {
      const [id, label, description] = cells;
      families.push({ id, label, description });
      continue;
    }
    need(kind === 'C', line, 'a layout file has F and C rows');
    const [id, familyId, surface, grain, tags] = cells;
    need(
      families.some((f) => f.id === familyId),
      line,
      `unknown family "${familyId}"`,
    );
    need(Object.values(MODES).includes(surface), line, `unknown surface "${surface}"`);
    need(['product', 'flow', 'view', 'region'].includes(grain), line, `unknown grain "${grain}"`);
    const { form, lineage, tags: list, spark, webLeverage } = entryOf(id, tags, fields, line);
    const layout = { id, familyId, surface, grain, form, lineage, tags: list, grammar: rulesOf(GRAMMAR, fields, line), spark, webLeverage };
    compositions.push(layout);
    reviews[id] = review(layout);
  }
  unique(compositions, 'layout');
  const qualityBar = { principle: 'A layout names a structure that stays strong in any look and can be drawn with a pencil.' };
  return {
    catalog: { schemaVersion: 1, catalogVersion: 'dfw-1', qualityBar, families, compositions },
    reviews: { schemaVersion: 2, reviews },
  };
}

/** The four files by name. */
export function seedFiles(dir = DIR) {
  const ideas = ideaFiles(fs.readFileSync(path.join(dir, 'ideas.txt'), 'utf8'));
  const layouts = layoutFiles(fs.readFileSync(path.join(dir, 'layouts.txt'), 'utf8'));
  const json = (/** @type {unknown} */ v) => JSON.stringify(v, null, 1) + '\n';
  return {
    'concept-ingredients.json': json(ideas.catalog),
    'concept-reviews.json': json(ideas.reviews),
    'composition-ingredients.json': json(layouts.catalog),
    'composition-reviews.json': json(layouts.reviews),
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const check = process.argv.includes('--check');
  for (const [name, text] of Object.entries(seedFiles())) {
    const file = path.join(DIR, 'seeds', name);
    if (!check) {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, text);
    } else if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== text) {
      console.error(`${path.relative(REPO, file)} is not what the texts give: run node scripts/make-seeds.mjs`);
      process.exitCode = 1;
    }
  }
}
