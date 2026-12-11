#!/usr/bin/env node
// Weekly upstream check (GitHub Actions). For each skill with a new upstream commit:
// - build a proposal report;
// - non-blocking -> branch with the lock bump + rebuilt plugin + report, and a PR (merging = approval);
// - blocking -> an issue with the report (needs an overlay/registry fix first), once per upstream commit;
// - anything failed for one skill (the proposal, the build, the push, the PR) -> logged, the tree is
//   put back, the other skills still run, and the run ends with a summary and exit 1.
// "Already proposed" means a PR exists for the branch. A branch without a PR is left over from a
// failed run: it is rebuilt and pushed over. A branch whose PR the repository setting refused is
// deleted again (no PR can exist for it).
// Never pushes to the default branch.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { REPO_ROOT } from './lib/build.mjs';

// Every git, gh and script call has a deadline, so a hung call fails that skill instead of the job.
export const EXEC_OPTS = { cwd: REPO_ROOT, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 15 * 60 * 1000 };
const sh = (cmd, args, opts = {}) => execFileSync(cmd, args, { ...EXEC_OPTS, ...opts }).trim();
const node = (...a) => sh(process.execPath, a);

export const blockedTitle = (u) => `Upstream update blocked: ${u.id} ${u.pinned.slice(0, 7)} -> ${u.latest.slice(0, 7)}`;

/** "skills.mjs propose" result: exit 0 = ready, exit 2 = blocking findings (report written), anything else = the run failed. */
export function proposeOutcome(err) {
  if (!err) return 'ready';
  return err.status === 2 ? 'blocked' : 'failed';
}

/** True when an open issue already has exactly this title (the search is fuzzy, so compare). */
export function issueExists(title, run = sh) {
  const out = run('gh', ['issue', 'list', '--state', 'open', '--search', `"${title}" in:title`, '--json', 'title', '--jq', '.[].title']);
  return out.split('\n').some((l) => l.trim() === title);
}

/** Newest proposal report (.md, relative to the repo) for this skill and commit, or null. */
export function findReport(id, sha, root = REPO_ROOT) {
  const dir = path.join(root, 'reports', 'proposals');
  if (!fs.existsSync(dir)) return null;
  const f = fs
    .readdirSync(dir)
    .filter((x) => x.endsWith(`-${id}-${sha.slice(0, 7)}.md`))
    .sort()
    .at(-1);
  return f ? path.join('reports', 'proposals', f) : null;
}

/** The repository setting the workflow token needs before it may open a PR. */
export const PR_SETTING =
  'Settings -> Actions -> General -> Workflow permissions -> "Allow GitHub Actions to create and approve pull requests" (in an organization, the organization\'s Actions settings must allow it first)';
export const SETTING_ISSUE_TITLE = 'upstream-check cannot open pull requests';
/** What `skills.mjs apply` and the proposal write; the bot commits these paths and nothing else. */
export const APPLY_PATHS = [
  'plugins',
  'registry',
  '.claude-plugin/marketplace.json',
  '.github/plugin/marketplace.json',
  'THIRD_PARTY_NOTICES.md',
];

/** The last lines a failed command printed (stderr, else stdout, else the error's message; git's hints left out) on one line. */
export function reason(err) {
  const text = [err?.stderr, err?.stdout, err?.message, err].find((t) => String(t ?? '').trim());
  return String(text)
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('hint:'))
    .slice(-3)
    .join(' | ');
}

/** True when GitHub refused `gh pr create` because the repository setting PR_SETTING is off. */
export function prNotPermitted(err) {
  return /not permitted to create or approve pull requests/i.test(String(err?.stderr || err?.message || ''));
}

/** The PRs of this repo from `branch`: 'open', 'closed' (closed or merged, none open) or 'none'. */
export function prState(branch, run = sh) {
  const out = run('gh', ['pr', 'list', '--head', branch, '--state', 'all', '--json', 'state,isCrossRepository']);
  const prs = JSON.parse(out || '[]').filter((p) => !p.isCrossRepository);
  if (prs.some((p) => p.state === 'OPEN')) return 'open';
  return prs.length ? 'closed' : 'none';
}

/**
 * What to do with an update, from its PRs and whether the branch is on origin:
 * 'proposed' (an open PR: skip), 'declined' (a PR was closed or merged: skip),
 * 'rebuild' (a branch without a PR, left by a failed run: build it again and push over it), 'create'.
 */
export function branchPlan(pr, branchOnOrigin) {
  if (pr === 'open') return 'proposed';
  if (pr === 'closed') return 'declined';
  return branchOnOrigin ? 'rebuild' : 'create';
}

/** The commit of exactly refs/heads/<branch> on origin, or '' (ls-remote also lists refs that only end with the name). */
export function remoteHead(branch, run = sh) {
  const ref = `refs/heads/${branch}`;
  for (const line of run('git', ['ls-remote', '--heads', 'origin', ref]).split('\n')) {
    const [sha, name] = line.trim().split(/\s+/);
    if (name === ref) return sha;
  }
  return '';
}

