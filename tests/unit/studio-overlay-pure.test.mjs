// Pure helpers of the overlay: selector specificity (which rule beats a layout edit), the snap
// choice of a resize, and the order of token names in the inspector.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { specificity, knownProp } from '../../core/studio/overlay/verify.js';
import { LAYOUT_PROP } from '../../core/studio/shared/enums.js';
import { gripStart, nearest } from '../../core/studio/overlay/layout.js';
import { match, semanticFirst } from '../../core/studio/overlay/tokens.js';
import { isTypingTarget } from '../../core/studio/overlay/fields.js';
import { labelOf, meantBy } from '../../core/studio/overlay/target.js';
import { parseHTML } from 'linkedom';

test('studio-overlay-pure: specificity counts ids, classes/attributes/pseudo-classes and types', () => {
  assert.deepEqual(specificity('#a'), [1, 0, 0]);
  assert.deepEqual(specificity('.cards > .pinned'), [0, 2, 0]);
  assert.deepEqual(specificity('main .cards > div'), [0, 1, 2]);
  assert.deepEqual(specificity("[data-dfw-id='x']:not(#dfw)"), [1, 1, 0]);
  assert.deepEqual(specificity(':where(.a, #b) p'), [0, 0, 1], ':where() adds nothing');
});

test('studio-overlay-pure: nearest picks the closest snap, the first of equals', () => {
  const list = [{ px: 10 }, { px: 20 }, { px: 30 }];
  assert.equal(nearest(list, 12), list[0]);
  assert.equal(nearest(list, 26), list[2]);
  assert.equal(nearest(list, 15), list[0], 'a tie keeps the first');
  assert.equal(nearest(list, 1000), list[2]);
});

test('studio-overlay-pure: a resize grip straddles the edge, takes a quarter of a small element, stays in the frame', () => {
  assert.equal(gripStart(500, 200, 12, 1440), 494, 'half inside, half outside');
  assert.equal(gripStart(500, 8, 12, 1440), 498, 'small: a quarter of it');
  assert.equal(gripStart(1440, 1440, 12, 1440), 1428, "on the frame's edge: all of it inside");
  assert.equal(gripStart(1440, 8, 12, 1440), 1436, 'there too a small element keeps a free half');
  assert.equal(gripStart(2000, 200, 12, 1440), 1994, 'an edge outside the frame stays where it is');
});

test('studio-overlay-pure: semantic token names come first, then shorter ones', () => {
  assert.deepEqual(semanticFirst(['space.4', 'space.md', 'space.inset.card']), ['space.md', 'space.inset.card', 'space.4']);
});

test('studio-overlay-pure: match keeps the tokens of the style group family', () => {
  const map = new Map([['16px', ['space.4', 'size.icon', 'radius.lg', 'font.size.md']]]);
  assert.deepEqual(match('padding', '16px', map), ['space.4']);
  assert.deepEqual(match('border-radius', '16px', map), ['radius.lg']);
  assert.deepEqual(match('font-size', '16px', map), ['size.icon', 'font.size.md']);
  assert.deepEqual(match('color', '16px', map), ['size.icon', 'radius.lg', 'font.size.md', 'space.4'], 'no family: every name');
  assert.deepEqual(match('padding', '3px', map), []);
});

test('studio-overlay-pure: isTypingTarget is one definition of a field for the overlay and live.js', () => {
  const { document } = parseHTML(
    '<!doctype html><html><body><input id="i"><textarea id="t"></textarea><select id="s"></select>' +
      '<div contenteditable id="ce"><b id="in">x</b></div><div contenteditable="false" id="off"></div><button id="b">B</button></body></html>',
  );
  const el = (id) => document.getElementById(id);
  for (const id of ['i', 't', 's', 'ce', 'in']) assert.equal(isTypingTarget(el(id)), true, id);
  // linkedom reports isContentEditable true for contenteditable="false"; a browser reports false.
  const off = el('off');
  assert.equal(
    isTypingTarget({ isContentEditable: false, closest: (s) => off.closest(s) }),
    false,
    'contenteditable="false" is not a field',
  );
  assert.equal(isTypingTarget(el('b')), false);
  assert.equal(isTypingTarget(null), false);
  assert.equal(isTypingTarget({ isContentEditable: true }), true, 'editable by inheritance');
  assert.equal(isTypingTarget(document), false, 'a node without closest()');
});

