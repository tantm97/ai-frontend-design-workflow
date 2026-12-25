// The build, validation and maintenance scripts (scripts/): the leftover check, vendored
// knowledge, overlays applied to Impeccable, the upstream bot, and the workflow and README texts
// they guard. The dfw plugin folder and its marketplaces: plugin-layout.test.mjs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import {
  leftoverCheck,
  trackedToolingCheck,
  workflowPipeCheck,
  staticLinuxCheck,
  supplyChainCheck,
  STATIC_LINUX_STEP,
  WORKFLOWS_DIR,
} from '../../scripts/lib/checks.mjs';
import { syncVersions, versionMismatch } from '../../scripts/lib/version.mjs';
import {
  checkSteps,
  notRunReason,
  skippedBecause,
  summary,
  WINDOWS_TARGET,
  NO_OP_CC,
  MUSL_TARGET,
  MUSL_CC,
  CARGO_DENY,
} from '../../scripts/lib/check-steps.mjs';
import { outputOf } from '../../scripts/lib/no-op-cc.mjs';
import {
  blockedTitle,
  proposeOutcome,
  issueExists,
  findReport,
  prState,
  preflight,
  reason,
  remoteHead,
  branchPlan,
  prNotPermitted,
  runAll,
  failureSummary,
  proposeOne,
  APPLY_PATHS,
  EXEC_OPTS,
  PR_SETTING,
  SETTING_ISSUE_TITLE,
} from '../../scripts/ci-upstream.mjs';
import { getHost, pluginUpdateSteps } from '../../scripts/lib/host.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const tmp = (p) => fs.mkdtempSync(path.join(os.tmpdir(), p));
const write = (file, text, mode) => {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text, mode ? { mode } : undefined);
  return file;
};

