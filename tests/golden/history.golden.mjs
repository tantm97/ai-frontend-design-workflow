// Which approved versions git holds: dfw reopen, its next steps and --accept-lost, in repositories
// built for each case.
// Run: node --test tests/golden/history.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {
  run,
  runWith,
  assertSame,
  skipReason,
  nativeBinary,
  suite,
  git,
  commitAll,
  copyDesign,
  lockDesign,
  dfw,
  MINIMAL_STATE,
  NOW,
} from './harness.mjs';

const test = suite('history');

/** The binary gives the recorded exit code, stdout, stderr and files. Returns its result. */
function same(args, opts) {
  const r = run(args, opts);
  assertSame(r, { stderr: true });
  return r.native;
}

const write = (root, rel, data) => {
  const file = path.join(root, rel);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, data);
};
const PAGE = 'design/screens/items/a.html';
const LOCK = 'design/approval.lock.json';
const edit = (root) => fs.appendFileSync(path.join(root, PAGE), '<!-- edited -->\n');
const GATE = { approvedAt: NOW, note: 'ok' };
const REOPEN = ['reopen', '--reason', 'x'];
const LOST = [...REOPEN, '--accept-lost'];
const state = { ...MINIMAL_STATE, phase: 'done' };
/** A project whose design is approved as v1 and then went through `steps`. */
const approved =
  (...steps) =>
  (root) => {
    lockDesign(root, 'v1');
    for (const step of steps) step(root);
  };
/** `git <args>` that is expected to stop half way. */
const stops = (root, ...args) => assert.throws(() => git(root, ...args));
const last = (r) => JSON.parse(r.files['.dfw/decisions.jsonl'].trim().split('\n').pop());