test('overlay: a layout prop from a message is looked up by own key only (S4)', () => {
  assert.equal(knownProp(LAYOUT_PROP.GRID_COLUMN), true);
  for (const inherited of ['constructor', 'toString', '__proto__', 'hasOwnProperty']) assert.equal(knownProp(inherited), false, inherited);
});

test('studio-overlay-pure: an element is named by its component, its id, its part of a component or its words', () => {
  const { document } = parseHTML(
    '<!doctype html><html><body><ul data-dfw-component="task-item" data-dfw-variant="overdue" data-dfw-id="home.first">' +
      '<li id="a" class="row task-item__due-date">1 March</li><li id="b" data-dfw-id="home.tag">Tag</li><li id="c">Paid in full</li></ul></body></html>',
  );
  assert.equal(labelOf(document.querySelector('ul')), 'task-item · overdue');
  assert.deepEqual(
    ['a', 'b', 'c'].map((id) => labelOf(document.getElementById(id))),
    ['due date', 'home.tag', 'li “Paid in full”'],
  );
});

/** The cards of a page as html, and what a comment on one of them finds there: its text, or the name of the place. */
function commentFinds(/** @type {string[]} */ cards, /** @type {any} */ target) {
  const list = cards.map((t) => `<article><h3 data-dfw-id="card.title">${t}</h3><p>from 12</p></article>`).join('');
  const { document } = parseHTML(`<!doctype html><html><body><div data-dfw-id="cards">${list}</div></body></html>`);
  const before = globalThis.document;
  globalThis.document = document;
  try {
    const el = meantBy(target);
    return el && (el.dataset.dfwId === 'cards' ? 'the cards' : el.textContent);
  } finally {
    globalThis.document = before;
  }
}
const SECOND = {
  selector: '[data-dfw-id="cards"] > article:nth-of-type(2) > h3',
  dfwId: 'card.title',
  exact: true,
  instance: '2 of 3',
  text: 'Black',
};

test('studio-overlay-pure: a comment stays on its card when cards are added, moved or removed', () => {
  assert.equal(commentFinds(['Green', 'Black', 'White'], SECOND), 'Black');
  assert.equal(commentFinds(['Tea', 'Green', 'Black', 'White'], SECOND), 'Black', 'one was added before it');
  assert.equal(commentFinds(['Black', 'White'], SECOND), 'Black', 'one before it is gone');
  assert.equal(commentFinds(['Green', 'White'], SECOND), 'the cards', 'the card itself is gone: no other card takes its place');
});

test('studio-overlay-pure: a comment whose text the fix changed keeps its pin', () => {
  assert.equal(commentFinds(['Green', 'Black tea', 'White'], SECOND), 'Black tea');
  assert.equal(commentFinds(['Green', 'Black', 'White'], { ...SECOND, selector: '[data-dfw-id="cards"] > article:nth-of-type(2) > p', instance: null }), 'the cards', 'an element with another id around it is not the one'); // prettier-ignore
});

test('studio-overlay-pure: a comment of dfw 0.14 on one of several instances finds the one with its text, else the first', () => {
  const old = { selector: '[data-dfw-id="card.title"]', dfwId: 'card.title' };
  assert.equal(commentFinds(['Green', 'Black', 'White'], { ...old, text: 'White' }), 'White');
  assert.equal(commentFinds(['Green', 'Black', 'White'], { ...old, text: 'Red' }), 'Green');
});