test('knowledge: vendored file keeps the upstream text byte for byte between markers', async () => {
  const { wrap, unwrap } = await import('../../scripts/knowledge.mjs');
  const body = '# Rules\n- MUST: x ≥ 24px …\n';
  const text = wrap(
    { repo: 'o/r', commit: 'a'.repeat(40), path: 'AGENTS.md', license: 'MIT', title: 'T', usage: 'U' },
    body,
    'MIT License\n...',
  );
  assert.equal(unwrap(text), body);
  assert.match(text, /## License \(MIT/);
  const reg = JSON.parse(fs.readFileSync(path.join(REPO, 'registry', 'skills.json'), 'utf8'));
  for (const k of reg.knowledge) assert.match(k.commit, /^[0-9a-f]{40}$/);
});

test('knowledge: parts split the upstream text at its sections and join back byte for byte', async () => {
  const { splitParts, joinParts } = await import('../../scripts/knowledge.mjs');
  const body = 'Intro.\n\n## A\n- a\n\n## B\n- b\n\n## C\n- c\n';
  const k = {
    id: 'x',
    sections: ['A', 'B', 'C'],
    parts: [{ sections: ['A', 'C'] }, { sections: ['B'] }],
  };
  const parts = splitParts(k, body);
  assert.equal(parts[0].body, 'Intro.\n\n## A\n- a\n\n## C\n- c\n');
  assert.equal(parts[1].body, '## B\n- b\n\n');
  assert.equal(
    joinParts(
      k,
      parts.map((p) => p.body),
    ),
    body,
  );
  assert.equal(joinParts(k, [parts[0].body, 'Stray.\n' + parts[1].body]), null, 'text before a later part is refused');
  assert.equal(joinParts(k, [parts[0].body, '']), null, 'a missing section is refused');
  assert.throws(() => splitParts({ ...k, sections: ['A', 'B'] }, body), /upstream sections are now A, B, C/);
  assert.throws(() => splitParts({ ...k, parts: [{ sections: ['A', 'B'] }] }, body), /exactly one part/);
});

test('overlay: the hooks reference is a short "not available" note and context is bounded', () => {
  const skillDir = path.join(REPO, 'plugins/impeccable/skills/impeccable');
  const hooks = fs.readFileSync(path.join(skillDir, 'reference/hooks.md'), 'utf8');
  assert.ok(hooks.length < 1500, 'short note, not the upstream guide');
  assert.match(hooks, /not available under dfw-marketplace and must not be enabled/);
  assert.doesNotMatch(hooks, /hooks on\b|settings\.local\.json|<skill-base-dir>/);
  const skillMd = fs.readFileSync(path.join(skillDir, 'SKILL.md'), 'utf8');
  assert.match(skillMd, /^\*\*Hooks:\*\* not available in dfw-marketplace and must not be enabled\./m);
  assert.match(skillMd, /^\*\*Pin \/ Unpin:\*\* not available in dfw-marketplace and must not be run/m);
  const setup = skillMd.split('\n').find((l) => l.startsWith('1. Run `"${CLAUDE_SKILL_DIR}/scripts/impeccable" context`'));
  assert.match(
    setup,
    /run `context` only through this launcher with its defaults.*never run it with that variable unset or changed, or with hooks enabled/,
  );
  assert.match(
    fs.readFileSync(path.join(skillDir, 'reference/doctor.md'), 'utf8'),
    /any finding about the design hook: report it and do not repair it/,
  );
});

test('checks: Impeccable text that tells how to enable hooks fails validation; the repo has none', () => {
  const root = tmp('dfw-left-');
  const ref = path.join(root, 'impeccable', 'skills', 'impeccable', 'reference');
  write(
    path.join(ref, 'ok.md'),
    '**Hooks:** not available in dfw-marketplace. Never run `hooks on`.\nWhen the design hook is active it already enforces the checks.\n',
  );
  assert.deepEqual(leftoverCheck({ pluginsRoot: root }), []);
  // Lines quoted from the upstream hooks reference.
  write(path.join(ref, 'hooks.md'), '# /impeccable hooks\n\nstatus says so and gives `impeccable hooks on` as the repair command.\n');
  write(path.join(ref, 'admin.md'), 'Invoke the admin script:\n\n   "<skill-base-dir>/scripts/impeccable" hooks <action> [args...]\n');
  const errs = leftoverCheck({ pluginsRoot: root });
  assert.deepEqual(errs, [
    'impeccable/skills/impeccable/reference/admin.md:3: instructions to enable Impeccable hooks shipped (replace them in overlays/impeccable.json).',
    'impeccable/skills/impeccable/reference/hooks.md:3: instructions to enable Impeccable hooks shipped (replace them in overlays/impeccable.json).',
  ]);
  // Other plugins may talk about hooks of their own (React hooks on a component, ...).
  write(path.join(root, 'other', 'skills', 's', 'a.md'), 'Use hooks on the client only.\n');
  assert.equal(leftoverCheck({ pluginsRoot: root }).length, 2);
  assert.deepEqual(leftoverCheck(), []);
});

test('texts: R9 names generate-image, shape is planning only, the reviewer says what it writes, README lists what remains', () => {
  const read = (rel) => fs.readFileSync(path.join(REPO, rel), 'utf8');
  const conflicts = read('core/workflow/policies/conflicts.md');
  const r9 = conflicts.split('\n').find((l) => l.includes('no paid APIs by default'));
  assert.match(r9, /Impeccable `generate-image`/);
  assert.doesNotMatch(r9, /Impeccable `generate` /);
  const r3 = conflicts.slice(conflicts.indexOf('## R3.'), conflicts.indexOf('## R4.'));
  assert.match(r3, /`shape` is allowed for UX planning only/);
  assert.doesNotMatch(r3, /`\/impeccable shape` \/ concept seed/);
  assert.match(
    read('core/workflow/references/phase-discovery.md'),
    /`shape` command for UX planning of a single feature \(planning only: stop before its design-direction phase/,
  );

  const reviewer = read('core/workflow/agents/visual-reviewer.md');
  assert.doesNotMatch(reviewer, /read-only/i);
  assert.match(reviewer, /never edits design or code/);
  assert.match(reviewer, /records Impeccable `critique`\/`audit` save under `\.impeccable\/`/);
  assert.doesNotMatch(read('core/workflow/SKILL.md'), /visual-reviewer.*\(read-only\)/);

  const readme = read('README.md');
  assert.doesNotMatch(readme, /Two calls remain/);
  for (const host of [
    'api/roll',
    'api/commands',
    'api/version',
    'api/chosen',
    'api.openai.com',
    'fonts.googleapis.com',
    'api.impeccable.style',
  ])
    assert.ok(readme.includes(host), `README lists ${host}`);
  assert.match(readme, /"Observed" means seen at runtime.*"read" means/);
  assert.match(readme, /impeccable\.allowUnverifiedEngine true --global/);
  assert.doesNotMatch(readme, /\]\(\.?\/?docs\//, 'README has no links into docs/');
});

test('checks: built plugins with <skill-dir> or a hook installer are errors; the repo has none', () => {
  const root = tmp('dfw-left-');
  fs.mkdirSync(path.join(root, 'p', 'skills', 's', 'scripts'), { recursive: true });
  fs.writeFileSync(path.join(root, 'p', 'skills', 's', 'ok.md'), 'Run node ${CLAUDE_SKILL_DIR}/scripts/x.mjs\n');
  assert.deepEqual(leftoverCheck({ pluginsRoot: root }), []);
  fs.writeFileSync(path.join(root, 'p', 'skills', 's', 'ref.md'), 'a\nnode <skill-dir>/scripts/x.mjs\n');
  fs.writeFileSync(path.join(root, 'p', 'skills', 's', 'scripts', 'install-hook.mjs'), '');
  const errs = leftoverCheck({ pluginsRoot: root });
  assert.equal(errs.length, 2);
  assert.ok(errs.some((e) => e.startsWith('p/skills/s/ref.md:2: unresolved <skill-dir>')));
  assert.ok(errs.some((e) => e.startsWith('p/skills/s/scripts/install-hook.mjs: upstream hook installer')));
  assert.deepEqual(leftoverCheck(), []);
});

test('upstream bot: propose outcomes, one blocked issue per commit, missing report', () => {
  assert.equal(proposeOutcome(null), 'ready');
  assert.equal(proposeOutcome({ status: 2 }), 'blocked');
  assert.equal(proposeOutcome({ status: 1 }), 'failed');
  assert.equal(proposeOutcome(new Error('spawn ENOENT')), 'failed');
  const title = blockedTitle({ id: 'hallmark', pinned: 'a'.repeat(40), latest: 'b'.repeat(40) });
  assert.equal(title, 'Upstream update blocked: hallmark aaaaaaa -> bbbbbbb');
  let seen;
  const gh = (out) => (cmd, args) => ((seen = [cmd, ...args]), out);
  assert.equal(issueExists(title, gh(`${title}\n`)), true);
  assert.deepEqual(seen.slice(0, 3), ['gh', 'issue', 'list']);
  assert.ok(seen.includes('open'));
  assert.equal(issueExists(title, gh('Upstream update blocked: hallmark aaaaaaa -> ccccccc')), false); // fuzzy search hit
  assert.equal(issueExists(title, gh('')), false);
  const root = tmp('dfw-rep-');
  assert.equal(findReport('hallmark', 'b'.repeat(40), root), null);
  fs.mkdirSync(path.join(root, 'reports', 'proposals'), { recursive: true });
  for (const d of ['2026-11-01', '2026-11-08']) fs.writeFileSync(path.join(root, 'reports', 'proposals', `${d}-hallmark-bbbbbbb.md`), '');
  assert.equal(findReport('hallmark', 'b'.repeat(40), root), path.join('reports', 'proposals', '2026-11-08-hallmark-bbbbbbb.md'));
});

/**
 * A fake of the bot's world for proposeOne: no network, no git. `on` maps the start of a command
 * line to its output (a string) or to a function that may throw; every command line is recorded.
 */
function botWorld(on = {}, { report = true } = {}) {
  const root = tmp('dfw-bot-');
  const calls = [];
  const answer = (line) => {
    calls.push(line);
    const key = Object.keys(on).find((k) => line.startsWith(k));
    const hit = key ? on[key] : '';
    return typeof hit === 'function' ? hit(line) : hit;
  };
  const ctx = {
    root,
    base: 'main',
    dry: false,
    prDenied: false,
    run: (cmd, args) => answer([cmd, ...args].join(' ')),
    node: (...a) => {
      const out = answer(['node', ...a].join(' '));
      if (report && a[1] === 'propose') {
        fs.mkdirSync(path.join(root, 'reports', 'proposals'), { recursive: true });
        for (const ext of ['md', 'json'])
          fs.writeFileSync(path.join(root, 'reports', 'proposals', `2026-12-07-${a[2]}-${a[4].slice(0, 7)}.${ext}`), '');
      }
      return out;
    },
  };
  return { ctx, calls, ran: (start) => calls.filter((c) => c.startsWith(start)) };
}
const failWith = (stderr) => () => {
  throw Object.assign(new Error('Command failed'), { stderr, status: 1 });
};
const DENIED =
  'pull request create failed: GraphQL: GitHub Actions is not permitted to create or approve pull requests (createPullRequest)\n';
const skill = (id, c = 'b') => ({ id, pinned: 'a'.repeat(40), latest: c.repeat(40) });

test('upstream bot: one skill that fails does not stop the others, and the summary names it', () => {
  const seen = [];
  const errors = [];
  const failed = runAll(
    [skill('one'), skill('two'), skill('three')],
    (u) => {
      seen.push(u.id);
      if (u.id === 'one') throw Object.assign(new Error('Command failed: gh pr create'), { stderr: 'first line\nGraphQL: refused\n' });
    },
    { error: (m) => errors.push(m) },
  );
  assert.deepEqual(seen, ['one', 'two', 'three']);
  assert.deepEqual(failed, [{ id: 'one', why: 'first line | GraphQL: refused' }]);
  assert.match(errors[0], /^one: FAILED: /);
  const text = failureSummary(failed, 3);
  assert.match(text, /^upstream-check: 1 of 3 update\(s\) failed\.\n- one: first line \| GraphQL: refused$/);
  assert.ok(failureSummary(failed, 3, true).includes(PR_SETTING));
  // A hung git or gh call fails its skill at the deadline; without one it would hold the whole job.
  assert.equal(EXEC_OPTS.timeout, 15 * 60 * 1000);
});

test('upstream bot: "already proposed" is an open pull request, not a branch on origin', () => {
  let seen;
  const gh = (out) => (cmd, args) => ((seen = [cmd, ...args]), out);
  assert.equal(prState('upstream/x-bbbbbbb', gh('[{"state":"OPEN","isCrossRepository":false}]')), 'open');
  assert.deepEqual(seen.slice(0, 5), ['gh', 'pr', 'list', '--head', 'upstream/x-bbbbbbb']);
  assert.equal(seen[seen.indexOf('--state') + 1], 'all');
  assert.equal(prState('b', gh('[{"state":"CLOSED","isCrossRepository":false},{"state":"MERGED","isCrossRepository":false}]')), 'closed');
  assert.equal(prState('b', gh('[]')), 'none');
  assert.equal(prState('b', gh('')), 'none');
  assert.equal(prState('b', gh('[{"state":"OPEN","isCrossRepository":true}]')), 'none'); // a fork's branch of the same name
  // Only the exact ref counts: ls-remote also lists refs that end with the name.
  const refs = 'dead\trefs/heads/foo/upstream/x-bbbbbbb\nc0ffee\trefs/heads/upstream/x-bbbbbbb';
  assert.equal(remoteHead('upstream/x-bbbbbbb', gh(refs)), 'c0ffee');
  assert.equal(seen.at(-1), 'refs/heads/upstream/x-bbbbbbb');
  assert.equal(remoteHead('upstream/x-bbbbbbb', gh('dead\trefs/heads/foo/upstream/x-bbbbbbb')), '');
  assert.equal(remoteHead('upstream/x-bbbbbbb', gh('')), '');
  assert.equal(branchPlan('open', true), 'proposed');
  assert.equal(branchPlan('closed', true), 'declined');
  assert.equal(branchPlan('closed', false), 'declined');
  assert.equal(branchPlan('none', true), 'rebuild');
  assert.equal(branchPlan('none', false), 'create');

  // An open PR: nothing is proposed, built or pushed.
  const open = botWorld({
    'git ls-remote': 'c0ffee\trefs/heads/upstream/x-bbbbbbb',
    'gh pr list': '[{"state":"OPEN","isCrossRepository":false}]',
  });
  assert.equal(proposeOne(skill('x'), open.ctx), 'proposed');
  assert.deepEqual(open.ran('node'), []);
  assert.deepEqual(open.ran('git push'), []);

  // A branch without a PR (a failed earlier run): built again and pushed over that exact commit.
  const orphan = botWorld({ 'git ls-remote': 'c0ffee\trefs/heads/upstream/x-bbbbbbb', 'gh pr list': '[]' });
  assert.equal(proposeOne(skill('x'), orphan.ctx), 'opened');
  assert.deepEqual(orphan.ran('git push'), [
    'git push -q --force-with-lease=refs/heads/upstream/x-bbbbbbb:c0ffee origin HEAD:refs/heads/upstream/x-bbbbbbb',
  ]);
  assert.equal(orphan.ran('gh pr create').length, 1);

  // No branch: a plain push, never a forced one.
  const fresh = botWorld({ 'gh pr list': '[]' });
  assert.equal(proposeOne(skill('x'), fresh.ctx), 'opened');
  assert.deepEqual(fresh.ran('git push'), ['git push -q origin HEAD:refs/heads/upstream/x-bbbbbbb']);
});

test('upstream bot: a refused pull request names the repository setting, removes its branch and opens one issue', () => {
  assert.equal(prNotPermitted({ stderr: DENIED }), true);
  assert.equal(prNotPermitted({ stderr: 'pull request create failed: GraphQL: No commits between main and x' }), false);
  assert.equal(prNotPermitted(null), false);
  assert.match(PR_SETTING, /Settings -> Actions -> General .*"Allow GitHub Actions to create and approve pull requests"/);

  const w = botWorld({ 'gh pr list': '[]', 'gh pr create': failWith(DENIED) });
  assert.throws(
    () => proposeOne(skill('x'), w.ctx),
    (e) => e.message.includes(PR_SETTING) && !e.message.includes('still on origin'),
  );
  assert.equal(w.ctx.prDenied, true);
  assert.deepEqual(w.ran('git push -q origin --delete'), ['git push -q origin --delete upstream/x-bbbbbbb']);
  const issue = w.ran('gh issue create');
  assert.equal(issue.length, 1);
  assert.ok(issue[0].includes(`--title ${SETTING_ISSUE_TITLE}`) && issue[0].includes(PR_SETTING));
  assert.deepEqual(w.ran('gh workflow run'), []);
  assert.equal(w.calls.at(-2), 'git checkout -q -f main'); // the checkout is put back for the next skill

  // The next skill in the same run: no push that would only be deleted again, still a failure.
  const before = w.calls.length;
  assert.throws(
    () => proposeOne(skill('y'), w.ctx),
    (e) => e.message.includes(PR_SETTING),
  );
  assert.deepEqual(
    w.calls.slice(before).filter((c) => /^git (push|commit)|^gh (pr create|issue create)/.test(c)),
    [],
  );

  // The reply was lost but GitHub opened the PR: the branch stays (deleting it would close the PR) and the skill is proposed.
  let lists = 0;
  const late = botWorld({
    'gh pr list': () => (lists++ ? '[{"state":"OPEN","isCrossRepository":false}]' : '[]'),
    'gh pr create': failWith('HTTP 502\n'),
  });
  assert.equal(proposeOne(skill('x'), late.ctx), 'opened');
  assert.deepEqual(late.ran('git push -q origin --delete'), []);
  assert.equal(late.ran('gh workflow run').length, 1);
  // Any other failure, whatever the PR list says or fails to say: the branch is never deleted on a guess
  // (GitHub may have opened the PR and not list it yet); the next run finds the PR or rebuilds the branch.
  for (const list of [() => '[]', () => '[{"state":"CLOSED","isCrossRepository":false}]', failWith('HTTP 503\n')]) {
    lists = 0;
    const w2 = botWorld({ 'gh pr list': (line) => (lists++ ? list(line) : '[]'), 'gh pr create': failWith('HTTP 502\n') });
    assert.throws(
      () => proposeOne(skill('x'), w2.ctx),
      (e) => /HTTP 502.*upstream\/x-bbbbbbb is still on origin/.test(e.message) && !e.message.includes('Allow GitHub Actions'),
    );
    assert.deepEqual(w2.ran('git push -q origin --delete'), []);
    assert.deepEqual(w2.ran('gh issue create'), []);
    assert.equal(w2.ctx.prDenied, false);
  }
  // Refused by the setting, and the branch could not be removed: the message names it.
  const stuck = botWorld({
    'gh pr list': '[]',
    'gh pr create': failWith(DENIED),
    'git push -q origin --delete': failWith('remote: denied\n'),
  });
  assert.throws(() => proposeOne(skill('x'), stuck.ctx), /Allow GitHub Actions.*upstream\/x-bbbbbbb is still on origin.*remote: denied/);

  // The issue is opened once: an open one with this title is enough.
  const again = botWorld({ 'gh pr list': '[]', 'gh pr create': failWith(DENIED), 'gh issue list': `${SETTING_ISSUE_TITLE}\n` });
  assert.throws(() => proposeOne(skill('x'), again.ctx));
  assert.deepEqual(again.ran('gh issue create'), []);
});

test('upstream bot: commits the named paths only, and stops when the update changed anything else', () => {
  const w = botWorld({ 'gh pr list': '[]' });
  assert.equal(proposeOne(skill('x'), w.ctx), 'opened');
  const report = path.join('reports', 'proposals', '2026-12-07-x-bbbbbbb');
  assert.deepEqual(w.ran('git add'), [`git add -- ${[...APPLY_PATHS, `${report}.md`, `${report}.json`].join(' ')}`]);
  assert.ok(APPLY_PATHS.every((p) => p !== '.' && !p.startsWith('-') && !p.includes('*')));
  assert.ok(w.calls.indexOf('git commit -q -m chore(skills): update x to bbbbbbb\n\nProposal report: ' + `${report}.md`) > 0);

  const stray = botWorld({ 'gh pr list': '[]', 'git ls-files --others': 'core/new-file.txt\n' });
  assert.throws(() => proposeOne(skill('x'), stray.ctx), /does not commit .*core\/new-file\.txt/);
  const edited = botWorld({ 'gh pr list': '[]', 'git diff --name-only': 'core/manifest.json\n' });
  assert.throws(() => proposeOne(skill('x'), edited.ctx), /does not commit .*core\/manifest\.json/);
  assert.deepEqual(edited.ran('git commit'), []);
  assert.deepEqual(stray.ran('git commit'), []);
  assert.deepEqual(stray.ran('git push'), []);
});

test('upstream bot: a failed proposal or build is an error for that skill and leaves the checkout on the base', () => {
  const noReport = botWorld({ 'gh pr list': '[]' }, { report: false });
  assert.throws(() => proposeOne(skill('x'), noReport.ctx), /proposal failed: no report written/);
  const crash = botWorld({ 'gh pr list': '[]', 'node scripts/skills.mjs propose': failWith('fetch failed\n') });
  assert.throws(() => proposeOne(skill('x'), crash.ctx), /proposal failed: fetch failed/);
  const build = botWorld({
    'gh pr list': '[]',
    'node scripts/skills.mjs apply': failWith('Validation failed; lock restored to aaaaaaa.\n'),
  });
  assert.deepEqual(
    runAll([skill('x')], (u) => proposeOne(u, build.ctx), { error() {} }),
    [{ id: 'x', why: 'Validation failed; lock restored to aaaaaaa.' }],
  );
  for (const w of [noReport, crash, build]) {
    assert.deepEqual(w.ran('git push'), []);
    assert.deepEqual(w.calls.slice(-2), ['git checkout -q -f main', 'git clean -q -fd']);
  }
  // The reset between skills is safe only on a clean tree with a branch checked out: a real run refuses otherwise.
  const tree = (out) => (cmd, args) => (assert.deepEqual([cmd, ...args], ['git', 'status', '--porcelain']), out);
  assert.match(preflight('main', false, tree('?? notes.txt')), /working tree has changes/);
  assert.match(preflight('HEAD', false, tree('')), /detached HEAD/);
  assert.equal(preflight('main', false, tree('')), '');
  assert.equal(preflight('HEAD', true, tree('?? notes.txt')), '');
  // The cause of a failed command, not git's hints; stdout when stderr is empty.
  assert.equal(
    reason({
      stderr: ' ! [rejected] HEAD -> x (fetch first)\nerror: failed to push some refs\nhint: Updates were rejected\nhint: See the note\n',
    }),
    '! [rejected] HEAD -> x (fetch first) | error: failed to push some refs',
  );
  assert.equal(
    reason({ stderr: '', stdout: 'nothing to commit, working tree clean\n', message: 'Command failed: git commit' }),
    'nothing to commit, working tree clean',
  );
  assert.equal(reason(new Error('spawn ENOENT')), 'spawn ENOENT');
  // A real run stops when it cannot tell whether a PR exists; a dry run reports without gh.
  const noGh = botWorld({ 'gh pr list': failWith('gh: not logged in\n') });
  assert.throws(() => proposeOne(skill('x'), noGh.ctx));
  assert.deepEqual(noGh.ran('node'), []);
  noGh.ctx.dry = true;
  assert.equal(proposeOne(skill('x'), noGh.ctx), 'ready');
  assert.deepEqual(noGh.ran('git push'), []);
  // Blocked: an issue with the report, once per upstream commit; no branch.
  const blocked = botWorld({ 'gh pr list': '[]', 'node scripts/skills.mjs propose': failWith('blocking') });
  blocked.ctx.node = (
    (inner) =>
    (...a) => {
      try {
        return inner(...a);
      } catch (e) {
        fs.mkdirSync(path.join(blocked.ctx.root, 'reports', 'proposals'), { recursive: true });
        fs.writeFileSync(path.join(blocked.ctx.root, 'reports', 'proposals', '2026-12-07-x-bbbbbbb.md'), '');
        throw Object.assign(e, { status: 2 });
      }
    }
  )(blocked.ctx.node);
  assert.equal(proposeOne(skill('x'), blocked.ctx), 'blocked');
  assert.equal(blocked.ran('gh issue create --title Upstream update blocked: x aaaaaaa -> bbbbbbb').length, 1);
  assert.deepEqual(blocked.ran('git push'), []);
});

/** A folder with the files that carry the release version, all at 1.2.3. */
function versionFiles() {
  const root = tmp('dfw-versions-');
  const files = {
    'native/Cargo.toml':
      '# a note\n[package]\nname = "dfw"\nversion = "1.2.3"\nedition = "2021"\n\n[dependencies]\nserde = { version = "1.2.3" }\n',
    'native/Cargo.lock':
      'version = 4\n\n[[package]]\nname = "aa"\nversion = "1.2.3"\n\n[[package]]\nname = "dfw"\nversion = "1.2.3"\ndependencies = [\n "aa",\n]\n',
    'core/manifest.json': '{\n  "name": "dfw",\n  "version": "1.2.3",\n  "dependencies": [{ "version": "1.2.3" }]\n}\n',
    'package.json': '{\n  "version": "1.2.3",\n  "private": true\n}\n',
    'package-lock.json':
      '{\n  "name": "x",\n  "version": "1.2.3",\n  "packages": {\n    "": {\n      "name": "x",\n      "version": "1.2.3"\n    },\n    "node_modules/a": {\n      "version": "1.2.3"\n    }\n  }\n}\n',
  };
  for (const [rel, text] of Object.entries(files)) write(path.join(root, rel), text);
  return { root, files };
}

test('versions: npm run build writes the version of native/Cargo.toml into the other files and nothing else', () => {
  const { root, files } = versionFiles();
  assert.equal(versionMismatch(root), null);
  assert.deepEqual(syncVersions(root), []);
  const raised = files['native/Cargo.toml'].replace('version = "1.2.3"', 'version = "1.10.0-rc.1"');
  write(path.join(root, 'native/Cargo.toml'), raised);
  assert.match(
    versionMismatch(root),
    /^versions differ from native\/Cargo\.toml 1\.10\.0-rc\.1: native\/Cargo\.lock \(dfw\) 1\.2\.3, core\/manifest\.json 1\.2\.3, package\.json 1\.2\.3, package-lock\.json 1\.2\.3, package-lock\.json \(packages\[""\]\) 1\.2\.3\. Run npm run build/,
  );
  const others = Object.keys(files).filter((f) => f !== 'native/Cargo.toml');
  assert.deepEqual(syncVersions(root), others);
  assert.equal(versionMismatch(root), null);
  assert.equal(fs.readFileSync(path.join(root, 'native/Cargo.toml'), 'utf8'), raised);
  for (const file of others) {
    const before = files[file].split('\n');
    const after = fs.readFileSync(path.join(root, file), 'utf8').split('\n');
    const changed = after.flatMap((line, i) => (line === before[i] ? [] : [line]));
    assert.equal(changed.length, file === 'package-lock.json' ? 2 : 1, file);
    assert.ok(
      changed.every((line) => line.includes('1.10.0-rc.1')),
      file,
    );
  }
  assert.doesNotThrow(() => JSON.parse(fs.readFileSync(path.join(root, 'package-lock.json'), 'utf8')));
});

test('versions: one file with another version is named; a file without one is an error, and nothing is written', () => {
  const { root, files } = versionFiles();
  write(path.join(root, 'package.json'), files['package.json'].replace('1.2.3', '1.2.2'));
  assert.match(versionMismatch(root), /: package\.json 1\.2\.2\. Run npm run build/);
  write(path.join(root, 'package-lock.json'), '{\n  "name": "x"\n}\n');
  assert.match(versionMismatch(root), /package-lock\.json \(none\)/);
  assert.throws(() => syncVersions(root), /package-lock\.json: no version to write/);
  assert.match(fs.readFileSync(path.join(root, 'package.json'), 'utf8'), /1\.2\.2/);
  write(path.join(root, 'native/Cargo.toml'), '[package]\nname = "dfw"\n\n[dependencies.x]\nversion = "9"\n');
  assert.throws(() => versionMismatch(root), /native\/Cargo\.toml: no version in \[package\]/);
});

test('versions: every file of the repository has the version of native/Cargo.toml', () => {
  assert.equal(versionMismatch(REPO), null);
});

test('checks: rust-version is the pinned toolchain and native/deny.toml has the released targets; the repo does', () => {
  const root = tmp('dfw-supply-');
  const target = 'x86_64-unknown-linux-musl';
  const files = {
    'native/Cargo.toml': '[package]\nrust-version = "1.2.3"\n',
    'native/rust-toolchain.toml': '[toolchain]\nchannel = "1.2.3"\n',
    'native/deny.toml': `[graph]\ntargets = [\n  "${target}",\n]\n`,
    [`${WORKFLOWS_DIR}/release-binaries.yml`]: `        include:\n          - { os: ubuntu, platform: linux-x64, target: ${target} }\n`,
  };
  for (const [rel, text] of Object.entries(files)) write(path.join(root, rel), text);
  assert.deepEqual(supplyChainCheck(root), []);
  write(path.join(root, 'native/rust-toolchain.toml'), '[toolchain]\nchannel = "1.2.4"\n');
  assert.match(supplyChainCheck(root).join('\n'), /rust-version 1\.2\.3, .* channel 1\.2\.4: raise them together/);
  write(path.join(root, 'native/deny.toml'), '[graph]\ntargets = []\n');
  assert.match(
    supplyChainCheck(root).join('\n'),
    /deny\.toml checks the targets \(none\), release-binaries\.yml builds x86_64-unknown-linux-musl/,
  );
  assert.deepEqual(supplyChainCheck(), []);
});

test('checks: both workflows run the same cargo-deny, by version and hash', () => {
  const steps = ['validate.yml', 'release-binaries.yml'].map((file) => {
    const text = fs.readFileSync(path.join(REPO, WORKFLOWS_DIR, file), 'utf8');
    assert.match(text, /sha256sum -c -/);
    return [/CARGO_DENY: (\S+)/.exec(text)?.[1], /CARGO_DENY_SHA256: ([0-9a-f]{64})/.exec(text)?.[1]];
  });
  assert.ok(steps[0].every(Boolean));
  assert.deepEqual(steps[0], steps[1]);
});

test('checks: tracked local tooling (AGENTS.md, docs/) is an error; vendored .claude/ folders are not; the repo has none', () => {
  const repoWith = (files) => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-tooling-'));
    execFileSync('git', ['init', '-q', dir]);
    for (const f of files) {
      fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true });
      fs.writeFileSync(path.join(dir, f), 'x');
    }
    execFileSync('git', ['-C', dir, 'add', '--', ...files]);
    return dir;
  };
  assert.equal(trackedToolingCheck(repoWith(['AGENTS.md'])).length, 1);
  assert.equal(trackedToolingCheck(repoWith(['docs/x.md'])).length, 1);
  assert.deepEqual(trackedToolingCheck(repoWith(['plugins/x/.claude/skills/s/SKILL.md', '.claude-plugin/marketplace.json'])), []);
  assert.deepEqual(trackedToolingCheck(), []);
});