describe('history: reopen', { skip: skipReason() }, () => {
  const held = (setup, opts = {}) => {
    const r = same(REOPEN, { state, setup, ...opts });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.files['.dfw/state.json'], /"version": 2,\n {4}"status": "draft"/);
  };
  /** Refused with every file as it was; what the message says, and what the flag records. */
  const refused = (setup, { says, flag = false, why, ...opts }) => {
    const r = same(REOPEN, { state, setup, ...opts });
    assert.equal(r.code, 1);
    assert.deepEqual(r.files, {});
    for (const part of [says].flat()) assert.match(r.stderr, part);
    assert.equal(r.stderr.includes('--accept-lost'), flag, r.stderr);
    const lost = same(LOST, { state, setup, ...opts });
    if (!why) {
      assert.equal(lost.code, 1);
      assert.deepEqual(lost.files, {});
      return;
    }
    assert.equal(lost.code, 0, lost.stderr);
    const entry = last(lost);
    assert.deepEqual([entry.topic, entry.flag, entry.version, entry.why], ['design:reopen:accepted-lost', '--accept-lost', 'v1', why]);
    assert.equal(entry.count, entry.files.length);
    const event = JSON.parse(lost.files['.dfw/state.json']).history.pop();
    assert.deepEqual([event.event, event.lost, event.hash], ['reopen', why, entry.hash]);
  };

  test('held: committed, in two steps, before a later change, in a subfolder, a merged version', () => {
    held(approved(commitAll));
    held(approved(commitAll, edit, commitAll));
    held(
      approved((root) => {
        git(root, 'init', '-q', '-b', 'main');
        git(root, 'add', LOCK);
        git(root, 'commit', '-q', '-m', 'the lock');
        git(root, 'add', '-A');
        git(root, 'commit', '-q', '-m', 'the design');
      }),
    );
    held(approved((root) => commitAll(path.dirname(root))));
    held((root) => {
      commitAll(root);
      git(root, 'checkout', '-q', '-b', 'feature');
      approved(commitAll)(root);
      git(root, 'checkout', '-q', 'main');
      write(root, 'note.txt', 'main');
      commitAll(root);
      git(root, 'merge', '-q', '--no-edit', 'feature');
    });
    // Rewritten history: other commit ids, the same files.
    held(
      approved(commitAll, edit, commitAll, (root) => {
        git(root, 'rebase', '-q', '--root', '--force-rebase');
      }),
    );
    // Nothing was lost, so the flag records nothing.
    const flag = same(LOST, { state, setup: approved(commitAll) });
    assert.equal(flag.code, 0);
    assert.doesNotMatch(flag.files['.dfw/decisions.jsonl'], /accepted-lost/);
  });

  test('held: line ends, attributes and filters that change what git stores', () => {
    const page = (root) => path.join(root, PAGE);
    const crlf = (root) => fs.writeFileSync(page(root), fs.readFileSync(page(root), 'utf8').replaceAll('\n', '\r\n'));
    // Approved and committed with CRLF, stored with LF by a rule that came later.
    held((root) => {
      crlf(root);
      approved(
        commitAll,
        (r) => write(r, '.gitattributes', '* text=auto\n'),
        (r) => git(r, 'add', '--renormalize', '.'),
        commitAll,
      )(root);
    });
    // A checkout with the other line ends.
    held(approved(commitAll, crlf));
    // A clean filter: no blob has the approved bytes, but the files on disk are the approved ones.
    // Its smudge program fails if anything starts it.
    const filter = (root) => {
      write(root, '.gitattributes', '*.html filter=upper\n');
      git(root, 'init', '-q', '-b', 'main');
      git(root, 'config', 'filter.upper.clean', "tr 'a-z' 'A-Z'");
      git(root, 'config', 'filter.upper.smudge', 'false');
      git(root, 'config', 'filter.upper.required', 'true');
    };
    if (process.platform !== 'win32') {
      const r = runWith(nativeBinary(), [], REOPEN, { state, setup: approved(filter, commitAll) });
      assert.equal(r.code, 0, r.stderr);
    }
  });

  test('held: a folder git knows under another letter case', { skip: process.platform === 'linux' }, () => {
    for (const repaired of [false, true]) {
      const setup = (root) => {
        const at = (name) => path.join(root, 'design', name);
        fs.renameSync(at('screens'), at('tmp'));
        fs.renameSync(at('tmp'), at('Screens'));
        commitAll(root);
        fs.renameSync(at('Screens'), at('tmp'));
        fs.renameSync(at('tmp'), at('screens'));
        write(root, 'design/screens/new/a.html', '<p>new</p>\n');
        lockDesign(root, 'v1');
        if (repaired) {
          git(root, 'mv', 'design/Screens', 'design/tmp');
          git(root, 'mv', 'design/tmp', 'design/screens');
        }
        commitAll(root);
      };
      const r = runWith(nativeBinary(), [], REOPEN, { state, setup });
      assert.equal(r.code, 0, r.stderr);
    }
  });

  test('refused: not committed, only staged, ignored', () => {
    const init = (root) => git(root, 'init', '-q', '-b', 'main');
    refused(approved(init), { says: [/design\/approval\.lock\.json/, /git add design \.dfw && git commit/], why: 'not-committed' });
    refused(
      approved(init, (root) => git(root, 'add', '-A')),
      { says: /git add design/, why: 'not-committed' },
    );
    refused(
      approved((root) => write(root, '.gitignore', '*.lock.json\n'), commitAll),
      {
        says: /"git check-ignore -v design\/approval\.lock\.json"/,
        why: 'not-committed',
      },
    );
    // A repository that ignores the records: the command does not name them.
    const quiet = same(REOPEN, { state, setup: approved(init, (root) => write(root, '.gitignore', '.dfw/\n')) });
    assert.match(quiet.stderr, /git add design && git commit/);
  });

  test('refused: a merge, a rebase, a cherry-pick or a revert is in progress, with the flag too', () => {
    /** v1 is on `feature` only, and note.txt differs on both sides. */
    const sides = (root) => {
      write(root, 'note.txt', 'start\n');
      commitAll(root);
      git(root, 'checkout', '-q', '-b', 'feature');
      write(root, 'note.txt', 'feature\n');
      approved(commitAll)(root);
      git(root, 'checkout', '-q', 'main');
      write(root, 'note.txt', 'main\n');
      commitAll(root);
    };
    for (const [what, start] of [
      ['merge', (root) => stops(root, 'merge', '-q', 'feature')],
      ['cherry-pick', (root) => stops(root, 'cherry-pick', 'feature')],
      ['rebase', (root) => (git(root, 'checkout', '-q', 'feature'), stops(root, 'rebase', '-q', 'main'))],
      [
        'revert',
        (root) => {
          stops(root, 'revert', '--no-edit', 'HEAD~1');
          git(root, 'checkout', 'feature', '--', '.dfw', 'design');
        },
      ],
    ]) {
      const setup = (root) => {
        if (what === 'revert') {
          write(root, 'note.txt', 'start\n');
          commitAll(root);
          git(root, 'checkout', '-q', '-b', 'feature');
          approved(commitAll)(root);
          git(root, 'checkout', '-q', 'main');
          for (const text of ['one\n', 'two\n']) {
            write(root, 'note.txt', text);
            commitAll(root);
          }
        } else sides(root);
        start(root);
        assert.equal(fs.existsSync(path.join(root, LOCK)), true, what);
      };
      refused(setup, { says: new RegExp(`A ${what} is in progress.*Finish or abort the ${what}`) });
    }
  });

  test('refused: only somewhere else (a shallow clone, another branch, a tag)', () => {
    const clone = (deepen) =>
      approved(commitAll, edit, commitAll, (root) => {
        const [origin, copy] = ['origin', 'copy'].map((name) => path.join(path.dirname(root), name));
        fs.renameSync(path.join(root, '.git'), origin);
        git(origin, 'config', 'core.bare', 'true');
        git(path.dirname(root), 'clone', '-q', '--depth', '1', `file://${origin}`, copy);
        fs.renameSync(path.join(copy, '.git'), path.join(root, '.git'));
        if (deepen) git(root, 'fetch', '-q', '--unshallow');
      });
    refused(clone(false), { says: /git fetch --unshallow/, why: 'shallow' });
    held(clone(true));
    const elsewhere =
      (after = () => {}) =>
      (root) => {
        commitAll(root);
        git(root, 'checkout', '-q', '-b', 'feature');
        approved(commitAll)(root);
        const records = fs.readFileSync(path.join(root, '.dfw/state.json'), 'utf8');
        git(root, 'checkout', '-q', 'main');
        write(root, '.dfw/state.json', records);
        after(root);
      };
    refused(elsewhere(), { says: /"feature" does/, why: 'other-branch' });
    const tagged = (root) => {
      git(root, 'tag', 'approved-v1', 'feature');
      git(root, 'branch', '-q', '-D', 'feature');
    };
    refused(elsewhere(tagged), { says: /"approved-v1" does/, why: 'other-branch' });
  });

  test('refused and named as a loss: in no commit, changed on the way into the commit', () => {
    refused(approved(edit, commitAll), {
      says: [/No commit holds design v1/, /design\/screens\/items\/a\.html/],
      flag: true,
      why: 'in-no-commit',
    });
    // The lock alone holds nothing.
    refused(
      approved((root) => fs.rmSync(path.join(root, PAGE)), commitAll),
      { says: /No commit holds/, flag: true, why: 'in-no-commit' },
    );
    // A commit hook rewrote a file, and the user has the approved one back.
    const formatted = (root) => {
      const page = fs.readFileSync(path.join(root, PAGE));
      edit(root);
      commitAll(root);
      fs.writeFileSync(path.join(root, PAGE), page);
    };
    refused(approved(formatted), { says: [/git add design/, /commit hook/], flag: true, why: 'not-committed' });
    // Without a reason nothing is looked at.
    assert.match(same(['reopen', '--accept-lost'], { state, setup: approved(edit, commitAll) }).stderr, /needs --reason/);
  });

  test('refused: no git to ask', () => {
    const noGit = { env: { PATH: '' } };
    refused(approved(commitAll), { says: /git was not found on PATH, so it is not known/, why: 'no-git', ...noGit });
    refused(approved(), { says: /no git repository.*git init/s, why: 'no-git' });
    refused(approved(edit), { says: /no git repository/, flag: true, why: 'no-git' });
  });
});

