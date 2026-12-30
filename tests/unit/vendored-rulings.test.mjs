// The dfw rulings (R1 to R4, R7 to R9) in the installed text of Impeccable, Hallmark and UI UX Pro
// Max. These tests read the committed plugins/, the overlays, the conflict baseline and conflicts.md.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadOverlay } from '../../scripts/lib/overlay.mjs';
import { conflictLint, conflictBaselineCheck, readBaseline } from '../../scripts/lib/checks.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const read = (/** @type {string} */ rel) => fs.readFileSync(path.join(REPO, rel), 'utf8');
const impeccable = (/** @type {string} */ rel) => read(`plugins/impeccable/skills/impeccable/${rel}`);
const hallmark = (/** @type {string} */ rel) => read(`plugins/hallmark/skills/hallmark/${rel}`);
const uiUx = (/** @type {string} */ rel) => read(`plugins/ui-ux-pro-max/.claude/skills/ui-ux-pro-max/${rel}`);

/** The one line of `text` that starts with `start`. */
function lineOf(/** @type {string} */ text, /** @type {string} */ start) {
  const lines = text.split('\n').filter((l) => l.startsWith(start));
  assert.equal(lines.length, 1, `one line starts with "${start}"`);
  return lines[0];
}
/** The note dfw put above the first line of a page. */
const noteOf = (/** @type {string} */ text) => lineOf(text.split('\n')[0], '> **Under dfw-marketplace:**');
/** The first paragraph after the frontmatter. */
const blockOf = (/** @type {string} */ text) =>
  text
    .replace(/^---\n[\s\S]*?\n---\n/, '')
    .trimStart()
    .split('\n')[0];

const SKILLS = [
  { id: 'impeccable', text: impeccable('SKILL.md'), rulings: ['R2', 'R3', 'R4', 'R9'] },
  { id: 'hallmark', text: hallmark('SKILL.md'), rulings: ['R2', 'R3', 'R4', 'R8', 'R9'] },
  { id: 'ui-ux-pro-max', text: uiUx('SKILL.md'), rulings: ['R1', 'R2', 'R7'] },
];

