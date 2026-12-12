/*
 * The on/off switch (every button.switch): a liquid glass knob that can be tapped, held and dragged.
 *
 * Ported to the web from LiquidToggle in Kyant0/AndroidLiquidGlass (Copyright 2025 Kyant, Apache License 2.0, see
 * lg-switch-LICENSE.txt). Changes from the original: Kotlin/AGSL rewritten as JavaScript/GLSL, round ends, and the
 * whole switch (not only the knob) takes the press.
 *
 * aria-checked stays the only truth. A tap or the keyboard goes to the button's own click handler as before, a drag calls
 * click() when it ends on the other side, and the knob follows whatever aria-checked then says. So no other file has to
 * know about this one.
 *
 * Each switch has a small 2D canvas of its own; one hidden WebGL canvas draws them all (a browser allows only a few WebGL
 * contexts). Nothing runs while the switches are at rest. Without WebGL the plain switch in css/lg-switch.css stays.
 */
(() => {
  'use strict';
  const doc = document;
  const W = 64, H = 28;            // the track, CSS px (also in css/lg-switch.css)
  const CW = 104, CH = 52;         // the canvas: room for the swollen knob and its shadow
  const TRAVEL = 20;               // how far the knob moves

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
uniform float u_dpr, u_knob, u_p;
uniform vec2 u_scale;
uniform vec4 u_track;
varying vec2 v;                                   // device px from the middle of the switch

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
vec4 paint(float a) { return vec4(u_track.rgb * u_track.a, u_track.a) * a; }

// What the knob looks through: the track, drawn smaller around the knob's middle. The panel behind shows through the rest.
vec4 content(vec2 local) {
  vec2 ts = vec2(mix(2.0 / 3.0, 0.75, u_p), mix(0.0, 0.75, u_p));
  if (ts.y < 0.001) return vec4(0.0);
  vec2 centre = vec2(u_knob, 0.0);
  vec2 s = centre + local * u_scale;
  vec2 t = centre + (s - centre) / ts;
  float sd = sdBox(t, vec2(32.0, 14.0) * u_dpr, 14.0 * u_dpr) * ts.y;
  float soft = max(0.7 * u_dpr, 5.0 * u_dpr * (1.0 - u_p));
  return paint(1.0 - smoothstep(-soft, soft, sd));
}

void main() {
  vec2 half_ = vec2(20.0, 12.0) * u_dpr;
  float r = 12.0 * u_dpr;
  vec2 local = (v - vec2(u_knob, 0.0)) / u_scale;
  float sd = sdBox(local, half_, r);
  float px = sd * min(u_scale.x, u_scale.y);
  float cover = clamp(0.5 - px, 0.0, 1.0);

  // outside the knob: the full track, with the knob's soft drop shadow over it
  vec4 outside = paint(clamp(0.5 - sdBox(v, vec2(32.0, 14.0) * u_dpr, 14.0 * u_dpr), 0.0, 1.0));
  float sigma = 4.0 * u_dpr * 0.57735 + 0.5;
  float so = sdBox(local - vec2(0.0, 4.0 * u_dpr / 6.0), half_, r) * u_scale.y;
  float shadow = 0.05 * (1.0 - smoothstep(-1.6 * sigma, 1.6 * sigma, so));
  outside = vec4(0.0, 0.0, 0.0, shadow) + outside * (1.0 - shadow);
  if (cover <= 0.0) { gl_FragColor = outside; return; }

  // inside: the lens bends what is behind it near the rim, with a little colour split
  vec4 k;
  float refH = 5.0 * u_dpr * u_p, inside = max(-sd, 0.0);
  if (refH > 0.01 && inside < refH) {
    float x = 1.0 - inside / refH;
    float d = (1.0 - sqrt(max(0.0, 1.0 - x * x))) * -10.0 * u_dpr * u_p;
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

  gl_FragColor = mix(outside, k, cover);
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
    for (const n of ['res', 'dpr', 'knob', 'p', 'scale', 'track']) U[n] = gl.getUniformLocation(program, 'u_' + n);
    return true;
  }
  if (!setup()) return;

  /* ---- springs, with the damping ratio and stiffness of the original ------------------------------------------ */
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
  const moving = new Set();
  const isOn = (b) => b.getAttribute('aria-checked') === 'true';
  const shown = (b) => b.isConnected && b.getClientRects().length > 0;

  function colour(style, name) {
    const [r, g, b, a] = style.getPropertyValue(name).trim().split(/\s+/).map(Number);
    return [r / 255, g / 255, b / 255, a];
  }

  function draw(s) {
    const dpr = Math.min(window.devicePixelRatio || 1, 3);
    const w = Math.round(CW * dpr), h = Math.round(CH * dpr);
    if (s.canvas.width !== w || s.canvas.height !== h) { s.canvas.width = w; s.canvas.height = h; }
    if (glc.width !== w || glc.height !== h) { glc.width = w; glc.height = h; }
    const style = getComputedStyle(s.button);
    const off = colour(style, '--lg-sw-off'), on = colour(style, '--lg-sw-on');
    const f = clamp(s.value.x, 0, 1);
    const rtl = doc.documentElement.dir === 'rtl';
    const v = s.velocity.x / 50;
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(U.res, w, h);
    gl.uniform1f(U.dpr, dpr);
    gl.uniform1f(U.knob, (TRAVEL * s.value.x - TRAVEL / 2) * (rtl ? -1 : 1) * dpr);
    gl.uniform1f(U.p, clamp(s.press.x, 0, 1));
    gl.uniform2f(U.scale, s.sx.x / (1 - clamp(v * 0.75, -0.2, 0.2)), s.sy.x * (1 - clamp(v * 0.25, -0.2, 0.2)));
    gl.uniform4f(U.track, ...off.map((c, i) => c + (on[i] - c) * f));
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
    for (const s of moving) {
      let busy = s.value.step(dt);
      s.velocity.target = s.value.v;
      if (s.releasing && Math.abs(s.value.x - s.value.target) < 0.025) {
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

  function rest(s, on) {
    s.value.snap(on ? 1 : 0);
    s.press.snap(0);
    s.velocity.snap(0);
    s.sx.snap(1);
    s.sy.snap(1);
    s.releasing = false;
    moving.delete(s);
    draw(s);
  }

  // aria-checked changed (or may have): bring the knob into step
  function follow(s) {
    const on = isOn(s.button);
    if (s.id !== null) return; // it is under a finger; the release sorts it out
    if (s.wanted !== null) {
      if (on !== s.wanted) return; // a dragged switch whose handler has not answered yet
      clearTimeout(s.timer);
      s.wanted = null;
    }
    const target = on ? 1 : 0;
    if (s.value.target === target) { if (!moving.has(s)) draw(s); return; }
    if (!shown(s.button) || performance.now() - s.born < 500 || (still && still.matches)) return rest(s, on);
    hold(s);
    s.value.target = target;
    letGo(s);
  }

  function attach(button) {
    if (states.has(button)) return;
    for (const old of button.querySelectorAll('.lg-sw-canvas')) old.remove(); // a cloned page brings an empty one along
    const canvas = doc.createElement('canvas');
    canvas.className = 'lg-sw-canvas';
    canvas.setAttribute('aria-hidden', 'true');
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    button.append(canvas);
    button.classList.add('lg');
    const v = isOn(button) ? 1 : 0;
    const s = {
      button, canvas, ctx,
      value: spring(v, 1, 1000, 0.001),
      press: spring(0, 1, 1000, 0.001),
      sx: spring(1, 0.6, 250, 0.001),
      sy: spring(1, 0.7, 250, 0.001),
      velocity: spring(0, 0.5, 300, 0.01),
      id: null, x: 0, scale: 1, travelled: 0, dragged: false, wanted: null, timer: 0, releasing: false,
      born: performance.now(),
    };
    states.set(button, s);
    draw(s);
  }

  const each = (root, fn) => {
    if (root.matches && root.matches('button.switch')) fn(root);
    if (root.querySelectorAll) root.querySelectorAll('button.switch').forEach(fn);
  };
  const redrawAll = () => each(doc, (b) => { const s = states.get(b); if (s) draw(s); });

  /* ---- tap, hold and drag, for every switch, including ones made later ---------------------------------------- */
  const stateOf = (e) => {
    const b = e.target instanceof Element ? e.target.closest('button.switch') : null;
    return b ? states.get(b) : null;
  };

  doc.addEventListener('pointerdown', (e) => {
    const s = stateOf(e);
    if (!s || e.button > 0 || s.button.disabled) return;
    clearTimeout(s.timer);
    s.wanted = null;
    s.dragged = false;
    s.id = e.pointerId;
    s.x = e.clientX;
    s.travelled = 0;
    s.scale = s.button.getBoundingClientRect().width / W || 1;
    try { s.button.setPointerCapture(e.pointerId); } catch (_) { /* a synthetic pointer */ }
    hold(s);
    wake(s);
  }, true);

  doc.addEventListener('pointermove', (e) => {
    const s = stateOf(e);
    if (!s || s.id !== e.pointerId) return;
    const d = (e.clientX - s.x) / s.scale;
    s.x = e.clientX;
    s.travelled += Math.abs(d);
    s.value.target = clamp(s.value.target + (doc.documentElement.dir === 'rtl' ? -d : d) / TRAVEL, 0, 1);
    wake(s);
  }, true);

  function release(e) {
    const s = stateOf(e);
    if (!s || s.id !== e.pointerId) return;
    s.id = null;
    if (e.type === 'pointerup' && s.travelled > 3) {
      const want = s.value.target >= 0.5;
      s.dragged = true; // swallow the click the browser sends after this
      if (want !== isOn(s.button)) {
        s.button.click();
        if (want !== isOn(s.button)) {
          // the handler answers later: wait for it, and go back if it never does
          s.wanted = want;
          s.timer = setTimeout(() => { s.wanted = null; follow(s); }, 700);
        }
      }
      s.value.target = want ? 1 : 0;
    } else {
      s.value.target = isOn(s.button) ? 1 : 0; // a tap: the click that follows flips it
    }
    letGo(s);
  }
  doc.addEventListener('pointerup', release, true);
  doc.addEventListener('pointercancel', release, true);
  doc.addEventListener('lostpointercapture', release, true);

  doc.addEventListener('click', (e) => {
    const s = stateOf(e);
    if (!s || !s.dragged || e.detail === 0) return;
    s.dragged = false;
    e.preventDefault();
    e.stopImmediatePropagation();
  }, true);

  /* ---- keeping up with the page --------------------------------------------------------------------------------- */
  new MutationObserver((records) => {
    let all = false;
    for (const r of records) {
      if (r.type === 'childList') {
        r.addedNodes.forEach((n) => { if (n.nodeType === 1) each(n, attach); });
      } else if (r.attributeName === 'aria-checked') {
        const s = states.get(r.target);
        if (s) follow(s);
      } else if (r.target === doc.documentElement) all = true; // theme or text direction
    }
    if (all) redrawAll();
  }).observe(doc.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['aria-checked', 'data-theme', 'dir'] });

  window.addEventListener('resize', redrawAll); // also covers a move to a screen with another pixel ratio
  glc.addEventListener('webglcontextlost', (e) => e.preventDefault());
  glc.addEventListener('webglcontextrestored', () => { if (setup()) redrawAll(); });

  each(doc, attach);
})();
