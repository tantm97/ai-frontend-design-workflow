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
    // The files of --session and --steps: what they hold is never repeated.
    const given = (text) => (root) => fs.writeFileSync(path.join(root, 'given.json'), text);
    const steps = (screens) => JSON.stringify({ schema: 1, screens });
    for (const [flag, text, message] of [
      ['--session', 'secret', /The session file .*given\.json is no JSON \(line 1\)/],
      ['--session', '{"cookies":[{"value":"secret"}]}', /is not of the form/],
      ['--session', '{"cookies":[],"origins":[]}', /has no cookie and no local storage/],
      ['--steps', steps({ items: { empty: { step: [] } } }), /items\.empty has the key "step"/],
      ['--steps', steps({ gone: {} }), /the screen "gone"/],
      ['--steps', steps({ items: { gone: { route: '/x' } } }), /the state "gone".*needs "drawn": false/],
      ['--steps', steps({ items: { default: { drawn: false, steps: [{ wait: 'h1' }] } } }), /but the design has it/],
    ]) {
      const r = run([...verify('items', APP), flag, 'given.json'], { state, setup: approved(route('/items'), studio, given(text)) });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 1, `${text}: ${r.native.stdout}`);
      assert.match(r.native.stderr, message);
      assert.doesNotMatch(r.native.stderr + r.native.stdout, /secret/);
      assert.ok(!(FILE in r.native.files));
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

  test('numbers of an earlier run are told as such in every command that prints them', () => {
    const mark = ['screen', 'mark', 'items', '--status', 'verified'];
    const tried = (root) => {
      const file = path.join(root, FILE);
      const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
      const { version, designHash } = doc.screens.items.implementation;
      const [at, notSeenAt] = ['2026-01-07T10:00:00.000Z', '2026-01-09T10:00:00.000Z'];
      doc.screens.items.check = { version, at, designHash, route: '/items', differs: 0.02, notSeenAt };
      fs.writeFileSync(file, JSON.stringify(doc, null, 2));
    };
    const words =
      /compared at v1: 2\.00% different, from an earlier run \(2026-01-07\): the last try \(2026-01-09\) did not see or record the page/;
    const link = ['screen', 'link', 'items', '--ticket', 'T-1'];
    const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/status.schema.json'), 'utf8'));
    const setup = approved(route('/items'), mark, tried);
    for (const args of [['status', '--screens'], link, mark]) {
      const [text, json] = [args, [...args, '--json']].map((all) => run(all, { state, setup }));
      for (const r of [text, json]) {
        assertSame(r, { stderr: true });
        assert.equal(r.native.code, 0, r.native.stderr);
      }
      assert.match(text.native.stdout, words);
      const printed = JSON.parse(json.native.stdout);
      assert.equal(printed.screens[0].check.notSeenAt, '2026-01-09T10:00:00.000Z');
      if (args[0] === 'status') assert.deepEqual(schemaProblems(schema, printed), []);
    }
  });

  test('what a verified screen does not say by itself: states nobody compared, and what has changed', () => {
    const states = manifest((doc) => (doc.screens[0].states = ['empty', 'error']));
    const mark = ['screen', 'mark', 'items', '--status', 'verified'];
    const marked = run(mark, { state, setup: approved(states) });
    assertSame(marked, { stderr: true });
    assert.equal(marked.native.code, 0, marked.native.stderr);
    assert.match(marked.native.stdout, /states not compared: empty, error/);
    // The shares of an earlier run: one state is left.
    const older = (root) => {
      const file = path.join(root, FILE);
      const doc = JSON.parse(fs.readFileSync(file, 'utf8'));
      const { version, at, designHash } = doc.screens.items.implementation;
      doc.screens.items.check = { version, at, designHash, route: '/items', differs: 0, states: { empty: 0.01 } };
      fs.writeFileSync(file, JSON.stringify(doc, null, 2));
    };
    const token = (root) => {
      fs.appendFileSync(path.join(root, 'design/tokens/tokens.json'), ' \n\n');
      lockDesign(root, 'v2');
    };
    const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/status.schema.json'), 'utf8'));
    for (const [args, message] of [
      [
        ['status', '--screens'],
        /verified at v1, and a part it shares with other screens .* has changed since .*states not compared: empty, error$/m,
      ],
      [['status', '--screens', '--json'], /"staleShared": true/],
    ]) {
      const r = run(args, { state, setup: approved(states, mark, older, token) });
      assertSame(r, { stderr: true });
      assert.equal(r.native.code, 0, r.native.stderr);
      assert.match(r.native.stdout, message);
      if (args.includes('--json')) assert.deepEqual(schemaProblems(schema, JSON.parse(r.native.stdout)), []);
    }
  });

  test('several screens: one without a page of its own does not stop the others', () => {
    // Both have none here, so neither a Studio nor a browser is needed.
    const two = manifest((doc) => {
      doc.screens[0].route = '/items/:id';
      doc.screens.push({ ...doc.screens[0], id: 'other', route: undefined });
      doc.pages[0].screens.push('other');
    });
    const r = run(verify('items,other', APP), { state, setup: approved(two) });
    assertSame(r, { stderr: true });
    assert.equal(r.native.code, 2, r.native.stderr);
    assert.match(r.native.stdout, /items: NOT COMPARED: .*placeholder[\s\S]*other: NOT COMPARED: .*no route/);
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
      const shoot = (page) => {
        const args = ['shoot', '--url', '@app', '--bp', 'mobile'];
        const setup = approved(route('/items'), serve, () => (args[2] = app + page));
        return runWith(nativeBinary(), [], args, { state, setup });
      };
      const [seen, unfinished] = [shoot('/late'), shoot('/hangs')];
      assert.match(seen.stdout, /^ok {3}\S+\n$/, seen.stderr);
      assert.match(
        unfinished.stdout,
        /^ok {3}\S+ \(the page was still loading after 10 s \(.*\/never\), so the image may show an unfinished page\)\n$/,
      );
      assert.doesNotMatch(unfinished.stdout, /secret/);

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

  // Not recorded, as above. The app is behind a sign-in and has a list, a dialog and a field.
  unrecorded('a real browser: a session, the states of a screen, a page without its content', { skip: CHROME }, () => {
    const server = `
      const http = require('node:http'), fs = require('node:fs'), path = require('node:path');
      const [root, port] = process.argv.slice(1);
      const design = path.join(root, 'design/screens/items/a.html');
      const page = (state) => '<!doctype html><title>Items</title><body style="margin:0;font:16px sans-serif"><h1>Items on hold</h1><main>' + state + '</main>';
      const rows = '<p>Blue vase, reserved by Ann Lee</p><p>Tea bowl, reserved by Tom Hill</p><button id="cancel">Cancel</button>';
      const states = {
        default: rows, empty: '<p>Nobody has reserved anything yet</p>', error: '<p role="alert">The list did not load</p>',
        loading: '<p>One moment</p>', cancel: rows + '<p role="dialog">Cancel for which reason? <b>Broken</b></p>',
      };
      // What the browser runs: signed in by a cookie (the server looks) and a token (the page looks).
      const app = () => {
        const main = document.querySelector('main');
        if (localStorage.getItem('token') !== 'secret') return void (main.textContent = 'no token');
        const states = JSON.parse(document.querySelector('#states').textContent);
        const draw = (name) => (main.innerHTML = states[name]);
        draw('loading');
        const load = (left) => fetch('/api/items').then((r) => (r.ok ? r.json() : Promise.reject()))
          .then((items) => draw(items.length ? 'default' : 'empty'))
          .catch(() => (left ? setTimeout(load, 900, left - 1) : draw('error')))
          .then(() => {
            const cancel = document.querySelector('#cancel');
            if (cancel) cancel.onclick = () => {
              main.insertAdjacentHTML('beforeend', '<form><input id="why"><button>Next</button></form>');
              document.querySelector('form').onsubmit = (event) => {
                event.preventDefault();
                const why = document.querySelector('#why').value;
                draw('cancel');
                document.querySelector('b').textContent = why;
              };
            };
          });
        load(2);
      };
      // Takes its token out, renews another and loads again: both must stay as it left them.
      const renews = () => {
        const [token, renewed] = ['token', 'refresh'].map((name) => localStorage.getItem(name));
        const as = (...values) => JSON.stringify([token, renewed]) === JSON.stringify(values);
        if (as('secret', 'secret')) {
          localStorage.removeItem('token');
          localStorage.setItem('refresh', 'renewed');
          location.reload();
        } else document.querySelector('main').innerHTML = as(null, 'renewed') ? rows : 'filled again';
      };
      http.createServer((req, res) => {
        const url = new URL(req.url, 'http://x');
        const send = (code, body, head = {}) => (res.writeHead(code, { 'content-type': 'text/html', ...head }), res.end(body));
        if (url.pathname.startsWith('/design/')) {
          if (/sid/.test(req.headers.cookie || '')) return send(500, 'the Studio got the session');
          return send(200, page(states[url.searchParams.get('state') || 'default']));
        }
        if (url.pathname === '/bare') return send(200, page(''));
        if (!/sid=secret/.test(req.headers.cookie || '')) return url.pathname === '/login' ? send(200, 'sign in') : send(302, '', { location: '/login' });
        if (url.pathname === '/api/items') return send(200, '[1]', { 'content-type': 'application/json' });
        if (url.pathname === '/renews') return send(200, page('') + '<script>const rows = ' + JSON.stringify(rows) + ';(' + renews + ')()</script>');
        send(200, page('') + '<script type="application/json" id="states">' + JSON.stringify(states) + '</script><script>(' + app + ')()</script>');
      }).listen(0, '127.0.0.1', function () { fs.writeFileSync(port, String(this.address().port)); });`;
    /** @type {import('node:child_process').ChildProcess[]} */
    const children = [];
    const serve = (root) => {
      const port = path.join(root, '..', 'port');
      const child = spawn(process.execPath, ['-e', server, root, port], { stdio: 'ignore' });
      children.push(child);
      const until = Date.now() + 10_000;
      while (!fs.existsSync(port) || !fs.readFileSync(port, 'utf8')) {
        assert.ok(Date.now() < until, 'the server did not start');
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
      }
      const app = `http://127.0.0.1:${fs.readFileSync(port, 'utf8')}`;
      studio(root, child.pid, `${app}/`);
      const session = {
        cookies: [
          { name: 'sid', value: 'secret', domain: '127.0.0.1', path: '/', expires: -1, httpOnly: true, secure: false, sameSite: 'Lax' },
        ],
        origins: [{ origin: app, localStorage: ['token', 'refresh'].map((name) => ({ name, value: 'secret' })) }],
      };
      fs.writeFileSync(path.join(root, 'session.json'), JSON.stringify(session));
      const list = { url: '/api/items' };
      const screens = {
        items: {
          empty: { answers: [{ ...list, json: [] }] },
          loading: { answers: [{ ...list, never: true }] },
          error: { answers: [{ ...list, status: 500 }], steps: [{ wait: '[role=alert]' }] },
          cancel: {
            steps: [
              { click: 'button', text: 'Cancel' },
              { fill: '#why', with: 'Broken' },
              { click: 'form button' },
              { wait: '[role=dialog]' },
            ],
          },
          offline: { drawn: false, answers: [{ ...list, fails: true }], steps: [{ wait: '[role=alert]' }] },
        },
      };
      const steps = { schema: 1, screens };
      const schema = JSON.parse(fs.readFileSync(path.join(REPO, 'core/schemas/verify-steps.schema.json'), 'utf8'));
      assert.deepEqual(schemaProblems(schema, steps), []);
      fs.writeFileSync(path.join(root, 'steps.json'), JSON.stringify(steps));
      const never = { answers: [{ url: '/api/other', json: [] }] };
      const lost = { steps: [{ click: '#gone' }] };
      fs.writeFileSync(
        path.join(root, 'lost.json'),
        JSON.stringify({ schema: 1, screens: { items: { empty: never, cancel: lost, gone: { ...lost, drawn: false } } } }),
      );
      return app;
    };
    const states = manifest((doc) => (doc.screens[0].states = ['empty', 'loading', 'error', 'cancel']));
    const compare = (page, ...rest) => {
      const args = ['verify', '--screens', 'items', '--url', '@app', '--route', page, ...rest];
      const setup = approved(states, (root) => (args[4] = serve(root)));
      return runWith(nativeBinary(), [], args, { state, setup });
    };
    const signedIn = ['--session', 'session.json'];
    /** Nothing dfw wrote or said holds the session; its file is the test's own. */
    const assertSilent = (r) => {
      const written = Object.entries(r.files).filter(([name]) => name !== 'session.json');
      assert.doesNotMatch(JSON.stringify(written) + r.stdout + r.stderr, /secret/);
    };
    try {
      // The frame of the page without its list: a few percent, and no match.
      const bare = compare('/bare');
      assert.equal(bare.code, 0, bare.stdout + bare.stderr);
      const share = JSON.parse(bare.files[FILE]).screens.items.check.differs;
      assert.ok(share > 0 && share < 0.05, `a small share: ${share}`);
      assert.match(bare.stdout, /LITTLE TEXT: the app shows \d+% of the drawing's words.*"Blue vase, reserved by Ann Lee"/);

      const out = compare('/items');
      assert.equal(out.code, 2);
      assert.match(out.stdout, /ended at \/login/);

      const all = compare('/items', ...signedIn, '--steps', 'steps.json', '--json');
      assert.equal(all.code, 0, all.stdout + all.stderr);
      const [screen] = JSON.parse(all.stdout).screens;
      const shares = [screen, ...screen.comparedStates].map((one) => [one.state, one.differs]);
      assert.deepEqual(shares, [
        [undefined, 0],
        ['empty', 0],
        ['loading', 0],
        ['error', 0],
        ['cancel', 0],
      ]);
      assert.deepEqual(screen.notCompared.states, []);
      const [offline, ...others] = screen.undrawnStates;
      assert.deepEqual([offline.state, offline.error, others], ['offline', null, []]);
      for (const picture of offline.breakpoints) {
        assert.match(picture.app, /__offline-app\.png$/);
        assert.ok(picture.app in all.files, picture.app);
        assert.ok(!('differs' in picture));
      }
      assert.doesNotMatch(all.stdout, /lacksText|stillBusy/);
      const { check } = JSON.parse(all.files[FILE]).screens.items;
      assert.deepEqual(check.states, { empty: 0, loading: 0, error: 0, cancel: 0 });
      // A wait at the end says that the state was drawn; the two others only that it was asked for.
      const waits = screen.comparedStates.map((one) => [one.state, 'noWait' in one]);
      assert.deepEqual(waits, [
        ['empty', true],
        ['loading', true],
        ['error', false],
        ['cancel', false],
      ]);
      assertSilent(all);

      const renewed = compare('/renews', ...signedIn, '--json');
      assert.equal(JSON.parse(renewed.stdout).screens[0].differs, 0, 'the storage was filled again');
      assertSilent(renewed);

      // What nothing asked for, and a step without its element: the state was not reached.
      const lost = compare('/items', ...signedIn, '--steps', 'lost.json');
      assert.equal(lost.code, 2, lost.stdout + lost.stderr);
      assert.match(lost.stdout, /items, state empty: NOT COMPARED at .*never asked for \/api\/other/);
      assert.match(lost.stdout, /items, state cancel: NOT COMPARED at .*step 1 \(click "#gone"\): no such element is to be seen/);
      assert.match(lost.stdout, /items, state gone: not in the drawing, and no picture of .*step 1/);
      assert.match(lost.stdout, /not compared: states loading, error/);
      assert.doesNotMatch(lost.stdout, /What the app showed/, 'a page of somebody who is signed in');
      const kept = Object.keys(lost.files).filter((name) => /__(empty|cancel)-app\.png$/.test(name));
      assert.deepEqual(kept, [], 'an image of a state that was not reached, of somebody who is signed in');
      assert.ok(JSON.parse(lost.files[FILE]).screens.items.check, 'the default state is kept');
    } finally {
      for (const child of children) child.kill();
    }
  });

  // Not recorded, as above. What a run must not take for the state that was asked for.
  unrecorded('a real browser: where a click leads, dialogs, a list that is read again', { skip: CHROME }, () => {
    const server = `
      const http = require('node:http'), fs = require('node:fs'), path = require('node:path');
      const [root, port] = process.argv.slice(1);
      const rows = (names) => names.map((name) => '<p>' + name + '</p>').join('');
      const buttons = ['login', 'out', 'gone', 'ask', 'leave', 'remove'].map((id) => '<button id="' + id + '">' + id + '</button>').join(' ') + ' <a id="tab" target="_blank" href="/login">tab</a><form method="post" action="/save"><button id="save">save</button></form>';
      const page = (list) => '<!doctype html><title>Items</title><body style="margin:0;font:16px sans-serif"><h1>Items on hold</h1><main>' + list + '</main>' + buttons;
      const app = () => {
        const on = (id, act) => (document.querySelector('#' + id).onclick = act);
        const load = () => fetch('/api/items').then((r) => r.json()).then((names) => {
          document.querySelector('main').innerHTML = names.map((name) => '<p>' + name + '</p>').join('');
          document.body.className = 'rows-' + names.length;
        });
        on('login', () => (location.href = '/login?token=abc'));
        on('out', () => (location.href = 'http://localhost:' + location.port + '/login'));
        on('gone', () => (location.href = '/gone'));
        on('ask', () => confirm('Remove the row of Ann Lee?') && load());
        on('leave', () => { addEventListener('beforeunload', (event) => event.preventDefault()); location.href = '/left'; });
        on('remove', () => fetch('/api/items/1', { method: 'DELETE' }).then(load));
        load();
        // A development build that reads twice, but not always.
        if (location.pathname === '/unsure' && innerWidth > 500) load();
      };
      const wanders = () => setTimeout(() => {
        document.querySelector('main').innerHTML = '<p id="soon">Soon</p>';
        setTimeout(() => location.replace('/login'), 400);
      }, 1000);
      http.createServer((req, res) => {
        const url = new URL(req.url, 'http://x');
        const send = (code, body, type = 'text/html') => (res.writeHead(code, { 'content-type': type }), res.end(body));
        if (req.method === 'POST') fs.appendFileSync(path.join(root, 'posts.txt'), url.pathname + ' ');
        if (url.pathname.startsWith('/design/')) return send(200, page(rows(/removed|page|since/.test(url.searchParams.get('state')) ? ['Tea bowl'] : ['Blue vase', 'Tea bowl'])));
        if (url.pathname === '/api/items') return send(200, '["Blue vase","Tea bowl"]', 'application/json');
        if (/^\\/(items|unsure)$/.test(url.pathname)) return send(200, page('') + '<script>(' + app + ')()</script>');
        if (url.pathname === '/wanders') return send(200, page('') + '<script>(' + wanders + ')()</script>');
        if (url.pathname === '/late') return send(200, page('') + '<script>setTimeout(() => alert("Ann Lee"), 200)</script>');
        if (url.pathname === '/inline') return send(200, page('') + '<script>alert("Ann Lee")</script>');
        if (url.pathname === '/stuck') return send(200, page('') + '<script>alert("Ann Lee")</script><img src="/hangs">');
        if (url.pathname === '/hangs') return;
        if (url.pathname === '/login' || url.pathname === '/left') return send(200, 'another page');
        send(404, 'nothing here');
      }).listen(0, function () { fs.writeFileSync(port, String(this.address().port)); });`;
    const click = (id) => ({ steps: [{ click: `#${id}` }] });
    const list = (json, rest = {}) => ({ url: '/api/items', json, ...rest });
    const items = {
      default: { answers: [list(['Blue vase', 'Tea bowl'])], steps: [{ wait: '.rows-2' }] },
      login: click('login'),
      out: click('out'),
      gone: click('gone'),
      ask: click('ask'),
      leave: click('leave'),
      tab: click('tab'),
      tabwait: { steps: [{ click: '#tab' }, { wait: '#none' }] },
      loginwait: { steps: [{ click: '#login' }, { wait: '#none' }] },
      // The form is sent by the browser itself, not by a script.
      save: { answers: [{ url: '/save', method: 'POST', status: 204 }], steps: [{ click: '#save' }, { wait: '.rows-2' }] },
      itself: { answers: [{ url: '/items', json: [] }], steps: [{ wait: '.rows-2' }] },
      stuck: { route: '/stuck', steps: [{ wait: 'h1' }] },
      wanders: { route: '/wanders', steps: [{ wait: '#soon' }] },
      removed: {
        answers: [
          list(['Blue vase', 'Tea bowl'], { times: 1 }),
          { url: '/api/items/1', method: 'DELETE', status: 204 },
          list(['Tea bowl']),
        ],
        steps: [{ click: '#remove' }, { wait: '.rows-1' }],
      },
      // Right however often the list was read before the click.
      since: {
        route: '/unsure',
        answers: [
          list(['Blue vase', 'Tea bowl']),
          { url: '/api/items/1', method: 'DELETE', status: 204 },
          list(['Tea bowl'], { fromStep: 1 }),
        ],
        steps: [{ click: '#remove' }, { wait: '.rows-1' }],
      },
      // It fits the address of the page too, which is never answered.
      page: { answers: [{ url: '*', json: ['Tea bowl'] }], steps: [{ wait: '.rows-1' }] },
    };
    /** @type {import('node:child_process').ChildProcess[]} */
    const children = [];
    const serve = (root) => {
      const port = path.join(root, '..', 'port');
      const child = spawn(process.execPath, ['-e', server, root, port], { stdio: 'ignore' });
      children.push(child);
      const until = Date.now() + 10_000;
      while (!fs.existsSync(port) || !fs.readFileSync(port, 'utf8')) {
        assert.ok(Date.now() < until, 'the server did not start');
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
      }
      const app = `http://127.0.0.1:${fs.readFileSync(port, 'utf8')}`;
      studio(root, child.pid, `${app}/`);
      fs.writeFileSync(path.join(root, 'steps.json'), JSON.stringify({ schema: 1, screens: { items } }));
      return app;
    };
    const names = Object.keys(items).filter((name) => name !== 'default');
    const states = manifest((doc) => (doc.screens[0].states = names));
    const compareAt = (page, ...rest) => {
      const args = ['verify', '--screens', 'items', '--url', '@app', '--route', page, ...rest];
      const setup = approved(states, (root) => (args[4] = serve(root)));
      return runWith(nativeBinary(), [], args, { state, setup });
    };
    const compare = (...rest) => compareAt('/items', '--steps', 'steps.json', ...rest);
    try {
      const started = Date.now();
      const all = compare('--json');
      const took = Date.now() - started;
      assert.ok(took < 100_000, `a dialog or a page that went away held a step up: ${took} ms\n${all.stdout}`);
      assert.equal(all.code, 2, all.stdout + all.stderr);
      const [screen] = JSON.parse(all.stdout).screens;
      assert.equal(screen.differs, 0, 'the default state has a way of its own');
      const of = Object.fromEntries(screen.comparedStates.map((one) => [one.state, one]));
      for (const [name, why] of [
        ['out', /ended at http:\/\/localhost:\d+\/login/],
        ['gone', /answered 404/],
        ['ask', /step 1 \(click "#ask"\): the page opened a dialog of the browser \(confirm\)/],
        ['stuck', /the app: the page opened a dialog of the browser \(alert\)/],
        ['tabwait', /step 2 \(wait "#none"\): no such element is to be seen, after 15 s; another window or tab was opened/],
        ['loginwait', /step 2 \(wait "#none"\): no such element is to be seen, after 15 s; the page is at \/login now/],
        ['itself', /only a page was opened at \/items, and the page itself is never answered/],
        ['wanders', /ended at \/login/],
      ]) {
        assert.match(String(of[name].error), why, name);
        assert.deepEqual(of[name].breakpoints, [], name);
      }
      assert.doesNotMatch(all.stdout, /Ann Lee/, 'the words of a dialog are data of the app');
      assert.doesNotMatch(all.stdout, /token/, 'the query of a page can hold a secret');
      assert.equal(of.save.differs, 0, String(of.save.error));
      assert.equal(all.files['posts.txt'], undefined, 'the server got the form that has an answer');
      // Also of a page that lies behind the tab it opened.
      for (const name of ['ask', 'tabwait']) {
        const [shown] = of[name].error.match(/\.dfw\/shots\/verify\/items\/\S+-app\.png/) || [];
        assert.ok(shown in all.files, `${name}: ${shown}`);
      }
      const led = (name) => of[name].breakpoints.map((shot) => shot.ledTo);
      assert.deepEqual([...new Set(led('login'))], ['/login']);
      assert.deepEqual([...new Set(led('leave'))], ['/left']);
      assert.ok(of.tab.breakpoints.length > 0 && of.tab.breakpoints.every((shot) => shot.otherWindow && !shot.ledTo));
      assert.equal(of.removed.differs, 0, 'the list that is read again has the row no more');
      assert.equal(of.page.differs, 0, 'the page itself was answered');
      assert.equal(of.since.differs, 0, String(of.since.error));
      const given = of.since.breakpoints.map((shot) => shot.answers.map((one) => one.duringSteps.join()));
      assert.deepEqual([...new Set(given.map(String))].sort(), ['0,0,1,1', '0,1,1'], 'which answer went out when');
      const numbers = of.since.breakpoints.flatMap((shot) => shot.answers.map((one) => one.index));
      assert.equal(Math.min(...numbers), 1, 'counted as in the text');

      const told = compare();
      assert.match(told.stdout, /ENDED AT \/login: a click led to another page/);
      assert.match(told.stdout, /OTHER WINDOW: the app opened/);
      assert.match(told.stdout, /NO WAIT/);
      assert.match(
        told.stdout,
        /answers: 1\. \/api\/items: 1 before the steps \(of 1\); 2\. DELETE \/api\/items\/1: 1 in step 1; 3\. \/api\/items: 1 in step 1/,
      );

      // Without a description too, a dialog is named and holds nothing up.
      for (const route of ['/late', '/inline']) {
        const from = Date.now();
        const plain = compareAt(route);
        const ms = Date.now() - from;
        assert.equal(plain.code, 2, plain.stdout + plain.stderr);
        assert.match(plain.stdout, /the app: the page opened a dialog of the browser \(alert\)/, route);
        assert.doesNotMatch(plain.stdout, /Ann Lee/, route);
        assert.ok(ms < 25_000, `${route} held the comparison up: ${ms} ms`);
      }
    } finally {
      for (const child of children) child.kill();
    }
  });
});
