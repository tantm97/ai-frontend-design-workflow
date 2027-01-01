// @ts-check
// The workflow guide (core/workflow) is what an agent does in a user's project. These tests hold
// what a build cannot see: paths, counts, pointers and commands that exist, and the sentences that
// carry a rule of the spec workflow-gates (a few words each, so a rewording that keeps the rule
// keeps the test).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { COMMAND_NAMES, commandNames } from '../support/commands.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const WORKFLOW = path.join(REPO, 'core', 'workflow');
/** What a host installs as the skill folder `{{SKILL_DIR}}`: the parts of this prefix. */
const SKILL_TARGET = 'skills/dfw/';
const CORE_COPY = 'adapters/core-copy.json';
/** Upstream text pinned by commit (workflow-docs.md W8): not ours to check. */
const PINNED = /^references\/web-interface-guidelines.*\.md$/;
/** Code spans that start with `dfw <word>` and are no command: the name of a Penpot page. */
const NOT_COMMANDS = ['components'];
/** A path stops being checkable at the first placeholder or glob. */
const PATTERN = /[<>*]/;

const readRepo = (/** @type {string} */ rel) => fs.readFileSync(path.join(REPO, rel), 'utf8');
const read = (/** @type {string} */ rel) => fs.readFileSync(path.join(WORKFLOW, rel), 'utf8');

/** Every Markdown file of the guide, as a path with `/` from core/workflow. */
function guideFiles() {
  return fs
    .readdirSync(WORKFLOW, { recursive: true })
    .map((f) => String(f).split(path.sep).join('/'))
    .filter((f) => f.endsWith('.md') && !PINNED.test(f));
}

/** The parts of core/workflow that land in the installed skill folder (`SKILL.md`, `references`). */
function installedParts() {
  const { hostText } = /** @type {{ hostText: { to: string }[] }} */ (JSON.parse(readRepo(CORE_COPY)));
  return hostText.filter((e) => e.to.startsWith(SKILL_TARGET)).map((e) => e.to.slice(SKILL_TARGET.length));
}

/**
 * The `{{SKILL_DIR}}` paths of `text` that leave the skill folder or name nothing in it.
 * @param {string} text
 * @param {string[]} parts what the skill folder holds at its top
 * @param {(rel: string) => boolean} exists
 */
