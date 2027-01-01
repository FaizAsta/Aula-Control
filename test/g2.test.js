'use strict';
// G2 corners (js/g2.js): the maths the page, the shader and the SVG maps share, and the wiring that keeps them on one curve.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const G2 = require('../src/js/g2.js');
const read = (f) => fs.readFileSync(path.join(__dirname, '..', 'src', f), 'utf8');
const glass = read('js/glass.js');
const gpu = read('js/glass-gpu.js');
const html = read('index.html');
const css = read('css/glass-g2.css');

test('g2: a corner is rect, cap or circle by its radius against half the shorter side, like the browser clamps it', () => {
  assert.equal(G2.kindOf(200, 100, 22), 'rect');
  assert.equal(G2.kindOf(200, 44, 22), 'cap', 'a radius of half the height is a pill');
  assert.equal(G2.kindOf(200, 44, 999), 'cap', '999px is clamped to half the shorter side');
  assert.equal(G2.kindOf(40, 40, 999), 'circle', 'a square with full corners stays a circle');
  assert.equal(G2.kindOf(200, 100, 0), 'none');
  assert.equal(G2.kindOf(0, 0, 10), 'none');
  assert.equal(G2.exponent(200, 100, 22), G2.RECT_N);
  assert.equal(G2.exponent(200, 44, 999), 2, 'a pill keeps its plain round end');
  assert.equal(G2.exponent(200, 44, 22), 2, 'so does a box whose corner is half its height');
  assert.equal(G2.exponent(12, 285, 999), 2, 'and a tall capsule such as the scroll thumb');
  assert.equal(G2.exponent(40, 40, 999), 2);
  assert.equal(G2.exponent(200, 100, 0), 2);
});

test('g2: the box corner is a real G2 corner (n above 2), and there is no profile for pills', () => {
  assert.ok(G2.RECT_N > 2);
  assert.ok(Math.abs(G2.RECT_N - 2 ** G2.RECT_K) < 1e-12, 'n = 2^K, which is what CSS superellipse(K) means');
  assert.equal(G2.CAP_N, undefined, 'a pill is not smoothed: it has no corner to ease');
});

test('g2: css() is nothing for the plain corner and superellipse(K) otherwise', () => {
  assert.equal(G2.css(2), '');
  assert.equal(G2.css(G2.RECT_N), `superellipse(${G2.RECT_K.toFixed(3)})`);
  assert.equal(G2.css(G2.exponent(200, 44, 999)), '', 'a pill gets no corner-shape at all');
});

test('g2: with n = 2 the edge is the old circular corner, point for point', () => {
  const o = {};
  const hw = 60;
  const hh = 40;
  const r = 18;
  for (let x = -hw + 0.5; x < hw; x += 3.7) {
    for (let y = -hh + 0.5; y < hh; y += 2.9) {
      G2.edge(x, y, hw, hh, r, 2, o);
      const qx = Math.abs(x) - (hw - r);
      const qy = Math.abs(y) - (hh - r);
      const depth = r - Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) - Math.min(Math.max(qx, qy), 0);
      assert.ok(Math.abs(o.depth - depth) < 1e-9, `depth at ${x},${y}`);
      assert.ok(Math.abs(Math.hypot(o.nx, o.ny) - 1) < 1e-9, 'the normal has length 1');
    }
  }
});

test('g2: the curve itself is on the edge (depth 0) and the normal is a unit vector pointing outwards', () => {
  const o = {};
  const hw = 80;
  const hh = 50;
  const r = 24;
  for (const n of [G2.RECT_N, 3.5, 4]) {
    for (let a = 0.02; a < 1; a += 0.04) {
      const ax = a;
      const ay = Math.pow(1 - Math.pow(ax, n), 1 / n); // a point of |x|^n + |y|^n = 1 in the corner box
      const x = hw - r + ax * r;
      const y = hh - r + ay * r;
      G2.edge(x, y, hw, hh, r, n, o);
      assert.ok(Math.abs(o.depth) < 1e-6, `n=${n} a=${a}: depth ${o.depth}`);
      assert.ok(Math.abs(Math.hypot(o.nx, o.ny) - 1) < 1e-9);
      assert.ok(o.nx > 0 && o.ny > 0, 'outward is up and to the right in this corner');
      G2.edge(x - 0.3 * o.nx, y - 0.3 * o.ny, hw, hh, r, n, o);
      assert.ok(o.depth > 0, 'a step inwards is inside');
    }
  }
});