test('checks: a workflow line that pipes into grep -q is an error; a comment is not; the repo has none', () => {
  const root = tmp('dfw-workflows-');
  const yml = (lines) => write(path.join(root, WORKFLOWS_DIR, 'ci.yml'), `jobs:\n  x:\n    steps:\n${lines.join('\n')}\n`);
  yml(['      - run: rustc -vV | grep -q "host: x"']);
  assert.match(workflowPipeCheck(root).join('\n'), /ci\.yml:4: a pipe into grep -q/);
  yml(['      - run: dfw --version |grep --quiet 0.6', '      - run: ls | grep -c x']);
  assert.equal(workflowPipeCheck(root).length, 1);
  yml(['      # `cmd | grep -q` fails under pipefail', '      - run: out=$(rustc -vV); case "$out" in *host*) ;; esac']);
  assert.deepEqual(workflowPipeCheck(root), []);
  assert.deepEqual(workflowPipeCheck(), []);
});

test('checks: Linux release targets are musl and the static-link step runs on Linux rows; the repo passes', () => {
  const root = tmp('dfw-static-linux-');
  const yml = ({ linux = 'x86_64-unknown-linux-musl', step = true, cond = "startsWith(matrix.platform, 'linux-')" } = {}) =>
    write(
      path.join(root, WORKFLOWS_DIR, 'release-binaries.yml'),
      [
        'jobs:',
        '  build:',
        '    strategy:',
        '      matrix:',
        '        include:',
        '          - { os: macos-15, platform: darwin-arm64, target: aarch64-apple-darwin }',
        `          - { os: ubuntu-24.04, platform: linux-x64, target: ${linux} }`,
        '    steps:',
        ...(step
          ? [`      - name: ${STATIC_LINUX_STEP}`, ...(cond ? [`        if: ${cond}`] : []), '        run: is_static dist/dfw']
          : []),
        '',
      ].join('\n'),
    );
  yml();
  assert.deepEqual(staticLinuxCheck(root), []);
  yml({ linux: 'x86_64-unknown-linux-gnu' });
  assert.match(staticLinuxCheck(root).join('\n'), /x86_64-unknown-linux-gnu.*-linux-musl/);
  yml({ step: false });
  assert.match(staticLinuxCheck(root).join('\n'), new RegExp(STATIC_LINUX_STEP));
  yml({ linux: 'x86_64-apple-darwin' });
  assert.match(staticLinuxCheck(root).join('\n'), /no Linux target found/);
  yml({ cond: '' });
  assert.match(staticLinuxCheck(root).join('\n'), /if: startsWith\(matrix\.platform, 'linux-'\)/);
  assert.deepEqual(staticLinuxCheck(), []);
});

