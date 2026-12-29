// The cat runs after what is being made now, the fish are what comes next, and the box is where the done things end up.
/* global Doodle */
(() => {
  'use strict';
  const G = Doodle.GROUND, moves = matchMedia('(prefers-reduced-motion: no-preference)').matches;
  const all = [...document.querySelectorAll('canvas[data-art]')].map(cv => ({ cv, x: cv.getContext('2d'), art: cv.dataset.art }));
  function draw(now) {
    const t = moves ? now / 1000 : 4;
    for (const { cv, x, art } of all) {
      const w = cv.clientWidth, h = cv.clientHeight, d = Math.min(2, devicePixelRatio || 1), k = h / 215;
      if (cv.width !== Math.round(w * d) || cv.height !== Math.round(h * d)) { cv.width = Math.round(w * d); cv.height = Math.round(h * d); }
      Doodle.use(x, t); x.setTransform(d, 0, 0, d, 0, 0); x.clearRect(0, 0, w, h); x.translate(0, h - 30 * k - G * k); x.scale(k, k);
      const live = { alive: moves }, bob = i => moves ? Math.sin(t * 2.4 + i * 1.7) * 5 : 0;
      Doodle.ground(0, w / k, moves);
      if (art === 'now') Doodle.cat(110, G, { s: .92, run: moves ? .9 : 0, alive: moves, gaze: [.9, -.1] });
      if (art === 'next') [[52, 480], [172, 425], [292, 478]].forEach(([a, b], i) => Doodle.piece('f' + i, a, b + bob(i), { ...live, k: i }));
      if (art === 'done') { Doodle.piece('f3', 112, G - 118 + bob(1) * .5, { ...live, r: -1.2 }); Doodle.piece('box', 112, G, live); }
    }
  }
  draw(4000); addEventListener('resize', () => draw(performance.now()));
  if (!moves) return;
  // They run for a while, and then they rest: something that never stops is tiring to read beside.
  let last = 0; const from = performance.now();
  const loop = now => { if (now - from > 12000) { draw(4000); return; } requestAnimationFrame(loop); if (document.hidden || now - last < 33) return; last = now; draw(now); };
  requestAnimationFrame(loop);
})();
