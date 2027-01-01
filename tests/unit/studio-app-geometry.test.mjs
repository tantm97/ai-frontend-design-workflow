// Canvas geometry of the Studio (core/studio/app/geometry.js): section and frame placement, Flow
// arrows and the camera maths.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  FRAME_MAX_H,
  L,
  ZMAX,
  ZMIN,
  boundsOf,
  fitRect,
  frameHeight,
  frameToScreen,
  insideFrame,
  layoutSections,
  nextZoom,
  pointerShift,
  wheelCamera,
  zoomAtPoint,
} from '../../core/studio/app/geometry.js';

test('studio-app-geometry: sections stack, rows stack, frames go left to right after the gutter', () => {
  const [a, b] = layoutSections([
    {
      headH: 100,
      headW: 500,
      gutter: 300,
      rows: [
        {
          gutH: 50,
          frames: [
            { w: 1440, h: 900 },
            { w: 390, h: 1200 },
          ],
        },
        { gutH: 0, frames: [{ w: 800, h: 600 }] },
      ],
    },
    {
      headH: 80,
      headW: 200,
      gutter: 0,
      map: {
        frames: [
          { x: 7, y: 200 },
          { x: 507, y: 90 },
        ],
        w: 900,
        h: 400,
      },
      rows: [
        {
          gutH: 0,
          frames: [
            { w: 100, h: 100 },
            { w: 100, h: 100 },
          ],
        },
      ],
    },
  ]);
  const fx = L.PAD + 300 + L.GUTTER_GAP;
  const y0 = L.PAD + 100 + L.HEAD_GAP;
  assert.deepEqual(a.head, { x: L.PAD, y: L.PAD });
  assert.deepEqual(a.rows[0].frames, [
    { x: fx, y: y0 },
    { x: fx + 1440 + L.FRAME_GAP, y: y0 },
  ]);
  assert.deepEqual(a.rows[1].frames, [{ x: fx, y: y0 + 1200 + L.ROW_GAP }], 'the next row starts below the tallest frame');
  assert.deepEqual(a.rows[0].gut, { x: L.PAD, y: y0, w: 300 });
  const w = fx + 1440 + L.FRAME_GAP + 390 - L.PAD + L.PAD * 2;
  const h = y0 + 1200 + L.ROW_GAP + 600 + L.PAD;
  assert.deepEqual(a.bounds, [0, 0, w, h]);
  assert.equal(b.bounds[1], h + L.SEC_GAP, 'sections stack with a gap');
  const top = h + L.SEC_GAP + L.PAD + 80 + L.HEAD_GAP;
  const places = [
    { x: L.PAD + 7, y: top + 200 },
    { x: L.PAD + 507, y: top + 90 },
  ];
  assert.deepEqual(b.rows[0].frames, places, 'the frames of a map stand where it puts them');
  assert.deepEqual(b.bounds.slice(2), [900 + L.PAD * 2, top + 400 + L.PAD - b.bounds[1]], 'its section holds the whole map');
});

test('studio-app-geometry: bounds of rectangles', () => {
  assert.equal(boundsOf([]), null);
  assert.deepEqual(
    boundsOf([
      [0, 0, 10, 10],
      [20, 5, 10, 30],
    ]),
    [0, 0, 30, 35],
  );
});

test('studio-app-geometry: zooming keeps the point under the pointer and stays in bounds', () => {
  const cam = zoomAtPoint({ x: 0, y: 0, z: 1 }, 100, 50, 2);
  assert.deepEqual(cam, { x: -100, y: -50, z: 2 });
  assert.equal(zoomAtPoint(cam, 0, 0, 100).z, ZMAX);
  assert.equal(zoomAtPoint(cam, 0, 0, 0).z, ZMIN);
  assert.equal(nextZoom(1, 1), 1.5);
  assert.equal(nextZoom(1, -1), 0.75);
  assert.equal(nextZoom(8, 1), ZMAX);
  assert.equal(nextZoom(0.02, -1), ZMIN);
});

