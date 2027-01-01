// Play in a frame (core/studio/overlay/places.js): which places lead on, what one bad link does, and that
// the page is not scrolled by marking them.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { parseHTML } from 'linkedom';
import { MSG } from '../../core/studio/shared/protocol.js';

const sent = [];
globalThis.parent = { postMessage: (m) => sent.push(m) };
globalThis.location = new URL('http://127.0.0.1:4600/design/screens/home/a.html');
globalThis.innerHeight = 800;
globalThis.matchMedia = () => ({ matches: false });
const { document: first } = parseHTML('<html><head></head><body></body></html>');
globalThis.document = first;
const { markPlaces, sendPlaces, showPlace } = await import('../../core/studio/overlay/places.js');

let scrolled = [];
beforeEach(() => {
  sent.length = 0;
  scrolled = [];
});

/** The page with this body: every element is shown, `top` is where it stands. */
function page(body, top = 0) {
  const { document } = parseHTML(`<html><head></head><body>${body}</body></html>`);
  globalThis.document = document;
  for (const el of document.querySelectorAll('a, button')) {
    el.getClientRects = () => [1];
    el.getBoundingClientRect = () => ({ top, bottom: top + 40 });
    el.scrollIntoView = () => scrolled.push(el.textContent);
  }
}
const placesSent = () => sent.find((m) => m.type === MSG.PLACES)?.places;

test('studio-overlay-places: one malformed link does not hide the others', () => {
  page('<a href="http://">Bad</a><a href="../list/a.html">List</a><button data-dfw-goto="cart">Cart</button><a href="#top">Top</a>');
  sendPlaces();
  assert.deepEqual(
    placesSent().map((p) => [p.goto || p.href, p.label]),
    [
      ['/design/screens/list/a.html', 'List'],
      ['cart', 'Cart'],
    ],
  );
});

test('studio-overlay-places: marking never scrolls; only showing the next place does, when it is out of view', () => {
  page('<button data-dfw-goto="cart">Cart</button>', 4000);
  sendPlaces();
  markPlaces({ on: [0], next: 0 });
  assert.equal(globalThis.document.querySelector('button').getAttribute('data-dfw-place'), 'next');
  assert.deepEqual(scrolled, []);
  showPlace({ i: 0 });
  assert.deepEqual(scrolled, ['Cart']);
  page('<button data-dfw-goto="cart">Cart</button>', 100);
  sendPlaces();
  showPlace({ i: 0 });
  assert.deepEqual(scrolled, ['Cart']);
});
