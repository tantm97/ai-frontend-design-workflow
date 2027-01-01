// The loops of a page while its frame rests (core/studio/quiet/hold.js), on a clock of this test:
// what is asked for once runs at once, a loop goes on once a second, and nothing is lost. That a
// browser shows it so is for the e2e test (studio-still.mjs).
import { test, before, beforeEach } from 'node:test';
import assert from 'node:assert/strict';

/** A window whose time moves only by `pass`; an animation frame comes every 16 ms. */
const clock = { now: 0, last: 0, jobs: new Map() };
const add = (work, at, every) => {
  clock.jobs.set(++clock.last, { work, at, every });
  return clock.last;
};
const window = {
  performance: { now: () => clock.now },
  requestAnimationFrame: (work) => add(() => work(clock.now), (Math.floor(clock.now / 16) + 1) * 16),
  setTimeout: (work, ms = 0, ...args) => add(() => work(...args), clock.now + Math.max(1, ms)),
  setInterval: (work, ms = 0, ...args) => add(() => work(...args), clock.now + Math.max(1, ms), Math.max(1, ms)),
};
for (const name of ['cancelAnimationFrame', 'clearTimeout', 'clearInterval']) window[name] = (id) => clock.jobs.delete(id);

function pass(ms) {
  const end = clock.now + ms;
  for (;;) {
    const [id, job] = [...clock.jobs].sort((a, b) => a[1].at - b[1].at || a[0] - b[0])[0] || [];
    if (!job || job.at > end) break;
    clock.now = job.at;
    if (job.every) job.at += job.every;
    else clock.jobs.delete(id);
    job.work();
  }
  clock.now = end;
}

let hold;
before(async () => {
  globalThis.window = window;
  const { holdLoops } = await import('../../core/studio/quiet/hold.js');
  ({ hold } = holdLoops());
});
beforeEach(() => {
  hold(false);
  pass(3000); // whatever a test before has used is given back
  hold(true);
});

/** How often a loop made by `start(count)` runs in ten seconds of rest; then it is stopped. */
function turnsOf(start) {
  let n = 0;
  let on = true;
  start(() => {
    n++;
    return on;
  });
  pass(25_000); // its free turns are used
  const before = n;
  pass(10_000);
  const made = n - before;
  on = false;
  pass(3000);
  return made;
}

test('hold: loops go on once a second, however they are made', () => {
  const frame = (go) => window.requestAnimationFrame(() => go() && frame(go));
  const timeout = (go) => window.setTimeout(() => go() && timeout(go), 16);
  const interval = (ms) => (go) => {
    const id = window.setInterval(() => go() || window.clearInterval(id), ms);
  };
  for (const loop of [frame, timeout, interval(16), interval(100)]) {
    const n = turnsOf(loop);
    assert.ok(n >= 8 && n <= 11, `${loop}: ${n}`);
  }
});

test('hold: a timer that is not short is left alone', () => {
  const id = window.setInterval(() => n++, 500);
  let n = 0;
  pass(10_000);
  window.clearInterval(id);
  assert.equal(n, 20);
});

test('hold: what is asked for once comes at once, with its arguments, and in its order', () => {
  const came = [];
  window.requestAnimationFrame(() => came.push('a'));
  window.requestAnimationFrame((now) => came.push(typeof now));
  window.setTimeout((x, y) => came.push(x + y), 20, 1, 2);
  pass(40);
  assert.deepEqual(came, ['a', 'number', 3]);
});

test('hold: beside a loop, what is asked for once comes within a second', () => {
  let on = true;
  const loop = () => on && window.requestAnimationFrame(loop);
  loop();
  pass(5000);
  let came = false;
  window.requestAnimationFrame(() => (came = true));
  pass(1100);
  on = false;
  assert.ok(came);
});

test('hold: what is taken back does not come, also while it waits', () => {
  const came = [];
  window.cancelAnimationFrame(window.requestAnimationFrame(() => came.push('frame')));
  const id = window.setInterval(() => came.push('tick'), 10);
  pass(3000);
  window.clearInterval(id);
  const { length } = came;
  pass(3000);
  assert.equal(came.length, length);
  assert.ok(!came.includes('frame'));
});

test('hold: an entrance that begins at rest gets to its end, and again after the frame has moved', () => {
  const gaps = (/** how many ms */ long) => {
    const from = clock.now;
    let last = from;
    let widest = 0;
    const step = (now) => {
      widest = Math.max(widest, now - last);
      last = now;
      if (now - from < long) window.requestAnimationFrame(step);
    };
    window.requestAnimationFrame(step);
    pass(long + 100);
    return [widest, last - from >= long];
  };
  assert.deepEqual(gaps(2900), [16, true]);
  assert.ok(gaps(9000)[0] > 500, 'what goes on is held');
  hold(false);
  hold(true);
  assert.deepEqual(gaps(2900), [16, true]);
  let typed = 0;
  const id = window.setInterval(() => ++typed === 60 && window.clearInterval(id), 40);
  pass(2500);
  assert.equal(typed, 60);
});

test('hold: a frame that moves again goes on at once and at full speed', () => {
  let n = 0;
  let on = true;
  const loop = () => on && window.requestAnimationFrame(() => (n++, loop()));
  loop();
  const id = window.setInterval(() => n++, 10);
  pass(5000);
  n = 0;
  hold(false);
  pass(1000);
  assert.ok(n > 140, String(n));
  on = false;
  window.clearInterval(id);
});
