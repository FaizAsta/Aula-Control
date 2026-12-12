/*
 * The sliders (every input.range): a liquid glass thumb that can be tapped, held and dragged, the same in Classic and Liquid glass.
 *
 * Ported to the web from LiquidSlider in Kyant0/AndroidLiquidGlass (Copyright 2025 Kyant, Apache License 2.0, see
 * lg-switch-LICENSE.txt). Changes from the original: Kotlin/AGSL rewritten as JavaScript/GLSL, and the bar and its fill are
 * drawn by the same shader as the thumb (the original draws the bar as a layer the thumb looks at), so the lens bends the
 * real bar. The page behind the thumb shows through it as it is; it is not bent.
 *
 * The native <input type="range"> stays in charge: dragging, keys, steps, the `input` and `change` events, disabled and
 * screen readers all work as before, and its value is still the only truth. This file only draws it. The thumb follows the
 * pointer smoothly, not step by step (a slider with five steps still glides under the finger) and settles into its step when
 * let go. A change made by the page (app.js sets .value and --pf) glides there too.
 *
 * Each slider has a canvas of its own, laid over it by CSS anchor positioning (css/lg-slider.css; the script gives the pair a
 * name), so it can never drift from the slider when the page moves; one hidden WebGL canvas draws them all (a browser allows only a few WebGL contexts). Nothing
 * runs while the sliders are at rest. Without WebGL or anchor positioning the plain slider in css/app.css stays.
 */
