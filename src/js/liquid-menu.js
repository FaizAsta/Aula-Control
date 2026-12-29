'use strict';
// Drop-down motion for every menu: a drop leaves the button, swells and settles over it, and the content comes into
// focus. Timed frame by frame from a screen recording of an iOS menu. Closing plays it backwards.
(() => {
  // seconds, width, height, fall, sideways, roundness (fall and sideways are in button heights)
  const DROP = [[0, 0, 0, 0, 0, 1], [0.07, 0, 0, 0, 0, 1], [0.09, 0.07, 0.06, 1, -0.33, 1], [0.125, 0.23, 0.17, 1.2, -0.25, 1],
    [0.135, 0.53, 0.38, 1.45, -0.12, 1], [0.17, 0.75, 0.62, 1.25, -0.05, 1], [0.2, 0.81, 0.75, 1, -0.03, 0.8],
    [0.25, 0.87, 0.88, 0.75, -0.02, 0.5], [0.27, 0.95, 0.95, 0.37, 0, 0.3], [0.32, 1, 1, 0.08, 0, 0.1], [0.36, 1, 1, 0, 0, 0]];
  const END = 0.36;
  const pops = ['selPop', 'supPop'].map((id) => document.getElementById(id)).filter(Boolean);
  if (!pops.length || !window.requestAnimationFrame) return;
  window.AulaLiquidMenu = true; // the older menu animations stand down
  const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');
  const still = () => (reduced && reduced.matches) || document.documentElement.classList.contains('lite');
  const clamp = (v) => Math.max(0, Math.min(1, v));
  const live = new Map(); // menu -> { button, end }

  function play(pop, button, back, done) {
    const style = getComputedStyle(pop);
    const radius = parseFloat(style.borderTopLeftRadius) || 14;
    const parts = ['lq-btn', 'lq-drop', 'lq-neck'].map((name) => {
      const el = document.createElement('div');
      el.className = name;
      el.setAttribute('aria-hidden', 'true');
      Object.assign(el.style, { position: style.position, zIndex: style.zIndex, background: style.backgroundColor });
      pop.before(el);
      return el;
    });
    const [remnant, drop, neck] = parts;
    drop.style.boxShadow = style.boxShadow;
    drop.style.backdropFilter = style.backdropFilter;
    pop.classList.add('lq-run');
    button.style.opacity = '0'; // the drop is the button now

    const [tx, ty = 0] = (pop.style.translate || '0px 0px').split(' ').map((v) => parseFloat(v) || 0);
    const box = pop.getBoundingClientRect();
    const scale = box.width / pop.offsetWidth || 1;
    const W = pop.offsetWidth;
    const H = pop.offsetHeight;
    const from = button.getBoundingClientRect();
    const b = { x: (from.left - box.left) / scale, y: (from.top - box.top) / scale, w: from.width / scale, h: from.height / scale };
    const leftwards = Math.abs(b.x) < Math.abs(W - b.x - b.w); // the menu shares the button's left edge
    const up = b.y > H / 2;
    const place = (el, x, y, w, h) => Object.assign(el.style, {
      left: `${pop.offsetLeft + tx + x}px`, top: `${pop.offsetTop + ty + y}px`, width: `${w}px`, height: `${h}px`,
    });

    function draw(t) {
      let i = DROP.findIndex((f) => f[0] >= t);
      i = Math.max(1, i < 0 ? DROP.length - 1 : i);
      const m = clamp((t - DROP[i - 1][0]) / (DROP[i][0] - DROP[i - 1][0]));
      const [, kw, kh, fall, side, round] = DROP[i].map((v, k) => DROP[i - 1][k] + (v - DROP[i - 1][k]) * m);
      const w = b.w + (W - b.w) * kw;
      const h = b.h + (H - b.h) * kh;
      const x = leftwards ? b.x - side * b.h : b.x + b.w + side * b.h - w;
      const y = up ? b.y + b.h - fall * b.h - h : b.y + fall * b.h;
      const r = radius + (Math.min(w, h) / 2 - radius) * round;
      place(drop, x, y, w, h);
      drop.style.borderRadius = `${r}px`;
      pop.style.clipPath = `inset(${y}px ${W - x - w}px ${H - y - h}px ${x}px round ${r}px)`;
      pop.style.opacity = String(clamp((t - 0.12) / 0.08));
      pop.style.filter = `blur(${7 * clamp((0.32 - t) / 0.15)}px)`;
      // the content is squeezed into the drop and spreads out with it
      for (const c of pop.children) {
        c.style.transformOrigin = `${-c.offsetLeft}px ${-c.offsetTop}px`;
        c.style.transform = `translate(${x}px, ${y}px) scale(${w / W}, ${h / H})`;
      }
      // the drop hangs from the button by a neck that thins and lets go
      const n = t > 0.07 && t < 0.17 ? (t - 0.07) / 0.1 : -1;
      remnant.hidden = neck.hidden = n < 0;
      if (n < 0) return;
      const k = 1 - 0.6 * n;
      place(remnant, b.x + (b.w * (1 - k)) / 2, b.y + (b.h * (1 - k)) / 2, b.w * k, b.h * k);
      remnant.style.borderRadius = '999px';
      const cx = b.x + b.w / 2;
      const cy = b.y + b.h / 2;
      const dx = Math.max(x + w * 0.3, Math.min(x + w * 0.7, cx)); // as near straight down as the drop allows
      const dy = up ? y + h * 0.86 : y + h * 0.14; // just inside the drop's edge
      const wa = b.h * 0.6 * (1 - n / 2);
      const wb = Math.min(w * 0.28, wa * 1.5);
      const left = Math.min(cx - wa, dx - wb);
      const top = Math.min(cy, dy);
      place(neck, left, top, Math.max(cx + wa, dx + wb) - left, Math.abs(dy - cy));
      const xy = (px, py) => `${px - left} ${py - top}`;
      const mx = (cx + dx) / 2;
      const my = (cy + dy) / 2;
      const waist = wa * (1 - 0.6 * n); // pinched in the middle, like a drop letting go
      neck.style.clipPath = `path('M${xy(cx - wa, cy)} L${xy(cx + wa, cy)} Q${xy(mx + waist, my)} ${xy(dx + wb, dy)} L${xy(dx - wb, dy)} Q${xy(mx - waist, my)} ${xy(cx - wa, cy)}Z')`;
    }

    let frame = 0;
    let start = null;
    function end() {
      cancelAnimationFrame(frame);
      for (const el of parts) el.remove();
      pop.classList.remove('lq-run');
      button.style.opacity = '';
      pop.style.clipPath = pop.style.filter = pop.style.opacity = '';
      for (const c of pop.children) c.style.transform = c.style.transformOrigin = '';
      if (done) done();
    }
    function tick(now) {
      if (start === null) start = now;
      const passed = (now - start) / 1000;
      const t = back ? END - passed * 1.5 : passed;
      if (back ? t <= 0 : t >= END) return end();
      draw(t);
      frame = requestAnimationFrame(tick);
    }
    draw(back ? END : 0);
    frame = requestAnimationFrame(tick);
    return end;
  }

  function open(pop) {
    const old = live.get(pop);
    if (old) old.end();
    live.delete(pop);
    pop.style.translate = '';
    const button = document.querySelector(pop.id === 'selPop'
      ? '[aria-controls="selPop"][aria-expanded="true"]' : '[data-support][aria-expanded="true"]');
    if (!button || !pop.offsetWidth || still()) return;
    // end up over the button, as the recording does, not beside it
    const box = pop.getBoundingClientRect();
    const b = button.getBoundingClientRect();
    const scale = box.width / pop.offsetWidth || 1;
    const dx = Math.abs(b.left - box.left) < Math.abs(b.right - box.right) ? b.left - box.left : b.right - box.right;
    const dy = box.top >= b.top ? b.top - box.top : b.bottom - box.bottom;
    pop.style.translate = `${dx / scale}px ${dy / scale}px`;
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