/** Files changed or new in the tree that `git add` of the named paths did not stage. */
export function unstaged(run = sh) {
  const list = (args) => run('git', args).split('\n').filter(Boolean);
  return [...list(['diff', '--name-only']), ...list(['ls-files', '--others', '--exclude-standard'])];
}

/** Runs `one` for every update; a throw is logged and recorded, and the next update still runs. */
export function runAll(updates, one, log = console) {
  const failed = [];
  for (const u of updates) {
    try {
      one(u);
    } catch (e) {
      const why = reason(e);
      log.error(`${u.id}: FAILED: ${why}`);
      failed.push({ id: u.id, why });
    }
  }
  return failed;
}

/** The closing lines of a run with failures: how many, which, why, and the setting when it is the cause. */
export function failureSummary(failed, total, prDenied = false) {
  const lines = [`upstream-check: ${failed.length} of ${total} update(s) failed.`, ...failed.map((f) => `- ${f.id}: ${f.why}`)];
  if (prDenied) lines.push(`To fix: in the repository, enable ${PR_SETTING}, then run the workflow again.`);
  return lines.join('\n');
}

function settingIssueBody(base) {
  return [
    'The weekly `upstream-check` workflow built an update branch, but GitHub refused to open the pull request:',
    '"GitHub Actions is not permitted to create or approve pull requests".',
    '',
    `To fix: enable ${PR_SETTING}, then run the workflow \`upstream-check\` again on \`${base}\`.`,
    '',
    'The workflow removes the branch it pushed when the pull request is refused; the log of the run names any branch it could not remove. Close this issue once the workflow opens its pull requests.',
  ].join('\n');
}

/**
 * Why a run that pushes cannot start here, or ''. Between skills the checkout is reset and cleaned
 * (restore), so local changes would be lost; and the pull requests need a base branch by name.
 */
export function preflight(base, dry, run = sh) {
  if (dry) return '';
  if (base === 'HEAD') return 'No branch is checked out (detached HEAD); run this on the default branch, or use --dry-run.';
  if (run('git', ['status', '--porcelain']))
    return 'The working tree has changes; this script resets it between skills. Commit or stash them, or use --dry-run.';
  return '';
}

/**
 * Puts the checkout back on `base` with nothing left of a half-done update, wherever it wrote
 * (preflight made sure the tree held no work of the user's). Never throws.
 */
function restore(ctx) {
  for (const args of [
    ['checkout', '-q', '-f', ctx.base],
    ['clean', '-q', '-fd'],
  ]) {
    try {
      ctx.run('git', args);
    } catch (e) {
      console.error(`could not restore the checkout (git ${args[0]}): ${reason(e)}`);
    }
  }
}

/**
 * One update, start to end. Returns 'proposed', 'declined', 'blocked', 'ready' (dry run) or 'opened';
 * throws with the cause when anything fails. `ctx`: run (commands), node (scripts), base, dry, root,
 * and prDenied, set here once GitHub refuses to open a PR so the later updates do not push in vain.
 */