describe('history: approve', { skip: skipReason() }, () => {
  const APPROVE = ['approve', 'G2', '--note', 'ok', '--accept-findings', '--accept-unverified'];
  const draft = { ...MINIMAL_STATE, phase: 'concepts', gates: { ...MINIMAL_STATE.gates, G1: GATE, DS: GATE } };
  const approve = (root) => dfw(root, ...APPROVE);
  const reopen = (root) => dfw(root, 'reopen', '--reason', 'more');
  const read = (root, rel) => fs.readFileSync(path.join(root, rel), 'utf8');
  /** `step`, with `.dfw/state.json` afterwards as it was before: a stop between the lock and the state, or an old file that came back. */
  const unrecorded = (step) => (root) => {
    const before = read(root, '.dfw/state.json');
    step(root);
    write(root, '.dfw/state.json', before);
  };
  /** The setup steps of a repository with everything committed, then `dfw approve G2`: its version and changes. */
  const approves = (steps, version, check = () => {}) => {
    const setup = (root) => {
      commitAll(root);
      for (const step of steps) step(root);
    };
    const r = same(APPROVE, { state: draft, setup });
    assert.equal(r.code, 0, r.stderr);
    const s = JSON.parse(r.files['.dfw/state.json']);
    assert.deepEqual([s.design.version, s.design.status, s.design.locked], [Number(version.slice(1)), 'approved', true]);
    assert.equal(s.design.approved.at(-1).version, version);
    assert.equal(new Set(s.design.approved.map((a) => a.version + a.hash)).size, s.design.approved.length);
    assert.ok(!Object.keys(r.files).some((f) => f.startsWith('design/approved/')), 'no copy');
    check(r, s);
    return r;
  };
  const lockOf = (r) => JSON.parse(r.files[LOCK]);

  test('three approvals leave one lock and no copy, and the lock names what changed', () => {
    approves([], 'v1', (r) => {
      assert.deepEqual(lockOf(r).changes, { since: null });
      assert.match(r.stdout, /Commit it: git add design \.dfw && git commit/);
    });
    const next = [approve, commitAll, reopen, edit];
    approves([...next, ...next], 'v3', (r) =>
      assert.deepEqual(lockOf(r).changes, { since: 'v2', added: [], changed: ['screens/items/a.html'], removed: [] }),
    );
  });

  test('a stop between the lock and the state: the same design is recorded, another one gets the next number', () => {
    for (const steps of [[], [commitAll]]) {
      approves([unrecorded(approve), ...steps], 'v1', (r) => {
        assert.ok(!(LOCK in r.files), 'the lock is not written again');
        assert.match(r.stdout, /was made before and not recorded/);
        assert.equal(r.stdout.includes('Commit it'), steps.length === 0);
      });
      approves([unrecorded(approve), ...steps, edit], 'v2', (r, s) => {
        assert.match(r.stdout, /v1 is taken by another design, so this one is v2/);
        assert.deepEqual(
          s.history.filter((e) => e.event === 'renumber').map((e) => [e.from, e.to]),
          [['v1', 'v2']],
        );
      });
    }
  });

  test('an older state came back', () => {
    const later = unrecorded((root) => [approve, commitAll, reopen, edit, approve, commitAll].forEach((step) => step(root)));
    approves([later], 'v2');
    approves([later, edit], 'v3');
  });

  test('the state of one side of a merge and the lock of the other', () => {
    /** Both sides approved their own v1; the merge keeps the state of main and `lock` of feature. */
    const merged =
      (lock = (root) => git(root, 'checkout', '-q', 'feature', '--', LOCK)) =>
      (root) => {
        git(root, 'checkout', '-q', '-b', 'feature');
        edit(root);
        approve(root);
        commitAll(root);
        git(root, 'checkout', '-q', 'main');
        approve(root);
        commitAll(root);
        git(root, 'merge', '-q', '--no-commit', '-s', 'ours', 'feature');
        lock(root);
        commitAll(root);
      };
    const check = (setup, says) => {
      const r = same(['verify-snapshot'], { state: draft, setup: (root) => (commitAll(root), setup(root)) });
      assert.equal(r.code, 2);
      assert.match(r.stdout, says);
      assert.match(r.stdout, /dfw reopen/);
    };
    check(merged(), /the lock is of another design/);
    approves([merged(), reopen], 'v2');
    const markers = (root) => write(root, LOCK, `<<<<<<< HEAD\n${read(root, LOCK)}=======\n>>>>>>> feature\n`);
    check(merged(markers), /cannot be read/);
    approves([merged(markers), reopen], 'v2', (r) => assert.deepEqual(lockOf(r).changes, { since: 'v1' }));
    // A state with markers stops every command.
    const broken = same(['status'], {
      setup: (root) => write(root, '.dfw/state.json', '<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> feature\n'),
    });
    assert.equal(broken.code, 1);
    assert.match(broken.stderr, /git checkout --ours \.dfw\/state\.json.*--theirs/);
    assert.deepEqual(broken.files, {});
  });

  test('names git spells in its own way: approved, committed and opened again', { skip: process.platform !== 'darwin' }, () => {
    const setup = (root) => {
      write(root, 'design/assets/Logo.svg', '<svg/>');
      commitAll(root);
      fs.renameSync(path.join(root, 'design/assets/Logo.svg'), path.join(root, 'design/assets/logo.svg'));
      write(root, 'design/assets/A\u0309nh 1.svg', '<svg/>');
      approve(root);
      const { files } = JSON.parse(read(root, LOCK));
      const names = files.map((f) => f.path).filter((f) => f.startsWith('assets/'));
      assert.deepEqual(names, ['assets/Logo.svg', 'assets/\u1ea2nh 1.svg']);
      dfw(root, 'verify-snapshot');
      commitAll(root);
    };
    const r = runWith(nativeBinary(), [], REOPEN, { state: draft, setup });
    assert.equal(r.code, 0, r.stderr);
  });

  const LOG = 'design/CHANGELOG.md';
  const headings = (text) =>
    text
      .split('\n')
      .filter((line) => line.startsWith('## '))
      .map((line) => line.split(',')[0]);

  test('the change log: an entry per approval and reopening, and what changed', () => {
    const add = (root) => write(root, 'design/screens/filter/a.html', '<p>filter</p>\n');
    const r = approves([approve, commitAll, (root) => dfw(root, 'reopen', '--reason', 'add filter'), edit, add], 'v2');
    const log = r.files[LOG];
    assert.deepEqual(headings(log), ['## v1 approved', '## v1 reopened', '## v2 approved']);
    assert.match(log, /## v1 reopened, .*\n\n> add filter\n/);
    assert.match(log, /changed since v1:\n\n- added: `screens\/filter\/a\.html`\n- changed: `screens\/items\/a\.html`\n$/);
    // The same design again.
    approves([approve, commitAll, reopen], 'v2', (same) => assert.match(same.files[LOG], /no file changed since v1/));
    const lost = same(LOST, { state: draft, setup: (root) => [commitAll, approve, edit].forEach((step) => step(root)) });
    assert.match(lost.files[LOG], /## v1 reopened.*\n\n> x\n\nThe approved version was given up: git did not hold it \(in-no-commit/);
  });

  test('an entry an interruption left out is added once, by approve, reopen and handoff', () => {
    /** `step`, with the log afterwards as it was before. */
    const unlogged = (step) => (root) => {
      const file = path.join(root, LOG);
      const before = fs.existsSync(file) ? fs.readFileSync(file) : null;
      step(root);
      if (before) fs.writeFileSync(file, before);
      else fs.rmSync(file);
    };
    const all = ['## v1 approved', '## v1 reopened', '## v2 approved'];
    approves([approve, commitAll, unlogged(reopen)], 'v2', (r) => assert.deepEqual(headings(r.files[LOG]), all));
    const after = (args, ...steps) => same(args, { state: draft, setup: (root) => [commitAll, ...steps].forEach((step) => step(root)) });
    assert.deepEqual(headings(after(REOPEN, unlogged(approve), commitAll).files[LOG]), all.slice(0, 2));
    assert.deepEqual(headings(after(['handoff'], unlogged(approve)).files[LOG]), all.slice(0, 1));
    assert.ok(!(LOG in after(['handoff'], approve).files), 'nothing to add');
  });

  test('the change log is the one source of a number the lock and the state lost', () => {
    const markers = (root) => write(root, LOCK, `<<<<<<< HEAD\n${read(root, LOCK)}=======\n>>>>>>> feature\n`);
    // A draft of v2 whose log came with the v2 of the other side.
    const other = (root) => fs.appendFileSync(path.join(root, LOG), '\n## v2 approved, 2026-01-01T00:00:00.000Z\n\nsha256 `x`\n');
    approves([approve, commitAll, reopen, markers, other], 'v3', (r) => {
      assert.deepEqual(headings(r.files[LOG]), ['## v1 approved', '## v1 reopened', '## v2 approved', '## v3 approved']);
      assert.deepEqual(lockOf(r).changes, { since: 'v2' });
    });
  });

  test("the user's own CHANGELOG.md is not touched", () => {
    const own = (root) => write(root, LOG, '# Our own log\n');
    const refused = (args, setup) => {
      const r = same(args, { state: draft, setup });
      assert.equal(r.code, 1);
      assert.match(r.stderr, /design\/CHANGELOG\.md is not the change log dfw writes\. Rename your file/);
      assert.deepEqual(r.files, {});
    };
    refused(APPROVE, (root) => (own(root), commitAll(root)));
    const old = (root) => (copyDesign(root, 'v2'), own(root), commitAll(root));
    refused(REOPEN, old);
    const handoff = same(['handoff'], { state: draft, setup: old });
    assert.equal(handoff.code, 0, handoff.stderr);
    assert.ok(!(LOG in handoff.files));
  });

  test('a project of 0.6 goes on: approved, with a draft, with an older state, approved again by 0.6', () => {
    /** Approved as v1, then changed and approved as v2, both by 0.6. */
    const two = (root) => {
      dfw(root, 'build');
      copyDesign(root, 'v1');
      edit(root);
      copyDesign(root, 'v2');
    };
    const works = (setup, version) => {
      for (const [args, says] of [
        [['status'], /design approved/],
        [['verify-snapshot'], new RegExp(`Design ${version} matches its lock`)],
        [['handoff'], new RegExp(`Wrote design/handoff/${version}\\.md`)],
        [REOPEN, /phase=concepts/],
      ]) {
        const r = same(args, { state: draft, setup });
        assert.equal(r.code, 0, `${args[0]}: ${r.stderr}`);
        assert.match(r.stdout, says);
        assert.ok(!Object.keys(r.files).some((f) => f.startsWith('design/approved/')), 'the copies stay as they are');
      }
      const check = same(['check', '--json'], { state: draft, setup });
      const compared = JSON.parse(check.stdout).results.find((r) => r.tool === 'dfw-approved-design');
      assert.deepEqual(compared.findings, []);
    };
    works(two, 'v2');
    approves([two, reopen], 'v3', (r) => {
      assert.deepEqual(lockOf(r).changes, { since: 'v2', added: [], changed: [], removed: [] });
      assert.deepEqual(headings(r.files[LOG]), ['## v2 reopened', '## v3 approved']);
    });
    // A draft of v2 whose v1 is a copy: v2 is not the first approval.
    const draftOfTwo = (root) => {
      dfw(root, 'build');
      copyDesign(root, 'v1');
      const s = JSON.parse(read(root, '.dfw/state.json'));
      s.design = { ...s.design, version: 2, status: 'draft', locked: false };
      write(root, '.dfw/state.json', JSON.stringify(s));
      edit(root);
    };
    approves([draftOfTwo], 'v2', (r) => {
      assert.deepEqual(lockOf(r).changes, { since: 'v1', added: [], changed: ['screens/items/a.html'], removed: [] });
      assert.match(r.files[LOG], /changed since v1/);
    });
    // The state came back older than the copies.
    const older = (root) => {
      draftOfTwo(root);
      const before = read(root, '.dfw/state.json');
      copyDesign(root, 'v2');
      edit(root);
      copyDesign(root, 'v3');
      write(root, '.dfw/state.json', before);
    };
    approves([older, edit], 'v4');
    approves([older], 'v3', (r) => assert.match(r.stdout, /was made before and not recorded/));
    // Somebody approved with 0.6 after the first lock was written.
    const mixed = (root) => {
      commitAll(root);
      approve(root);
      commitAll(root);
      const lock = read(root, LOCK);
      reopen(root);
      edit(root);
      copyDesign(root, 'v2');
      write(root, LOCK, lock);
      commitAll(root);
    };
    works(mixed, 'v2');
    approves([mixed, reopen, edit], 'v3', (r) => assert.equal(lockOf(r).changes.since, 'v2'));
  });
});