test('g2: the curvature starts at 0 where the corner leaves the straight edge (G2), where a circle jumps to 1 / r', () => {
  // The corner's distance from the straight line it leaves, a little way along: ~ x^n / n for the superellipse, ~ x^2 / 2 for the circle.
  const off = (n, ax) => 1 - Math.pow(1 - Math.pow(ax, n), 1 / n);
  for (const n of [G2.RECT_N, 4]) {
    assert.ok(off(n, 0.2) < off(2, 0.2) * 0.7, `n=${n}: leaves the edge flatter than a circle`);
    // curvature of y(x) at ax is y'' / (1 + y'^2)^1.5, taken numerically: it tends to 0 at the join
    const k = (ax) => {
      const e = 1e-4;
      const y = (x) => Math.pow(1 - Math.pow(x, n), 1 / n);
      const d1 = (y(ax + e) - y(ax - e)) / (2 * e);
      const d2 = (y(ax + e) - 2 * y(ax) + y(ax - e)) / (e * e);
      return Math.abs(d2) / Math.pow(1 + d1 * d1, 1.5);
    };
    assert.ok(k(0.001) < 0.25 && k(0.02) < 0.5, `n=${n}: the curvature at the join is far below a circle's 1`);
    assert.ok(k(0.001) < k(0.02) && k(0.02) < k(0.1) && k(0.1) < k(0.4), `n=${n}: the curvature grows out of 0`);
  }
});

test('g2: the rim is continuous from the straight edge into the corner (no step in depth or normal)', () => {
  const o = {};
  const hw = 70;
  const hh = 45;
  const r = 20;
  for (const n of [G2.RECT_N, 4]) {
    // walk along a line 3px inside the top edge, across the start of the right-hand corner
    let prev = null;
    for (let x = hw - r - 6; x <= hw - r + 6; x += 0.25) {
      G2.edge(x, -(hh - 3), hw, hh, r, n, o);
      const cur = { d: o.depth, nx: o.nx, ny: o.ny };
      if (prev) {
        assert.ok(Math.abs(cur.d - prev.d) < 0.2, `n=${n} x=${x}: depth jumps ${prev.d} -> ${cur.d}`);
        assert.ok(Math.abs(cur.nx - prev.nx) < 0.15 && Math.abs(cur.ny - prev.ny) < 0.15, `n=${n} x=${x}: the normal jumps`);
      }
      prev = cur;
    }
  }
});

test('g2: the shader does the same sum as edge() and gets the exponent as a uniform', () => {
  assert.ok(/uniform float uG2;/.test(gpu));
  assert.ok(/gl\.uniform1f\(U\('uG2'\), d\.g2 \|\| 2\);/.test(gpu), 'set for every surface, 2 (plain) when it has none');
  assert.ok(/pow\(a, vec2\(uG2 - 1\.0\)\)/.test(gpu) && /pow\(nm, uG2 - 1\.0\)/.test(gpu), 'the same first-order distance as js/g2.js');
  assert.ok(/if \(uG2 > 2\.001\)/.test(gpu), 'the plain corner keeps its cheap path');
});

test('g2: glass.js tags every surface, draws the maps with the same corner, and lets go of it when the glass goes', () => {
  assert.ok(/window\.AulaG2 && window\.AulaG2\.supported\(\) \? window\.AulaG2 : null/.test(glass), 'no g2.js or no corner-shape: plain corners everywhere');
  assert.ok(/function paint\(el, w, h, radius\) \{\s*tagCorner\(el, g2Of\(w, h, radius\)\);/.test(glass), 'every painted surface wears the corner its glass has');
  assert.ok(/g2: d\.g2/.test(glass), 'the graphics card is told the corner');
  assert.ok(/const e = edgeAt\(cx, cy, hw, hh, mr, n\)/.test(glass) && /const e = edgeAt\(cx, cy, hw, hh, r, n\)/.test(glass), 'both maps use the shared edge');
  assert.ok(/el\.style\.removeProperty\('corner-shape'\);\s*el\._agG2 = undefined;/.test(glass), 'released glass loses its corner');
  assert.ok(/marks\.push\(\[el, el\.offsetWidth, el\.offsetHeight, G2 \? cornerOf\(el\)/.test(glass) && /if \(G2 && w && h\) tagCorner/.test(glass), 'light glass is measured and tagged too');
  assert.ok(/g2Key\(n\)/.test(glass), 'the filters and maps are cached per corner');
});

test('g2: the page loads g2.js before the glass and the stylesheet that gives panels the same corner', () => {
  const a = html.indexOf('js/g2.js');
  assert.ok(a > 0 && a < html.indexOf('js/glass-gpu.js') && a < html.indexOf('js/glass.js'));
  assert.ok(html.includes('css/glass-g2.css'));
  assert.ok(/::after[^{]*\{[^}]*\}|corner-shape: inherit/.test(css) && /\.ag-panel::after/.test(css) && /\.ag > \.ag-lit/.test(css) && /corner-shape: inherit;/.test(css));
});

test('g2: a big radius is held to a share of the box, so a short card never turns into an almost-pill', () => {
  assert.equal(G2.fit(468, 74), 25);
  assert.equal(G2.fit(74, 468), 25, 'the shorter side counts, whichever it is');
  assert.equal(G2.kindOf(468, 74, G2.fit(468, 74)), 'rect', 'so it keeps the G2 corner');
  assert.ok(/fitCorners\(dirty\);/.test(glass), 'every surface is fitted before its radius is measured');
  assert.ok(/--ag-fit/.test(css), 'and the style sheet uses the ceiling');
});
