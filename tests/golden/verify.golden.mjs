// dfw verify: screens of a running app against the approved design. The refusals need no browser; the
// comparisons run only with DFW_TEST_CHROME=1.
// Run: node --test tests/golden/verify.golden.mjs
import { describe, test as unrecorded } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { REPO, run, runWith, nativeBinary, assertSame, skipReason, suite, dfw, lockDesign, MINIMAL_STATE } from './harness.mjs';
import { schemaProblems } from '../support/json-schema.mjs';

const test = suite('verify');
const CHROME = process.env.DFW_TEST_CHROME === '1' ? false : 'needs Chrome: set DFW_TEST_CHROME=1';

const FILE = 'design/tracking.json';
const APP = 'http://localhost:3000';
const state = { ...MINIMAL_STATE, phase: 'verify' };
const G4 = ['approve', 'G4', '--note', 'ok'];
const verify = (screens, url, ...rest) => ['verify', '--screens', screens, '--url', url, ...rest];
const manifest = (change) => (root) => {
  const file = path.join(root, 'design/design.json');
  const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
  change(doc);
  fs.writeFileSync(file, JSON.stringify(doc, null, 2));
};
const route = (text) => manifest((doc) => (doc.screens[0].route = text));
/** A Studio that runs, as far as the record says. */
const studio = (root, pid = process.pid, url = 'http://127.0.0.1:9/') => {
  fs.mkdirSync(path.join(root, '.dfw'), { recursive: true });
  fs.writeFileSync(path.join(root, '.dfw/studio.json'), JSON.stringify({ pid, url }));
};
/** A project after `before`, approved as v1, and then after `steps`. */
const approved =
  (before, ...steps) =>
  (root) => {
    before(root);
    lockDesign(root, 'v1');
    for (const step of steps)
      if (Array.isArray(step)) dfw(root, ...step);
      else step(root);
  };

