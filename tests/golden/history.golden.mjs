// Which approved versions git holds: dfw reopen, its next steps and --accept-lost, in repositories
// built for each case.
// Run: node --test tests/golden/history.golden.mjs
import { describe } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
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
/** The object `name` leads to is gone from the repository, which is no clone. */
const without = (name) => (root) => {
  const id = git(root, 'rev-parse', name).trim();
  fs.rmSync(path.join(root, '.git/objects', id.slice(0, 2), id.slice(2)), { force: true });
};
/** The project moved into `folder` of the repository, which stays at the top; `env` then has its new place. */
const into = (folder, env) => (root) => {
  const to = path.join(root, folder);
  const names = fs.readdirSync(root).filter((name) => name !== '.git');
  fs.mkdirSync(to, { recursive: true });
  for (const name of names) fs.renameSync(path.join(root, name), path.join(to, name));
  env.DFW_PROJECT_DIR = to;
  env.CLAUDE_PROJECT_DIR = to;
};
/** `steps` in the folder the project was moved to. */
const inside =
  (env, ...list) =>
  () => {
    for (const step of list) step(env.DFW_PROJECT_DIR);
  };
const link = (to, rel) => (root) => {
  fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
  fs.rmSync(path.join(root, rel), { force: true });
  fs.symlinkSync(to, path.join(root, rel));
};
const noLinks = { skip: process.platform === 'win32' };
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

  test('held: the folder of the project has another letter case than in git', { skip: process.platform === 'linux' }, () => {
    const env = {};
    const setup = approved(into('apps/web', env), commitAll, (root) => {
      const at = (name) => path.join(root, 'apps', name);
      fs.renameSync(at('web'), at('tmp'));
      fs.renameSync(at('tmp'), at('Web'));
      env.DFW_PROJECT_DIR = env.CLAUDE_PROJECT_DIR = at('Web');
    });
    const r = same(REOPEN, { state, setup, env });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /design: v2 draft/);
  });

  test('refused: the lock names the id of another file as the approved one', () => {
    const forged = (root) => {
      const good = fs.readFileSync(path.join(root, PAGE));
      git(root, 'init', '-q', '-b', 'main');
      edit(root);
      const blob = git(root, 'hash-object', PAGE).trim();
      const changed = fs.readFileSync(path.join(root, PAGE));
      fs.writeFileSync(path.join(root, PAGE), good);
      lockDesign(root, 'v1', (files) => files.map((f) => (PAGE.endsWith(f.path) ? { ...f, blob } : f)));
      fs.writeFileSync(path.join(root, PAGE), changed);
      commitAll(root);
    };
    refused(forged, { says: [/No commit holds design v1/, /design\/screens\/items\/a\.html/], flag: true, why: 'in-no-commit' });
  });

  test('held: the filter rule of the approved files is gone', () => {
    const ruled = (root) => {
      write(root, '.gitattributes', '*.html filter=up\n');
      git(root, 'init', '-q', '-b', 'main');
      git(root, 'config', 'filter.up.clean', "tr 'a-z' 'A-Z'");
      git(root, 'config', 'filter.up.smudge', "tr 'A-Z' 'a-z'");
      lockDesign(root, 'v1', (files) =>
        files.map((f) => ({
          ...f,
          blob: git(root, 'hash-object', f.path.startsWith('docs/') ? f.path.slice(5) : `design/${f.path}`).trim(),
        })),
      );
      commitAll(root);
      fs.rmSync(path.join(root, '.gitattributes'));
      commitAll(root);
    };
    if (process.platform !== 'win32') held(ruled);
  });

  test('refused: moved, and the filter rule names the old folder: how to write the files again', () => {
    if (process.platform === 'win32') return;
    const env = {};
    let at;
    const setup = (root) => {
      at = root;
      write(root, '.gitattributes', 'design/** filter=up\n');
      git(root, 'init', '-q', '-b', 'main');
      git(root, 'config', 'filter.up.clean', "tr 'a-z' 'A-Z'");
      git(root, 'config', 'filter.up.smudge', "tr 'A-Z' 'a-z'");
      lockDesign(root, 'v1', (files) =>
        files.map((f) => ({
          ...f,
          blob: git(root, 'hash-object', f.path.startsWith('docs/') ? f.path.slice(5) : `design/${f.path}`).trim(),
        })),
      );
      // The lock and the root documents go through no filter.
      write(root, '.gitattributes', 'design/** filter=up\ndesign/*.lock.json -filter\n');
      commitAll(root);
      fs.mkdirSync(path.join(root, 'web'));
      git(root, 'mv', 'design', '.dfw', 'web/');
      git(root, 'commit', '-qm', 'moved');
      env.DFW_PROJECT_DIR = path.join(root, 'web');
      env.CLAUDE_PROJECT_DIR = env.DFW_PROJECT_DIR;
    };
    const r = runWith(nativeBinary(), [], REOPEN, { state, setup, env });
    assert.equal(r.code, 1, r.stdout);
    assert.match(r.stderr, /\n {2}git -C <root>\/web add --renormalize design .*&& git -C <root>\/web commit\n/);
    const works = (root) => {
      setup(root);
      git(at, '-C', 'web', 'add', '--renormalize', 'design');
      git(at, 'commit', '-qm', 'again');
    };
    const after = runWith(nativeBinary(), [], REOPEN, { state, setup: works, env });
    assert.equal(after.code, 0, after.stderr);
  });

  test('the history of the whole repository is not searched for a version whose files are here', () => {
    const trace = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'dfw-golden-trace-')), 'git.log');
    const asked = (args, opts) => {
      fs.rmSync(trace, { force: true });
      const r = runWith(nativeBinary(), [], args, { env: { GIT_TRACE: trace }, ...opts });
      return { r, log: fs.readFileSync(trace, 'utf8') };
    };
    const whole = /\*\*\//;
    try {
      const gates = { ...MINIMAL_STATE.gates, G1: GATE, DS: GATE };
      const approve = ['approve', 'G2', '--note', 'ok', '--accept-findings', '--accept-unverified'];
      const first = asked(approve, { state: { ...MINIMAL_STATE, phase: 'concepts', gates }, setup: commitAll });
      assert.equal(first.r.code, 0, first.r.stderr);
      assert.doesNotMatch(first.log, whole);
      const again = asked(REOPEN, { state, setup: (root) => (commitAll(root), lockDesign(root, 'v1')) });
      assert.match(again.r.stderr, /is not committed.*git add design/s);
      assert.doesNotMatch(again.log, whole);
    } finally {
      fs.rmSync(path.dirname(trace), { recursive: true, force: true });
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

  test('a project in a deeper folder of a repository that has nothing of it yet', () => {
    for (const folder of ['web', 'apps/web', 'apps/web app/ü']) {
      const env = {};
      const setup = (root) => {
        git(root, 'init', '-q', '-b', 'main');
        into(folder, env)(root);
        write(root, 'apps/api/x', 'x');
        git(root, 'add', 'apps/api');
      };
      const r = runWith(nativeBinary(), [], APPROVE, { state: draft, setup, env });
      assert.equal(r.code, 0, `${folder}: ${r.stderr}`);
    }
  });

  test('refused: a link in the design, or one for a document', noLinks, () => {
    const outside = (root) => write(root, 'shared/a.html', '<p>shared</p>\n');
    for (const [rel, to] of [
      ['design/screens/cart', '../../shared'],
      ['design/styles/theme.css', '../../shared/a.html'],
      ['design/assets/gone.png', 'nowhere.png'],
      ['PRODUCT.md', 'shared/a.html'],
      ['DESIGN.md', 'shared/a.html'],
    ]) {
      const r = same(APPROVE, { state: draft, setup: (root) => (outside(root), link(to, rel)(root), commitAll(root)) });
      assert.equal(r.code, 1);
      assert.deepEqual(r.files, {});
      assert.ok(r.stderr.includes(`\n  ${rel}\n`) || r.stderr.includes(rel), r.stderr);
      assert.match(r.stderr, /These are links.*Put a copy of the file or folder in the place of each link/s);
    }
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

  describe('the files that were not chosen', () => {
    const MANIFEST = 'design/design.json';
    const TRIAL = 'design/screens/_dir/a.html';
    const variants = (id, ...names) => names.map((name) => ({ id: name, file: `screens/${id}/${name}.html` }));
    /** `items` with the approved variant `a` and two others, and an exploration; `then` before the commit. */
    const choice =
      (then = () => {}) =>
      (root) => {
        const m = JSON.parse(read(root, MANIFEST));
        Object.assign(m.screens[0], { approvedVariant: 'a', variants: variants('items', 'a', 'b', 'c') });
        m.screens.push({ id: '_dir', variants: variants('_dir', 'a') });
        write(root, MANIFEST, JSON.stringify(m, null, 2));
        for (const f of [other('b'), other('c'), TRIAL]) write(root, f, '<p>x</p>\n');
        then(root);
        commitAll(root);
      };
    const other = (name) => `design/screens/items/${name}.html`;
    const prunes = (setup, flags = []) => same([...APPROVE, '--prune', ...flags], { state: draft, setup });

    test('without the flag they are named and stay', () => {
      const r = same(APPROVE, { state: draft, setup: choice() });
      assert.equal(r.code, 0, r.stderr);
      assert.match(r.stdout, /^Not chosen, and part of this version:\n( {2}design\/screens\/.*\n){3}With --prune/m);
      assert.deepEqual(lockOf(r).files.filter((f) => f.path.startsWith('screens/')).length, 4);
    });

    test('with it they are deleted before the design is locked, and the log names them', () => {
      const r = prunes(choice());
      assert.equal(r.code, 0, r.stderr);
      const lock = lockOf(r);
      const gone = ['screens/items/b.html', 'screens/items/c.html', 'screens/_dir/a.html'];
      assert.deepEqual(lock.changes, { since: null, pruned: gone });
      assert.deepEqual(
        lock.files.map((f) => f.path).filter((f) => f.startsWith('screens/')),
        ['screens/items/a.html'],
      );
      const m = JSON.parse(r.files[MANIFEST]);
      assert.deepEqual(
        m.screens.map((s) => [s.id, s.variants.length]),
        [['items', 1]],
      );
      for (const f of gone) assert.match(r.files['design/CHANGELOG.md'], new RegExp(`^- \`${f}\`$`, 'm'));
      // The version matches its lock, a commit holds it, and it can be opened again.
      const round = (root) => [choice(), (at) => dfw(at, ...APPROVE, '--prune'), commitAll].forEach((step) => step(root));
      assert.equal(same(['verify-snapshot'], { state: draft, setup: round }).code, 0);
      assert.equal(same(REOPEN, { state: draft, setup: round }).code, 0);
    });

    test('refused, and nothing changed: not committed, changed since, already approved, another gate', () => {
      const refuses = (r, says) => {
        assert.equal(r.code, 1, r.stdout);
        assert.match(r.stderr, says);
        assert.deepEqual(r.files, {});
      };
      const twice = (after) => (root) => [choice(), after].forEach((step) => step(root));
      const added = (root) => git(root, 'rm', '-q', '--cached', TRIAL);
      refuses(
        prunes(twice((root) => write(root, other('b'), 'new'))),
        /^Nothing was deleted or approved: .*\n {2}design\/screens\/items\/b\.html\n.*git add design/m,
      );
      refuses(prunes(twice((root) => (added(root), git(root, 'commit', '-q', '-m', 'x')))), /^ {2}design\/screens\/_dir\/a\.html$/m);
      // The last commit names it, and git could not give it back.
      refuses(prunes(twice(without(`HEAD:${other('b')}`))), /"git fetch --refetch --filter=blob:limit=1g"/);
      refuses(prunes(twice((root) => (approve(root), commitAll(root)))), /already approved/);
      refuses(same(['approve', 'G1', '--note', 'ok', '--prune'], { state: draft }), /--prune is for "dfw approve G2"/);
    });

    test('a file with an open comment stays, one that git kept is named once in the log', () => {
      const c = { id: 'fb_001', screen: 'items', variant: 'b', file: other('b'), comment: 'x', status: 'open', target: {}, thread: [] };
      const session = JSON.stringify({ id: 'rv_1', createdAt: NOW, comments: [c] });
      const r = prunes(
        choice((root) => write(root, '.dfw/reviews/rv_1.json', session)),
        ['--accept-open-comments'],
      );
      assert.equal(r.code, 0, r.stderr);
      assert.match(r.stdout, /^design\/screens\/items\/b\.html stays: comment fb_001 on it is not closed\.$/m);
      assert.deepEqual(lockOf(r).changes.pruned, ['screens/items/c.html', 'screens/_dir/a.html']);

      const before = (root) => [choice(), approve, commitAll, reopen].forEach((step) => step(root));
      const next = prunes(before);
      assert.equal(next.code, 0, next.stderr);
      assert.deepEqual(lockOf(next).changes.removed.length, 3);
      assert.equal(next.files['design/CHANGELOG.md'].split('screens/items/b.html').length, 2);
    });
  });

  describe('approve G2 --prune: what is safe to delete', () => {
    const page = (screen, name) => `design/screens/${screen}/${name}.html`;
    const [B, C, TRIAL] = [page('orders', 'b'), page('orders', 'c'), page('_dir', 'a')];
    const variant = (screen, id) => ({ id, label: id, file: `screens/${screen}/${id}.html` });
    /** `home`, `orders` with a chosen `a` and two others, `_dir`; `change` gets the manifest and the project before the commit. */
    const design =
      (change = () => {}) =>
      (root) => {
        const m = JSON.parse(read(root, 'design/design.json'));
        m.screens = [
          { id: 'home', title: 'Home', page: m.screens[0].page, variants: [variant('home', 'a')] },
          {
            id: 'orders',
            title: 'Orders',
            page: m.screens[0].page,
            approvedVariant: 'a',
            variants: ['a', 'b', 'c'].map((id) => variant('orders', id)),
          },
          { id: '_dir', title: 'Dir', variants: [variant('_dir', 'a')] },
        ];
        fs.rmSync(path.join(root, 'design/screens'), { recursive: true });
        for (const s of m.screens) for (const v of s.variants) write(root, `design/${v.file}`, `<p>${s.id} ${v.id}</p>\n`);
        change(m, root);
        write(root, 'design/design.json', JSON.stringify(m, null, 2));
        commitAll(root);
      };
    /** The run on a project that is looked at afterwards: its result, and which files are left. */
    const prune = (setup, flags = []) => {
      let at;
      const kept = (r) => new Set(r.files['design/approval.lock.json'] ? lockOf(r).files.map((f) => `design/${f.path}`) : []);
      const r = runWith(nativeBinary(), [], [...APPROVE, '--prune', ...flags], {
        state: draft,
        setup: (root) => ((at = root), setup(root)),
      });
      return { ...r, at, kept: kept(r) };
    };
    const untouched = (r, says) => {
      assert.equal(r.code, 1, r.stdout);
      assert.match(r.stderr, /Nothing was deleted or approved/);
      assert.match(r.stderr, says);
      assert.ok(!(LOCK in r.files), 'not approved');
    };

    /** Another dfw approves for some seconds, and `change` happens in that time, after the checks. */
    const meanwhile = (change) => (root) => {
      const lock = path.join(root, '.dfw/cache/approval.lock');
      fs.mkdirSync(lock, { recursive: true });
      const code = `const fs = require('fs'); const [root, lock] = process.argv.slice(1);
        fs.writeFileSync(lock + '/owner', 'other\\n' + process.pid + '\\n');
        setTimeout(() => { process.chdir(root); (${change})(fs); fs.rmSync(lock, { recursive: true }); }, 4000);`;
      spawn(process.execPath, ['-e', code, root, lock], { detached: true, stdio: 'ignore' }).unref();
      while (!fs.existsSync(path.join(lock, 'owner'))) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
    };

    test('work saved in a file while the approval runs is not deleted', () => {
      const saved = "(fs) => fs.writeFileSync('design/screens/orders/b.html', 'an hour of work')";
      const r = prune((root) => (design()(root), meanwhile(saved)(root)));
      untouched(r, /design\/screens\/orders\/b\.html/);
      assert.ok(!Object.keys(r.files).some((f) => f === C || f === TRIAL), 'nothing else went either');
    });

    test('a screen that came into the manifest while the approval runs', () => {
      const added = `(fs) => {
        const m = JSON.parse(fs.readFileSync('design/design.json', 'utf8'));
        m.screens.unshift({ id: 'new', title: 'New', variants: [] });
        fs.writeFileSync('design/design.json', JSON.stringify(m, null, 2));
      }`;
      const r = prune((root) => (design()(root), meanwhile(added)(root)));
      untouched(r, /design\/design\.json/);
      const m = JSON.parse(r.files['design/design.json']);
      assert.deepEqual(
        m.screens.map((s) => [s.id, s.variants.length]),
        [
          ['new', 0],
          ['home', 1],
          ['orders', 3],
          ['_dir', 1],
        ],
      );
    });

    test('the chosen file under another spelling stays', () => {
      const spellings = ['./screens/orders/a.html', 'screens//orders/a.html', 'screens/home/../orders/a.html'];
      if (process.platform !== 'linux') spellings.push('screens/orders/A.html', 'screens/Orders/a.html');
      for (const file of spellings) {
        const r = prune(design((m) => (m.screens[1].variants[1].file = file)));
        assert.equal(r.code, 0, `${file}: ${r.stderr}`);
        assert.ok(r.kept.has(page('orders', 'a')), file);
        // A path with `..` is no file of the design at all.
        if (!file.includes('..')) assert.match(r.stdout, /orders\/a\.html stays: a variant that stays has the same file/);
      }
    });

    test('a file that a kept file of the design may need stays, and the output says so', () => {
      const says = (r, from) => {
        assert.equal(r.code, 0, `${from}: ${r.stderr}`);
        assert.ok(r.kept.has(B), from);
        assert.match(r.stdout, new RegExp(`^design/screens/orders/b\\.html stays: ${from.replace(/[.]/g, '\\.')} `, 'm'));
        assert.ok(!r.kept.has(C), 'what nothing names goes');
      };
      const home = (text) => design((_, root) => write(root, page('home', 'a'), text));
      for (const text of [
        '<iframe src="../orders/b.html"></iframe>',
        '<object data="../orders/b.html"></object>',
        '<a href="../orders/B.html">x</a>',
        '<a href="../orders/%62.html">x</a>',
        '<script>open("{{base}}screens/orders/b.html")</script>',
        '<a href="http://localhost:4173/design/screens/orders/b.html">x</a>',
        '<a href="x/../../orders/x/../b.html#orders/b.html">x</a>',
        '<a href="../orders/&#98;.html">x</a>',
        '<a href="../orders/b\n.html">x</a>',
        '<style>a { background: url("../orders/\\62 .html") }</style>',
        '<script>open("../orders/\\u0062.html")</script>',
      ])
        says(prune(home(text), ['--accept-findings']), page('home', 'a'));
      for (const [file, text] of [
        ['design/screens/overview.html', '<a href="orders/b.html">x</a>'],
        ['design/screens/overview.html', '<a data-dfw-goto="orders/b">x</a>'],
        ['design/screens/orders/note.html', '<iframe src="b.html"></iframe>'],
        ['design/flow.js', 'const next = "b.html";'],
        ['PRODUCT.md', 'See design/screens/orders/b.html.'],
      ])
        says(
          prune(
            design((_, root) => write(root, file, text)),
            ['--accept-findings'],
          ),
          file,
        );
      const flow = design((m) => (m.flows = [{ id: 'f', from: 'home', to: 'orders/b' }]));
      says(prune(flow, ['--accept-findings']), 'design/design.json');
      // A name alone does not say which file is meant.
      says(prune(home('<a href="b.html">x</a>'), ['--accept-findings']), page('home', 'a'));
      const longer = prune(home('<a href="ab.html">x</a> <a href="../my-b.html">y</a>'), ['--accept-findings']);
      assert.ok(!longer.kept.has(B), longer.stdout);
    });

    test('a folder with a space, a name with an accent, a page that is no text: the files stay', () => {
      const spaced = 'design/screens/my orders/b.html';
      const move = (file, text) =>
        design((m, root) => {
          write(root, `design/${file}`, '<p>x</p>');
          m.screens[1].variants[1].file = file;
          write(root, page('home', 'a'), text);
        });
      for (const text of ['<a href="../my%20orders/b.html">x</a>', '<a href="../my orders/b.html">x</a>']) {
        const r = prune(move('screens/my orders/b.html', text), ['--accept-findings']);
        assert.ok(r.kept.has(spaced), r.stdout + r.stderr);
      }
      // One disk writes the accent as a letter of its own, another as a part of the letter.
      const accent = prune(move('screens/orders/caf\u00e9.html', '<a href="../orders/cafe\u0301.html">x</a>'), ['--accept-findings']);
      assert.match(accent.stdout, /caf.*\.html stays: its name has letters/);
      const wide = Buffer.from('\ufeff<a href="../orders/b.html">x</a>', 'utf16le');
      const r = prune(
        design((_, root) => fs.writeFileSync(path.join(root, 'design/screens/overview.html'), wide)),
        ['--accept-findings'],
      );
      assert.equal(r.code, 0, r.stderr);
      for (const file of [B, C, TRIAL]) assert.ok(r.kept.has(file), file);
      assert.match(r.stdout, /orders\/b\.html stays: design\/screens\/overview\.html cannot be read as text/);
    });

    /** What a first run in the same project says when it fails. */
    const failed = (root) => {
      try {
        dfw(root, ...APPROVE, '--prune', '--accept-findings');
      } catch (err) {
        return err.message;
      }
      return assert.fail('it was approved');
    };

    test('stopped before the lock was written: the next approval names the deleted files', () => {
      const stopped = (root) => {
        design()(root);
        // The lock cannot be written: a folder is in its place.
        fs.mkdirSync(path.join(root, LOCK, 'x'), { recursive: true });
        const first = failed(root);
        assert.match(first, /design\/approval\.lock\.json/);
        assert.ok(!fs.existsSync(path.join(root, B)), first);
        fs.rmSync(path.join(root, LOCK), { recursive: true });
      };
      const r = prune(stopped, ['--accept-findings']);
      assert.equal(r.code, 0, r.stderr);
      const names = [B, C, TRIAL].map((f) => f.slice('design/'.length));
      assert.deepEqual(lockOf(r).changes.pruned.sort(), names.sort());
    });

    test('the own .gitignore of the cache stays, and nothing is written through a link', () => {
      const file = '.dfw/cache/.gitignore';
      const works = (change) => {
        const r = prune((root) => (design()(root), change(root)), ['--accept-findings']);
        assert.equal(r.code, 0, r.stderr);
        return r.files;
      };
      assert.ok(!(file in works((root) => write(root, file, '*\n!keep.txt\n'))));
      works((root) => fs.mkdirSync(path.join(root, file), { recursive: true }));
      if (process.platform === 'win32') return;
      const mine = '.dfw/mine.txt';
      assert.ok(!(mine in works((root) => (write(root, mine, 'mine'), link('../mine.txt', file)(root)))));
      const other = '.dfw/other';
      const folder = works((root) => (write(root, `${other}/x`, 'x'), link('other', '.dfw/cache')(root)));
      assert.ok(!(`${other}/.gitignore` in folder), Object.keys(folder).join());
    });

    const root0 = process.platform === 'win32' || process.getuid?.() === 0;
    test('what cannot be written is named', { skip: root0 }, () => {
      const refuses = (root, says, folder) => {
        if (folder) fs.chmodSync(path.join(root, folder), 0o555);
        const said = failed(root);
        if (folder) fs.chmodSync(path.join(root, folder), 0o755);
        assert.match(said, says);
      };
      const r = prune(
        (root) => {
          design()(root);
          fs.rmSync(path.join(root, '.dfw/cache'), { recursive: true, force: true });
          refuses(root, /\.dfw\/cache.*Permission denied/, '.dfw');
          link('gone', '.dfw/cache')(root);
          refuses(root, /\.dfw\/cache/);
          fs.unlinkSync(path.join(root, '.dfw/cache'));
          refuses(root, /design\/design\.json.*Permission denied.*git checkout -- .*design\/screens\/orders\/b\.html/s, 'design');
          git(root, 'checkout', '--', 'design');
        },
        ['--accept-findings'],
      );
      assert.equal(r.code, 0, r.stderr);
    });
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

describe('history: an earlier version', { skip: skipReason() }, () => {
  const draftOf = (version) => (root) => {
    const s = JSON.parse(fs.readFileSync(path.join(root, '.dfw/state.json'), 'utf8'));
    s.design = { ...s.design, version, status: 'draft', locked: false };
    write(root, '.dfw/state.json', JSON.stringify(s));
  };
  const lock = (version) => (root) => lockDesign(root, version);
  /** v1 and v2 approved with a commit each, then a changed draft of v3. */
  const three = [lock('v1'), commitAll, edit, lock('v2'), commitAll, draftOf(3), edit, commitAll];
  const steps =
    (...list) =>
    (root) => {
      for (const step of list) step(root);
    };
  const ask = (setup, version, code, says) => {
    const r = same(['verify-snapshot', version], { state, setup });
    assert.equal(r.code, code, r.stdout + r.stderr);
    for (const part of [says].flat()) assert.match(r.stdout + r.stderr, part);
    return r;
  };
  const COMMIT = /is intact: commit [0-9a-f]{12} holds it/;

  test('found in the branch: rewritten, committed in two steps, a merge of two with one number', () => {
    ask(steps(...three), 'v1', 0, COMMIT);
    ask(steps(...three), 'v2', 0, COMMIT);
    ask(
      steps(...three, (root) => git(root, 'rebase', '-q', '--root', '--force-rebase')),
      'v1',
      0,
      COMMIT,
    );
    const apart = (root) => {
      git(root, 'init', '-q', '-b', 'main');
      git(root, 'add', LOCK);
      git(root, 'commit', '-q', '-m', 'the lock');
      commitAll(root);
    };
    ask(steps(lock('v1'), apart, draftOf(2), edit, commitAll), 'v1', 0, COMMIT);
    const merged = (root) => {
      commitAll(root);
      git(root, 'checkout', '-q', '-b', 'feature');
      steps(edit, edit, lock('v1'), commitAll)(root);
      git(root, 'checkout', '-q', 'main');
      steps(lock('v1'), commitAll)(root);
      git(root, 'merge', '-q', '-s', 'ours', '--no-edit', 'feature');
      steps(draftOf(2), edit, commitAll)(root);
    };
    ask(merged, 'v1', 0, COMMIT);
    // The state of the other side: its v1 is in the second parent.
    ask(
      steps(merged, (root) => git(root, 'checkout', '-q', 'feature', '--', '.dfw'), draftOf(2)),
      'v1',
      0,
      COMMIT,
    );
  });

  test('found elsewhere: another branch, a copy of 0.6 on disk and removed', () => {
    const branch = (root) => {
      commitAll(root);
      git(root, 'checkout', '-q', '-b', 'feature');
      steps(...three)(root);
      const s = fs.readFileSync(path.join(root, '.dfw/state.json'), 'utf8');
      git(root, 'checkout', '-q', 'main');
      write(root, '.dfw/state.json', s);
    };
    ask(branch, 'v1', 0, COMMIT);
    const copy = (root) => copyDesign(root, 'v1');
    ask(steps(copy, draftOf(2), edit), 'v1', 0, /its copy in design\/approved\/ is as it was approved/);
    const removed = (root) => git(root, 'rm', '-rq', 'design/approved');
    ask(steps(copy, commitAll, removed, draftOf(2), edit, commitAll), 'v1', 0, COMMIT);
    // The copy was committed when design/ was a new draft already.
    ask(steps(copy, draftOf(2), edit, commitAll, removed, commitAll), 'v1', 0, COMMIT);
    // 0.6 on Windows: hashes of CRLF files and a Thumbs.db git ignores; git stores LF.
    const windows = (root) => {
      const page = path.join(root, PAGE);
      fs.writeFileSync(page, fs.readFileSync(page, 'utf8').replaceAll('\n', '\r\n'));
      write(root, 'design/Thumbs.db', 'x');
      write(root, '.gitignore', 'Thumbs.db\n');
      write(root, '.gitattributes', '* text=auto\n');
      copyDesign(root, 'v1');
      steps(commitAll, removed, draftOf(2), edit, commitAll)(root);
    };
    ask(windows, 'v1', 0, COMMIT);
  });

  test('in no commit: why, and the next step', () => {
    const never = [commitAll, lock('v1'), edit, lock('v2'), commitAll];
    ask(steps(...never), 'v1', 3, /never committed, or its commit was dropped \(a squash merge/);
    const amended = (root) => git(root, 'commit', '-q', '--amend', '-a', '-m', 'amended');
    ask(steps(lock('v1'), commitAll, draftOf(2), edit, amended), 'v1', 3, /an amended commit/);
    // A squash merge keeps the last version.
    const squashed = (root) => {
      commitAll(root);
      git(root, 'checkout', '-q', '-b', 'feature');
      steps(...three.slice(0, 5))(root);
      git(root, 'checkout', '-q', 'main');
      git(root, 'merge', '-q', '--squash', 'feature');
      git(root, 'commit', '-q', '-m', 'squashed');
      git(root, 'branch', '-q', '-D', 'feature');
    };
    ask(squashed, 'v2', 0, /matches its lock/);
    ask(squashed, 'v1', 3, /never committed, or its commit was dropped/);
    const shallow = (root) => {
      const origin = `${root}-origin`;
      steps(...three.slice(0, 5))(root);
      fs.renameSync(root, origin);
      git(path.dirname(root), 'clone', '-q', '--depth', '1', `file://${origin}`, root);
    };
    ask(shallow, 'v2', 0, /matches its lock/);
    ask(shallow, 'v1', 3, /git fetch --unshallow/);
    ask(steps(lock('v1'), draftOf(2), edit), 'v1', 3, /needs git, and this project is in no git repository/);
    // A filter that came between the approval and the commit.
    const filtered = (root) => {
      lockDesign(root, 'v1');
      git(root, 'init', '-q', '-b', 'main');
      write(root, '.gitattributes', '*.html filter=upper\n');
      git(root, 'config', 'filter.upper.clean', "tr 'a-z' 'A-Z'");
      steps(commitAll, draftOf(2), edit, commitAll)(root);
    };
    ask(filtered, 'v1', 3, [/Commit [0-9a-f]{12} has its lock/, /design\/screens\/items\/a\.html/, /an attribute or a filter/]);
    const lost = same(['verify-snapshot', 'v1'], {
      state: { ...MINIMAL_STATE, phase: 'concepts' },
      setup: steps(commitAll, lock('v1'), edit, (root) => dfw(root, ...LOST)),
    });
    assert.equal(lost.code, 3);
    assert.match(lost.stderr, /was given up at 2026-01-02T/);
  });

  test('found under another folder: the project was moved, or renamed by letter case', () => {
    const env = {};
    const moved = (from, to) => (root) => {
      into(from, env)(root);
      inside(
        env,
        lock('v1'),
        () => commitAll(root),
        draftOf(2),
        edit,
        () => commitAll(root),
      )();
      const old = path.join(root, from);
      env.DFW_PROJECT_DIR = env.CLAUDE_PROJECT_DIR = path.join(root, to);
      const names = fs.readdirSync(old).filter((name) => name !== '.git');
      const tmp = path.join(path.dirname(root), 'moving');
      fs.mkdirSync(tmp);
      for (const name of names) fs.renameSync(path.join(old, name), path.join(tmp, name));
      if (from !== '.') fs.rmdirSync(old);
      fs.mkdirSync(path.join(root, to), { recursive: true });
      for (const name of names) fs.renameSync(path.join(tmp, name), path.join(root, to, name));
      fs.rmdirSync(tmp);
    };
    const says = (from, to, commit, words) => {
      const setup = (root) => (moved(from, to)(root), commit && commitAll(root));
      const r = runWith(nativeBinary(), [], ['verify-snapshot', 'v1'], { state, setup, env });
      assert.equal(r.code, 0, `${from} to ${to}: ${r.stderr}`);
      assert.match(r.stdout, words);
    };
    says('old', 'web', true, /commit [0-9a-f]{12} holds it, with the project in old\/\./);
    says('old', 'web', false, /commit [0-9a-f]{12} holds it, with the project in old\/\./);
    says('.', 'apps/web', true, /holds it, with the project at the top of the repository\./);
    if (process.platform !== 'linux') says('web', 'Web', false, COMMIT);
  });

  test('not found: a lock whose list is not the approved one, or names the id of another file', () => {
    // The hash is right and the list is not.
    const list = (root) => {
      lockDesign(root, 'v1');
      const file = path.join(root, LOCK);
      const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
      doc.files.pop();
      write(root, LOCK, JSON.stringify(doc));
    };
    ask(steps(list, commitAll, draftOf(2), edit, commitAll), 'v1', 3, /is in no commit/);
    const forged = (root) => {
      git(root, 'init', '-q', '-b', 'main');
      const blob = git(root, 'hash-object', 'design/design.json').trim();
      lockDesign(root, 'v1', (files) => files.map((f) => (PAGE.endsWith(f.path) ? { ...f, blob } : f)));
      fs.copyFileSync(path.join(root, 'design/design.json'), path.join(root, PAGE));
      steps(commitAll, draftOf(2), edit, commitAll)(root);
    };
    ask(forged, 'v1', 3, [/has its lock, but there these files are missing or different/, /design\/screens\/items\/a\.html/]);
  });

  test('links: what they lead to is not covered, and the checks say so', noLinks, () => {
    const cart = 'design/screens/cart';
    // As 0.7 before this check wrote it: without what the link leads to.
    const unlinked = (root) => lockDesign(root, 'v1', (files) => files.filter((f) => !f.path.startsWith('screens/cart')));
    const linked = steps((root) => write(root, 'shared/a.html', '<p>shared</p>\n'), link('../../shared', cart), unlinked, commitAll);
    ask(linked, 'v1', 2, /link: screens\/cart \(the approval does not cover what it leads to\)/);
    ask(steps(unlinked, commitAll, link('../../shared', cart)), 'v1', 2, /link: screens\/cart/);
    ask(steps(linked, draftOf(2), edit, commitAll), 'v1', 2, [
      /v1 had links/,
      /design\/screens\/cart/,
      /Everything else is intact: commit/,
    ]);
    for (const setup of [linked, steps(linked, draftOf(2))]) {
      const handoff = same(['handoff'], { state, setup });
      assert.equal(handoff.code, 1);
      assert.match(handoff.stderr, /screens\/cart/);
    }
    const check = runWith(nativeBinary(), [], ['check', '--json'], { state, setup: linked });
    assert.match(check.stdout, /link: screens\/cart/);
    // The next version can be made: the link does not make v1 a lost one.
    const reopened = same(REOPEN, { state, setup: linked });
    assert.equal(reopened.code, 0, reopened.stderr);
  });

  // What git says about an object it does not have differs from version to version, so none of it is
  // in what dfw prints.
  const NOT_KNOWN = [/not known whether a commit holds design v1/, /"git fetch --refetch --filter=blob:limit=1g"/];
  const unknown = (r, code) => {
    assert.equal(r.code, code, r.stdout + r.stderr);
    for (const part of NOT_KNOWN) assert.match(r.stdout + r.stderr, part);
    assert.doesNotMatch(r.stdout + r.stderr, /in no commit|No commit|promisor|git refused/);
  };
  /** The project as a clone made with `--filter=<filter>`. */
  const partial =
    (filter, ...list) =>
    (root) => {
      const origin = `${root}-origin`;
      steps(...list)(root);
      fs.renameSync(root, origin);
      git(origin, 'config', 'uploadpack.allowFilter', 'true');
      git(path.dirname(root), 'clone', '-q', `--filter=${filter}`, `file://${origin}`, root);
    };

  test('a clone without the contents: the next step works', () => {
    const cloned = partial('blob:none', ...three.slice(0, 5));
    unknown(same(['verify-snapshot', 'v1'], { state, setup: cloned }), 3);
    const fetched = (root) => git(root, 'fetch', '-q', '--refetch', '--filter=blob:limit=1g');
    ask(steps(cloned, fetched), 'v1', 0, COMMIT);
    // Without the contents of any older version, and without their folders.
    for (const filter of ['blob:none', 'tree:0']) unknown(same(['verify-snapshot', 'v1'], { state, setup: partial(filter, ...three) }), 3);
  });

  test('an object that is not here is never taken for a version in no commit', () => {
    const first = 'HEAD~2';
    // The lock, a page, a folder on the way to the lock, and every folder of the commit.
    const gone = [LOCK, PAGE, 'design', ''].map((name) => without(`${first}:${name}`));
    for (const harm of gone) unknown(same(['verify-snapshot', 'v1'], { state, setup: steps(...three, harm) }), 3);
    const setup = steps(...three, gone[0]);
    unknown(same(['handoff', 'v1'], { state, setup }), 1);
    const doctor = runWith(nativeBinary(), [], ['doctor'], { state, setup });
    assert.match(doctor.stdout, /approved v1 can be read back.*not known whether a commit holds design v1/);
    // Another commit has all of v1.
    const twice = [lock('v1'), commitAll, edit, commitAll, draftOf(2), edit, commitAll];
    ask(steps(...twice, without(`HEAD~1:${PAGE}`)), 'v1', 0, COMMIT);
  });

  test('reopen: an object that is not here is not known, and not lost', () => {
    const only = [lock('v1'), commitAll, edit, commitAll];
    const setups = [LOCK, PAGE].map((name) => steps(...only, without(`HEAD~1:${name}`)));
    // The lock has not changed since, so without it the last commit is not whole either.
    for (const setup of [...setups, partial('blob:none', ...only)]) unknown(same(REOPEN, { state, setup }), 1);
    const given = same(LOST, { state, setup: setups[1] });
    assert.equal(given.code, 0, given.stderr);
    assert.equal(JSON.parse(given.files['.dfw/state.json']).history.pop().lost, 'incomplete');
    // The files are the approved ones, and git could not give this one back.
    unknown(same(REOPEN, { state, setup: steps(lock('v1'), commitAll, without(`HEAD:${PAGE}`)) }), 1);
    // An earlier version that is not here does not hide what to do about this one.
    const uncommitted = steps(partial('blob:none', ...three.slice(0, 5)), edit, lock('v3'));
    assert.match(same(REOPEN, { state, setup: uncommitted }).stderr, /Design v3 is not committed.*git add design/s);
  });

  /** The folder `verify-snapshot v1` prints, and what is in it. */
  const folderOf = (root) => {
    const said = dfw(root, 'verify-snapshot', 'v1');
    const folder = said.split('\nIts files: ')[1].trim();
    const files = fs.readdirSync(folder, { recursive: true, withFileTypes: true }).filter((f) => f.isFile());
    return { folder, files: files.map((f) => path.relative(folder, path.join(f.parentPath, f.name)).split(path.sep).join('/')).sort() };
  };

  test('the folder of a version: laid out like a project, ignored by git, never trusted', () => {
    let page, files, dirty;
    const setup = (root) => {
      write(root, 'PRODUCT.md', '# Product\n');
      write(root, 'design/assets/logo.png', Buffer.from([0, 255, 13, 10, 10, 0]));
      steps(lock('v1'), commitAll, draftOf(2), edit, commitAll)(root);
      write(root, 'PRODUCT.md', '# Another\n');
      const first = folderOf(root);
      page = fs.readFileSync(path.join(first.folder, PAGE), 'utf8');
      files = first.files;
      assert.deepEqual([...fs.readFileSync(path.join(first.folder, 'design/assets/logo.png'))], [0, 255, 13, 10, 10, 0]);
      assert.equal(fs.readFileSync(path.join(first.folder, 'PRODUCT.md'), 'utf8'), '# Product\n');
      dirty = git(root, 'status', '--porcelain');
      // Changed, missing and added files: the folder is written again.
      for (const harm of [
        () => fs.appendFileSync(path.join(first.folder, PAGE), 'x'),
        () => fs.rmSync(path.join(first.folder, PAGE)),
        () => write(first.folder, 'design/other.html', 'x'),
      ]) {
        harm();
        assert.deepEqual(folderOf(root).files, files);
        assert.equal(fs.readFileSync(path.join(first.folder, PAGE), 'utf8'), page);
      }
      assert.deepEqual(fs.readdirSync(path.dirname(first.folder)), [path.basename(first.folder)]);
    };
    ask(setup, 'v1', 0, /\nIts files: .*v1-[0-9a-f]{12}\n/);
    assert.ok(files.includes('PRODUCT.md') && files.includes(PAGE));
    assert.ok(!files.includes(LOCK));
    assert.doesNotMatch(page, /edited/);
    assert.equal(dirty, ' M PRODUCT.md\n');
  });

  test('the folder of a version: from a copy of 0.6, and a file git keeps through a filter', () => {
    const copied = (root) => {
      write(root, 'PRODUCT.md', '# Product\n');
      copyDesign(root, 'v1');
      steps(draftOf(2), edit)(root);
      const { files } = folderOf(root);
      assert.ok(files.includes('PRODUCT.md') && !files.includes('docs/PRODUCT.md'));
    };
    ask(copied, 'v1', 0, /its copy in/);
    // The lock has the id git gave the file, and its smudge program fails when it is started.
    const kept = (root) => {
      git(root, 'init', '-q', '-b', 'main');
      write(root, '.gitattributes', '*.html filter=upper\n');
      git(root, 'config', 'filter.upper.clean', "tr 'a-z' 'A-Z'");
      git(root, 'config', 'filter.upper.smudge', 'false');
      git(root, 'config', 'filter.upper.required', 'true');
      lockDesign(root, 'v1', (files) =>
        files.map((f) => ({
          ...f,
          blob: git(root, 'hash-object', f.path.startsWith('docs/') ? f.path.slice(5) : `design/${f.path}`).trim(),
        })),
      );
      steps(commitAll, draftOf(2), edit, commitAll)(root);
    };
    ask(kept, 'v1', 0, [/is intact: commit/, /design\/screens\/items\/a\.html/, /git worktree add <folder> [0-9a-f]{40}/]);
  });

  test('doctor: each earlier version, a squashed one as a warning, the exit code as before', () => {
    const squashed = (root) => {
      steps(lock('v1'), commitAll, (r) => git(r, 'checkout', '-q', '-b', 'feature'))(root);
      steps(edit, lock('v2'), commitAll, edit, lock('v3'), commitAll)(root);
      git(root, 'checkout', '-q', 'main');
      git(root, 'merge', '-q', '--squash', 'feature');
      git(root, 'commit', '-q', '-m', 'squashed');
      git(root, 'branch', '-q', '-D', 'feature');
    };
    const { code, stdout } = runWith(nativeBinary(), [], ['doctor'], { state, setup: squashed });
    assert.equal(code, 0);
    const lines = stdout.split('\n').filter((l) => /approved (v\d|design)/.test(l));
    assert.equal(lines.length, 3, stdout);
    assert.match(lines[0], /^ok {3}approved design matches its lock/);
    assert.match(lines[1], /^ok {3}approved v1 can be read back - commit [0-9a-f]{12} holds it$/);
    assert.match(lines[2], /^WARN approved v2 can be read back - Design v2 is in no commit: .*a squash merge/);
  });

  test('a long history: the version in the oldest of 2,000 commits, and one that is in none', () => {
    const long = (root) => {
      steps(lock('v1'), commitAll, draftOf(2), edit, commitAll)(root);
      const commit = (n) =>
        [
          'commit refs/heads/main',
          `committer Test <test@example.com> ${1767225600 + n} +0000`,
          'data 0',
          n ? '' : 'from refs/heads/main^0',
          'M 100644 inline design/note.html',
          `data ${String(n).length}`,
          `${n}\n`,
        ]
          .filter(Boolean)
          .join('\n');
      const input = Array.from({ length: 2000 }, (_, n) => commit(n)).join('\n');
      execFileSync('git', ['fast-import', '--quiet'], { cwd: root, input, timeout: 60_000 });
      assert.equal(git(root, 'rev-list', '--count', 'HEAD').trim(), '2002');
    };
    const asked = (setup) => runWith(nativeBinary(), [], ['verify-snapshot', 'v1'], { state, setup });
    const found = asked(long);
    assert.match(found.stdout, COMMIT, found.stderr);
    const dropped = asked((root) => {
      long(root);
      const file = path.join(root, '.dfw/state.json');
      fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace(/"hash": ?"[0-9a-f]{4}/g, '"hash":"0000'));
    });
    assert.equal(dropped.code, 3);
    assert.match(dropped.stderr, /is in no commit/);
  });

  test('names: one that differs in letter case only, two of them, an unknown version, a path that leaves', () => {
    /** The folder in the commit is `Screens`, the lock says `screens`. */
    const renamed = (root) => {
      steps(lock('v1'), commitAll)(root);
      git(root, 'mv', 'design/screens', 'design/x');
      git(root, 'mv', 'design/x', 'design/Screens');
      git(root, 'commit', '-q', '--amend', '-m', 'renamed');
      draftOf(2)(root);
      fs.rmSync(path.join(root, 'design/Screens'), { recursive: true });
      commitAll(root);
    };
    ask(renamed, 'v1', 0, COMMIT);
    ask(steps(...three), 'v7', 1, /There is no approved design "v7"\. Approved: v1, v2\./);
    const leaves = (root) => {
      lockDesign(root, 'v1', (files) => [...files, { path: '../../x', sha256: files[0].sha256 }]);
      steps(commitAll, draftOf(2), edit, commitAll)(root);
    };
    ask(leaves, 'v1', 3, /is in no commit/);
  });
});

describe('history: the copies of 0.6', { skip: skipReason() }, () => {
  const COPY = 'design/approved/v1';
  const migrate = (...steps) => {
    const r = same(['migrate'], { state, setup: (root) => steps.forEach((step) => step(root)) });
    assert.equal(r.code, 0, r.stderr);
    assert.deepEqual(r.files, {}, 'it only prints');
    return r.stdout;
  };
  const copied = (version) => (root) => copyDesign(root, version);
  /** v2 with a lock beside the design, as the first approval of this version leaves it. */
  const locked = (root) => (edit(root), lockDesign(root, 'v2'));

  test('no copies', () => assert.match(migrate(commitAll), /^Nothing to clean up/));

  test('the copy with the only lock stays, an older one can go', () => {
    assert.match(migrate(copied('v1'), commitAll), /^design\/approved\/v1 stays: it has the only lock/);
    const both = migrate(copied('v1'), edit, copied('v2'), commitAll);
    assert.match(both, /^ {2}git rm -r -q design\/approved\/v1 && git commit/m);
    assert.match(both, /^design\/approved\/v2 stays: it has the only lock/m);
  });

  test('the lock beside the design is of another version: the copy of the approved one stays', () => {
    // 0.7 approved v1, then somebody approved v2 with 0.6, which leaves the lock of v1 where it is.
    const mixed = (root) => {
      lockDesign(root, 'v1');
      const lock = fs.readFileSync(path.join(root, LOCK));
      edit(root);
      copyDesign(root, 'v2');
      fs.writeFileSync(path.join(root, LOCK), lock);
    };
    assert.match(migrate(mixed, commitAll), /^design\/approved\/v2 stays: it has the only lock/);
  });

  test('what no commit has stays', () => {
    assert.match(migrate(commitAll, copied('v1'), locked), /^design\/approved\/v1 stays: the last commit does not have all of it/);
    const changed = (root) => write(root, `${COPY}/screens/items/a.html`, 'x');
    assert.match(migrate(copied('v1'), locked, commitAll, changed), /for example design\/approved\/v1\/screens\/items\/a\.html/);
    const own = (root) => write(root, 'design/approved/notes/x.md', 'x');
    assert.match(migrate(own, commitAll), /^design\/approved\/notes stays: it is no copy/);
  });

  test('after the command the version is still there', () => {
    const removed = (root) => {
      const said = dfw(root, 'migrate');
      const [, folders] = said.match(/^ {2}git rm -r -q (.*) && git commit/m);
      git(root, 'rm', '-r', '-q', ...folders.split(' '));
      commitAll(root);
      assert.ok(!fs.existsSync(path.join(root, COPY)));
    };
    const setup = (root) => [copied('v1'), locked, commitAll, removed].forEach((step) => step(root));
    const r = same(['verify-snapshot', 'v1'], { state, setup });
    assert.equal(r.code, 0, r.stderr);
    assert.match(r.stdout, /^Design v1 is intact: commit/);
  });
});