test('check: macOS and Linux also run clippy for the Windows target with a no-op C compiler; Windows does not', () => {
  const windowsClippy = (platform) => checkSteps({ platform }).filter((s) => s.args.includes(WINDOWS_TARGET));
  for (const platform of ['darwin', 'linux']) {
    const [step, ...more] = windowsClippy(platform);
    assert.equal(more.length, 0);
    assert.equal(step.args[0], 'clippy');
    assert.ok(step.args.includes('--all-targets') && step.args.includes('warnings'));
    assert.equal(step.target, WINDOWS_TARGET);
    assert.deepEqual(Object.values(step.env), [NO_OP_CC, NO_OP_CC]);
    assert.ok(Object.keys(step.env).every((k) => k.endsWith(WINDOWS_TARGET.replaceAll('-', '_'))));
    const names = checkSteps({ platform }).map((s) => s.name);
    assert.ok(names.indexOf(step.name) > names.indexOf('cargo clippy') && names.indexOf(step.name) < names.indexOf('cargo test'));
  }
  assert.deepEqual(windowsClippy('win32'), []);
  if (process.platform !== 'win32') assert.ok(fs.statSync(NO_OP_CC).mode & 0o111, 'the no-op compiler is executable');
});

test('check: a Studio e2e that skipped itself is "not run" with its reason, never passed', () => {
  const e2e = checkSteps().find((s) => s.name === 'Studio e2e');
  // The line the e2e prints when Playwright is missing, taken from the script so the two stay in step.
  const source = fs.readFileSync(path.join(REPO, 'tests', 'e2e', 'studio.e2e.mjs'), 'utf8');
  const printed = source.match(/console\.log\('(SKIP: [^']+)'\)/)?.[1];
  assert.ok(printed, 'studio.e2e.mjs prints a SKIP: line when Playwright is missing');
  const reason = skippedBecause(e2e, `${printed}\n`);
  assert.match(reason, /^playwright not found/);
  assert.equal(skippedBecause(e2e, 'ok: 40 checks\n'), null);
  // A step without a skip line ran, whatever it printed.
  assert.equal(skippedBecause(checkSteps()[0], `${printed}\n`), null);

  assert.match(summary([]), /^All checks passed\./);
  const last = summary([
    { name: 'golden with Chrome', reason: '--no-chrome' },
    { name: 'Studio e2e', reason },
  ]);
  assert.doesNotMatch(last, /All checks passed/);
  assert.match(last, /^Not run: golden with Chrome \(--no-chrome\), Studio e2e \(playwright not found/);
  assert.match(last, /not verified/);
});

test('check: the Rust tests on the musl target run on Linux with the target and musl-gcc; otherwise not run, with the reason', () => {
  const musl = (platform) => checkSteps({ platform }).find((s) => s.target === MUSL_TARGET);
  const step = musl('linux');
  assert.deepEqual(step.args, ['test', '--no-fail-fast', '--target', MUSL_TARGET]);
  assert.deepEqual(step.env, { [`CC_${MUSL_TARGET.replaceAll('-', '_')}`]: MUSL_CC });
  const names = checkSteps({ platform: 'linux' }).map((s) => s.name);
  assert.equal(names.indexOf(step.name), names.indexOf('cargo test') + 1);
  const ready = { platform: 'linux', installedTargets: [MUSL_TARGET], onPath: () => true };
  assert.equal(notRunReason(step, ready), null);
  assert.match(notRunReason(step, { ...ready, installedTargets: [] }), /rustup target add x86_64-unknown-linux-musl/);
  assert.match(notRunReason(step, { ...ready, onPath: (c) => c !== MUSL_CC }), /musl-gcc is not on PATH \(apt-get install musl-tools\)/);
  for (const platform of ['darwin', 'win32']) assert.equal(notRunReason(musl(platform), { ...ready, platform }), 'Linux only');
  // A required target that is missing is not "not run": check.mjs fails on it.
  const windows = checkSteps({ platform: 'darwin' }).find((s) => s.target === WINDOWS_TARGET);
  assert.equal(notRunReason(windows, { ...ready, platform: 'darwin', installedTargets: [] }), null);
});

test('check: cargo deny runs when it is installed; otherwise not run, with the way to install it', () => {
  const step = checkSteps().find((s) => s.cmd === CARGO_DENY);
  assert.deepEqual(step.args, ['check']);
  assert.equal(notRunReason(step, { installedTargets: [], onPath: () => true }), null);
  assert.match(
    notRunReason(step, { installedTargets: [], onPath: () => false }),
    /cargo-deny is not on PATH \(cargo install --locked cargo-deny\)/,
  );
});

test('no-op compiler: writes the -o file and the archive empty, and nothing for a probe', () => {
  assert.equal(outputOf(['-O0', '-c', 'a.c', '-o', 'out/a.o']), 'out/a.o');
  assert.equal(outputOf(['cq', 'libring.a', 'a.o', 'b.o']), 'libring.a');
  assert.equal(outputOf(['s', 'libring.a']), 'libring.a');
  assert.equal(outputOf(['-E', 'detect_compiler_family.c']), undefined);
  const dir = tmp('dfw-no-op-cc-');
  const src = write(path.join(dir, 'probe.c'), 'int x;');
  execFileSync(process.execPath, [NO_OP_CC, '-c', src, '-o', path.join(dir, 'probe.o')]);
  execFileSync(process.execPath, [NO_OP_CC, '-E', src]);
  assert.equal(fs.readFileSync(path.join(dir, 'probe.o'), 'utf8'), '');
  assert.equal(fs.readFileSync(src, 'utf8'), 'int x;');
});

test('skills apply: the next steps name every host the registry builds a plugin for, and no host is spelt in the script', () => {
  const registry = JSON.parse(fs.readFileSync(path.join(REPO, 'registry', 'skills.json'), 'utf8'));
  const market = registry.marketplace.name;
  /** A vendored plugin that an apply rebuilds. */
  const plugin = 'hallmark';
  const steps = pluginUpdateSteps(market, plugin);
  const hosts = new Set(registry.local.map((l) => l.host));
  assert.ok(hosts.size >= 2, [...hosts].join(', '));
  for (const id of hosts) {
    const host = getHost(id);
    assert.ok(
      steps.some((s) => s.startsWith(`${host.name}: `) && s.includes(market)),
      `${host.name} missing from: ${steps.join(' | ')}`,
    );
  }
  assert.ok(
    steps.some((s) => s.includes(plugin)),
    'the changed plugin is named',
  );
  const script = fs.readFileSync(path.join(REPO, 'scripts', 'skills.mjs'), 'utf8');
  for (const id of hosts) assert.ok(!script.includes(`${id} plugin `), `scripts/skills.mjs spells the ${id} command`);
});

test('texts: the screen skeleton and the presets name the command that writes them, not "copy"', () => {
  const skeleton = fs.readFileSync(path.join(REPO, 'core', 'templates', 'screen.html'), 'utf8');
  const head = skeleton.slice(0, skeleton.indexOf('-->'));
  assert.match(head, /dfw screen add writes it/);
  assert.doesNotMatch(head, /\bcopy\b/i);
  const presets = path.join(REPO, 'core', 'kits', 'base', 'presets');
  for (const file of fs.readdirSync(presets).filter((f) => f.endsWith('.tokens.json'))) {
    const name = file.replace(/\.tokens\.json$/, '');
    const { $description } = JSON.parse(fs.readFileSync(path.join(presets, file), 'utf8'));
    assert.ok($description.includes(`dfw system init --preset ${name}`), `${file}: ${$description}`);
    assert.doesNotMatch($description, /\bcopy\b/i, file);
  }
});

test('crate licences: the release targets come from the release workflow matrix', async () => {
  const { releaseTargets } = await import('../../scripts/crate-licenses.mjs');
  const yml = fs.readFileSync(path.join(REPO, '.github', 'workflows', 'release-binaries.yml'), 'utf8');
  const targets = releaseTargets(yml);
  assert.ok(targets.includes('x86_64-pc-windows-msvc'), targets.join(', '));
  assert.equal(targets.length, (yml.match(/platform: [\w-]+, target:/g) || []).length);
});

test('crate licences: a list with an unread licence, a missing crate or other targets is refused; the committed one is not', async () => {
  const { listProblems, releaseTargets } = await import('../../scripts/crate-licenses.mjs');
  const lockText = fs.readFileSync(path.join(REPO, 'native', 'Cargo.lock'), 'utf8');
  const targets = releaseTargets(fs.readFileSync(path.join(REPO, '.github', 'workflows', 'release-binaries.yml'), 'utf8'));
  const data = JSON.parse(fs.readFileSync(path.join(REPO, 'native', 'crate-licenses.json'), 'utf8'));
  assert.deepEqual(listProblems(lockText, data, targets), []);
  const unread = structuredClone(data);
  unread.crates[0].license = 'not recorded (no licence field could be read)';
  assert.match(listProblems(lockText, unread, targets).join('\n'), /has no licence for .*: run `cargo fetch --locked`/);
  const short = { ...data, crates: data.crates.slice(1) };
  assert.match(listProblems(lockText, short, targets).join('\n'), /does not list exactly the crates of native\/Cargo\.lock/);
  assert.match(listProblems(lockText, data, targets.slice(1)).join('\n'), /lists the release targets/);
  const oldShape = structuredClone(data);
  oldShape.crates[0].linked = 'none of x';
  assert.match(listProblems(lockText, oldShape, targets).join('\n'), /"linked" is not a list of release targets/);
});

test('noticesText credits the C runtime linked into the Linux binaries', async () => {
  const { noticesText, loadRegistry, loadLock } = await import('../../scripts/lib/build.mjs');
  const text = noticesText(loadRegistry(), loadLock());
  const table = text.slice(text.indexOf('## Code and data in the dfw binary'), text.indexOf("Downloaded on the user's machine"));
  assert.match(
    table,
    /\| musl libc 1\.2\.5 \|[^\n]*\| MIT \(some parts under other permissive notices, see musl's COPYRIGHT below\) \|[^\n]*Linux binaries only/,
  );
  const copyright = text.slice(text.indexOf('## musl libc 1.2.5 COPYRIGHT'));
  assert.match(copyright, /musl as a whole is licensed under the following standard MIT license/);
  assert.match(copyright, /Copyright © 1993,2004 Sun Microsystems/);
  assert.match(copyright, /math library/i);
  assert.match(table, /\| LLVM libunwind \|[^\n]*\| Apache-2\.0 WITH LLVM-exception \|[^\n]*Linux binaries only/);
  assert.match(table, /\| LLVM compiler-rt crtbegin\.o, crtend\.o \|[^\n]*\| Apache-2\.0 WITH LLVM-exception \|[^\n]*Linux binaries only/);
  assert.match(text, /chrome-headless-shell[^\n]*not on Linux systems without glibc/);
  assert.match(text, /x86_64-unknown-linux-musl, aarch64-unknown-linux-musl/);
});

test('notices: the committed THIRD_PARTY_NOTICES.md is what the build writes, and names a licence for every crate', async () => {
  const { noticesText, loadRegistry, loadLock, NOTICES } = await import('../../scripts/lib/build.mjs');
  const committed = fs.readFileSync(path.join(REPO, NOTICES), 'utf8');
  assert.equal(committed, noticesText(loadRegistry(), loadLock()));
  assert.doesNotMatch(committed, /not recorded/);
});