describe('verify', { skip: skipReason() }, () => {
  test('what is refused before a browser starts', () => {
    const good = approved(route('/items'), studio);
    const mark = (text) => ['screen', 'mark', 'items', '--status', 'implemented', '--route', text];
    const edit = (root) => fs.appendFileSync(path.join(root, 'design/screens/items/a.html'), '<!-- edited -->\n');
    const cases = [
      [['verify'], good, /dfw verify-snapshot[\s\S]*dfw phase verify/],
      [['verify', '--screens', 'items'], good, /Usage/],
      [['verify', '--screens', ',', '--url', APP], good, /Usage/],
      [['verify', 'v1'], good, /Unexpected word "v1"/],
      [verify('items', APP, '--bp', 'mobile'), good, /Unknown option --bp/],
      [verify('items', APP, '--url', APP), good, /given twice/],
      [verify('gone', APP), good, /No screen "gone"/],
      [verify('items', APP), approved(route('/items'), studio, edit), /design\/screens\/items\/a\.html/],
      [verify('items', APP), approved(route('/items')), /dfw studio start/],
      [verify('items', APP), approved(route(undefined), studio), /has no route/],
      [verify('items', APP), approved(route('/items/:id'), studio), /placeholder/],
      ...['//evil.example/x', 'https://evil.example/', '/\\evil.example', '/../admin'].map((text) => [
        verify('items', APP),
        approved(route('/items'), studio, mark(text)),
        /The route .* of the screen "items"/,
      ]),
      ...['file:///etc/passwd', 'javascript:alert(1)', 'http://user:secret@localhost/', 'http://localhost:3000/?token=secret'].map(
        (url) => [verify('items', url), good, /--url must be/],
      ),
    ];
    for (const [args, setup, message] of cases) {
      const r = run(args, { state, setup });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 1, args.join(' '));
      assert.match(r.native.stderr, message);
      assert.doesNotMatch(r.native.stderr + r.native.stdout, /secret/);
      assert.ok(!(FILE in r.native.files), args.join(' '));
    }
    const none = run(verify('items', APP), { setup: studio });
    assertSame(none, { stderr: true });
    assert.match(none.native.stderr, /No design is approved yet/);
  });

  test('--app: refused with --screens and --route; a screen without a page is reported', () => {
    const app = manifest((doc) => {
      doc.screens[0].route = '/items/:id';
      doc.pages[0].app = 'admin';
    });
    const setup = approved(app);
    const all = (...rest) => ['verify', '--app', 'admin', '--url', APP, ...rest];
    for (const [args, message] of [
      [all('--screens', 'items'), /not both/],
      [all('--route', '/items/1'), /--route is the page of one screen/],
      [['verify', '--app', 'admin'], /Usage/],
      [['verify', '--app', 'shop', '--url', APP], /Apps: "admin"\./],
    ]) {
      const r = run(args, { state, setup });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 1, args.join(' '));
      assert.match(r.native.stderr, message);
    }
    for (const args of [all(), all('--json')]) {
      const r = run(args, { state, setup });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 2, r.native.stderr);
      assert.match(r.native.stdout, /placeholder/);
      assert.ok(!(FILE in r.native.files));
    }
  });

  test('a comparison is no mark: G4 warns and goes on, and none removes it', () => {
    const doc = {
      schema: 1,
      screens: { items: { check: { version: 'v1', at: '2026-01-01T00:00:00.000Z', designHash: 'other', route: '/items', differs: 0 } } },
    };
    const compared = (root) => fs.writeFileSync(path.join(root, FILE), JSON.stringify(doc, null, 2) + '\n');
    const setup = approved(route('/items'), compared);
    for (const [args, message] of [
      [['status', '--screens'], /items +not started +compared at v1: 0\.00% different, before its design changed/],
      [['status', '--screens', '--json'], /"check": \{/],
      [G4, /items/],
    ]) {
      const r = run(args, { state, setup });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 0, args.join(' '));
      assert.match(r.native.stdout + r.native.stderr, message);
      assert.ok(!(FILE in r.native.files));
    }
    const none = run(['screen', 'mark', 'items', '--status', 'none'], { state, setup });
    assertSame(none, { stderr: true });
    assert.deepEqual(JSON.parse(none.native.files[FILE]).screens, {});
  });

  // Not recorded: the images depend on the fonts of the machine and the port is another one each time.
  unrecorded('a real browser: the same page, another one, 404, sign-in, a page that is not there', { skip: CHROME }, () => {
    // One server is the Studio (/design/...) and the app; it runs beside, because `run` waits for dfw.
    const server = `
      const http = require('node:http'), fs = require('node:fs'), path = require('node:path');
      const [root, port] = process.argv.slice(1);
      const page = path.join(root, 'design/screens/items/a.html');
      const app = http.createServer((req, res) => {
        const at = req.url.split('?')[0];
        const send = (code, body, head = {}) => (res.writeHead(code, { 'content-type': 'text/html', ...head }), res.end(body));
        if (at.startsWith('/design/') || at === '/same') return send(200, fs.readFileSync(page));
        if (at === '/other') return send(200, '<body style="background:#000;color:#fff">' + 'x<br>'.repeat(300));
        if (at === '/moved') return send(302, '', { location: '/login' });
        if (at === '/script') return send(200, '<script>location.replace("/login")</script>');
        if (at === '/login') return send(200, 'sign in');
        if (at === '/port') return send(302, '', { location: 'http://127.0.0.1:' + other.address().port + '/port' });
        if (at === '/hash') return send(200, '<script>location.hash = "#/login?next=secret"</script>sign in');
        if (at === '/anchor') return send(200, '<script>location.hash = "top"</script>a page');
        if (at === '/blank') return send(200, '');
        // Pages that load after their load event, as an app with import() for its routes does.
        if (at === '/late' || at === '/polls')
          return send(200, '<body>Loading<script type="module">import("/route.js" + location.search);' +
            (at === '/polls' ? 'setInterval(() => fetch("/same"), 100)' : 'new EventSource("/events")') + '</script>');
        if (at === '/route.js') return setTimeout(() => send(200, 'document.body.style = "background:#000;color:#fff"; document.body.innerHTML = "x<br>".repeat(300);', { 'content-type': 'text/javascript' }), 400);
        if (at === '/hangs') return send(200, '<body>Loading<br>the page<script>fetch("/never?key=secret")</script>');
        if (at === '/never') return;
        if (at === '/events') return res.writeHead(200, { 'content-type': 'text/event-stream' }), res.write(': open\\n\\n');
        send(404, 'nothing here');
      });
      const other = http.createServer((req, res) => res.end('another app'));
      other.listen(0, '127.0.0.1', () =>
        app.listen(0, '127.0.0.1', () => fs.writeFileSync(port, String(app.address().port))));`;
    /** @type {import('node:child_process').ChildProcess[]} */
    const children = [];
    let app = '';
    const serve = (root) => {
      const port = path.join(root, '..', 'port');
      const child = spawn(process.execPath, ['-e', server, root, port], { stdio: 'ignore' });
      children.push(child);
      const until = Date.now() + 10_000;
      while (!fs.existsSync(port) || !fs.readFileSync(port, 'utf8')) {
        assert.ok(Date.now() < until, 'the server did not start');
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
      }
      app = `http://127.0.0.1:${fs.readFileSync(port, 'utf8')}`;
      studio(root, child.pid, `${app}/`);
    };
    // The address is known only once the server runs: the last step of the set-up puts it in.
    const compare = (page, ...rest) => {
      const args = ['verify', '--screens', 'items', '--url', '@app', '--route', page, ...rest];
      const setup = approved(route('/items'), serve, () => (args[4] = app));
      return runWith(nativeBinary(), [], args, { state, setup });
    };
    try {
      const same = compare('/same?key=secret#top', '--json');
      assert.equal(same.code, 0, same.stdout + same.stderr);
      const [screen] = JSON.parse(same.stdout).screens;
      assert.equal(screen.differs, 0);
      assert.ok(screen.breakpoints.length > 0);
      for (const shot of screen.breakpoints) for (const key of ['design', 'app', 'diff']) assert.ok(shot[key] in same.files, shot[key]);
      const { check } = JSON.parse(same.files[FILE]).screens.items;
      assert.equal(check.route, '/same');
      const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/tracking.schema.json'), 'utf8'));
      assert.deepEqual(schemaProblems(schema, JSON.parse(same.files[FILE])), []);
      assert.doesNotMatch(same.files[FILE] + same.stdout, /secret|127\.0\.0\.1/);

      // A route behind `#` that stays, and a fragment that is no route.
      for (const page of ['/same#/cart', '/anchor']) assert.equal(compare(page).code, 0, page);

      const other = compare('/other');
      assert.equal(other.code, 0, other.stdout + other.stderr);
      assert.ok(JSON.parse(other.files[FILE]).screens.items.check.differs > 0.5);

      // The placeholder of a route that is still loading is not what is compared.
      const late = compare('/late', '--json');
      const [loaded] = JSON.parse(late.stdout).screens;
      assert.ok(loaded.differs > 0.5, late.stdout);
      assert.ok(
        loaded.breakpoints.every((shot) => !('stillBusy' in shot)),
        late.stdout,
      );
      const polls = compare('/polls');
      assert.equal(polls.code, 0, polls.stdout + polls.stderr);
      assert.match(polls.stdout, /NOT SETTLED: the app was still changing after 10 s/);
      assert.doesNotMatch(polls.stdout, /NOT RECORDED/);
      assert.ok(JSON.parse(polls.files[FILE]).screens.items.check, 'recorded, with the note');
      const hangs = compare('/hangs');
      assert.equal(hangs.code, 2, hangs.stdout + hangs.stderr);
      assert.match(
        hangs.stdout,
        /NOT RECORDED in design\/tracking\.json: the app was still loading after 10 s \(http:\/\/127\.0\.0\.1:\d+\/never\) at /,
      );
      assert.doesNotMatch(hangs.stdout, /secret/);
      assert.ok(!(FILE in hangs.files), 'a share of an unfinished page is not kept');

      for (const [page, why] of [
        ['/gone', /answered 404/],
        ['/moved', /ended at \/login/],
        ['/script', /ended at \/login/],
        ['/port', /ended at http:\/\/127\.0\.0\.1:\d+\/port/],
        ['/hash#/cart', /ended at \/hash#\/login/],
        ['/hash', /ended at \/hash#\/login/],
        ['/blank', /one plain colour/],
      ]) {
        const r = compare(page);
        assert.equal(r.code, 2, `${page}: ${r.stdout}${r.stderr}`);
        assert.match(r.stdout, why);
        assert.doesNotMatch(r.stdout + r.stderr, /secret/);
        assert.ok(!(FILE in r.files), page);
      }
    } finally {
      for (const child of children) child.kill();
    }
  });
});