export function badSkillPaths(text, parts, exists) {
  return [...text.matchAll(/\{\{SKILL_DIR\}\}\/([^`\s)]+)/g)]
    .map((m) => m[1])
    .filter((raw) => {
      const pattern = raw.search(PATTERN);
      const whole = pattern < 0 ? raw : raw.slice(0, raw.lastIndexOf('/', pattern) + 1);
      const rel = path.posix.normalize(whole);
      return !parts.includes(rel.split('/')[0]) || !exists(rel);
    });
}

/** The rows of the "Criteria" table of the rubric (a row starts with its number). */
export function rubricRows(/** @type {string} */ rubric) {
  return section(rubric, 'Criteria')
    .split('\n')
    .filter((l) => /^\| \d+[a-z]? \|/.test(l)).length;
}

/** The count of rubric criteria a text states ("12 rows", "12 criteria"), or null. */
export function statedCriteria(/** @type {string} */ text) {
  const m = /(?<![\d-])(\d+) (?:rows|criteria)\b/.exec(text);
  return m ? Number(m[1]) : null;
}

/** The headings of a Markdown text: each as written, and its part before " (". */
export function headings(/** @type {string} */ text) {
  return [...text.matchAll(/^#{1,6} (.+)$/gm)].flatMap((m) => [m[1].trim(), m[1].split(' (')[0].trim()]);
}

/** The pointers `references/<file>.md` > "<heading>" of a text. */
export function pointers(/** @type {string} */ text) {
  return [...text.matchAll(/`(references\/[\w-]+\.md)` > "([^"]+)"/g)].map((m) => ({ file: m[1], heading: m[2] }));
}

/**
 * The first words of the code spans `dfw <word> ...` that name no command.
 * @param {string} text
 * @param {string[]} names
 */
export function unknownCommands(text, names) {
  return [...text.matchAll(/`dfw ([a-z][\w-]*)/g)].map((m) => m[1]).filter((w) => !names.includes(w) && !NOT_COMMANDS.includes(w));
}

/** Whether an agent file that has the Skill tool says how many skills it may load. */
export function statesSkillLimit(/** @type {string} */ agent) {
  if (!/^tools: .*\bSkill\b/m.test(agent)) return true;
  return /at most (one|two) skills?\b|no skill beyond/.test(agent);
}

/** The text under `## <heading>` or `### <heading>`, up to the next heading of that level or above. */
export function section(/** @type {string} */ text, /** @type {string} */ heading) {
  const lines = text.split('\n');
  const start = lines.findIndex((l) => /^#{2,3} /.test(l) && l.replace(/^#+ /, '').startsWith(heading));
  assert.ok(start >= 0, `no heading "${heading}"`);
  const level = lines[start].indexOf(' ');
  const end = lines.findIndex((l, i) => i > start && new RegExp(`^#{1,${level}} `).test(l));
  return lines.slice(start, end < 0 ? undefined : end).join('\n');
}

/** The one line of `text` that starts with `start`. */
function line(/** @type {string} */ text, /** @type {string} */ start) {
  const found = text.split('\n').filter((l) => l.trimStart().startsWith(start));
  assert.equal(found.length, 1, `${found.length} lines start with "${start}"`);
  return found[0];
}

/** Every phrase is in `text`, in this order. */
function inOrder(/** @type {string} */ text, /** @type {string[]} */ phrases) {
  let at = 0;
  for (const phrase of phrases) {
    const next = text.indexOf(phrase, at);
    assert.ok(next >= 0, `"${phrase}" is missing, or comes too early, in: ${text}`);
    at = next + phrase.length;
  }
}

test('the checks catch a bad path, count, pointer, command and a missing skill limit', () => {
  const exists = (/** @type {string} */ rel) => ['references/', 'stacks/', 'policies/a.md'].includes(rel);
  const parts = ['SKILL.md', 'references', 'policies', 'stacks'];
  const paths =
    '`{{SKILL_DIR}}/references/` `{{SKILL_DIR}}/policies/a.md` `{{SKILL_DIR}}/stacks/<stack>.md` ' +
    '`{{SKILL_DIR}}/../../templates/screen.html` `{{SKILL_DIR}}/policies/gone.md` `{{SKILL_DIR}}/agents/x.md`';
  assert.deepEqual(badSkillPaths(paths, parts, exists), ['../../templates/screen.html', 'policies/gone.md', 'agents/x.md']);

  assert.equal(rubricRows('## Criteria\n| # | C |\n|---|---|\n| 0 | a |\n| 9a | b |\n| 9 | c |\n\n## Next\n| 1 | d |\n'), 3);
  assert.equal(statedCriteria('Score (the 12 rows of the table) 0-2'), 12);
  assert.equal(statedCriteria('Score each criterion (0-10 rows) 0-2'), null);

  assert.deepEqual(headings('# A\n### Live comments (the user comments)\n'), [
    'A',
    'A',
    'Live comments (the user comments)',
    'Live comments',
  ]);
  assert.deepEqual(pointers('see `references/a.md` > "B c" and `references/d.md`'), [{ file: 'references/a.md', heading: 'B c' }]);

  assert.deepEqual(unknownCommands('`dfw status` `dfw nope --x` dfw prose `dfw components` `dfw <command>`', ['status']), ['nope']);

  assert.equal(statesSkillLimit('tools: Read, Skill\n\nLoad what you like.'), false);
  assert.equal(statesSkillLimit('tools: Read, Skill\n\nLoad at most two skills.'), true);
  assert.equal(statesSkillLimit('tools: Read, Bash\n\nNo skills here.'), true);
});

test('every {{SKILL_DIR}} path of the guide exists in the installed skill folder', () => {
  const parts = installedParts();
  assert.ok(parts.includes('SKILL.md') && parts.includes('references'), `unexpected skill parts: ${parts.join(', ')}`);
  const exists = (/** @type {string} */ rel) => fs.existsSync(path.join(WORKFLOW, rel));
  assert.deepEqual(
    guideFiles().flatMap((f) => badSkillPaths(read(f), parts, exists).map((p) => `${f}: ${p}`)),
    [],
  );
});

test('the rubric and the reviewer state the number of rubric criteria the table has', () => {
  const rubric = read('references/quality-rubric.md');
  const rows = rubricRows(rubric);
  assert.ok(rows >= 10, `only ${rows} rows read`);
  assert.equal(statedCriteria(section(rubric, 'Loop')), rows);
  assert.equal(statedCriteria(read('agents/visual-reviewer.md')), rows);
});

test('every pointer to a heading of a reference names a heading that exists', () => {
  const found = guideFiles().flatMap((f) => pointers(read(f)).map((p) => ({ from: f, ...p })));
  assert.ok(found.length >= 6, `only ${found.length} pointers found`);
  assert.deepEqual(
    found.filter((p) => !headings(read(p.file)).includes(p.heading)),
    [],
  );
});

test('every command the guide names is in the command table', () => {
  const names = commandNames(readRepo(COMMAND_NAMES));
  assert.deepEqual(
    guideFiles().flatMap((f) => unknownCommands(read(f), names).map((w) => `${f}: dfw ${w}`)),
    [],
  );
});

test('every agent that can load skills states its limit', () => {
  const agents = guideFiles().filter((f) => f.startsWith('agents/'));
  assert.ok(agents.length >= 4);
  assert.deepEqual(
    agents.filter((f) => !statesSkillLimit(read(f))),
    [],
  );
});

test('texts: a new request in a project with a workflow has its commands', () => {
  const skill = read('SKILL.md');
  const step2 = line(skill, '2. **State.**');
  assert.match(step2, /`references\/modes\.md` > "A new request in a project that already has a workflow"/);
  assert.match(step2, /`dfw init` is only for a project with no workflow/);

  const s = section(read('references/modes.md'), 'A new request in a project that already has a workflow');
  const row = (/** @type {RegExp} */ re) => {
    const found = s.split('\n').filter((l) => l.startsWith('|') && re.test(l));
    assert.equal(found.length, 1, `${found.length} rows match ${re}`);
    return found[0];
  };
  const design = row(/changes the design/);
  assert.match(design, /any mode except `review-only`/);
  inOrder(design, ['ask the user', 'dfw reopen --reason']);
  assert.match(row(/`draft`/), /`dfw phase <phase>`/);
  const verify = row(/compare a running app/);
  assert.match(verify, /any mode except `review-only`/);
  inOrder(verify, ['dfw phase verify', "earlier round's", 'dfw approve G4 --note', 'dfw phase done']);

  assert.match(s, /G2 and G4 open again/);
  assert.match(s, /G1 and DS kept/);
  inOrder(line(s, '- **App code.**'), ['no dfw command and no gate', '`dfw handoff`', "project's own process", '`dfw phase verify`']);
  assert.match(s, /Not covered here/);
  assert.match(s, /ask the user which way to go before you run a command/);
  assert.doesNotMatch(s, /`dfw mode [<\w]/, 'the section runs no mode switch');

  inOrder(line(section(read('references/phase-review.md'), 'Approval (gate G2)'), '5. Next:'), [
    '`dfw phase done`',
    'handoff',
    '`dfw phase verify`',
  ]);
});

test('texts: small work in an approved project runs on open screens, and the mode stays', () => {
  const s = section(read('references/modes.md'), 'A new request in a project that already has a workflow');
  const rows = s.split('\n').filter((l) => /^ {2}\| (`quick`|`refine`|the change is in the app)/.test(l));
  assert.equal(rows.length, 3);
  for (const row of rows.slice(0, 2)) inOrder(row, ['`dfw reopen --screens <id>', '--reason', 'G2']);
  inOrder(rows[2], ['`--catch-up`', 'The app was changed first']);
  inOrder(line(s, '- **Small work:'), ['whatever the mode is', 'the mode stays', "user's yes"]);
});

test('texts: a design that catches up is asked for, shown and approved', () => {
  const s = section(read('references/phase-review.md'), 'The app was changed first');
  inOrder(s, [
    'Ask in chat before you open anything',
    'dfw reopen --screens <id>[,<id>] --catch-up --reason',
    'dfw shoot --url <page>',
    'mended in the code, never drawn',
    'it is no proof',
    'the app beside the redrawn page at every breakpoint',
    'what nobody saw',
    'dfw approve G2 --note',
    'the drawn pages, not the app',
    'dfw verify --screens <id> --url',
  ]);
});

test('texts: the modes that waive DS say what happens to the design system', () => {
  const modes = read('references/modes.md');
  const s = section(modes, 'Design system step when DS is waived');
  assert.match(s, /`DS=approved`/);
  assert.match(s, /`design\/approved\/`/);
  assert.match(s, /`dfw system init`/, 'what dfw wrote on its own is no approved system');
  const reduced = line(s, '- **None, `ui-refinement`:**');
  inOrder(reduced, [
    'design/system/extracted.tokens.json',
    'cannot be run',
    'design/tokens/tokens.json',
    'app-shell',
    '?page=system',
    'G2 note',
  ]);
  const quick = line(s, '- **None, `quick-change`:**');
  inOrder(quick, ['stop', '`ui-refinement`']);
  assert.match(line(modes, '| quick-change |'), /every token or master that changed/);
  // An audit must not recommend a mode that would stop at once.
  const report = line(read('references/phase-review.md'), '3. Deliver a report');
  assert.match(report, /quick-change only when the project has an approved design system/);

  const modeList = line(read('SKILL.md'), '- `new` -> design');
  inOrder(modeList, ['`quick` with no workflow', 'no approved design system', '`refine`', 'before `dfw init`']);
});

test('texts: parallel builders start from a complete manifest', () => {
  const guide = read('references/phase-concepts-parallel.md');
  assert.match(read('references/phase-concepts.md'), /`references\/phase-concepts-parallel\.md`/);
  const before = section(guide, 'Before you start the builders');
  inOrder(before, ['design/design.json', '`variants`', 'missing master']);
  inOrder(before, ['`manifest-file-missing`', 'expected', 'never remove the entries', 'still writing', 'to the builder']);
  const after = section(guide, 'After they return');
  assert.match(after, /design\/system\/components\//);
  assert.match(after, /`dfw lint`/);
  assert.match(after, /`dfw layout check --screen <[^>]+> --states`/);
  assert.doesNotMatch(guide, /--changed/, "a builder's own check can leave --changed with nothing to render");

  const builder = read('agents/screen-builder.md');
  inOrder(line(builder, '5. Check as you go'), [
    '`dfw layout check --screen <id> --states --no-system`',
    '`0 render(s)`',
    '`could not render`',
    '`Layout check unavailable`',
    'not verified',
  ]);
  assert.match(line(builder, 'Report (short)'), /not verified/);
});

test('texts: one skill budget, and every phase fits it', () => {
  const budget = line(read('SKILL.md'), '- **Skill load budget per phase:**');
  assert.match(budget, /at most one lead \+ at most two supporting skills/);
  assert.match(budget, /subagent's skills count in its own file/);

  const swap = /place of one support/;
  const concepts = line(read('references/phase-concepts.md'), 'Skills (budget)');
  assert.match(concepts, swap);
  assert.match(line(read('references/phase-discovery.md'), '5. **Domain research.**'), swap);
  assert.match(line(read('references/quality-rubric.md'), '5. Optional third opinion'), swap);

  const discovery = line(read('references/phase-discovery.md'), 'Skills');
  assert.match(discovery, /lead `ux-research:user-research`/);
  assert.match(discovery, /support[^.]*`ux-research:research-synthesis`/i);
  assert.match(read('references/phase-direction.md'), /^- Lead: none in the main thread/m);
});

test('texts: nothing asks for the phases, the gate or the modes 0.7.0 removed', () => {
  const gone = /\bG3\b|phase (stack|implement)\b|new-product|design-only|implement-approved/;
  const files = [...guideFiles().map((f) => [f, read(f)]), ['handoff.md', readRepo('core/templates/handoff.md')]];
  assert.deepEqual(
    files.filter(([, text]) => gone.test(text)).map(([f]) => f),
    [],
  );
  // The question comes before the command that adds the dependency.
  inOrder(line(read('references/phase-verify.md'), '3. Live review'), ['`dfw inspector setup`', 'ask', '`dfw inspector setup --write`']);
});

test('texts: a refusal and an exception have a next step', () => {
  const skill = read('SKILL.md');
  const exit = line(read('references/phase-discovery.md'), '8. **Exit check.**');
  inOrder(exit, ['roles', 'workflows', 'business rules', 'data extremes', 'platforms', 'brand inputs', '"Assumptions"']);
  assert.match(line(skill, '| discovery |'), /exit check/);

  const direction = read('references/phase-direction.md');
  assert.match(line(direction, '7. **Draw each idea'), /one exception to "design system before screens"/);
  assert.match(line(skill, '- **Design system before screens.**'), /`references\/phase-direction\.md` step 7/);
  const present = line(direction, '8. **Present the ideas**');
  assert.match(present, /director's briefs/);
  inOrder(line(direction, '- **One:** `dfw idea choose'), ['recorded as a decision', 'in no check', '`--prune` deletes them', 'not G1']);
  inOrder(line(direction, '- **Other ones, or none of them:**'), ['dfw idea drop', 'step 3', 'dfw idea open']);
  // The idea comes first, its themes after it, and G1 is the user's word on both.
  inOrder(direction, [
    'dfw idea add',
    'dfw idea choose',
    'dfw system options',
    'dfw system choose',
    'in their own words in chat',
    'dfw approve G1',
  ]);
  const redirect = line(direction, '- **The user rejects them all:**');
  inOrder(redirect, ['dfw decide --level 1 --topic direction', 'step 9', 'dfw system options <new ids>', 'not `dfw system init`', 'no G1']);

  // A stack the user names limits the design; recording it moves nothing.
  const named = line(skill, '- **Never choose the frontend stack silently.**');
  inOrder(named, ['`dfw stack set`', 'no gate and no phase', 'PRODUCT.md']);
});

test('texts: review-only says the same in its three places', () => {
  const modesRow = line(read('references/modes.md'), '| review-only |');
  const audit = section(read('references/phase-review.md'), 'Audit (review-only mode)');
  for (const text of [modesRow, audit])
    inOrder(text, ['dfw init', '`PRODUCT.md`', '`DESIGN.md`', '`design/`', 'only under `.dfw/`', '`.impeccable/`']);
  assert.match(read('agents/visual-reviewer.md'), /`\.impeccable\/`/);
});

test('texts: the skeleton, the target size and the handoff point at what exists', () => {
  const format = line(read('references/phase-concepts.md'), 'Format:');
  assert.match(format, /full example[^.]*`references\/design-format-screens\.md`/i);
  assert.match(format, /`dfw screen add`[^.]*only for a screen not in the manifest yet/);
  assert.match(read('references/design-format-screens.md'), /<dfw-head><\/dfw-head>/);

  inOrder(line(read('agents/visual-reviewer.md'), '5. Accessibility floor'), ['24x24', '44px']);

  const handoff = line(section(read('references/phase-review.md'), 'Approval (gate G2)'), '4. `dfw handoff`');
  assert.doesNotMatch(handoff, /component mapping/);
  assert.match(handoff, /mapping to whoever implements/);
  assert.match(handoff, /"For the implementation"/);
  const template = readRepo('core/templates/handoff.md');
  const mapping = section(template, '8. For the implementation');
  inOrder(mapping, ['Map each design component', 'No raw values', 'ask the user', '`dfw verify --screens']);
});

test('texts: the Flutter guide has each part a web design needs a translation for', () => {
  const page = fs.readFileSync(path.join(REPO, 'core/workflow/stacks/flutter.md'), 'utf8');
  for (const part of [
    'Tokens',
    'Colors',
    'Text',
    'Layout',
    'Breakpoints',
    'Safe areas',
    'Components and states',
    'Assets and fonts',
    'Accessibility',
    'Motion',
    'What CSS has and Flutter has not',
  ])
    assert.ok(page.includes(`- **${part}:**`), part);
  // The library is the project's choice: the guide names both imports of Material and adds no package by itself.
  assert.match(page, /package:material_ui\/material_ui\.dart/);
  assert.match(page, /package:flutter\/material\.dart/);
  // Since when: the reader's SDK decides which of them works.
  assert.match(page, /deprecated (there )?since Flutter 3\.50/);
  assert.match(page, /need Flutter 3\.47/);
  assert.match(page, /`MediaQuery\.reduceMotionOf` \(iOS; Flutter 3\.50/);
});

test('texts: the language is taken from what the user writes, said once and asked only when unclear', () => {
  const s = line(section(read('SKILL.md'), '0. Every invocation, in order'), '1. **Language');
  inOrder(s, [
    'dfw lang status',
    'the language the user writes in and do not ask',
    '`dfw lang set <code> --session <id>`',
    'say in one line',
    'name another one',
    'Only when their words do not show one',
    'ask once',
  ]);
});

test('texts: a project in another folder is named with --root', () => {
  inOrder(line(section(read('SKILL.md'), '0. Every invocation, in order'), '2. **State.'), [
    'not the folder you stand in',
    '`--root <path of the project>`',
  ]);
});
