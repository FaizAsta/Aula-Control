// G2 corners for Liquid glass: the rim of every glass surface has continuous curvature instead of a plain circular corner.
//
// A normal rounded corner (what border-radius draws) is a circular arc that meets the straight edge at once: the edge has no
// curvature, the arc has 1 / radius, so the curvature jumps there (G1: the tangent matches, the curvature does not). Light bent by
// the glass rim shows that jump as a hard kink where each corner starts, and the eye sees it as a flat spot or a bulge. A G2 corner
// (Kyant's ContinuousRoundedRectangle / ContinuousCapsule in the Backdrop and Capsule libraries, iOS's continuous corner) lets the
// curvature grow from 0 along the straight edge, so the corner flows out of the edge with no jump.
//
// The corner is the quarter of a superellipse |x|^n + |y|^n = r^n that fills the corner's r x r box (the box border-radius draws):
//   n = 2     the circle (the plain corner, G1),
//   n > 2     the curvature is 0 where the corner meets the straight edge (G2), and the corner is a little squarer.
// CSS draws exactly this with `corner-shape: superellipse(K)`, where n = 2^K (K = 1 is the circle, K = 2 the "squircle", n = 4).
// So the page (CSS), the graphics-card shader (js/glass-gpu.js) and the SVG maps (js/glass.js) all use the same curve, and the glass
// edge, the tint and the outline always meet.
//
// Only boxes get it. A pill, a capsule or a circle keeps the plain round end it always had:
//   rect    boxes, cards, menus, keys (a corner smaller than half the shorter side): RECT_K, G2,
//   cap     pills and capsules (a corner of half the shorter side or more): the plain circular end,
//   circle  a square with full corners: the plain circle.
(function (root) {
  'use strict';

  const RECT_K = 1.32; // n = 2.5: measured from the reference phone menus, a soft, very round corner that eases out of the straight edge
  // The most a box is rounded, as a share of its shorter side. The big radii of css/glass-g2.css are held to this (js/glass.js fitCorners),
  // so a short card stays a rounded box and never turns into an almost-pill.
  const FIT = 0.34;
  const fit = (w, h) => Math.floor(Math.min(w, h) * FIT);
  const RECT_N = Math.pow(2, RECT_K);

  // What a corner of `radius` on a w x h box is: 'none' (no corner), 'rect', 'cap' or 'circle'. The radius is the CSS one, so a value
  // larger than half the shorter side (999px for a pill) counts as half of it, the way the browser clamps it.
  function kindOf(w, h, radius) {
    const half = Math.min(w, h) / 2;
    if (!(radius > 0.5) || !(half > 0)) return 'none';
    if (radius < half - 0.5) return 'rect';
    return Math.abs(w - h) < 1.5 ? 'circle' : 'cap';
  }

  // The exponent n of the corner of a w x h box with this CSS radius. 2 is the plain circular corner.
  function exponent(w, h, radius) {
    const kind = kindOf(w, h, radius);
    return kind === 'rect' ? RECT_N : 2; // pills, capsules and circles keep the plain round end
  }

  // `corner-shape` for an exponent: '' for the plain corner (nothing to set), else superellipse(K).
  function css(n) {
    return n > 2.001 ? `superellipse(${Math.log2(n).toFixed(3)})` : '';
  }

  // Does this browser draw it? (Chromium 139 and later, which Electron has long had; anything else keeps the plain corner on the page,
  // and then the shader and the maps must keep it too, or the glass would be a different shape from its box.)
  function supported() {
    try {
      return typeof CSS !== 'undefined' && !!CSS.supports && CSS.supports('corner-shape', 'superellipse(2)');
    } catch (_) {
      return false;
    }
  }

  // The rim at one point of a box: how far inside the edge the point is (depth, 0 on the edge) and the way the nearest edge faces
  // (nx, ny, outward), for a box that is hw x hh from its middle, a corner of radius r and exponent n. (cx, cy) is the point from the
  // middle of the box. The glass shader (glass-gpu.js, main()) does the same sum.
  //
  // In the straight parts this is exact. In the corner it is the first-order distance to the superellipse: with N(q) the n-norm of the
  // point (in units of r), the distance to the curve N = 1 is (N - 1) / |grad N| (exact on the curve and for n = 2; off the curve it
  // stays smooth and monotone, which is all the bend and the reflection need).
  function edge(cx, cy, hw, hh, r, n, out) {
    const qx = Math.abs(cx) - (hw - r);
    const qy = Math.abs(cy) - (hh - r);
    const sx = cx < 0 ? -1 : 1;
    const sy = cy < 0 ? -1 : 1;
    let sdf;
    let nx;
    let ny;
    if (qx > 0 && qy > 0) {
      if (n > 2.001) {
        const ax = qx / r;
        const ay = qy / r;
        const px = Math.pow(ax, n - 1);
        const py = Math.pow(ay, n - 1);
        const norm = Math.pow(ax * px + ay * py, 1 / n);
        const g = Math.hypot(px, py);
        sdf = (r * (norm - 1) * Math.pow(norm, n - 1)) / g;
        nx = (sx * px) / g;
        ny = (sy * py) / g;
      } else {
        const len = Math.hypot(qx, qy);
        sdf = len - r;
        nx = (sx * qx) / len;
        ny = (sy * qy) / len;
      }
    } else if (qx > qy) {
      sdf = qx - r;
      nx = sx;
      ny = 0;
    } else {
      sdf = qy - r;
      nx = 0;
      ny = sy;
    }
    out.depth = -sdf;
    out.nx = nx;
    out.ny = ny;
    return out;
  }

  const api = { RECT_K, RECT_N, FIT, fit, kindOf, exponent, css, supported, edge };
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.AulaG2 = api;
})(typeof window !== 'undefined' ? window : null);