export function proposeOne(u, ctx) {
  const { run, node: script, base, dry, root = REPO_ROOT } = ctx;
  const short = u.latest.slice(0, 7);
  const branch = `upstream/${u.id}-${short}`;
  const onOrigin = remoteHead(branch, run);
  let pr = 'none';
  try {
    pr = prState(branch, run);
  } catch (e) {
    // A dry run only reports; it works without a gh login. A real run must know before it pushes.
    if (!dry) throw e;
    console.error(`${u.id}: could not list pull requests (${reason(e)}); the dry run goes on as if there were none.`);
  }
  const plan = branchPlan(pr, Boolean(onOrigin));
  if (plan === 'proposed') {
    console.log(`${u.id}: an open pull request already proposes ${branch}; skipping.`);
    return plan;
  }
  if (plan === 'declined') {
    console.log(`${u.id}: a pull request for ${branch} was closed or merged; not proposed again (reopen it to take the update).`);
    return plan;
  }
  try {
    let err = null;
    try {
      script('scripts/skills.mjs', 'propose', u.id, '--to', u.latest);
    } catch (e) {
      err = e;
    }
    const outcome = proposeOutcome(err);
    const reportPath = findReport(u.id, u.latest, root);
    if (outcome === 'failed' || !reportPath) throw new Error(`proposal failed: ${err ? reason(err) : 'no report written'}`);
    const reportFiles = [reportPath, reportPath.replace(/\.md$/, '.json')];
    if (dry) {
      console.log(`${u.id}: ${outcome === 'blocked' ? 'BLOCKED' : 'ready'} (${reportPath})`);
      return outcome;
    }
    if (outcome === 'blocked') {
      const title = blockedTitle(u);
      if (issueExists(title, run)) console.log(`${u.id}: blocked; an open issue already reports it.`);
      else {
        run('gh', ['issue', 'create', '--title', title, '--body-file', path.join(root, reportPath)]);
        console.log(`${u.id}: blocked -> issue opened.`);
      }
      return outcome;
    }
    if (ctx.prDenied) throw new Error(`not proposed: GitHub Actions may not open pull requests here (enable ${PR_SETTING})`);
    run('git', ['checkout', '-q', '-B', branch]);
    script('scripts/skills.mjs', 'apply', u.id, '--to', u.latest);
    run('git', ['add', '--', ...APPLY_PATHS, ...reportFiles.filter((f) => fs.existsSync(path.join(root, f)))]);
    const left = unstaged(run);
    if (left.length) throw new Error(`the update changed files the bot does not commit (add them to APPLY_PATHS): ${left.join(', ')}`);
    run('git', ['commit', '-q', '-m', `chore(skills): update ${u.id} to ${short}\n\nProposal report: ${reportPath}`]);
    // A leftover branch is replaced, but only if it is still the commit seen above.
    const force = plan === 'rebuild' ? [`--force-with-lease=refs/heads/${branch}:${onOrigin}`] : [];
    run('git', ['push', '-q', ...force, 'origin', `HEAD:refs/heads/${branch}`]);
    if (plan === 'rebuild') console.log(`${u.id}: ${branch} was on origin without a pull request; rebuilt and pushed over it.`);
    try {
      run('gh', [
        'pr',
        'create',
        '--base',
        base,
        '--head',
        branch,
        '--title',
        `Update ${u.id} to ${short}`,
        '--body-file',
        path.join(root, reportPath),
      ]);
    } catch (e) {
      const failure = prFailure(e, branch, ctx);
      if (failure) throw new Error(failure, { cause: e });
      console.error(`${u.id}: gh pr create reported an error, but the pull request is open: ${reason(e)}`);
    }
    // A PR opened with GITHUB_TOKEN does not fire pull_request workflows: start validate on the branch.
    try {
      run('gh', ['workflow', 'run', 'validate.yml', '--ref', branch]);
    } catch (e) {
      console.error(`${u.id}: could not start validate.yml on ${branch} (the workflow token needs "actions: write"): ${reason(e)}`);
    }
    console.log(`${u.id}: PR opened from ${branch}. Merging it is the approval.`);
    return 'opened';
  } finally {
    if (!dry) restore(ctx);
  }
}

/**
 * After a failed `gh pr create`. Returns '' when the pull request is open after all (the reply was
 * lost, not the request), else the message for this skill. The pushed branch is removed only when
 * GitHub refused by the repository setting, so no pull request can exist: deleting the head of a PR
 * closes it, and a closed PR reads as declined on every later run. After any other error the branch
 * stays, and the next run finds its PR or rebuilds it.
 */
function prFailure(err, branch, ctx) {
  const stays = ` The branch ${branch} is still on origin; the next run rebuilds it.`;
  if (!prNotPermitted(err)) {
    try {
      if (prState(branch, ctx.run) === 'open') return '';
    } catch (e) {
      console.error(`could not list the pull requests of ${branch}: ${reason(e)}`);
    }
    return `the pull request was not opened: ${reason(err)}.${stays}`;
  }
  ctx.prDenied = true;
  let kept = '';
  try {
    ctx.run('git', ['push', '-q', 'origin', '--delete', branch]);
  } catch (e) {
    kept = `${stays} (${reason(e)})`;
  }
  try {
    if (!issueExists(SETTING_ISSUE_TITLE, ctx.run))
      ctx.run('gh', ['issue', 'create', '--title', SETTING_ISSUE_TITLE, '--body', settingIssueBody(ctx.base)]);
  } catch (e) {
    console.error(`could not open the issue "${SETTING_ISSUE_TITLE}": ${reason(e)}`);
  }
  return `the pull request was not opened: GitHub Actions may not create pull requests in this repository. Enable ${PR_SETTING}.${kept}`;
}

function main() {
  const dry = process.argv.includes('--dry-run');
  const base = sh('git', ['rev-parse', '--abbrev-ref', 'HEAD']);
  const refusal = preflight(base, dry);
  if (refusal) {
    console.error(refusal);
    process.exitCode = 1;
    return;
  }
  const updates = JSON.parse(node('scripts/skills.mjs', 'check', '--json')).filter((u) => u.upToDate === false);
  if (!updates.length) {
    console.log('All pinned skills are current.');
    return;
  }
  const ctx = { run: sh, node, base, dry, prDenied: false };
  const failed = runAll(updates, (u) => proposeOne(u, ctx));
  if (failed.length) {
    const text = failureSummary(failed, updates.length, ctx.prDenied);
    console.error(text);
    if (process.env.GITHUB_ACTIONS) console.log(`::error title=upstream-check::${text.replaceAll('%', '%25').replaceAll('\n', '%0A')}`);
    process.exitCode = 1;
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
