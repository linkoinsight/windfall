// Draws the doodle: its own strokes, as they were drawn in Paint (doodle-data.js), in pieces that can move.
// How the cat runs, jumps and is scared is taken from the game's own source (github.com/linkoinsight/cat, MIT).
window.Doodle = (() => {
  'use strict';
  const COL = { k: '#000', g: '#22b14c', y: '#ffc90e', b: '#00a2e8', o: '#ff7f27', l: '#b5e61d', n: '#b97a57', r: '#ed1c24', w: '#fff' };
  const PEN = 5.6, GROUND = 549, TILE = 1135, HAND = '"Hand","Segoe Print",cursive';
  const P = {};
  for (const name in window.DOODLE) {
    P[name] = window.DOODLE[name].map(([c, f, d]) => {
      const p = [];
      let x = 0, y = 0;
      for (let i = 0; i < d.length; i += 2) { x += d[i]; y += d[i + 1]; p.push([x / 2, y / 2]); }
      return { c, f, p };
    });
  }
  let X = null;            // the canvas being drawn on
  let clock = 0, frame = 0; // the lines tremble a little when the drawing is alive
  const use = (ctx, t) => { X = ctx; clock = t; frame = Math.floor(t * 7) % 3; };

  // A trembling copy of each stroke; variant 0 is the line exactly as it was drawn.
  const cache = {};
  function strokes(name, v) {
    const key = name + v;
    if (cache[key]) return cache[key];
    return (cache[key] = P[name].map((s, j) => {
      const q = new Path2D(), a = v ? Math.min(1.1, s.p.length / 26) : 0;
      s.p.forEach(([x, y], i) => {
        const dx = a * (Math.sin(i * .37 + v * 2.1 + j) + Math.sin(i * .15 + v * 4.4 + j * 2)) * .6;
        const dy = a * (Math.cos(i * .33 + v * 3.3 + j * 3) + Math.sin(i * .19 + v * 1.7 + j)) * .6;
        q[i ? 'lineTo' : 'moveTo'](x + dx, y + dy);
      });
      return { c: s.c, f: s.f, q };
    }));
  }
  function pen(w = PEN, c = '#000') { X.lineWidth = w; X.strokeStyle = c; X.lineCap = X.lineJoin = 'round'; }
  function curve(p) {
    X.beginPath(); X.moveTo(p[0][0], p[0][1]);
    for (let i = 1; i < p.length - 1; i++) X.quadraticCurveTo(p[i][0], p[i][1], (p[i][0] + p[i + 1][0]) / 2, (p[i][1] + p[i + 1][1]) / 2);
    const e = p[p.length - 1]; X.lineTo(e[0], e[1]); X.stroke();
  }
  function paint(list) {
    for (const s of list) if (s.f && s.f !== 'w' && s.f !== 'k' && s.f !== 'r') { X.fillStyle = COL[s.f]; X.fill(s.q); }
    for (const s of list) {
      if (s.f === 'w' || s.f === 'k' || s.f === 'r') { X.fillStyle = COL[s.f]; X.fill(s.q); }
      pen(PEN, COL[s.c]); X.stroke(s.q);
    }
  }
  function piece(name, x, y, o = {}) {
    const s = o.s || 1;
    X.save(); X.translate(x, y);
    if (o.r) X.rotate(o.r);
    X.scale(s * (o.sx || 1) * (o.f < 0 ? -1 : 1), s * (o.sy || 1));
    if (o.a != null) X.globalAlpha *= o.a;
    paint(strokes(name, o.alive ? 1 + (frame + (o.k || 0)) % 3 : 0));
    X.restore();
  }
  // The same piece being drawn: t from 0 to 1 is the pen, after that the colour runs in.
  function drawing(name, x, y, t) {
    if (t <= 0) return;
    const list = P[name], all = list.reduce((a, s) => a + s.p.length, 0);
    let left = Math.min(1, t) * all;
    X.save(); X.translate(x, y);
    const colour = Math.max(0, Math.min(1, (t - 1) * 5));
    if (colour > 0) {
      X.save(); X.globalAlpha = colour;
      for (const s of strokes(name, 0)) if (s.f) { X.fillStyle = COL[s.f]; X.fill(s.q); }
      X.restore();
    }
    for (const s of list) {
      if (left <= 0) break;
      const n = Math.min(s.p.length, Math.ceil(left));
      pen(PEN, COL[s.c]); X.beginPath();
      for (let i = 0; i < n; i++) X[i ? 'lineTo' : 'moveTo'](s.p[i][0], s.p[i][1]);
      X.stroke(); left -= s.p.length;
    }
    X.restore();
  }
  function ground(a, b, alive) {
    if (a >= b) return;
    const v = alive ? 1 + frame : 0;
    X.save(); X.beginPath(); X.rect(a, GROUND - 14, b - a, 60); X.clip();
    for (let k = Math.floor((a - 4) / TILE); k * TILE < b; k++) {
      X.save(); X.translate(k * TILE, 0); paint(strokes('grass', v)); paint(strokes('line', v)); X.restore();
    }
    X.restore();
  }
  const EYES = [[-21.3, -93.4], [19.4, -95]], TAIL = [[-56, -63], [-87, -69], [-91, -86], [-91, -108], [-79, -131], [-80, -138], [-91, -150]];
  // o: s size, f facing, fear 0..1, run, air, happy, blink, r turned, look -1..1, gaze [x, y], alive
  function cat(x, y, o = {}) {
    const s = o.s || 1, fe = o.fear || 0, alive = o.alive, side = o.f < 0 ? -1 : 1;
    X.save(); X.translate(x, y);
    if (o.r) { X.translate(0, -60 * s); X.rotate(o.r); X.translate(0, 60 * s); }
    X.scale(s * side * (o.sx || 1), s * (o.sy || 1));
    if (fe > .3 && alive) X.translate(Math.sin(clock * 70) * 1.4 * fe, 0);
    const T = TAIL.map((p, i) => [p[0] + (alive ? Math.sin(clock * (3 + fe * 6) + i * .7) * i * 1.1 : 0) - fe * i * 2, p[1] - fe * i * 3]);
    if (fe > .15) {
      pen(4.5);
      for (let i = 1; i < T.length - 1; i++) for (const u of [0, .5]) {
        const x0 = T[i][0] * (1 - u) + T[i + 1][0] * u, y0 = T[i][1] * (1 - u) + T[i + 1][1] * u, q = 13 * fe;
        X.beginPath(); X.moveTo(x0 - q, y0 - q * .7); X.lineTo(x0, y0); X.lineTo(x0 + q, y0 - q * .7); X.stroke();
      }
    }
    pen(); curve(T);
    const r = o.run || 0, ph = clock * 22;
    const leg = (hx, fx, k) => {
      const sw = r ? Math.sin(ph + k) * 17 : 0, li = r ? Math.max(0, Math.cos(ph + k)) * 11 : 0;
      const x1 = o.air ? fx + (k ? 13 : -13) : fx + sw, y1 = o.air ? -5 - (k ? 4 : 0) : -2 - li;
      curve([[hx, -36], [(hx + x1) / 2, (-36 + y1) / 2], [x1, y1]]);
    };
    pen(); leg(-25, -26, 0); leg(20, 22, 3.14);
    if (fe > .1) {
      pen(4.5);
      for (let i = 0; i < 26; i++) {
        const a = i / 26 * 6.283 + .1; if (Math.abs(Math.sin(a)) < .2) continue;
        const q = 1 + (.2 + .05 * ((i * 7) % 3)) * fe, cx = Math.cos(a), cy = Math.sin(a);
        X.beginPath(); X.moveTo(cx * 57, -83 + cy * 50); X.lineTo(cx * 60 * q, -83 + cy * 53 * q); X.stroke();
      }
    }
    const B = strokes('cat', alive ? 1 + frame : 0);
    for (const i of [0, 1, 2]) { X.fillStyle = COL.o; X.fill(B[i].q); }
    for (const i of [0, 1, 2]) { pen(); X.stroke(B[i].q); }
    if (o.happy || (o.blink && fe < .2)) {
      for (const [e, g] of EYES) { pen(5); curve(o.happy ? [[e - 12, g + 5], [e, g - 13], [e + 12, g + 5]] : [[e - 13, g], [e, g + 7], [e + 13, g]]); }
    } else if (fe > .25) {
      const R = 17 + fe * 6;
      for (const [e, g] of EYES) {
        const lx = (o.look || 0) * side * 7 * fe;
        X.fillStyle = '#fff'; pen(5); X.beginPath(); X.ellipse(e, g, R * .93, R, 0, 0, 7); X.fill(); X.stroke();
        X.fillStyle = '#000'; X.beginPath(); X.arc(e + lx, g + 2, 6.5 - fe * 2.4, 0, 7); X.fill();
      }
    } else {
      const gz = o.gaze || [.62, .3];
      for (const i of [3, 4]) { X.fillStyle = '#fff'; X.fill(B[i].q); pen(); X.stroke(B[i].q); }
      for (const [e, g] of EYES) { X.fillStyle = '#000'; X.beginPath(); X.arc(e + gz[0] * 6.4, g + gz[1] * 7, 5.2, 0, 7); X.fill(); }
    }
    pen(5);
    if (fe > .25 && !o.happy) {
      if (o.air || o.r) { X.fillStyle = COL.r; X.beginPath(); X.ellipse(0, -54, 9, 9, 0, 0, 7); X.fill(); X.stroke(); }
      else curve([[-15, -55], [-9, -61], [-3, -54], [3, -61], [9, -54], [15, -60]]);
    } else X.stroke(B[7].q);
    pen(); for (const i of [8, 9, 10, 11]) X.stroke(B[i].q);
    X.restore();
  }
  function word(s, x, y, size, o = {}) {
    X.save(); X.translate(x, y); if (o.r) X.rotate(o.r);
    X.font = size + 'px ' + HAND; X.textAlign = o.al || 'center'; X.textBaseline = 'middle';
    if (o.back) { X.lineWidth = size * .28; X.lineJoin = 'round'; X.strokeStyle = o.back; X.strokeText(s, 0, 0); }
    X.fillStyle = o.c || '#000'; X.fillText(s, 0, 0); X.restore();
  }
  // The largest cucumber: the same strokes, z times the size. x is its front.
  function giant(x, z = 5.4) {
    const r = Math.sin(clock * 7);
    X.save(); X.translate(x - 68 * z, GROUND + 4 - Math.abs(r) * 8); X.rotate(r * .02); X.scale(-z, z);
    paint(strokes('c1', 1 + frame)); X.restore();
  }
  return { use, piece, drawing, ground, cat, word, giant, curve, pen, GROUND, get clock() { return clock; }, get frame() { return frame; } };
})();