(() => {
  'use strict';
  const doc = document;
  const TW = 40, TH = 24;   // the thumb, CSS px (css/lg-slider.css gives the native thumb the same size)
  const BAR = 6;            // the bar's height
  const PADX = 24;          // the canvas reaches this far past each end of the slider (the swollen thumb and its shadow)
  const CH = 64;            // the canvas height (also in css/lg-slider.css)
  const PEEK_MS = 700;      // how long the thumb stays swollen after a key press
  const STRETCH = 1500;     // px per second of thumb speed at which the drop stretches by a quarter of the most it can

  if (!(window.CSS && CSS.supports && CSS.supports('anchor-name', '--lg-rg'))) return;
  const glc = doc.createElement('canvas');
  const gl = glc.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false });
  if (!gl) return;

  const VS = 'attribute vec2 a; uniform vec2 u_res; varying vec2 v; void main(){ v = vec2(a.x, -a.y) * u_res * 0.5; gl_Position = vec4(a, 0.0, 1.0); }';
  const FS = `
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform float u_dpr, u_knob, u_fill, u_half, u_p, u_focus;
uniform vec2 u_scale;
uniform vec4 u_on, u_off;
varying vec2 v;                                   // device px from the middle of the strip (the slider, with room at both ends)

float sdBox(vec2 p, vec2 h, float r) {
  vec2 q = abs(p) - (h - r);
  return length(max(q, 0.0)) - r + min(max(q.x, q.y), 0.0);
}
vec2 gradBox(vec2 p, vec2 h, float r) {
  vec2 q = abs(p) - (h - r);
  vec2 s = vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
  if (q.x >= 0.0 || q.y >= 0.0) {
    vec2 m = max(q, 0.0);
    return s * (length(m) > 0.0 ? normalize(m) : vec2(0.0, 1.0));
  }
  float gx = step(q.y, q.x);
  return s * vec2(gx, 1.0 - gx);
}
float cover(float sd, float k, float soft) { return 1.0 - smoothstep(-soft, soft, sd * k); }

// The bar (${BAR} px high, rounded ends) with its fill from the start to u_fill, rounded at its end.
// The fill is as long as the value says of the WHOLE bar: nothing at 0%, the whole bar at 100%. It is not cut at the middle of the
// thumb, because the middle only travels from half a thumb in to half a thumb short of the bar's ends: through the clear lens that
// left a blue stub at 0% and a grey end at 100%. A fill shorter than the bar is high shrinks to a round drop, and with nothing it is gone.
// k is how much the picture is squashed up and down (1 on the page, less inside the lens while it swells), soft how blurred its edge is.
vec4 bar(vec2 t, float k, float soft) {
  float hh = ${BAR / 2}.0 * u_dpr;
  float tr = cover(sdBox(t, vec2(u_half, hh), hh), k, soft);
  float len = max(u_fill + u_half, 0.0);
  float fr = min(hh, 0.5 * len);
  float fl = cover(sdBox(t - vec2(0.5 * (u_fill - u_half), 0.0), vec2(0.5 * len, fr), fr), k, soft) * smoothstep(0.0, 1.5 * u_dpr, len);
  vec4 track = vec4(u_off.rgb * u_off.a, u_off.a) * tr;
  vec4 fill = vec4(u_on.rgb * u_on.a, u_on.a) * fl;
  return fill + track * (1.0 - fill.a);
}

// What the thumb looks through: the bar, drawn smaller around the thumb's middle. The page behind shows through the rest.
vec4 content(vec2 local) {
  vec2 ts = vec2(mix(2.0 / 3.0, 1.0, u_p), mix(0.0, 1.0, u_p));
  if (ts.y < 0.001) return vec4(0.0);
  vec2 centre = vec2(u_knob, 0.0);
  vec2 s = centre + local * u_scale;
  vec2 t = centre + (s - centre) / ts;
  return bar(t, ts.y, max(0.7 * u_dpr, 5.0 * u_dpr * (1.0 - u_p)));
}

void main() {
  vec2 half_ = vec2(${TW / 2}.0, ${TH / 2}.0) * u_dpr;
  float r = ${TH / 2}.0 * u_dpr;
  vec2 local = (v - vec2(u_knob, 0.0)) / u_scale;
  float sd = sdBox(local, half_, r);
  float px = sd * min(u_scale.x, u_scale.y);
  float cv = clamp(0.5 - px, 0.0, 1.0);

  // outside the thumb: the bar as it is, with the thumb's soft drop shadow over it
  vec4 outside = bar(v, 1.0, 0.5 * u_dpr);
  float sigma = 4.0 * u_dpr * 0.57735 + 0.5;
  float so = sdBox(local - vec2(0.0, 4.0 * u_dpr / 6.0), half_, r) * u_scale.y;
  float shadow = 0.05 * (1.0 - smoothstep(-1.6 * sigma, 1.6 * sigma, so));
  outside = vec4(0.0, 0.0, 0.0, shadow) + outside * (1.0 - shadow);

  vec4 col = outside;
  if (cv > 0.0) {
    // inside: the lens bends what is behind it near the rim, with a little colour split
    vec4 k;
    float refH = 10.0 * u_dpr * u_p, inside = max(-sd, 0.0);
    if (refH > 0.01 && inside < refH) {
      float x = 1.0 - inside / refH;
      float d = (1.0 - sqrt(max(0.0, 1.0 - x * x))) * -14.0 * u_dpr * u_p;
      vec2 grad = normalize(gradBox(local, half_, min(r * 1.5, half_.y)));
      vec2 q = local + d * grad;
      vec2 dp = d * grad * ((local.x * local.y) / (half_.x * half_.y));
      vec4 c0 = content(q + dp), c1 = content(q + dp * 0.6667), c2 = content(q + dp * 0.3333), c3 = content(q),
           c4 = content(q - dp * 0.3333), c5 = content(q - dp * 0.6667), c6 = content(q - dp);
      k.r = (c0.r + c1.r + c2.r) / 3.5 + c6.r / 7.0;
      k.g = c1.g / 7.0 + (c2.g + c3.g + c4.g) / 3.5;
      k.b = (c4.b + c5.b + c6.b) / 3.0;
      k.a = (c0.a + c1.a + c2.a + c3.a + c4.a + c5.a + c6.a) / 7.0;
    } else k = content(local);

    // solid white at rest, clear glass while held
    float white = 1.0 - u_p;
    k = vec4(white) + k * (1.0 - white);

    // inner shadow
    if (u_p > 0.001) {
      float ir = 4.0 * u_dpr * u_p, is = ir * 0.57735 + 0.5;
      float o = sdBox(local - vec2(0.0, ir), half_, r) * u_scale.y;
      float ia = 0.15 * u_p * smoothstep(-1.6 * is, 1.6 * is, o);
      k = vec4(0.0, 0.0, 0.0, ia) + k * (1.0 - ia);
    }

    // rim light from 45 degrees
    float w = ceil(u_dpr / 3.0);
    float band = 1.0 - smoothstep(w * 0.5, w * 1.5, -px);
    float lit = dot(gradBox(local, half_, min(r * 1.5, half_.y)), vec2(0.7071, 0.7071));
    float ra = 0.38 * abs(lit) * band * u_p;
    k = vec4(vec3(step(0.0, lit)) * ra, ra) + k * (1.0 - ra);

    col = mix(outside, k, cv);
  }

  // keyboard focus: a soft ring round the thumb
  float rd = abs(px - 2.5 * u_dpr) - 1.0 * u_dpr;
  float ring = u_focus * clamp(0.5 - rd, 0.0, 1.0) * (1.0 - cv);
  vec4 rc = vec4(u_on.rgb, 1.0) * (0.55 * ring);
  gl_FragColor = rc + col * (1.0 - rc.a);
}`;

  let U = null;
  function setup() {
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return false;
    gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    const at = gl.getAttribLocation(program, 'a');
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
    U = {};
    for (const n of ['res', 'dpr', 'knob', 'fill', 'half', 'p', 'focus', 'scale', 'on', 'off']) U[n] = gl.getUniformLocation(program, 'u_' + n);
    return true;
  }
  if (!setup()) return;

  /* ---- springs, with the damping ratio and stiffness of the original (the same as the switch) ------------------- */
  const spring = (value, damping, stiffness, eps) => ({
    x: value, v: 0, target: value,
    step(dt) {
      const n = Math.ceil(dt / 0.004), h = dt / n, c = 2 * damping * Math.sqrt(stiffness);
      for (let i = 0; i < n; i++) {
        this.v += (-stiffness * (this.x - this.target) - c * this.v) * h;
        this.x += this.v * h;
      }
      if (Math.abs(this.x - this.target) < eps && Math.abs(this.v) < eps * 20) {
        this.x = this.target;
        this.v = 0;
        return false;
      }
      return true;
    },
    snap(t) { this.x = this.target = t; this.v = 0; },
  });

  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const still = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
  const states = new WeakMap();
  let count = 0;
  const moving = new Set();
  const all = new Set();
  const isRange = (n) => n.nodeType === 1 && n.matches('input.range');

  // where the value sits along the bar, 0 to 1
  function fracOf(input) {
    const min = input.min === '' ? 0 : +input.min;
    const max = input.max === '' ? 100 : +input.max;
    return max > min ? clamp((+input.value - min) / (max - min), 0, 1) : 0;
  }
  const sigOf = (i) => `${i.value}|${i.min}|${i.max}|${i.disabled}|${i.style.getPropertyValue('--pf')}`;

  function colour(style, name) {
    const [r, g, b, a] = style.getPropertyValue(name).trim().split(/\s+/).map(Number);
    return [r / 255, g / 255, b / 255, Number.isFinite(a) ? a : 1];
  }

  function draw(s) {
    if (!(s.W > 0)) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 3);
    const w = Math.round((s.W + 2 * PADX) * dpr), h = Math.round(CH * dpr);
    if (s.canvas.width !== w || s.canvas.height !== h) { s.canvas.width = w; s.canvas.height = h; }
    if (glc.width !== w || glc.height !== h) { glc.width = w; glc.height = h; }
    const style = getComputedStyle(s.input);
    const off = colour(style, '--lg-rg-off'), on = colour(style, '--lg-rg-on');
    const span = Math.max(0, s.W - TW);
    // a drop of liquid: the faster it moves the wider and flatter it stretches (either way), then it settles
    const v = Math.abs(s.velocity.x) / STRETCH;
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(U.res, w, h);
    gl.uniform1f(U.dpr, dpr);
    gl.uniform1f(U.knob, (-s.W / 2 + TW / 2 + span * clamp(s.value.x, 0, 1)) * dpr);
    gl.uniform1f(U.fill, (-s.W / 2 + s.W * clamp(s.value.x, 0, 1)) * dpr); // the fill's end: the start of the bar at 0%, its end at 100%
    gl.uniform1f(U.half, (s.W / 2) * dpr);
    gl.uniform1f(U.p, clamp(s.press.x, 0, 1));
    gl.uniform1f(U.focus, s.focus && !s.input.disabled ? 1 : 0);
    gl.uniform2f(U.scale, s.sx.x / (1 - clamp(v * 0.75, 0, 0.2)), s.sy.x * (1 - clamp(v * 0.25, 0, 0.2)));
    gl.uniform4f(U.on, ...on);
    gl.uniform4f(U.off, ...off);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    s.ctx.clearRect(0, 0, w, h);
    s.ctx.drawImage(glc, 0, 0);
  }

  /* ---- the loop: only while something moves --------------------------------------------------------------------- */
  let frame = 0, last = 0;
  function wake(s) {
    moving.add(s);
    if (!frame) { last = 0; frame = requestAnimationFrame(tick); }
  }
  function tick(now) {
    const dt = last ? clamp((now - last) / 1000, 0, 0.05) : 0.016;
    last = now;
    const calm = !!(still && still.matches);
    for (const s of moving) {
      if (!s.input.isConnected) { moving.delete(s); continue; }
      if (calm) {
        // reduced motion: everything goes straight to where it is headed (the swell too: it is only a change of look)
        s.value.snap(s.value.target);
        s.press.snap(s.press.target);
        s.sx.snap(s.sx.target);
        s.sy.snap(s.sy.target);
        s.velocity.snap(0);
      }
      let busy = s.value.step(dt);
      s.velocity.target = s.value.v * Math.max(0, s.W - TW);
      if (s.releasing && Math.abs(s.value.x - s.value.target) * Math.max(0, s.W - TW) < 1.5) {
        s.releasing = false;
        s.press.target = 0;
        s.sx.target = s.sy.target = 1;
      }
      for (const part of [s.press, s.sx, s.sy, s.velocity]) busy = part.step(dt) || busy;
      draw(s);
      if (!busy && !s.releasing) moving.delete(s);
    }
    frame = moving.size ? requestAnimationFrame(tick) : 0;
  }

  const hold = (s) => { s.releasing = false; s.press.target = 1; s.sx.target = s.sy.target = 1.5; };
  const letGo = (s) => { s.releasing = true; wake(s); };

  // straight to where the value is, no gliding (the first sight of a slider, a slider that was hidden)
  function rest(s) {
    s.value.snap(fracOf(s.input));
    s.press.snap(0);
    s.velocity.snap(0);
    s.sx.snap(1);
    s.sy.snap(1);
    s.releasing = false;
    moving.delete(s);
    draw(s);
  }

  // the value may have changed (the page set it, or a key moved it): glide the thumb there, unless a pointer holds it
  function follow(s) {
    if (s.id !== null) return;
    s.value.target = fracOf(s.input);
    s.sig = sigOf(s.input);
    if (!(s.W > 0)) return; // hidden: the observer rests it when it is shown
    if (still && still.matches) return rest(s);
    wake(s);
  }

  function attach(input) {
    if (states.has(input) || !input.parentNode) return;
    const stale = input.nextElementSibling;
    if (stale && stale.classList.contains('lg-rg-canvas')) stale.remove(); // a cloned page brings an empty one along
    const canvas = doc.createElement('canvas');
    canvas.className = 'lg-rg-canvas';
    canvas.setAttribute('aria-hidden', 'true');
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    // Each slider has an anchor name of its own: with one shared name the browser lays every canvas against the last slider on the page.
    const name = `--lg-rg-${++count}`;
    input.style.setProperty('anchor-name', name);
    canvas.style.setProperty('position-anchor', name);
    const f = fracOf(input);
    const s = {
      input, canvas, ctx,
      W: 0,
      value: spring(f, 1, 1000, 0.0003),
      press: spring(0, 1, 1000, 0.001),
      sx: spring(1, 0.6, 250, 0.001),
      sy: spring(1, 0.7, 250, 0.001),
      velocity: spring(0, 0.5, 300, 0.5),
      id: null, grab: 0, releasing: false, focus: false, peek: 0, sig: sigOf(input),
    };
    states.set(input, s);
    all.add(s);
    input.after(canvas);
    input.classList.add('lg-range'); // not .lg: css/battery.css already uses that for the legend dots
    new MutationObserver(() => { if (sigOf(input) !== s.sig) follow(s); })
      .observe(input, { attributes: true, attributeFilter: ['style', 'min', 'max', 'disabled'] });
    ro.observe(input); // reports the width straight away (before the next paint), which draws it
  }

  const ro = new ResizeObserver((entries) => {
    for (const e of entries) {
      const s = states.get(e.target);
      if (!s) continue;
      const box = e.borderBoxSize && e.borderBoxSize[0];
      const W = box ? box.inlineSize : e.target.offsetWidth;
      s.W = W;
      s.canvas.style.visibility = W > 0 ? '' : 'hidden';
      if (!(W > 0)) { moving.delete(s); continue; }
      if (s.id === null && !s.releasing && !moving.has(s)) rest(s);
      else draw(s);
    }
  });

  /* ---- hold and drag, for every slider, including ones made later ------------------------------------------------ */
  const stateOf = (e) => {
    const i = e.target instanceof Element ? e.target.closest('input.range') : null;
    return i ? states.get(i) : null;
  };
  // where the pointer puts the middle of the thumb along the bar (0 to 1): the same rule the native slider follows. A panel that
  // is scaled while it opens is allowed for (the on-screen width against the layout width).
  function contFrom(s, clientX) {
    const r = s.input.getBoundingClientRect();
    const k = s.input.offsetWidth ? r.width / s.input.offsetWidth : 1;
    const span = r.width - TW * k;
    return span > 0 ? clamp((clientX - s.grab - r.left - (TW * k) / 2) / span, 0, 1) : 0;
  }

  let holder = null; // the slider the pointer holds (one at a time)
  function move(e) {
    const s = holder;
    if (!s || s.id !== e.pointerId) return;
    s.value.target = contFrom(s, e.clientX); // the thumb follows the pointer, not the step the value has snapped to
    wake(s);
  }
  function release(e) {
    const s = holder;
    if (!s || s.id !== e.pointerId) return;
    holder = null;
    s.id = null;
    window.removeEventListener('pointermove', move, true);
    window.removeEventListener('pointerup', release, true);
    window.removeEventListener('pointercancel', release, true);
    s.value.target = fracOf(s.input); // it settles into the step the value snapped to
    s.sig = sigOf(s.input);
    letGo(s);
  }

  doc.addEventListener('pointerdown', (e) => {
    const s = stateOf(e);
    if (!s || e.button > 0 || s.input.disabled || !(s.W > 0)) return;
    if (holder) release({ pointerId: holder.id });
    clearTimeout(s.peek);
    // Like the native slider: picked up on the thumb, it keeps the distance between the pointer and the thumb's middle; a press on
    // the bar puts the middle of the thumb under the pointer.
    const r = s.input.getBoundingClientRect();
    const k = s.input.offsetWidth ? r.width / s.input.offsetWidth : 1;
    const mid = r.left + (TW * k) / 2 + (r.width - TW * k) * clamp(s.value.x, 0, 1);
    const onThumb = Math.abs(e.clientX - mid) <= (TW * k) / 2 && Math.abs(e.clientY - (r.top + r.height / 2)) <= (TH * k) / 2 + 1;
    s.grab = onThumb ? e.clientX - mid : 0;
    s.id = e.pointerId;
    holder = s;
    s.value.target = contFrom(s, e.clientX);
    hold(s);
    wake(s);
    window.addEventListener('pointermove', move, true);
    window.addEventListener('pointerup', release, true);
    window.addEventListener('pointercancel', release, true);
  }, true);

  // a key press: the thumb swells for a moment, so the change is seen
  doc.addEventListener('input', (e) => {
    const s = stateOf(e);
    if (!s || s.id !== null) return;
    follow(s);
    hold(s);
    wake(s);
    clearTimeout(s.peek);
    s.peek = setTimeout(() => letGo(s), PEEK_MS);
  }, true);

  const focusRing = (e) => {
    const s = stateOf(e);
    if (!s) return;
    s.focus = e.type === 'focus' && s.input.matches(':focus-visible');
    if (e.type === 'blur' && s.id === null && !s.releasing && s.press.x > 0) { clearTimeout(s.peek); letGo(s); }
    if (!moving.has(s)) draw(s);
  };
  doc.addEventListener('focus', focusRing, true);
  doc.addEventListener('blur', focusRing, true);

  /* ---- keeping up with the page --------------------------------------------------------------------------------- */
  const each = (root, fn) => {
    if (isRange(root)) fn(root);
    if (root.querySelectorAll) root.querySelectorAll('input.range').forEach(fn);
  };
  const redrawAll = () => { for (const s of all) { if (s.input.isConnected) draw(s); else all.delete(s); } };

  new MutationObserver((records) => {
    for (const r of records) {
      r.addedNodes.forEach((n) => { if (n.nodeType === 1) each(n, attach); });
      r.removedNodes.forEach((n) => {
        if (n.nodeType !== 1) return;
        each(n, (input) => {
          if (input.isConnected) return; // moved, not removed
          const s = states.get(input);
          if (!s) return;
          clearTimeout(s.peek);
          moving.delete(s);
          all.delete(s);
          s.canvas.remove();
          ro.unobserve(input);
          states.delete(input);
          input.classList.remove('lg-range');
        });
      });
    }
  }).observe(doc.documentElement, { subtree: true, childList: true });

  // theme, accent, text direction: the colours are read again
  new MutationObserver(redrawAll).observe(doc.documentElement, { attributes: true, attributeFilter: ['data-theme', 'class', 'style', 'dir'] });

  window.addEventListener('resize', redrawAll); // also covers a move to a screen with another pixel ratio
  glc.addEventListener('webglcontextlost', (e) => e.preventDefault());
  glc.addEventListener('webglcontextrestored', () => { if (setup()) redrawAll(); });

  each(doc, attach);
})();
