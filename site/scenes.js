// Everything that is drawn while you look: the doodle on the first screen, the chase, the cat on the grass and the cat in its box.
// None of it is a film. The strokes are those of the drawing in Paint (doodle-data.js, doodle.js), and the runs are the ones
// with which the game's own robot player won, played again by the game's own rules (game-rules.js).
/* global Doodle, L, PLANS, platX, fresh, step, CS */
window.Scenes = (() => {
  'use strict';
  const G = Doodle.GROUND;
  const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v)), mix = (a, b, t) => a + (b - a) * t;
  const ease = (t, a, b) => { const u = clamp((t - a) / (b - a)); return u * u * (3 - 2 * u); };
  const narrow = () => innerWidth <= 900;

  // ---------- the robot player's runs ----------
  const KEYS = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 0, 1], [0, 1, 1], [0, 0, 1]], runs = [];
  function run(i) {
    if (runs[i]) return runs[i];
    const S = fresh(i), rows = [], eeks = [];
    let n = 0;
    const keep = () => rows.push({
      x: S.cat.x, y: S.cat.y, on: S.cat.on, f: S.cat.face, fear: S.cat.fear, fl: S.cat.fl || 0, vx: S.cat.vx, big: S.big ? S.big.x : 0,
      fish: S.fish.slice(), cukes: S.cukes.map(c => [c.x, c.y - c.h]),
    });
    keep();
    for (const a of PLANS[i]) {
      const k = KEYS[a], I = { l: k[0], r: k[1], j: k[2], d: 0 };
      if (I.j && S.cat.on) S.cat.held = 0;
      for (let q = 0; q < 22 && S.mode !== 'win'; q++) {
        const ev = []; step(S, I, 1 / 120, ev);
        if (ev.includes('eek')) eeks.push({ t: S.t, x: S.cat.x, y: S.cat.y });
        if (++n % 4 === 0) keep();
      }
      if (S.mode === 'win') break;
    }
    keep();
    return (runs[i] = { rows, eeks, end: S.t, wx: S.cat.x, wy: S.cat.y });
  }
  function at(i, t) {
    const r = run(i), u = clamp(t, 0, r.end) * 30, k = Math.min(r.rows.length - 1, Math.floor(u)), a = r.rows[k], b = r.rows[Math.min(k + 1, r.rows.length - 1)], w = u - k;
    return { ...a, x: mix(a.x, b.x, w), y: mix(a.y, b.y, w), big: mix(a.big, b.big, w), cukes: a.cukes.map((c, j) => [mix(c[0], b.cukes[j][0], w), mix(c[1], b.cukes[j][1], w)]), t, won: t > r.end ? t - r.end : 0, wx: r.wx, wy: r.wy };
  }

  // One level, drawn as the game draws it
  function level(ctx, i, s, x0, x1, o = {}) {
    const l = L[i], c = Doodle.clock, live = { alive: true };
    if (!l.big) {
      Doodle.piece('rays', 1043, 148, { ...live, r: c * .25 }); Doodle.piece('sun', 1043, 148, live);
      l.clouds.forEach(([x, y], k) => Doodle.piece('cloud', x + Math.sin(c * .35 + k) * 14, y, { ...live, k }));
    }
    const jump = s.won > 0, inBox = s.won > .55 * .62;
    const cat = () => {
      if (!jump) {
        Doodle.cat(s.x, s.y, { s: o.size || CS, f: s.f, fear: Math.max(s.fear, o.scared || 0), look: o.scared > .5 ? -1 : s.fl, run: s.on && Math.abs(s.vx) > 40 && !o.rest ? 1 : 0, air: !s.on, alive: true, blink: c % 3.7 > 3.58 });
        return;
      }
      const e = Math.min(1, s.won / .62), bx = l.box, x = s.wx + (bx - s.wx) * e;
      const y = e < 1 ? s.wy + (560 - s.wy) * e - 600 * e * (1 - e) : 562 - (s.won > .95 ? Math.min(1, (s.won - .95) * 5) * 66 : 0) + Math.sin(c * 5) * 2;
      ctx.save();
      if (inBox) { ctx.beginPath(); ctx.rect(x0 - 50, -900, x1 - x0 + 100, 1446); ctx.clip(); }
      Doodle.cat(x, y, { s: CS, air: e < 1, happy: 1, alive: true }); ctx.restore();
    };
    if (jump && inBox) cat();
    const sq = jump && inBox ? Math.max(0, .75 - s.won) : 0;
    Doodle.piece('box', l.box, G, { ...live, sx: 1 + sq * .25, sy: 1 - sq * .35 });
    l.plats.forEach((p, k) => { const x = platX(p, s.t); if (x > x0 - 130 && x < x1 + 130) Doodle.piece(p[0], x, p[2], { ...live, k }); });
    l.ground.forEach(g => Doodle.ground(i ? Math.max(g[0], x0 - 10) : x0 - 10, i ? Math.min(g[1], x1 + 10) : x1 + 10, true));
    s.cukes.forEach((q, k) => { if (q[0] > x0 - 130 && q[0] < x1 + 130) Doodle.piece(['c0', 'c2', 'c1'][k % 3], q[0], q[1], { ...live, k }); });
    l.fish.forEach((f, k) => { if (!s.fish[k] && f[0] > x0 - 60 && f[0] < x1 + 60) Doodle.piece('f' + [0, 3, 2, 1][k % 4], f[0], f[1] + Math.sin(c * 2.6 + k * 1.7) * 5, { ...live, k, r: Math.sin(c * 2 + k) * .06 }); });
    if (!(jump && inBox)) cat();
    if (l.big) Doodle.giant(Math.max(s.big, s.x - (o.gap || 9999)), o.giant);
    for (const e of run(i).eeks) { const u = (s.t - e.t) / .7; if (u > 0 && u < 1) Doodle.word('eek!', e.x - 84, e.y - 92 - u * 34, 30, { c: '#ed1c24', back: l.bg, r: -.08 }); }
  }

  // A canvas in its own size, sharp on every screen. draw(ctx, W, H) begins with an empty one.
  function sheet(canvas) {
    const ctx = canvas.getContext('2d'); let W = 0, H = 0, D = 1;
    return {
      ctx, get W() { return W; }, get H() { return H; },
      fit() {
        const w = canvas.clientWidth, h = canvas.clientHeight, d = Math.min(2, devicePixelRatio || 1);
        if (w === W && h === H && d === D) return;
        W = w; H = h; D = d; canvas.width = Math.round(W * D); canvas.height = Math.round(H * D);
      },
      clear(t) { Doodle.use(ctx, t); ctx.setTransform(D, 0, 0, D, 0, 0); ctx.clearRect(0, 0, W, H); },
    };
  }

  // ---------- The first screen: the drawing is drawn, the cat hears the word, and runs ----------
  const pieces = [['cloud', 290, 155, .5], ['p0', 351, 425, .3], ['p1', 584, 319, .42], ['p2', 814, 407, .55], ['f0', 340, 367, .4], ['f1', 580, 211, .58], ['f2', 805, 352, .64], ['f3', 610, 446, .54], ['box', 1024, 549, .66], ['c1', 586, 316, .5], ['c0', 418, 549, .28], ['c2', 824, 549, .56]];
  const TIMES = { word: 1.42, calm: 2.2, later: 2.25, run: 3.25 }; // seconds: "cucumbers" is said, the fur lies down, the time passes, the cat runs
  function hero(canvas, place) {
    const s = sheet(canvas), ctx = s.ctx;
    let t = 1e3, seen = true, held = false, last = 0, on = false, drawn = 0, pointer = null, hop = -1, over = false, cat = null;
    const long = () => run(0).end + 1.9, GAP = .5, end = () => TIMES.run + 2 * long() + GAP;
    // Where in the run: null while it is only a drawing
    function running() {
      const u = t - TIMES.run;
      if (u < 0 || u > 2 * long() + GAP) return null;
      if (u < long()) return u;
      return u < long() + GAP ? null : u - long() - GAP;
    }
    function draw(now) {
      s.fit(); if (!s.W) return;
      const { k, left, gy, sky } = place(s.W, s.H), c = now / 1000, x0 = left, x1 = left + s.W / k, r = running();
      s.clear(c); ctx.translate(-left * k, gy - G * k); ctx.scale(k, k);
      cat = null;
      if (r !== null) { level(ctx, 0, at(0, r), x0, x1, { size: mix(1, CS, clamp(r / .3)) }); return; }
      const into = t > TIMES.run ? 99 : t;
      Doodle.ground(x0 - 10, mix(x0 - 10, x1 + 10, ease(into, 0, .6)), false);
      Doodle.drawing('sun', 1043, 148, (into - .4) / .3); Doodle.drawing('rays', 1043, 148, (into - .62) / .3);
      for (const [name, x, y, from] of pieces) Doodle.drawing(name, x, y, (into - from) / .36);
      if (into < .8) { Doodle.drawing('cat', 117, 548, (into - .04) / .5); Doodle.drawing('tail', 117, 548, (into - .34) / .2); Doodle.drawing('legs', 117, 548, (into - .44) / .16); return; }
      // The cat looks at whoever is there, and is scared when it hears the word
      const p = hop >= 0 ? Math.min(1, (c - hop) / .62) : 1, up = p < 1 ? 4 * p * (1 - p) : 0; if (p >= 1) hop = -1;
      const heard = ease(into, TIMES.word, TIMES.word + .07) * (1 - ease(into, TIMES.calm, TIMES.calm + .15)), start = heard ? Math.max(0, Math.sin(clamp((into - TIMES.word) / .42) * Math.PI)) : 0;
      const fear = Math.max(heard, up > 0 ? 1 : 0), eyes = { x: (117 - left) * k, y: gy - 94 * k };
      let gaze = [.62, .3];
      if (pointer) { const dx = pointer[0] - eyes.x, dy = pointer[1] - eyes.y, d = Math.hypot(dx, dy) || 1, m = Math.min(1, d / 60); gaze = [dx / d * m, dy / d * m]; }
      const y = 548 - up * 95 - start * 44;
      Doodle.cat(117, y, { fear, look: 1, air: up > 0 || start > .1, alive: fear > .1, gaze, blink: into > 4 && c % 4.3 > 4.18 });
      if (up > .02 || heard > .3) Doodle.word('eek!', 117 + 104, y - 170, 38, { c: '#ed1c24', back: '#fff', r: .1 });
      const later = ease(into, TIMES.later, TIMES.later + .2) * (1 - ease(into, TIMES.run - .12, TIMES.run));
      if (later > 0 && into < 99) { ctx.save(); ctx.globalAlpha = later; Doodle.word('14 minutes later', sky.x, sky.y, sky.size, { back: '#fff', r: -.02 }); ctx.restore(); }
      cat = { x: eyes.x - 75 * k, y: gy - 185 * k, w: 150 * k, h: 185 * k };
    }
    function tick(now) {
      if (!seen || document.hidden || held) { on = false; return; }
      requestAnimationFrame(tick);
      const dt = Math.min(.05, (now - last) / 1000 || .016); last = now; t += dt;
      const busy = t < end() + .3 || hop >= 0;
      if (busy || now - drawn > 100) { drawn = now; draw(now); }
    }
    function wake() { if (!on && seen && !held && !document.hidden) { on = true; last = performance.now(); requestAnimationFrame(tick); } }
    document.addEventListener('visibilitychange', wake);
    addEventListener('pointermove', e => {
      if (e.pointerType !== 'mouse' || !seen || held) return;
      const b = canvas.getBoundingClientRect(); pointer = [e.clientX - b.left, e.clientY - b.top];
      const is = !!cat && pointer[0] > cat.x && pointer[0] < cat.x + cat.w && pointer[1] > cat.y && pointer[1] < cat.y + cat.h;
      if (is && !over && hop < 0 && t > TIMES.run) hop = performance.now() / 1000;
      over = is; drawn = 0;
    }, { passive: true });
    new ResizeObserver(() => draw(performance.now())).observe(canvas);
    return {
      TIMES,
      play() { t = 0; wake(); draw(performance.now()); },
      rest() { t = 1e3; draw(5000); wake(); },
      hold(is) { held = is; if (!held && t > end()) t = TIMES.run; wake(); },
      see(is) { seen = is; if (is) { draw(performance.now()); wake(); } },
      draw: () => draw(performance.now()),
      at(v) { t = v; held = true; draw(v * 1000); }, // for taking its picture
    };
  }

  // ---------- The last level: it moves only while the page moves ----------
  function chase(section, calm) {
    const canvas = section.querySelector('canvas'), words = section.querySelector('.words'), only = section.querySelector('.only'), s = sheet(canvas), ctx = s.ctx;
    let T = -1, on = false;
    const target = () => { const b = section.getBoundingClientRect(), h = innerHeight, a = h * .7; return clamp((a - b.top) / (b.height + a - h * .35)); };
    function draw(rest) {
      s.fit(); if (!s.W) return;
      const { W, H } = s, phone = narrow(), end = run(5).end, t = mix(3.3, end - 1.7, T), S = at(5, t);
      const k = phone ? W / 600 : H / 790, floor = H - (phone ? 46 : Math.max(34, H * .05)), w = W / k;
      // It comes closer all the way. Its face is in the picture from the beginning.
      const size = phone ? 1.22 : .95, near = mix(phone ? 205 : 560, phone ? 132 : 300, ease(T, .1, .95)), cat = phone ? .83 : .74;
      const x0 = S.x - w * cat;
      s.clear(t); ctx.fillStyle = L[5].bg; ctx.fillRect(0, 0, W, H);
      ctx.translate(-x0 * k, floor - G * k); ctx.scale(k, k);
      level(ctx, 5, S, x0, x0 + w, { rest, size, scared: 1, gap: near, giant: phone ? 4.1 : 5.4 });
      const over = calm ? 0 : phone ? ease(T, .56, .63) : ease(T, .5, .58);
      words.style.opacity = String(1 - (phone ? ease(T, .5, .56) : ease(T, .44, .5))); only.style.opacity = String(over);
    }
    function tick() {
      const to = target(), d = to - T;
      T = Math.abs(d) < .0006 ? to : T + d * .24;
      const still = T === to; draw(still);
      if (still) { on = false; return; }
      requestAnimationFrame(tick);
    }
    const wake = () => { if (!on) { on = true; requestAnimationFrame(tick); } };
    if (calm) { T = .3; new ResizeObserver(() => draw(true)).observe(canvas); return; }
    let near = false;
    new IntersectionObserver(([e]) => { near = e.isIntersecting; if (near) { if (T < 0) T = target(); wake(); } }, { rootMargin: '300px' }).observe(section);
    addEventListener('scroll', () => { if (near) wake(); }, { passive: true });
    new ResizeObserver(() => { if (near) wake(); }).observe(canvas);
  }

  // A small picture that lives while it is seen, about sixteen times a second (fast: as often as the screen)
  function alive(canvas, calm, fast, draw) {
    const s = sheet(canvas); let seen = false, on = false, last = 0;
    const once = (now, dt) => { s.fit(); if (s.W) draw(s, calm ? 5 : now / 1000, dt); };
    const loop = now => {
      if (!seen || document.hidden) { on = false; return; }
      requestAnimationFrame(loop);
      if (fast || now - last > 60) { const dt = Math.min(.1, (now - last) / 1000); last = now; once(now, dt); }
    };
    const wake = () => { if (seen && !on && !calm) { on = true; last = performance.now(); requestAnimationFrame(loop); } };
    new ResizeObserver(() => once(performance.now(), 0)).observe(canvas);
    new IntersectionObserver(([e]) => { seen = e.isIntersecting; wake(); }).observe(canvas);
    document.addEventListener('visibilitychange', wake);
  }

  // ---------- It runs along the grass, and stops as soon as the visitor touches the mouse ----------
  function strip(canvas, calm) {
    let x = -1, touched = -9, still = 0, pointer = null;
    const touch = e => { touched = performance.now() / 1000; const b = canvas.getBoundingClientRect(); pointer = [e.clientX - b.left, e.clientY - b.top]; };
    addEventListener('pointermove', touch, { passive: true }); addEventListener('pointerdown', touch, { passive: true });
    alive(canvas, calm, true, (s, t, dt) => {
      const k = s.H / 210, w = s.W / k, gy = s.H - 16 * k;
      if (x < 0) x = w * .3;
      const stop = calm || performance.now() / 1000 - touched < 1.1;
      still += ((stop ? 1 : 0) - still) * Math.min(1, dt * 14);
      x += dt * 330 * (1 - still); if (x > w + 120) x = -120;
      s.clear(t); s.ctx.translate(0, gy - G * k); s.ctx.scale(k, k);
      Doodle.ground(-10, w + 10, !calm && !stop);
      let gaze = [.62, .3];
      if (stop && pointer) { const dx = pointer[0] - x * k, dy = pointer[1] - (gy - 94 * k), d = Math.hypot(dx, dy) || 1, m = Math.min(1, d / 50); gaze = [dx / d * m, dy / d * m]; }
      Doodle.cat(x, G, { run: still < .5 ? 1 : 0, alive: !stop, gaze, blink: t % 3.9 > 3.78 });
    });
  }

  // ---------- The cat, safe in its box ----------
  function home(canvas, calm) {
    alive(canvas, calm, false, (s, t) => {
      const k = s.H / 285, left = -(s.W / k) / 2, x = s.ctx, live = !calm;
      s.clear(t); x.translate(s.W / 2, s.H - 34 * k - G * k); x.scale(k, k);
      x.save(); x.beginPath(); x.rect(-300, 0, 600, 546); x.clip(); Doodle.cat(0, 494 + (live ? Math.sin(t * 2.2) * 2 : 0), { happy: 1, alive: live }); x.restore();
      Doodle.piece('box', 0, G, { alive: live }); Doodle.ground(left, -left, live);
      Doodle.piece('f0', -190, G - 24, { alive: live, r: .5 }); Doodle.piece('c0', Math.max(215, Math.min(-left - 90, 420)), G, { alive: live, f: 1 });
    });
  }

  return { hero, chase, strip, home };
})();
