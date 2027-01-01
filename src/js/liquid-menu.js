'use strict';
// Drop-down motion for every menu: a drop leaves the button, swells and settles over it, and the content comes into
// focus. Modelled on a screen recording of an iOS menu, on continuous springs so nothing jerks. Closing plays it backwards.
(() => {
  const END = 0.6; // seconds to open
  const BACK = 0.45; // closing starts here (the rest is only settling) and runs 1.2 times as fast
  const pops = ['selPop', 'supPop'].map((id) => document.getElementById(id)).filter(Boolean);
  if (!pops.length || !window.requestAnimationFrame) return;
  window.AulaLiquidMenu = true; // the older menu animations stand down
  const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');
  const still = () => (reduced && reduced.matches) || document.documentElement.classList.contains('lite');
  const clamp = (v) => Math.max(0, Math.min(1, v));
  const live = new Map(); // menu -> { button, end }
  // A damped spring from 0 to 1: w is how quick it is, z how little it bounces.
  function spring(t, w, z) {
    if (t <= 0) return 0;
    const d = w * Math.sqrt(1 - z * z);
    return 1 - Math.exp(-z * w * t) * (Math.cos(d * t) + ((z * w) / d) * Math.sin(d * t));
  }
  const ease = (from, to, t) => {
    const x = clamp((t - from) / (to - from));
    return x * x * (3 - 2 * x);
  };

  // The neck the drop hangs by, the same shape as in the Rust app (liquid_neck in main.rs).
  const BREAK = 0.68; // where it parts into two tips
  const TIP = 2;
  // A rounded rect as a clockwise path, seen from the origin o.
  function pill(m, o) {
    const r = Math.max(0, Math.min(m.r, m.w / 2, m.h / 2));
    const x = m.x - o.x;
    const y = m.y - o.y;
    const to = (px, py) => `A${r} ${r} 0 0 1 ${px} ${py}`;
    return `M${x + r} ${y}H${x + m.w - r}${to(x + m.w, y + r)}V${y + m.h - r}${to(x + m.w - r, y + m.h)}H${x + r}${to(x, y + m.h - r)}V${y + r}${to(x + r, y)}Z`;
  }
  // The y of a rounded rect's top or bottom edge at x, and how steeply the edge runs there.
  function edgeAt(m, x, top) {
    const r = Math.max(0.001, Math.min(m.r, m.w / 2, m.h / 2));
    let past = x < m.x + r ? x - (m.x + r) : x > m.x + m.w - r ? x - (m.x + m.w - r) : 0;
    past = Math.max(-0.9 * r, Math.min(0.9 * r, past));
    const rise = Math.sqrt(r * r - past * past);
    return top ? [m.y + r - rise, past / rise] : [m.y + m.h - r + rise, -past / rise];
  }
  // One half of the neck: each side leaves the rounded mass along its edge and curves in to the tip.
  // Wound clockwise like pill(), so that all the pieces add up to one shape.
  function neckHalf(m, top, at, base, tip, waist, o) {
    const toward = top ? -1 : 1;
    const pt = (x, y) => `${x - o.x} ${y - o.y}`;
    const side = (sign) => {
      const x = Math.max(m.x + 1, Math.min(m.x + m.w - 1, at + sign * base));
      const [edge, slope] = edgeAt(m, x, top);
      const y = edge - toward; // starts a point inside the mass, so no seam shows
      const ex = tip[0] + sign * waist;
      const turn = Math.max(Math.min(y, tip[1]), Math.min(Math.max(y, tip[1]), y + slope * (ex - x)));
      return { from: pt(x, y), turn: pt(ex, turn), end: pt(ex, tip[1]) };
    };
    const a = side(top ? -1 : 1);
    const b = side(top ? 1 : -1);
    return `M${a.from}Q${a.turn} ${a.end}L${b.end}Q${b.turn} ${b.from}Z`;
  }
  // Liquid between what is left of the button (blob) and the drop (body): it thins, parts and draws back.
  function neckPath(blob, body, size, up, n, o) {
    const from = up ? blob.y : blob.y + blob.h;
    const to = up ? body.y + body.h : body.y;
    if ((to - from) * (up ? -1 : 1) <= 0) return ''; // the drop has not left the button yet
    const x = blob.x + blob.w / 2;
    const inset = Math.min(body.r * 0.6, body.w / 2);
    const under = Math.max(body.x + inset, Math.min(body.x + body.w - inset, x));
    const mid = [(x + under) / 2, (from + to) / 2];
    const a = size * 0.6;
    const b = size * 0.85;
    if (n < BREAK) {
      const waist = Math.max(TIP, a * 0.62 * (1 - ease(0.42, BREAK, n)));
      return neckHalf(blob, up, x, a, mid, waist, o) + neckHalf(body, !up, under, b, mid, waist, o);
    }
    const gone = (n - BREAK) / (1 - BREAK);
    const keep = 1 - gone;
    const end = TIP * keep;
    const tipA = [x + (mid[0] - x) * keep, from + (mid[1] - from) * keep];
    const tipB = [under + (mid[0] - under) * keep, to + (mid[1] - to) * keep];
    const disc = ([cx, cy]) => pill({ x: cx - end, y: cy - end, w: end * 2, h: end * 2, r: end }, o);
    return neckHalf(blob, up, x, a * (1 - 0.5 * gone), tipA, end, o)
      + neckHalf(body, !up, under, b * (1 - 0.5 * gone), tipB, end, o) + disc(tipA) + disc(tipB);
  }

  function play(pop, button, back, done) {
    const style = getComputedStyle(pop);
    const radius = parseFloat(style.borderTopLeftRadius) || 14;
    // skin: the one frosted piece (drop, neck and button remnant). shade: the drop's shadow and outline.
    const parts = ['lq-drop', 'lq-shade'].map((name) => {
      const el = document.createElement('div');
      el.className = name;
      el.setAttribute('aria-hidden', 'true');
      Object.assign(el.style, { position: style.position, zIndex: style.zIndex });
      pop.before(el);
      return el;
    });
    const [skin, shade] = parts;
    skin.style.background = style.backgroundColor;
    shade.style.boxShadow = style.boxShadow;
    const full = style.backdropFilter || 'none';
    // Liquid glass bends with a filter made for the menu's own size, so the split shape uses a plain blur.
    const bare = full.replace(/url\([^)]*\)/g, '');
    const plain = !/url\(/.test(full) || /blur\(/.test(bare) ? bare : `blur(10px) ${bare}`;
    pop.classList.add('lq-run');

    const box = pop.getBoundingClientRect();
    const scale = box.width / pop.offsetWidth || 1;
    const W = pop.offsetWidth;
    const H = pop.offsetHeight;
    const from = button.getBoundingClientRect();
    const b = { x: (from.left - box.left) / scale, y: (from.top - box.top) / scale, w: from.width / scale, h: from.height / scale };
    const up = b.y > H / 2;
    const place = (el, x, y, w, h) => Object.assign(el.style, {
      left: `${pop.offsetLeft + x}px`, top: `${pop.offsetTop + y}px`, width: `${w}px`, height: `${h}px`,
    });

    function draw(t) {
      const travel = spring(t, 16, 0.65); // leaves first, dips a little past, settles
      const kw = spring(t - 0.03, 14, 0.82); // then swells
      const kh = spring(t - 0.05, 13, 0.82);
      const round = 1 - ease(0.2, 0.46, t);
      const w = b.w + (W - b.w) * kw;
      const h = b.h + (H - b.h) * kh;
      const x = b.x * (1 - kw);
      const y = up ? H + (b.y + b.h - H) * (1 - travel) - h : b.y * (1 - travel);
      const r = radius + (Math.min(w, h) / 2 - radius) * round;
      pop.style.clipPath = `inset(${y}px ${W - x - w}px ${H - y - h}px ${x}px round ${r}px)`;
      pop.style.opacity = String(ease(0.1, 0.3, t));
      pop.style.filter = `blur(${7 * (1 - ease(0.14, 0.44, t))}px)`;
      // the content is squeezed into the drop and spreads out with it
      for (const c of pop.children) {
        c.style.transformOrigin = `${-c.offsetLeft}px ${-c.offsetTop}px`;
        c.style.transform = `translate(${x}px, ${y}px) scale(${w / W}, ${h / H})`;
      }
      // the drop hangs from the button by a liquid neck that thins, breaks and draws back
      const body = { x, y, w, h, r };
      const n = t > 0.04 && t < 0.3 ? (t - 0.04) / 0.26 : -1;
      skin.style.opacity = shade.style.opacity = String(Math.min(1, t / 0.03));
      place(shade, x, y, w, h);
      shade.style.borderRadius = `${r}px`;
      if (n < 0) {
        place(skin, x, y, w, h);
        skin.style.borderRadius = `${r}px`;
        skin.style.backdropFilter = full;
        skin.style.clipPath = shade.style.clipPath = '';
        return;
      }
      const k = 1 - 0.6 * n;
      const blob = { x: b.x + (b.w * (1 - k)) / 2, y: b.y + (b.h * (1 - k)) / 2, w: b.w * k, h: b.h * k, r: (b.h * k) / 2 };
      const o = { x: Math.min(x, b.x), y: Math.min(y, b.y) };
      place(skin, o.x, o.y, Math.max(x + w, b.x + b.w) - o.x, Math.max(y + h, b.y + b.h) - o.y);
      skin.style.borderRadius = '0';
      skin.style.backdropFilter = plain;
      skin.style.clipPath = `path('${pill(body, o)}${pill(blob, o)}${neckPath(blob, body, b.h, up, n, o)}')`;
      // no outline where the neck joins the drop
      const cut = neckPath(blob, body, b.h, up, n, body);
      shade.style.clipPath = cut ? `path(evenodd, 'M-99 -99H${w + 99}V${h + 99}H-99Z${cut}')` : '';
    }

    let frame = 0;
    let start = null;
    function end() {
      cancelAnimationFrame(frame);
      for (const el of parts) el.remove();
      pop.classList.remove('lq-run');
      pop.style.clipPath = pop.style.filter = pop.style.opacity = '';
      for (const c of pop.children) c.style.transform = c.style.transformOrigin = '';
      if (done) done();
    }
    function tick(now) {
      if (start === null) start = now;
      const passed = (now - start) / 1000;
      const t = back ? BACK - passed * 1.2 : passed;
      if (back ? t <= 0 : t >= END) return end();
      draw(t);
      frame = requestAnimationFrame(tick);
    }
    draw(back ? BACK : 0);
    frame = requestAnimationFrame(tick);
    return end;
  }

  function open(pop) {
    const old = live.get(pop);
    if (old) old.end();
    live.delete(pop);
    const button = document.querySelector(pop.id === 'selPop'
      ? '[aria-controls="selPop"][aria-expanded="true"]' : '[data-support][aria-expanded="true"]');
    if (!button || !pop.offsetWidth || still()) return;
    live.set(pop, { button, end: play(pop, button, false) });
  }

  function close(pop) {
    const state = live.get(pop);
    if (!state) return;
    state.end();
    live.delete(pop);
    if (!state.button.getBoundingClientRect().width || still()) return;
    const ghost = pop.cloneNode(true);
    ghost.hidden = false;
    ghost.removeAttribute('id');
    for (const el of ghost.querySelectorAll('[id]')) el.removeAttribute('id');
    ghost.classList.add('lq-ghost');
    ghost.setAttribute('aria-hidden', 'true');
    ghost.inert = true;
    pop.after(ghost);
    play(ghost, state.button, true, () => ghost.remove());
  }

  const watch = new MutationObserver((list) => {
    for (const pop of new Set(list.map((r) => r.target))) (pop.hidden ? close : open)(pop);
  });
  for (const pop of pops) watch.observe(pop, { attributes: true, attributeFilter: ['hidden'] });
})();
