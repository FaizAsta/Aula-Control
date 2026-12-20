// Liquid glass engine: iOS 27 (Settings > Theme > Liquid glass > Glass engine). Loaded in <head>, before glass-gpu.js and glass.js.
//
// The app has two Liquid glass engines and the person picks one (prefs.glassEngine, saved by app.js):
//
//   original  Everything the app has always drawn. Nothing in this file runs for it, and every rule of css/glass-engine27.css starts with
//             html.ag-ios27, a class that only exists while this engine is picked, so picking it leaves the original exactly as it was.
//   ios27     The Liquid Glass of iOS 27. What Apple changed in it (WWDC 2026), and where each change is made here:
//               - Lensing. The rim is a convex lens that bends the picture by Snell's law, instead of a curve that was drawn by hand: the
//                 shader works out the slope of a convex squircle bezel at every pixel, the angle a ray takes through glass of index 1.5
//                 there and how far that moves what you see (lens27 below). The strongest bend is right at the rim and it fades smoothly
//                 into the flat middle, the way a thick piece of glass does. A tiny, fixed colour spread comes with it (DISP27).
//               - More diffusion. The material scatters complex content behind it more, so it reads better: the blur behind every surface
//                 is a little wider than the Blur setting (diffuse() below). The lens edge reads the same wider blur where it squeezes the
//                 picture, which glass-gpu.js already does for the original.
//               - A darkened edge. A thin shade runs just inside the rim all the way round, deeper on the side that faces away from the
//                 light, so a surface stands off a bright picture (the ring in shade() below; css/glass-engine27.css does it for the
//                 surfaces the graphics card does not draw).
//               - Brighter, sharper highlights. The specular is a crisp line a pixel inside the rim on the edges that face the light, with
//                 a fainter one on the far side and a soft glow behind it (the line and glow in shade() below).
//               - The Transparency setting is Apple's new slider from ultra clear to fully tinted: it already is one (js/glass.js).
//
// This file draws nothing itself. It gives glass-gpu.js the iOS 27 version of the shader's shade() function (fragment() builds it from the
// original's text, so the original shader is never edited and cannot change), and gives glass.js the diffusion. If the shader cannot be built
// (the original's text changed shape, or this card refuses it) fragment() returns null and glass-gpu.js keeps drawing the original, so the
// glass never disappears.
(() => {
  'use strict';

  const NAME = 'ios27';
  const LIMIT_BLUR = 18; // px: the widest frost any surface gets, so a wide Blur setting plus the diffusion cannot make a texture the card chokes on

  // How much of the iOS 27 look there is. dark: how much the edge ring takes off the glass underneath (dark theme, light theme); hi: the highlights.
  const LOOK = { dark: 0, darkLight: 0, hi: 1 }; // dark / darkLight: the darkened edge, off (no black shade on any glass surface)

  // ---------------------------------------------------------------------------------------------------- the lens (also in GLSL below)
  const IOR = 1.5; // glass
  const KH = 1.2; // thickness of the glass as a multiple of the bezel width: how steep the rim is
  const FADE = 1.5; // the bend is faded out towards the end of the bezel, so it is gone before the inside of a box's corner, where the edge's direction flips (a seam)
  // The largest value of the raw profile for KH = 1.2, by edge shape (the curve power: 2 is the circle, 4 the squircle), so lens() tops out at 1.
  const PEAKS = { 2: 0.2135, 4: 0.4495 };
  const peakOf = (curve) => (curve < 3 ? PEAKS[2] : PEAKS[4]);

  // How far the lens moves what you see at depth t (0 on the rim, 1 where the bezel ends), as a share of its strongest move. `curve` is the edge shape
  // (Settings > Edge shape: 2 circle, 4 squircle): the bezel is a convex superellipse of that power, so the circle bends in a wide, soft band and the
  // squircle packs the bend against the rim.
  function lens(t, curve = 2) {
    const n = curve < 3 ? 2 : 4;
    const u = 1 - Math.min(1, Math.max(0, t));
    const q = Math.max(1 - Math.pow(u, n), 0.0001);
    const h = Math.pow(q, 1 / n); // height of the convex bezel
    const s = Math.pow(u, n - 1) * Math.pow(q, 1 / n - 1); // its slope
    const t1 = Math.atan(s * KH); // the angle a ray meets the surface at
    const t2 = Math.asin(Math.sin(t1) / IOR); // and the angle it takes in the glass (Snell)
    return (h * Math.tan(t1 - t2) * Math.pow(u, FADE)) / peakOf(n);
  }

  // The blur behind a surface: the Blur setting, a touch wider, with a little diffusion even at 0 so a clear glass still scatters busy detail.
  // `blur` is the surface's own number (js/glass.js describe()), which already holds the extra frost of a panel.
  function diffuse(blur) {
    const b = Number.isFinite(+blur) ? Math.max(0, +blur) : 0;
    const out = b * 1.15 + (b > 0 ? 1.4 : 0.6);
    return Math.round(Math.min(LIMIT_BLUR, out) * 100) / 100;
  }

  // ---------------------------------------------------------------------------------------------------- the shader
  const DECLS = `uniform float uDark27;  // the darkened edge
uniform float uHi27;    // the highlights
uniform float uPanel27; // 1 for a big box: a thicker, quieter material
const float IOR27 = ${IOR.toFixed(2)};
const float KH27 = ${KH.toFixed(2)};
const float FADE27 = ${FADE.toFixed(2)};
const float PEAK27_C = ${PEAKS[2].toFixed(4)};   // the strongest raw move of the circle edge
const float PEAK27_S = ${PEAKS[4].toFixed(4)};   // and of the squircle edge
const float DISP27 = 0.07;          // the fixed colour spread of the lens, as a share of its pull
const float FRINGE27 = 0.4;         // how much of the Colour fringe setting this lens uses: its bend is wider than the original's, so the same number would split the colours too far
const float SPEC27_REACH = 8.0;     // CSS px: how deep inside the rim the ring, the line and the glow can reach (the shader's fast path starts below this)
// How far the lens moves the picture at depth t (0 on the rim, 1 where the bezel ends), as a share of its strongest move: Snell's law on a convex bezel
// of the edge shape's power (uCurve: 2 circle, 4 squircle).
float lens27(float t) {
  float u = 1.0 - clamp(t, 0.0, 1.0);
  float q = max(1.0 - pow(u, uCurve), 0.0001);
  float h = pow(q, 1.0 / uCurve);
  float s = pow(u, uCurve - 1.0) * pow(q, 1.0 / uCurve - 1.0);
  float t1 = atan(s * KH27);
  float t2 = asin(sin(t1) / IOR27);
  return h * tan(t1 - t2) * pow(u, FADE27) / (uCurve < 3.0 ? PEAK27_C : PEAK27_S);
}
`;

  const SHADE = `// The glass at one spot, iOS 27: the picture bent by the lens (frosted all over), the colours of the rim, the bevel's light, the darkened edge and the highlights.
vec3 shade(vec2 p, float depth, vec2 n) {
  vec3 o;
  float dpt = max(depth, 0.0);
  float t = dpt / uBezel;
  float dl = dot(n, uLight);
  float slope = 0.0;
  if (uBent > 0.5) {
    float prof = 0.0;
    float g = 1.0; // how much the lens squeezes the picture here: the rim then reads a wider blur (frostBent), so the edge is as frosted as the box
    if (t < 1.0) {
      prof = lens27(t);
      float ta = max(t - 0.02, 0.0);
      float tb = min(t + 0.02, 1.0);
      float dprof = (lens27(tb) - lens27(ta)) / (tb - ta);
      slope = abs(uAmount * dprof / uBezel);
      g = max(abs(1.0 + uAmount * dprof / uBezel), 1.0);
    }
    if (prof <= 0.0) {
      o = backdrop(p);
    } else {
      vec2 d = -uAmount * prof * n;                      // look from further in: the rim bends the picture inwards
      if (uCa <= 0.0) {
        // a hint of colour spread that real glass always has: red is pulled a little further than blue
        o.r = backdrop(p + d * (1.0 + DISP27), g).r;
        o.g = backdrop(p + d, g).g;
        o.b = backdrop(p + d * (1.0 - DISP27), g).b;
      } else {
        // the Colour fringe setting: five shifts blended into a smooth spectrum, as the original does, but spread less, because this lens bends over a wider band
        float spread = uCa * CA_SCALE * FRINGE27 + DISP27;
        o = vec3(0.0);
        for (int i = 0; i < 5; i++) o += CW[i] * backdrop(p + d * (1.0 + spread * CK[i]), g);
      }
    }
  } else {
    o = backdrop(p);
  }
  // the colours of the rim: the picture's own colours along the edge, richer and brighter, strongest where the edge faces the light
  float tt = clamp(1.0 - (dpt - 0.5) / uRimW, 0.0, 1.0);
  float fade = tt * tt * (3.0 - 2.0 * tt);
  float lit = pow(max(dl, 0.0), 1.3);
  float back = 0.7 * pow(max(-dl, 0.0), 1.3);
  float mask = step(0.001, uRimK) * fade * min(1.0, uRimFloor + lit + back);
  if (mask > 0.0) {
    vec3 src = uBent > 0.5 ? o : backdrop(p - n * uPull);
    vec3 rc = clamp(mix(vec3(dot(src, LUM)), src, uRimSat) * uRimGain + uRimLift, 0.0, 1.0);
    o = mix(o, rc, mask * 0.85);
  }
  // the bevel: the rim is a lens, so its face tilts outwards; the side that faces the light is lit, the far side shaded
  if (uBent > 0.5 && t < 1.0) o *= 1.0 + uBevel * (slope / (1.0 + slope)) * dl * (1.0 - t);
  // the darkened edge: a thin shade just inside the rim all the way round, a little deeper on the side facing away from the light
  float pnl = uPanel27;
  float ring = exp(-dpt / mix(1.25, 1.9, pnl));
  float away = 0.7 + 0.3 * clamp(0.5 - 0.5 * dl, 0.0, 1.0);
  o *= 1.0 - uDark27 * mix(1.0, 0.8, pnl) * ring * away;
  // the highlights: a crisp line a pixel inside the rim on the edges that face the light, a fainter one on the far side, and a soft glow behind it
  float sl = pow(max(dl, 0.0), 2.0) + 0.55 * pow(max(-dl, 0.0), 2.0) + 0.1;
  float rk = max(uRimK, 0.001);
  float line = step(0.001, uRimK) * exp(-pow((dpt / rk - 0.85) / mix(0.55, 0.7, pnl), 2.0));
  float glow = step(0.001, uRimK) * exp(-dpt / (rk * mix(3.2, 5.0, pnl)));
  float hi = uHi27 * mix(1.0, 0.75, pnl);
  o = mix(o, vec3(1.0), clamp(line * sl * 0.9 * hi, 0.0, 1.0));
  o += (vec3(1.0) - o) * clamp(glow * sl * 0.16 * hi, 0.0, 1.0);
  return o;
}

`;

  // The iOS 27 fragment shader, built from the original's text: the same uniforms, the same backdrop and frost helpers, the same main(); only the
  // glass at one spot (shade) is replaced and a few uniforms are added. null when the original's text is not in the shape this expects.
  function fragment(src) {
    if (typeof src !== 'string') return null;
    const from = src.indexOf('vec3 shade(vec2 p, float depth, vec2 n) {');
    const to = src.indexOf('void main() {');
    const reach = 'max(uRimW + 0.5, SPEC_W)';
    if (from < 0 || to < from || src.indexOf(reach) < 0) return null;
    // the uniforms and the lens go in just before shade, after everything of the original's that shade needs has been declared
    let out = src.slice(0, from) + DECLS + SHADE + src.slice(to);
    out = out.replace(reach, 'max(uRimW + 0.5, SPEC27_REACH)');
    return out;
  }

  window.AulaGlassEngine27 = { NAME, LOOK, IOR, KH, FADE, PEAKS, LIMIT_BLUR, lens, diffuse, fragment };
})();
