// Windfall's page. No library, nothing stored, nothing fetched from anywhere but this address.
/* global Scenes, WORKS */
(() => {
  'use strict';
  const HOME = 'https://linkoinsight.github.io/', CODE = 'https://github.com/linkoinsight/';
  const $ = (s, at = document) => at.querySelector(s), $$ = (s, at = document) => [...at.querySelectorAll(s)];
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const root = document.documentElement, atPc = root.classList.contains('at-pc');
  const calm = matchMedia('(prefers-reduced-motion: reduce)').matches, thrifty = calm || !!navigator.connection?.saveData;
  const narrow = () => innerWidth <= 900, glide = calm ? 'auto' : 'smooth';
  const make = (tag, props = {}, ...inside) => { const e = Object.assign(document.createElement(tag), props); e.append(...inside); return e; };

  // What is only true until a certain moment goes away by itself.
  $$('[data-until]').forEach(e => { if (Date.now() >= Date.parse(e.dataset.until)) e.remove(); });

  const works = WORKS.filter(w => w.ready), work = id => works.find(w => w.id === id);
  const hero = $('.hero'), scene = $('.scene'), said = $('.said'), film = $('.film'), still = $('.still'), later = $('.later'), frame = $('.frame'), others = $('.others');
  const play = $('.play', hero), hold = $('.press .hold'), text = $('.text'), how = $('.how'), on = $('.while-on');
  const pill = $('.pill'), pillSays = $('.pill-says'), help = $('.help');
  const seen = new Set();
  let now = works[0], turn = 0, held = thrifty, inSight = true;

  // ---------- The drawing on the first screen: where it stands ----------
  const doodle = Scenes.hero($('.doodle'), (W, H) => {
    if (narrow()) { const k = W / 1152; return { k, left: 0, gy: H - 26 * k, sky: { x: 668, y: 128, size: 78 } }; }
    const ground = others.offsetTop - Math.max(30, H * .035), words = e => $(e).offsetTop + $(e).offsetHeight;
    // As large as there is room for: under the sentence, and beside the words on the left
    let k = Math.min(W * .72 / 1152, (ground - words('.capsule') - 12) / 446, (ground - 64) / 480);
    const from = z => W - 1152 * z - Math.max(10, W * .015), right = Math.max(...['.press', '.hint'].map(e => { const b = $$(e).find(x => x.offsetWidth); return b ? b.offsetLeft + b.offsetWidth : 0; }));
    if (from(k) + 20 * k < right) k = Math.min(k, Math.max((ground - words('.press') - 60) / 185, .4));
    return { k, left: -from(k) / k, gy: ground, sky: { x: 728, y: 124, size: 62 } };
  });

  const step = name => { hero.dataset.step = name; };
  const shows = kind => { hero.classList.toggle('is-film', kind === 'film'); hero.classList.toggle('is-still', kind === 'still'); };

  // The page takes the colours of the thing that was made.
  function world(it) {
    now = it; hero.dataset.world = it.id; hero.classList.toggle('is-long', it.said.length > 90);
    for (const [name, value] of Object.entries(it.world)) hero.style.setProperty('--' + name, value);
    if (it.near) { hero.style.setProperty('--x', it.near.x + '%'); hero.style.setProperty('--y', it.near.y + '%'); hero.style.setProperty('--zoom', it.near.zoom); }
    $('meta[name="theme-color"]').content = it.world.top;
    $$('[data-is]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.is === it.id)));
    $('span', play).textContent = it.verb; $('use', play).setAttribute('href', '#' + it.kind);
    play.href = HOME + it.page + '/'; play.setAttribute('role', 'button');
    how.href = CODE + it.page + '#how-it-was-made';
  }

  function speak(it, each) {
    const words = `“${it.said}”`.split(' ');
    said.replaceChildren(...words.flatMap((w, i) => { const s = make('span', { className: 'word', textContent: w }); s.style.setProperty('--at', 250 + i * each); return i ? [' ', s] : [s]; }));
    return 250 + words.length * each + 240;
  }

  const tellWhat = it => text.replaceChildren(make('b', { textContent: it.later + ':' }), ` ${it.what} ${(narrow() ? it.phone : it.wide) ?? ''}`.trimEnd());

  const picture = it => new Promise(done => { still.onload = still.onerror = () => done(); still.src = it.still; still.hidden = false; if (still.complete) done(); });
  function roll(it) {
    if (!it.film || held) return;
    film.oncanplay = () => { film.oncanplay = null; if (now === it && !held) film.play().then(() => { if (now === it && hero.dataset.step === 'done') shows('film'); }, () => {}); };
    film.src = it.film; film.load();
  }

  // Said, some time later, done.
  async function say(it) {
    const mine = ++turn;
    leave(); shows('none'); film.pause(); film.removeAttribute('src'); world(it);
    later.textContent = it.later;
    const ready = it.live ? null : picture(it);
    face();
    if (calm) { said.textContent = `“${it.said}”`; } else {
      step('say');
      if (it.live) held ? doodle.rest() : doodle.play();
      const spoken = speak(it, it.live ? 90 : 45);
      await wait(it.live ? doodle.TIMES.later * 1000 : spoken); if (mine !== turn) return;
      step('later');
      await wait(it.live ? (doodle.TIMES.run - doodle.TIMES.later) * 1000 : seen.has(it.id) ? 450 : 1000); if (mine !== turn) return;
    }
    if (it.live && calm) doodle.rest();
    await ready; if (mine !== turn) return;
    seen.add(it.id);
    tellWhat(it);
    step('done');
    if (!it.live) { shows('still'); roll(it); }
  }

  // ---------- Playing: the real thing takes the whole screen, and the way to Windfall stays in view ----------
  async function start() {
    const it = now, mine = ++turn;
    said.textContent = `“${it.said}”`; later.textContent = 'Here it comes';
    step('start'); film.pause(); doodle.see(false);
    on.hidden = false; $('.keys', on).textContent = matchMedia('(hover: hover)').matches ? it.keys ?? '' : '';
    $('[data-do="own"]').href = HOME + it.page + '/'; $('[data-do="full"]').hidden = !document.fullscreenEnabled;
    scrollTo({ top: 0, behavior: 'instant' }); showPill();
    const f = make('iframe', { title: it.what, allow: 'autoplay; fullscreen; gamepad; clipboard-write; web-share; accelerometer; gyroscope' });
    f.src = HOME + it.page + '/';
    const loaded = new Promise(r => { f.onload = r; });
    frame.replaceChildren(f);
    if (!history.state?.playing) history.pushState({ playing: it.id }, ''); // so that Back leaves the game, not the page
    await Promise.race([loaded, wait(9000)]); if (mine !== turn) return;
    step('on'); f.focus();
    // One press is enough: the thing's own start is pressed for the visitor.
    try {
      const w = f.contentWindow;
      $$('a[href^="http"]', w.document).forEach(a => { a.target = '_blank'; a.rel = 'noopener'; });
      const when = (ready, then) => { if (mine !== turn) return; ready() ? then() : setTimeout(() => when(ready, then), 100); };
      if (!it.esc) w.addEventListener('keydown', e => { if (e.key === 'Escape' && mine === turn && !document.fullscreenElement) stop(); });
      it.start?.(w, when);
    } catch { /* Another address, such as a file on a disk: the visitor presses the game's own button. */ }
  }
  // To go from one straight to another is one step, and Back leaves the last of them.
  function leave(toAnother) {
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    if (!frame.firstChild) return false;
    frame.replaceChildren(); on.hidden = true; doodle.see(inSight);
    if (history.state?.playing && !toAnother) history.back();
    return true;
  }
  function stop() {
    if (!leave()) return;
    turn++; step('done');
    if (now.live) doodle.rest(); else { shows('still'); if (!still.getAttribute('src')?.endsWith(now.still)) picture(now); roll(now); }
    tellWhat(now);
    scrollTo({ top: 0, behavior: 'instant' }); play.focus({ preventScroll: true }); showPill();
  }
  addEventListener('popstate', stop);

  play.addEventListener('click', e => { if (e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); start(); });
  play.addEventListener('keydown', e => { if (e.key === ' ') { e.preventDefault(); start(); } });
  for (const e of [$('.doodle'), film, still]) e.addEventListener('click', () => { if (hero.dataset.step !== 'on') start(); });
  $('[data-do="stop"]').addEventListener('click', stop);
  $('[data-do="full"]').addEventListener('click', () => { scene.requestFullscreen?.().then(() => $('iframe', frame)?.focus()).catch(() => {}); });
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && hero.dataset.step === 'on' && !document.fullscreenElement) stop(); });

  function face() { hold.classList.toggle('is-held', held); hold.setAttribute('aria-label', held ? 'Let the picture move' : 'Pause the picture'); hold.hidden = !now.live && !now.film; }
  hold.addEventListener('click', () => {
    held = !held; face(); doodle.hold(held);
    if (now.live) return;
    if (held) film.pause(); else if (film.getAttribute('src')) film.play().catch(() => {}); else roll(now);
  });

  // ---------- The other sentences ----------
  function entry(it) {
    const b = make('button', { type: 'button' }, make('img', { src: it.thumb, alt: '', width: 144, height: 144 }), make('span', {}, make('q', { textContent: it.short }), make('small', { textContent: it.time })));
    b.dataset.is = it.id; b.setAttribute('aria-pressed', 'false');
    b.addEventListener('click', () => { scrollTo({ top: 0, behavior: glide }); say(it); });
    const fetch = () => { if (it.still && !seen.has(it.id)) new Image().src = it.still; }; // its picture is on its way before it is pressed
    b.addEventListener('pointerenter', fetch, { once: true }); b.addEventListener('focus', fetch, { once: true });
    return make('li', {}, b);
  }
  $('.says').replaceChildren(...works.slice(0, 6).map(entry));
  $('.says').style.setProperty('--n', Math.min(6, works.length));
  if (works.length > 6) { $('.made ul').replaceChildren(...works.slice(6).map(entry)); $('.made').hidden = false; $$('.made img').forEach(i => { i.loading = 'lazy'; }); }
  $$('[data-open]').forEach(a => a.addEventListener('click', e => { const it = work(a.dataset.open); if (!it || e.ctrlKey || e.metaKey) return; e.preventDefault(); leave(true); shows('none'); world(it); face(); start(); }));

  // ---------- Films: fetched when they come near, and played only while they are seen ----------
  const seconds = s => `0:${String(Math.floor(s)).padStart(2, '0')}`;
  function cinema(video, button, src, from = () => 0) {
    let stopped = thrifty, visible = false;
    const face = () => { button.classList.toggle('is-held', stopped); button.setAttribute('aria-label', stopped ? 'Play the film' : 'Pause the film'); };
    const go = () => { if (!stopped && visible) video.play().catch(() => {}); };
    const load = () => { if (!video.getAttribute('src')) { video.preload = 'auto'; video.src = src(); } };
    video.addEventListener('loadedmetadata', () => { video.currentTime = Math.max(.01, from()); });
    video.addEventListener('seeked', go);
    button.addEventListener('click', () => { stopped = !stopped; face(); if (stopped) video.pause(); else { load(); go(); } });
    new IntersectionObserver(([e]) => { visible = e.isIntersecting; if (!visible) video.pause(); else { if (!stopped) load(); if (video.readyState > 1) go(); } }, { threshold: .3 }).observe(video);
    face();
    return { fresh(play) { stopped = !play; face(); video.src = src(); }, get stopped() { return stopped; }, go };
  }
  const soon = (e, then) => { const o = new IntersectionObserver(([x]) => { if (x.isIntersecting) { o.disconnect(); then(); } }, { rootMargin: '600px' }); o.observe(e); };

  const build = $('.build video');
  cinema(build, $('.build .hold'), () => build.dataset.src); soon(build, () => { build.poster = build.dataset.poster; });

  // from: where something begins to happen. close: how much nearer, to leave out the test machine's own words in the corner.
  const films = {
    'dark-mode': { from: 13.5, long: 26, close: 1.2, phone: 1.2, at: '0 0', note: 'In real time, from the 13th second, when it has opened the settings.', of: 'switching to dark mode and making the mouse pointer bigger' },
    form: { from: 12, long: 27, close: 1.18, phone: 1.18, at: '20% 0', note: 'In real time, from the 12th second, when it has read the note.', of: 'filling in a membership form with what a note says' },
    'show-me-how': { from: 14.6, long: 40, close: 1.5, phone: 1.4, at: '100% 100%', note: 'In real time, from the 14th second, when it has looked.', of: 'drawing a ring around the button for a new layer in GIMP' },
    'paint-cat': { from: .2, long: 68, close: 1, phone: 1.1, at: '30% 40%', fast: true, note: 'Shown in 11.', of: 'drawing an orange cat in Paint' },
  };
  const screen = $('.screen video'), clock = $('.clock'), glass = $('.glass');
  let current = 'dark-mode';
  const small = cinema(screen, $('.screen .hold'), () => `media/${current}.mp4`, () => films[current].from);
  function put(name, first) {
    const f = films[name]; current = name;
    $$('[data-film]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.film === name)));
    screen.poster = `img/${name}.webp`; screen.setAttribute('aria-label', `A film without sound of Windfall ${f.of}`);
    glass.style.setProperty('--close', f.close); glass.style.setProperty('--phone', f.phone); glass.style.setProperty('--from', f.at);
    $('.speed').textContent = f.note; clock.textContent = f.fast ? `${f.long} seconds` : `${seconds(f.from)} of ${seconds(f.long)}`;
    if (!first) small.fresh(true);
  }
  soon(glass, () => put(current, true));
  screen.addEventListener('timeupdate', () => { const f = films[current]; if (!f.fast && !screen.paused) clock.textContent = `${seconds(screen.currentTime)} of ${seconds(f.long)}`; });
  screen.addEventListener('ended', () => setTimeout(() => { if (screen.ended && !small.stopped) screen.currentTime = films[current].from; }, 1500));
  $$('[data-film]').forEach(b => b.addEventListener('click', () => { put(b.dataset.film); if (narrow()) $('.screen').scrollIntoView({ block: 'nearest', behavior: glide }); }));

  // ---------- The small capsule at the top ----------
  let atGet = false, news = false;
  function showPill() { const is = news || (!inSight && !atGet); pill.classList.toggle('is-here', is); pill.inert = !is; pill.setAttribute('aria-hidden', String(!is)); }
  new IntersectionObserver(([e]) => { inSight = e.isIntersecting; doodle.see(inSight && !frame.firstChild); if (now.film && hero.classList.contains('is-film') && !held) inSight ? film.play().catch(() => {}) : film.pause(); showPill(); }).observe(hero);
  new IntersectionObserver(([e]) => { atGet = e.isIntersecting; showPill(); }).observe($('.end .get'));
  function tell(words, steps) { pillSays.textContent = words; $('.get', pill).hidden = true; $('.close', pill).hidden = false; help.hidden = !steps; if (!pill.classList.contains('is-here')) pill.classList.toggle('aside', inSight && !!steps); news = true; showPill(); }
  $('.close', pill).addEventListener('click', () => { news = false; showPill(); setTimeout(() => { if (news) return; pillSays.textContent = 'Windfall'; help.hidden = true; pill.classList.remove('aside'); $('.close', pill).hidden = true; $('.get', pill).hidden = false; }, 600); });

  // On a PC: the file, and what to press next, for as long as it is needed. Elsewhere: the link, sent to where the PC is.
  let old = false;
  navigator.userAgentData?.getHighEntropyValues?.(['platformVersion']).then(v => { old = atPc && v.platformVersion && parseInt(v.platformVersion, 10) < 13; }, () => {});
  $$('[data-get]').forEach(a => a.addEventListener('click', async e => {
    if (atPc) return old ? tell('Windfall needs Windows 11, and this looks like Windows 10.') : tell('What to press next', true);
    e.preventDefault();
    const url = HOME + 'windfall/';
    if (navigator.share) return navigator.share({ title: 'Windfall, for my PC with Windows 11', url }).catch(() => {});
    try { await navigator.clipboard.writeText(url); tell('The link is copied. Send it to yourself, and open it on the PC.'); } catch { tell('On the PC, go to linkoinsight.github.io/windfall'); }
  }));

  // ---------- And off it goes ----------
  document.fonts?.load('40px Hand');
  Scenes.chase($('.chase'), calm); Scenes.strip($('.strip'), calm); Scenes.home($('.home'), calm);
  if (held) doodle.hold(true);
  say(work(location.hash.slice(1)) ?? works[0]);
})();
