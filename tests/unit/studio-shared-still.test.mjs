// A drawing at the end of its movement (core/studio/shared/still.js), on a small DOM (linkedom): what
// each movement leaves behind. That a browser shows it so is for the e2e and the Rust tests.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DOMParser } from 'linkedom';
import { stillSvg } from '../../core/studio/shared/still.js';

const svg = (inside) => `<svg xmlns="http://www.w3.org/2000/svg">${inside}</svg>`;
const still = (inside) => stillSvg(svg(inside), DOMParser);

test('still: a drawing that does not move is left alone', () => {
  assert.equal(still('<rect width="9"/>'), null);
  assert.equal(stillSvg('no drawing', DOMParser), null);
});

test('still: what stays keeps its last value, what runs for ever its first, and the rest nothing', () => {
  const moving = (movement) => still(`<rect x="1">${movement}</rect>`);
  for (const [movement, want] of [
    ['<animate attributeName="x" from="0" to="5" dur="1s" fill="freeze"/>', '5'],
    ['<animate attributeName="x" values="0; 3; 7" dur="1s" fill="freeze"/>', '7'],
    ['<animate attributeName="x" from="0" to="5" dur="1s"/>', '1'],
    ['<animate attributeName="x" values="2;9" dur="1s" repeatCount="indefinite"/>', '2'],
    ['<animate attributeName="x" to="5" begin="a.end+1s" dur="1s" fill="freeze"/>', '5'],
    ['<animate attributeName="x" to="5" begin="click" dur="1s" fill="freeze"/>', '1'],
    ['<set attributeName="x" to="4" begin="2s"/>', '4'],
    ['<set attributeName="x" to="4" dur="2s"/>', '1'],
  ]) {
    const made = moving(movement);
    assert.match(made, new RegExp(` x="${want}"`), movement);
    assert.doesNotMatch(made, /<(animate|set)/, movement);
  }
});

test('still: a turn is added to the place a drawing has, when it says so', () => {
  const turn = (more) =>
    still(
      `<g transform="translate(5)"><animateTransform attributeName="transform" type="rotate" to="90" dur="1s" fill="freeze" ${more}/></g>`,
    );
  assert.match(turn(''), / transform="rotate\(90\)"/);
  assert.match(turn('additive="sum"'), / transform="translate\(5\) rotate\(90\)"/);
});

test('still: movement in CSS is held at its end', () => {
  assert.match(still('<style>@keyframes in { from { opacity: 0 } }</style><rect/>'), /animation-play-state:paused/);
});