test('studio-app-geometry: fit a rectangle in the viewport', () => {
  assert.deepEqual(fitRect([0, 0, 1000, 500], 1128, 628), { z: 1, x: 64, y: 64 });
  assert.equal(fitRect([0, 0, 4000, 500], 1128, 628).z, 0.25);
  assert.equal(fitRect([0, 0, 0, 0], 1128, 628), null);
});

test('studio-app-geometry: wheel pans (Shift: sideways), Ctrl/Cmd zooms at the pointer', () => {
  const cam = { x: 0, y: 0, z: 1 };
  assert.deepEqual(wheelCamera(cam, { dx: 0, dy: 10, dm: 0, ctrl: false, shift: false, x: 0, y: 0 }), { x: 0, y: -10, z: 1 });
  assert.deepEqual(wheelCamera(cam, { dx: 0, dy: 1, dm: 1, ctrl: false, shift: true, x: 0, y: 0 }), { x: -16, y: 0, z: 1 });
  const z = wheelCamera(cam, { dx: 0, dy: -100, dm: 0, ctrl: true, shift: false, x: 0, y: 0 }).z;
  assert.ok(Math.abs(z - Math.pow(2, 30 * 0.012)) < 1e-9, 'zoom step is clamped to 30 units');
});

test('studio-app-geometry: a rectangle in a frame to window coordinates', () => {
  assert.deepEqual(frameToScreen({ x: 100, y: 200 }, [10, 20, 30, 40], { x: 5, y: 6, z: 0.5 }, { left: 240, top: 44 }), [300, 160, 15, 20]);
});

test('studio-app-geometry: after a zoom or pan, a still pointer is at the frame point that is under it now', () => {
  const f = { x: 1840, y: 312 };
  const vr = { left: 240, top: 44 };
  const p = [211.5, 97.25];
  const cams = [
    { x: 10, y: 20, z: 1 },
    { x: -1500, y: -90, z: 1.5 }, // a + key step
    { x: 33.3, y: 7.7, z: 0.18 },
    { x: -9000, y: -2400, z: 4 },
    { x: -400, y: 50, z: 0.76 },
  ];
  for (const a of cams) {
    for (const b of cams) {
      const { k, dx, dy } = pointerShift(f, a, b);
      const q = [p[0] * k + dx, p[1] * k + dy];
      const [ax, ay] = frameToScreen(f, [p[0], p[1], 0, 0], a, vr);
      const [bx, by] = frameToScreen(f, [q[0], q[1], 0, 0], b, vr);
      assert.ok(Math.abs(ax - bx) < 1e-6 && Math.abs(ay - by) < 1e-6, `same screen point from z ${a.z} to z ${b.z}`);
    }
  }
  assert.deepEqual(pointerShift(f, cams[0], cams[0]), { k: 1, dx: 0, dy: 0 }, 'no move, no shift');
});

test('studio-app-geometry: a frame grows to its whole document, a design system page of 46,000px too', () => {
  assert.equal(frameHeight(45977, 900), 45977, 'the lower half of a tall page is not cut off');
  assert.equal(frameHeight(300.2, 900), 900);
  assert.equal(frameHeight(1200.4, 900), 1201);
  assert.equal(frameHeight(5e6, 900), FRAME_MAX_H, 'a page that keeps growing stops at the guard');
});

test('studio-app-geometry: a box ends with the frame that shows only the top of its screen', () => {
  const frame = { w: 100, h: 80 };
  assert.deepEqual(insideFrame([10, 60, 50, 50], frame), [10, 60, 50, 20]);
  assert.deepEqual(insideFrame([-10, -5, 50, 20], frame), [0, 0, 40, 15]);
  assert.equal(insideFrame([10, 90, 50, 50], frame), null);
  assert.equal(insideFrame([10, -40, 50, 30], frame), null);
});