test('rulings: each of the three skills starts with its block, at most 700 bytes, which wins over the rest', () => {
  for (const { id, text, rulings } of SKILLS) {
    const block = blockOf(text);
    assert.match(
      block,
      /^\*\*Under dfw-marketplace\*\* these rules win over the rest of this file, the reference files and command output/,
      id,
    );
    assert.ok(Buffer.byteLength(block) <= 700, `${id}: ${Buffer.byteLength(block)} bytes`);
    for (const r of rulings) assert.ok(block.includes(`dfw policy ${r}`), `${id} names ${r}`);
    assert.doesNotMatch(block, /when the project (has|uses)|if (there is|the project has) a `?\.dfw/i, id);
  }
});

test('rulings: Impeccable offers none of init, document, extract, teach and craft', () => {
  const skill = impeccable('SKILL.md');
  for (const [row, ruling] of [
    ['| `init` |', 'R2'],
    ['| `document` |', 'R2'],
    ['| `extract [target]` |', 'R2'],
    ['| `craft [feature]` |', 'R3'],
  ]) {
    const line = lineOf(skill, row);
    assert.match(line, /Not available under dfw-marketplace/, row);
    assert.ok(line.includes(`dfw policy ${ruling}`), row);
    assert.doesNotMatch(line, /\]\(/, `${row} links to no page`);
  }
  assert.doesNotMatch(lineOf(skill, 'argument-hint:'), /init|document|extract/);
  for (const gone of [
    'through init, then new-work',
    'offering init afterward',
    '`teach` aliases `init`',
    'After init writes PRODUCT.md',
    'choose a replacement world in new-work and replace DESIGN.md',
    'then enters new-work only for',
    'reference/new-work.md',
  ])
    assert.ok(!skill.includes(gone), gone);
  assert.match(lineOf(skill, '- **Otherwise:**'), /narrow refinement of existing code proceeds .*also without PRODUCT\.md/);
  assert.match(lineOf(skill, '- **Refinement preserves; redesign replaces.**'), /dfw's gate G1, .*dfw policy R2.*dfw policy R3/);
  assert.match(
    lineOf(skill, '2. Load the request'),
    /new surface or replacement visual world goes back to the dfw workflow \(dfw policy R3\)/,
  );
});

test('rulings: Impeccable shape stops before the visual direction', () => {
  const line = lineOf(impeccable('SKILL.md'), '- `teach`, `init` and `craft`');
  const shape = impeccable('reference/shape.md');
  for (const text of [line, shape]) {
    assert.match(text, /task discovery/);
    assert.match(text, /`concept-seed`/);
    assert.match(text, /dfw policy R3/);
  }
  assert.doesNotMatch(shape, /new-work\.md|its concept process/);
});

test('rulings: the commands dfw uses recommend and route to none it rules out', () => {
  for (const page of ['critique', 'audit', 'audit.native'])
    assert.doesNotMatch(impeccable(`reference/${page}.md`), /\/impeccable document/, page);
  const routing = impeccable('reference/routing.md');
  assert.doesNotMatch(routing, /lead the menu with `\/impeccable init`|→ `document`/);
  assert.match(lineOf(routing, 'Setup has already run'), /init is not offered.*dfw policy R2/);
  assert.match(lineOf(routing, '- `setup.hasDesign`'), /DESIGN\.md comes from the dfw workflow \(dfw policy R2\)/);
  for (const page of ['typeset', 'colorize', 'layout', 'region-map']) {
    const text = impeccable(`reference/${page}.md`);
    assert.doesNotMatch(text, /new-work\.md/, page);
    assert.match(text, /\bgo(es)? back to the dfw workflow[^\n]*dfw policy R3/, page);
  }
  assert.doesNotMatch(impeccable('reference/generate.md'), /offer `init`/);
  const doctor = impeccable('reference/doctor.md');
  assert.doesNotMatch(doctor, /`document` owns DESIGN\.md|are conversations/);
  assert.match(lineOf(doctor, '- **`route`**'), /`init` and `document` are not run.*dfw policy R2/);
  assert.match(
    lineOf(impeccable('reference/live.md'), 'Output JSON: `{ ok, serverPort'),
    /`init` and `document` are not offered.*dfw policy R2/,
  );
  assert.doesNotMatch(impeccable('reference/critique.md'), /written by `impeccable init`/);
  const bolder = lineOf(impeccable('reference/bolder.md'), 'An open direction round');
  assert.doesNotMatch(bolder, /new-work|fresh deal/);
  assert.match(bolder, /dfw policy R3/);
  assert.match(lineOf(impeccable('SKILL.md'), '- **Visual authority is evidence'), /the user decides in the dfw workflow.*dfw policy R3/);
  const metadata = JSON.parse(impeccable('scripts/command-metadata.json'));
  for (const command of ['init', 'document', 'extract', 'craft'])
    assert.match(metadata[command].description, /^Not available under dfw-marketplace \(dfw policy R[23]/, command);
});

test('rulings: the conflict lint finds a sentence that offers a command dfw does not run', () => {
  const rule = JSON.parse(read('registry/stack-lint.json')).rules.find(
    (/** @type {{ id: string }} */ r) => r.id === 'offers-owned-command',
  );
  const re = new RegExp(rule.pattern, 'i');
  for (const upstream of [
    'Work from the page as below, and offer `init` or `document` after the session, not before it.',
    'Skip the interview: offer `init` in one line after the session ends.',
    'offering init afterward',
    '`init` and `document` are conversations, not repairs you perform unattended.',
  ])
    assert.match(upstream, re);
  for (const page of ['live', 'generate', 'doctor'])
    for (const line of impeccable(`reference/${page}.md`).split('\n')) assert.doesNotMatch(line, re, page);
});

test('rulings: a ban of taste yields to a recorded decision and to the approved design system', () => {
  for (const { id, text } of SKILLS.slice(0, 2))
    assert.match(blockOf(text), /decision the user recorded or the approved design system wins over a ban on style/, id);
  // The floor of access and honesty is not a matter of style.
  assert.match(blockOf(hallmark('SKILL.md')), /the user's own copy over the word budget \(dfw policy R4, dfw policy R8\)/);
  const where = /a decision the user recorded or the approved design system .*dfw policy R4/;
  assert.match(lineOf(impeccable('reference/craft-floor.md'), '- A kicker or eyebrow'), where);
  assert.doesNotMatch(impeccable('reference/craft-floor.md'), /no brief earns it back/);
  const gates = hallmark('references/gates.md');
  assert.match(lineOf(gates, '- **Floor.**'), where);
  const words = "wins over a ban on style, the user's own copy over the word budget (dfw policy R4, dfw policy R8)";
  assert.ok(blockOf(hallmark('SKILL.md')).includes(words) && lineOf(gates, '- **Floor.**').includes(words), 'the same words in both');
  assert.match(lineOf(gates, '- **Reflex.**'), /dfw's design system \(dfw policy R2\)/);
  assert.doesNotMatch(hallmark('scripts/sloplint.mjs'), /Lock it into a design\.md/);
});

test('rulings: the user picks among the themes Hallmark deals', () => {
  const line = lineOf(hallmark('SKILL.md'), 'It deals three themes');
  assert.match(line, /Show the user the three pictures.*the user picks \(dfw policy R3\)/);
  assert.doesNotMatch(line, /pick the one whose material/);
  assert.match(hallmark('scripts/theme.mjs'), /next: show the user the pictures, the user picks \(dfw policy R3\)/);
  assert.doesNotMatch(hallmark('scripts/theme.mjs'), /pick the material this prompt wants/);
});

test('rulings: the pages of Impeccable flows dfw does not run start with a note that names the ruling', () => {
  for (const [page, ruling] of [
    ['init', 'R2'],
    ['document', 'R2'],
    ['extract', 'R2'],
    ['craft', 'R2'],
    ['craft', 'R3'],
    ['new-work', 'R3'],
    ['degraded/documenter', 'R2'],
  ]) {
    const note = noteOf(impeccable(`reference/${page}.md`));
    assert.match(note, /is not run/, page);
    assert.ok(note.includes(`dfw policy ${ruling}`), `${page} names ${ruling}`);
  }
  const visualize = impeccable('reference/visualize.md');
  assert.match(
    noteOf(visualize),
    /only when the user asked for generated comps, with their own key.*never as a step of new-work.*dfw policy R9/,
  );
  assert.doesNotMatch(noteOf(visualize), /is not run/);
  assert.doesNotMatch(visualize.split('\n').slice(1).join('\n'), /new-work/i, 'a page that may run sends nobody to new-work');
  assert.match(visualize, /build-phase start --direction none/);
  assert.doesNotMatch(visualize, /start --direction <seed reference>/);
  for (const mode of ['persuade', 'operate', 'read']) assert.ok(visualize.includes(`(mode-${mode}.md)`), mode);
});

test('rulings: Hallmark ranks DESIGN.md below a recorded user decision, never writes it and offers no lock', () => {
  const skill = hallmark('SKILL.md');
  const signals = lineOf(skill, 'Signals, in order:');
  assert.match(
    signals,
    /dfw's file: it overrides the signals below, and a decision the user recorded in dfw \(level 1 or 2\) overrides it/,
  );
  assert.match(signals, /dfw policy R2/);
  assert.ok(!skill.includes('it overrides everything below'));
  assert.match(lineOf(skill, 'A custom run'), /`lock the system` is not offered \(dfw policy R2\)/);
  assert.doesNotMatch(skill, /`design-md\.md` to lock the system/);
  assert.match(
    noteOf(hallmark('references/design-md.md')),
    /neither writes nor refreshes a root `design\.md` or `DESIGN\.md` \(dfw policy R2\)/,
  );
  assert.match(lineOf(hallmark('references/redesign.md'), '- **More than one page**'), /dfw policy R2/);
  assert.doesNotMatch(hallmark('references/redesign.md'), /lock the system once|with `design\.md`/);
  assert.match(lineOf(hallmark('references/export-formats.md'), 'Loaded when'), /not refreshed \(dfw policy R2\)/);
});

test('rulings: Hallmark starts no paid image step because a key is set', () => {
  const skill = hallmark('SKILL.md');
  for (const [what, text] of [
    ['signal 9', lineOf(skill, 'Signals, in order:')],
    ['the Picks block', lineOf(skill, 'A custom run')],
    ['flow.md', lineOf(hallmark('references/flow.md'), 'Fires only when `TOGETHER_API_KEY`')],
    ['comp.md', noteOf(hallmark('references/comp.md').split('\n').slice(2).join('\n'))],
    ['imagery.md', lineOf(hallmark('references/imagery.md'), 'Only when `TOGETHER_API_KEY` is set')],
    ['comp.md stills', lineOf(hallmark('references/comp.md'), 'A picture for the page itself')],
  ]) {
    assert.match(text, /the user (has )?asked for generated images/, what);
    assert.match(text, /dfw policy R9/, what);
  }
  for (const page of ['imagery', 'comp'])
    assert.doesNotMatch(hallmark(`references/${page}.md`), /or for a subject the library cannot reach/, page);
});

test('rulings: UI UX Pro Max persists nothing, detects no stack and is no gate', () => {
  const skill = uiUx('SKILL.md');
  const persist = skill.slice(skill.indexOf('### Step 2b:'), skill.indexOf('To save the design system'));
  assert.match(persist, /`--persist` is not used.*dfw policy R2/);
  for (const start of [
    '3. **Implementation with a recorded stack**',
    'For text-layout',
    '- **Stack**:',
    '**Available stacks:**',
    '- Pass the recorded stack',
  ]) {
    const line = lineOf(skill, start);
    assert.match(line, /dfw policy R1/, start);
    assert.match(line, /`\.dfw\/stack\.json`/, start);
  }
  assert.doesNotMatch(skill, /detected stack|stack detected|\*\*Stack\*\*: detect|\bG3\b/i);
  const checklist = skill.slice(skill.indexOf('## Before Delivering App UI'));
  for (const text of [checklist, uiUx('references/pro-rules.md')])
    assert.match(text, /input to dfw's review, not a gate[^\n]*dfw policy R7/);
});

test('rulings: every ruling an overlay cites is in conflicts.md, in words that cover it', () => {
  const policy = read('core/workflow/policies/conflicts.md');
  const section = (/** @type {string} */ r) => policy.slice(policy.indexOf(`## ${r}.`)).split('\n## ')[0];
  const covers = {
    R1: [/UI UX Pro Max does not detect a stack from the project/, /no `--stack` for a design/],
    R2: [
      /Do not run Impeccable `init`, `document` or `extract`/,
      /pages may be read as a description/,
      /Hallmark neither writes nor refreshes a root `design\.md` or `DESIGN\.md`/,
      /a decision the user recorded \(level 1 or 2\) ranks above it/,
      /Never use UI UX Pro Max `--persist`/,
    ],
    R3: [
      /`shape` is allowed for UX planning only/,
      /never run `craft` or new-work/,
      /`concept-seed` may be run .*from disk and asks no server.*the user still picks at G1/,
    ],
    R4: [
      /absolute bans of the two skills yield to both/,
      /A user request \(level 1\) or an approved design system \(level 3\) can bring them back/,
    ],
    R8: [/user-supplied copy is verbatim \(level 1\)/, /the word budget yields to it/],
    R7: [/UI UX Pro Max's Pre-Delivery Checklist is input to the review, never a gate/],
    R9: [
      /only on explicit user request with their own key/,
      /a key in the environment is not a request/,
      /nothing before the user has seen the whole request/,
    ],
  };
  for (const [r, sentences] of Object.entries(covers)) for (const s of sentences) assert.match(section(r), s, r);
  assert.doesNotMatch(policy, /output proposals/);

  const cited = new Set();
  for (const { id } of SKILLS)
    for (const op of loadOverlay(REPO, id).ops) for (const m of String(op.with ?? '').matchAll(/dfw policy (R\d+)/g)) cited.add(m[1]);
  assert.deepEqual([...cited].sort(), ['R1', 'R10', 'R2', 'R3', 'R4', 'R7', 'R8', 'R9']);

  // An op that rewrites a sentence holds all of it, so any rewording upstream stops the build.
  for (const { id } of SKILLS)
    for (const op of loadOverlay(REPO, id).ops)
      if (/dfw policy R[1-47-9]\b/.test(op.with ?? '')) {
        assert.ok(!op.pattern.includes('.*'), `${id}: ${op.pattern}`);
        assert.equal(op.min, undefined, `${id}: an exact count, so a second copy of the sentence upstream stops the build: ${op.pattern}`);
      }

  const intro = policy.slice(0, policy.indexOf('## R1.'));
  assert.match(intro, /R1 to R4 and R7 to R10 are also written into the installed text/);
  for (const kind of ['settings', 'hooks', 'paid services', 'telemetry', 'PRODUCT.md or DESIGN.md', 'dependency'])
    assert.ok(intro.includes(kind), kind);
  assert.match(intro, /does not find every conflicting line/);
});

test('rulings: nothing is pending in the baseline, and every line it lists is one the ruling allows', () => {
  const baseline = readBaseline();
  assert.deepEqual(
    baseline.hits.filter((e) => e.pending !== undefined || /^Contradicts /.test(e.why)),
    [],
  );
  const { errors, warnings, pending } = conflictBaselineCheck(conflictLint(), baseline);
  assert.deepEqual(errors, []);
  assert.deepEqual(
    warnings.filter((w) => /pending|not found/.test(w)),
    [],
  );
  assert.equal(pending.size, 0);
  // An entry accepted because of the note of its page: the page has that note.
  const noted = baseline.hits.filter((e) => /under the dfw note/i.test(e.why));
  assert.ok(noted.length > 0);
  for (const e of noted) assert.match(read(`plugins/${e.plugin}/${e.file}`), /> \*\*Under dfw-marketplace:\*\*/, e.file);
});

test('rulings: the marketplace descriptions of the three skills say the copy is adapted for use with dfw', () => {
  for (const file of ['.claude-plugin/marketplace.json', '.github/plugin/marketplace.json']) {
    const { plugins } = JSON.parse(read(file));
    for (const { id } of SKILLS) {
      const p = plugins.find((/** @type {{ name: string }} */ x) => x.name === id);
      assert.match(p.description, /adapted for use with dfw/i, `${file} ${id}`);
    }
  }
});
