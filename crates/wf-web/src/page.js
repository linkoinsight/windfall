// Runs in a world of its own in each frame: it sees the page, and the page's own scripts neither see nor change it. The outermost frame of
// each process (the root) reads those within it that it can reach; the others are read by themselves and put in their place by page.rs.
(() => {
if (globalThis.windfall) return;
const W = globalThis.windfall = { next: 1, numbers: new WeakMap(), elements: new Map(), secrets: new WeakSet(), counts: new WeakMap(), roots: new WeakSet(), changes: 0, scrolls: 0, changedAt: 0, asked: new WeakSet() };
const now = () => performance.timeOrigin + performance.now();
const root = (() => { let w = self; try { while (w !== w.parent && w.parent.windfall) w = w.parent; } catch { } return w.windfall; })();

// ---- what changes

// Something that only ticks (a clock, an animation) can go on for ever: from the fifth time on it does not count. What grows always does.
W.touch = all => {
  W.changes++;
  for (const r of all) {
    if (r.attributeName === 'type' && /^password$/i.test(r.oldValue ?? '')) W.secrets.add(r.target);
    if (!(r.type === 'childList' && r.addedNodes.length > r.removedNodes.length)) {
      const n = (W.counts.get(r.target) ?? 0) + 1;
      W.counts.set(r.target, n);
      if (n > 4) continue;
    }
    W.changedAt = now();
  }
};
const watcher = new MutationObserver(all => root.touch(all));
const watch = node => { if (W.roots.has(node)) return; W.roots.add(node); watcher.observe(node, { subtree: true, childList: true, characterData: true, attributes: true, attributeOldValue: true }); };
watch(document);
// What is written in a field changes nothing that the watcher sees.
for (const what of ['input', 'change', 'toggle']) addEventListener(what, e => { root.changes++; if (e.type !== 'input') root.changedAt = now(); }, true);
// The browser says in a bubble of its own what a form lacks, and that is no part of the page.
addEventListener('invalid', e => { root.changes++; root.lacks ??= [numberOf(e.target), nameOf(e.target), line(e.target.validationMessage, 200)]; }, true);
addEventListener('scroll', () => { root.scrolls++; }, { capture: true, passive: true });
// There is one clipboard on a computer, and the person may have something in it.
for (const what of ['copy', 'cut']) addEventListener(what, e => { e.preventDefault(); e.stopImmediatePropagation(); }, true);
if (root !== W) return;

// Whether a reading still holds: what is seen is another after scrolling too.
W.count = () => W.changes + W.scrolls;
W.begin = () => { W.lacks = null; W.had = new Set(choicesIn(rootsOf())); W.counts = new WeakMap(); return W.changes; };
const later = ms => new Promise(done => setTimeout(done, ms));
const moving = () => document.getAnimations().some(a => { if (a.playState !== 'running') return false; const t = a.effect?.getComputedTiming(); return t && t.endTime !== Infinity && t.endTime - (t.localTime ?? 0) < 1200; });
// Until nothing has changed for `still` milliseconds; when nothing at all has changed since `before`, it is given `first` to begin.
W.quiet = async (before, still, first, most) => {
  const from = now(), isNew = before < 0;
  for (;;) {
    const t = now(), has = W.changes !== before, last = Math.max(W.changedAt, has ? 0 : from);
    if (t - from >= most) return false;
    if (t - last >= (has ? still : first) && document.readyState !== 'loading' && !moving() && !(isNew && t - from < 2000 && isComing(document))) return true;
    await later(Math.min(30, Math.max(4, (has ? still : first) - (t - last))));
  }
};
// A page of the same site within this one that can be seen and is not there yet.
const isComing = (doc, deep = 0) => deep < 4 && [...doc.querySelectorAll('iframe[src],frame[src]')].slice(0, 30).some(f => {
  const b = f.getBoundingClientRect();
  if (b.width < 30 || b.height < 20 || f.loading === 'lazy') return false;
  let d = null;
  try { d = f.contentDocument; } catch { }
  if (!d) return false;
  if (d.URL === 'about:blank') { try { return new URL(f.src, doc.baseURI).origin === location.origin; } catch { return false; } }
  return d.readyState === 'loading' || isComing(d, deep + 1);
});
// Something is still on its way to be shown, and the page says so with something that turns or fills.
const isBusy = () => { const sees = e => { const b = e.getBoundingClientRect(); return b.width > 3 && b.height > 1 && b.bottom > 0 && b.top < innerHeight && isShown(e); }; return [...document.querySelectorAll('[aria-busy=true],[role=progressbar],progress')].slice(0, 20).some(sees) || document.getAnimations().some(a => a.playState === 'running' && a.effect?.getComputedTiming().endTime === Infinity && a.effect.target && a.effect.target.getBoundingClientRect().width < 200 && sees(a.effect.target)); };
const hasMuch = () => { const b = own(document, 'body'); return !!b && (b.querySelectorAll('a[href],button,input,select,textarea').length > 5 || (b.innerText?.length ?? 0) > 300); };
// Whether what was waited for is there, though the page goes on asking for something: it has changed, or has much on it, and has long stood still.
W.calm = async (before, still, most) => { const from = now(); for (;;) { const t = now(); if (t - from >= most) return false; if (t - Math.max(W.changedAt, from - still / 2) >= still && (before < 0 ? hasMuch() : W.changes !== before) && !isBusy()) return true; await later(60); } };
// When something has changed since then, or the time is over.
W.changed = async (before, most) => { const until = now() + most; while (W.count() === before && now() < until) await later(15); return W.count(); };

// ---- small things

// A form or a page has its fields as properties too, so one that is called "title" would stand in the way of the real one.
const own = (doc, name) => Object.getOwnPropertyDescriptor(Document.prototype, name).get.call(doc);
const parentGet = Object.getOwnPropertyDescriptor(Node.prototype, 'parentElement').get, childrenGet = Object.getOwnPropertyDescriptor(Node.prototype, 'childNodes').get;
const parentOf = e => parentGet.call(e);
const above = e => parentOf(e) ?? Node.prototype.getRootNode.call(e)?.host ?? null;
const attr = (e, name) => Element.prototype.getAttribute.call(e, name);
const shadowOf = e => e.shadowRoot ?? W.closed?.get(e) ?? null;
const kidsOf = e => { const s = shadowOf(e); return s ? childrenGet.call(s) : e.tagName === 'SLOT' && e.assignedNodes().length ? e.assignedNodes() : childrenGet.call(e); };
// The page in a frame, when it can be reached and is not one that is kept private.
const inside = f => { try { const d = f.contentDocument; return d && !W.kept?.includes(d.URL) ? d : null; } catch { return null; } };
W.keep = all => { W.kept = all; };
const line = (text, most = 300) => { const s = String(text ?? '').replace(/\s+/g, ' ').trim(); return s.length > most ? s.slice(0, most - 1) + '…' : s; };
const styleOf = e => getComputedStyle(e);
const holds = (outer, inner) => { for (let e = inner; e; e = above(e)) if (e === outer) return true; return false; };
const numberOf = e => { let n = W.numbers.get(e); if (!n) { n = W.next++; W.numbers.set(e, n); W.elements.set(n, new WeakRef(e)); } return n; };
const at = n => { const e = W.elements.get(n)?.deref(); return e?.isConnected ? e : null; };
const role = e => (attr(e, 'role') ?? '').trim().split(/\s+/)[0].toLowerCase();

// ---- what a thing is, and what it is called

const kinds = { button: 'Button', link: 'Link', checkbox: 'Checkbox', menuitemcheckbox: 'Checkbox', radio: 'Radio', menuitemradio: 'Radio', switch: 'Switch', textbox: 'Field', searchbox: 'Field', combobox: 'Dropdown', listbox: 'List', option: 'Item', menuitem: 'MenuItem', tab: 'Tab', treeitem: 'TreeItem', slider: 'Slider', spinbutton: 'Number' };
const inputs = { button: 'Button', submit: 'Button', reset: 'Button', image: 'Button', file: 'Button', checkbox: 'Checkbox', radio: 'Radio', range: 'Slider', number: 'Number', date: 'Date', time: 'Date', 'datetime-local': 'Date', month: 'Date', week: 'Date' };
const usable = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable]:not([contenteditable=false]),' + Object.keys(kinds).filter(k => k !== 'listbox').map(k => `[role=${k}]`).join();
const isEditor = e => e.isContentEditable && !parentOf(e)?.isContentEditable;
const isText = e => e.tagName === 'TEXTAREA' || e.isContentEditable || e.tagName === 'INPUT' && !(e.type in inputs && !['number'].includes(e.type)) && !['hidden', 'color'].includes(e.type);
// Null when it is nothing that can be used.
const kindOf = (e, style, hand) => {
  const tag = e.tagName, r = role(e);
  if (tag === 'INPUT') return e.type === 'hidden' ? null : r === 'switch' ? 'Switch' : inputs[e.type] ?? (r === 'spinbutton' ? 'Number' : 'Field');
  if (tag === 'SELECT') return e.multiple || e.size > 1 ? 'List' : 'Dropdown';
  if (tag === 'TEXTAREA' || isEditor(e)) return 'Field';
  if (e.isContentEditable) return null;
  if (r === 'listbox') return null;
  if (kinds[r]) return kinds[r];
  if (tag === 'BUTTON' || tag === 'SUMMARY') return 'Button';
  if (tag === 'A' || tag === 'AREA') return e.hasAttribute('href') ? 'Link' : e.hasAttribute('onclick') || style?.cursor === 'pointer' ? 'Button' : null;
  if (e.hasAttribute('onclick') && tag !== 'BODY' && tag !== 'HTML') return 'Button';
  // Something that is pressed without saying so still shows the hand.
  return style?.cursor === 'pointer' && !hand && tag !== 'LABEL' && tag !== 'BODY' && tag !== 'HTML' && tag !== 'svg' && !(e instanceof SVGElement) ? 'Button' : null;
};

const skipped = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'META', 'LINK', 'TITLE', 'AUDIO', 'OBJECT', 'EMBED', 'DATALIST', 'SOURCE', 'TRACK', 'PARAM', 'COL', 'COLGROUP', 'WBR', 'RP', 'RT']);
// What it says, the way a screen reader puts it together.
const saidIn = (e, not, deep = 0) => {
  if (!e.childElementCount && !shadowOf(e) && e.tagName !== 'SLOT') return attr(e, 'aria-hidden') === 'true' ? '' : iconless(e, e.textContent);
  let s = '';
  for (const k of kidsOf(e)) {
    if (s.length > 1500 || deep > 40) break;
    if (k.nodeType === 3) { s += k.data; continue; }
    if (k.nodeType !== 1 || k === not || skipped.has(k.tagName) || attr(k, 'aria-hidden') === 'true' || !k.checkVisibility({ visibilityProperty: true })) continue;
    // A branch of a tree is not called after all that hangs on it.
    if (/^(group|tree|menu)$/.test(role(k)) && /^(treeitem|menuitem)/.test(role(e))) continue;
    const label = attr(k, 'aria-label');
    const said = label?.trim() ? label : k.tagName === 'IMG' ? k.alt : k.tagName === 'INPUT' ? '' : k.tagName === 'SELECT' ? k.selectedOptions[0]?.text ?? '' : k.tagName === 'svg' ? svgTitle(k) : saidIn(k, not, deep + 1);
    s += k.tagName === 'BR' ? ' ' : styleOf(k).display.startsWith('inline') && k.tagName !== 'IMG' ? said : ` ${said} `;
  }
  return s;
};
const svgTitle = e => { for (const k of e.children) if (k.tagName === 'title') return k.textContent; return ''; };
// Some draw their icons with letters: "arrow_drop_down" is a picture then.
const iconless = (e, s) => /^\s*[a-z][a-z_0-9]*\s*$/.test(s) && /icon|symbol/i.test(styleOf(e).fontFamily) ? '' : s.replace(/[\uE000-\uF8FF]/g, '');
const byIds = (e, ids) => { const r = e.getRootNode(); return (ids ?? '').split(/\s+/).filter(Boolean).map(id => { const o = r.getElementById?.(id); return o ? attr(o, 'aria-label') || saidIn(o) || (o.type in inputs && inputs[o.type] === 'Button' ? o.value : '') : ''; }).join(' '); };
// The browser looks through all of the page for each one that is asked for its labels.
const labels = e => { if (!e.labels || !(e.id && e.ownerDocument.getElementsByTagName('label').length) && !e.closest('label')) return []; return [...e.labels]; };
const labelsOf = e => labels(e).map(l => attr(l, 'aria-label') || saidIn(l, e)).join(' ');
const nameOf = e => {
  const tag = e.tagName, isInput = tag === 'INPUT';
  let s = line(byIds(e, attr(e, 'aria-labelledby'))) || line(attr(e, 'aria-label'));
  if (s) return s;
  if (isInput && ['submit', 'button', 'reset'].includes(e.type)) s = e.value || { submit: 'Submit', reset: 'Reset' }[e.type] || '';
  else if (isInput && e.type === 'image') s = e.alt || e.value;
  else if (e.labels && labels(e).length) s = labelsOf(e);
  else if (tag === 'IMG' || tag === 'AREA') s = e.alt;
  else if (tag === 'svg') s = svgTitle(e);
  else if (!isInput && tag !== 'SELECT' && tag !== 'TEXTAREA' && !e.isContentEditable && !['combobox', 'slider', 'spinbutton', 'textbox', 'searchbox', 'listbox'].includes(role(e))) s = saidIn(e);
  return line(s) || line(e.title) || line(attr(e, 'placeholder') || attr(e, 'aria-placeholder') || attr(e, 'data-placeholder'));
};
// For one without a name: what its maker calls it says more than nothing.
const madeAs = e => {
  const icon = e.querySelector?.('[data-icon],use,[class*=icon]'), of = icon && (attr(icon, 'data-icon') || (attr(icon, 'href') ?? attr(icon, 'xlink:href'))?.split('#')[1] || /(?:^|\s)\S*?icon[-_]+([a-z][\w-]+)/i.exec(attr(icon, 'class') ?? '')?.[1]);
  const to = e.tagName === 'A' ? e.pathname?.split('/').filter(Boolean).at(-1) : null;
  return line(of || attr(e, 'data-tooltip') || attr(e, 'data-testid') || to || e.id || attr(e, 'name') || '', 60);
};

// What the browser itself says the field is for counts for more than what the page calls it. Names are judged in private.rs.
const isSecret = e => isText(e) && (e.type === 'password' && !!W.secrets.add(e) || W.secrets.has(e) || /password|one-time-code|cc-(number|csc|exp)/.test(attr(e, 'autocomplete') ?? '') || (styleOf(e).webkitTextSecurity ?? 'none') !== 'none');
const written = { date: '2026-12-24', time: '14:30', 'datetime-local': '2026-12-24T14:30', month: '2026-12', week: '2026-W52' };

const OFF = 1, SECRET = 2, TICK = 4, TICKED = 8, FOLDS = 16, OPEN = 32, SEEN = 64, FIXED = 128, PARTLY = 256, KEYS = 512, NEEDED = 1024;
const yes = (e, a) => attr(e, a) === 'true';
const flagsOf = (e, kind) => {
  let f = 0;
  if (e.disabled || e.matches(':disabled') || yes(e, 'aria-disabled')) f |= OFF;
  if (isSecret(e)) f |= SECRET;
  if (kind === 'Checkbox' || kind === 'Radio' || kind === 'Switch' || kind === 'Tab' || kind === 'Item' || e.hasAttribute('aria-pressed') || e.hasAttribute('aria-selected') || e.hasAttribute('aria-checked')) {
    const isNative = e.tagName === 'INPUT' && (e.type === 'checkbox' || e.type === 'radio');
    f |= TICK;
    if (isNative ? e.checked : yes(e, 'aria-checked') || yes(e, 'aria-selected') || yes(e, 'aria-pressed') || e.selected === true) f |= TICKED;
    if (isNative ? e.indeterminate : attr(e, 'aria-checked') === 'mixed') f |= PARTLY;
  }
  if (e.hasAttribute('aria-expanded') || e.tagName === 'SUMMARY') { f |= FOLDS; if (yes(e, 'aria-expanded') || e.tagName === 'SUMMARY' && parentOf(e)?.open) f |= OPEN; }
  if (e.readOnly && isText(e) || yes(e, 'aria-readonly')) f |= FIXED;
  if (e.required || yes(e, 'aria-required')) f |= NEEDED;
  return f;
};
const valueOf = (e, kind, most = 400) => {
  if (e.tagName === 'SELECT') return [...e.selectedOptions].map(o => line(o.text, 80)).join(', ');
  if (e.tagName === 'INPUT') return e.type === 'file' ? [...e.files].map(f => f.name).join(', ') : ['Button', 'Checkbox', 'Radio', 'Switch'].includes(kind) ? null : cut(e.value, most);
  if (e.tagName === 'TEXTAREA') return cut(e.value, most);
  if (e.isContentEditable) return cut(e.innerText.replace(/\n$/, ''), most);
  if (kind === 'Slider' || kind === 'Number' || kind === 'Progress') return attr(e, 'aria-valuetext') || attr(e, 'aria-valuenow');
  // A list that the page has made itself says what is chosen in its own text.
  if (kind === 'Dropdown') { const s = line(saidIn(e)); return s && s !== nameOf(e) ? s : attr(e, 'aria-valuetext') || (e.value !== undefined ? String(e.value) : null); }
  return null;
};
const cut = (s, most) => { s = String(s ?? ''); return s.length > most ? s.slice(0, most - 1) + '…' : s; };
// What can be read beside it is told there.
const isDescribed = e => (attr(e, 'aria-describedby') ?? '').split(/\s+/).filter(Boolean).every(id => { const o = e.getRootNode().getElementById?.(id); return o && isShown(o) && o.getBoundingClientRect().height > 1; });
const hintOf = (e, name, kind) => {
  const said = [line(attr(e, 'aria-description') || (isDescribed(e) ? '' : byIds(e, attr(e, 'aria-describedby'))), 160), line(e.title, 120), isText(e) ? line(attr(e, 'placeholder') || attr(e, 'aria-placeholder') || attr(e, 'data-placeholder'), 120) : ''];
  if (e.type === 'file') said.push('takes files');
  if (e.type in written && e.tagName === 'INPUT') said.push(`as ${written[e.type]}`);
  if (kind === 'Slider' || kind === 'Number') { const [a, b] = [attr(e, 'min') ?? attr(e, 'aria-valuemin'), attr(e, 'max') ?? attr(e, 'aria-valuemax')]; if (a && b) said.push(`${a} to ${b}`); }
  if (!name) said.push(madeAs(e));
  return [...new Set(said.filter(s => s && s !== name))].join('; ');
};
const choicesOf = e => {
  const all = e.tagName === 'SELECT' ? [...e.options].filter(o => !o.disabled).map(o => o.text) : e.list ? [...e.list.options].map(o => o.label || o.value) : null;
  return all ? [all.length, ...all.slice(0, 40).map(s => line(s, 60))] : 0;
};
const leadsTo = e => e.tagName === 'A' && e.href && !e.href.startsWith('javascript:') ? cut(e.href, 1000) : '';
// [how it follows, kind, number, name, flags, value, hint, address, wants, choices, heading, depth]
const told = (e, kind, follows, level, seen) => {
  const name = nameOf(e), flags = flagsOf(e, kind);
  const it = [follows, kind, numberOf(e), name, flags | (seen ? SEEN : 0) | (e === active() ? KEYS : 0), flags & SECRET ? null : valueOf(e, kind), hintOf(e, name, kind), leadsTo(e), line(attr(e, 'autocomplete'), 60), choicesOf(e), level, kind === 'TreeItem' || kind === 'Item' ? +attr(e, 'aria-level') || 0 : 0, flags & SECRET ? '' : idOf(e)];
  while (it.length > 5 && !it.at(-1) && !(it.length === 6 && it[5] === '')) it.pop();
  return it;
};
const idOf = e => isText(e) ? line(e.id || attr(e, 'name'), 80) : '';
const active = () => {
  let e = own(document, 'activeElement');
  for (;;) {
    let inner = null;
    try { const d = e?.tagName === 'IFRAME' || e?.tagName === 'FRAME' ? inside(e) : null; inner = shadowOf(e ?? document.body)?.activeElement ?? (d && own(d, 'activeElement')); } catch { }
    if (!inner || inner === e) return e && e !== e.ownerDocument.body && e !== e.ownerDocument.documentElement ? e : null;
    e = inner;
  }
};

// ---- where things are

// Where the corner of the frame it stands in lies in the root.
const cornerOf = e => { let [x, y] = [0, 0]; try { for (let w = e.ownerDocument.defaultView; w && w !== self; w = w.parent) { const f = w.frameElement; if (!f) break; const b = f.getBoundingClientRect(); x += b.left + f.clientLeft; y += b.top + f.clientTop; } } catch { } return [x, y]; };
const boxOf = e => { const b = [...e.getClientRects()].find(r => r.width > 1 && r.height > 1) ?? e.getBoundingClientRect(), [x, y] = cornerOf(e); return { left: b.left + x, top: b.top + y, right: b.right + x, bottom: b.bottom + y, width: b.width, height: b.height }; };
const topAt = (x, y, doc = document) => {
  let e = doc.elementFromPoint(x, y);
  for (;;) {
    const s = e && shadowOf(e), inner = s?.elementFromPoint?.(x, y);
    if (inner && inner !== e) { e = inner; continue; }
    if (e?.tagName === 'IFRAME' || e?.tagName === 'FRAME') { const d = inside(e); if (d) { const b = e.getBoundingClientRect(); return topAt(x - b.left - e.clientLeft, y - b.top - e.clientTop, d) ?? e; } }
    return e;
  }
};
// Nothing of it can be seen. What only comes up when one scrolls there has its place in the page already.
const isClear = (style, b) => style.opacity < 0.05 && (/absolute|fixed/.test(style.position) || !!b && b.top < innerHeight);
// What is kept from a screen reader is seen all the same. When it stands there twice, once for the eye and once for the ear, the second
// is the better text: "Price 135 kr" and not "135 00 kr".
const spoken = e => {
  for (const k of parentOf(e)?.children ?? []) if (k !== e && attr(k, 'aria-hidden') !== 'true') { const b = k.getBoundingClientRect(); if ((b.width <= 1 || b.height <= 1 || b.right + scrollX <= 0) && k.checkVisibility()) { const s = line(k.textContent, 300); if (s) return s; } }
  return null;
};
// A picture out of a font: its letters are no text.
const isDrawn = e => !!e.textContent.trim() && !line(iconless(e, e.textContent));
const isShown = e => e.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true });
// Many pages draw a tick box or a list of their own and lay the real one over it, or beside it, where nobody sees it.
const standIn = e => {
  if (!['SELECT', 'INPUT'].includes(e.tagName)) return null;
  const b = e.getBoundingClientRect();
  if (isShown(e) && b.width > 1 && b.height > 1) return null;
  if (!e.checkVisibility() && e.type !== 'file') return null;
  if (!['checkbox', 'radio', 'file'].includes(e.type) && e.tagName !== 'SELECT') return null;
  const l = labels(e).find(l => isShown(l) && l.getBoundingClientRect().height > 1);
  return l ?? (b.width > 7 && b.height > 7 && above(e) && isShown(above(e)) ? e : null);
};

// ---- reading

const layerNames = 'dialog[open],[role=dialog],[role=alertdialog],[aria-modal=true]';
// What lies over all of the page and has to be dealt with first, or null.
const layerOver = () => {
  const real = [...document.querySelectorAll('dialog:modal,[aria-modal=true]')].filter(d => { const b = d.getBoundingClientRect(); return b.width > 20 && b.height > 20 && isShown(d); }).at(-1);
  if (real) return real;
  // One that does not say so: whatever is touched, near the corners and in the middle, it is this that is touched.
  let one = null;
  for (const [x, y] of [[.5, .5], [.03, .05], [.97, .05], [.03, .95], [.97, .95], [.5, .97]]) {
    let e = document.elementFromPoint(innerWidth * x, innerHeight * y), layer = null;
    for (; e && e !== document.body; e = above(e)) { const s = styleOf(e); if (s.position === 'fixed') layer = e; }
    if (!layer) return null;
    // A dark sheet and the box that lies on it are often beside each other.
    if (one && one !== layer && parentOf(one) !== parentOf(layer)) return null;
    if (!one || !line(one.innerText) && line(layer.innerText)) one = layer;
  }
  // A sheet with nothing on it: what is meant is the box that lies over it.
  if (one && !line(one.innerText)) {
    let box = null;
    for (let u = one; u && u !== document.documentElement; u = above(u)) for (const k of (u.parentElement ?? u).children) {
      if (k === one || k === u || !/fixed|absolute/.test(styleOf(k).position) || !isShown(k) || !line(k.innerText)) continue;
      const b = k.getBoundingClientRect(), x = (Math.max(b.left, 0) + Math.min(b.right, innerWidth)) / 2, y = (Math.max(b.top, 0) + Math.min(b.bottom, innerHeight)) / 2, top = topAt(x, y);
      if (top && holds(k, top)) box = k;
    }
    one = box;
  }
  if (!one || !document.querySelector(usable)) return null;
  // A page that is one single layer has nothing under it.
  const under = [...document.querySelectorAll(usable)].slice(0, 400).some(e => !holds(one, e) && !styleOfAbove(e, 'fixed') && isShown(e));
  return under ? one : null;
};
const styleOfAbove = (e, position) => { for (; e; e = above(e)) if (e.nodeType === 1 && styleOf(e).position === position) return true; return false; };

const LINE = 0, SPACE = 1, BESIDE = 2;
W.look = (mostNodes, mostMs, mostLetters) => {
  const out = [], began = performance.now(), high = innerHeight, wide = innerWidth;
  const sx = scrollX, sy = scrollY, fullWide = Math.max(wide, document.documentElement?.scrollWidth ?? 0), fullHigh = Math.max(high, document.documentElement?.scrollHeight ?? 0);
  let nodes = 0, letters = 0, isWhole = true, text = '', textBox = null, textSeen = false, isNew = true, lastBox = null, asks = 0;
  const layers = [];
  // Of a page without an end only what lies near the screen is read.
  const isHuge = document.getElementsByTagName('*').length > mostNodes, range = isHuge ? high * 3 : Infinity;
  const seen = b => b.bottom > 0 && b.top < high && b.right > 0 && b.left < wide;
  const follows = b => {
    const how = !isNew ? SPACE : lastBox && b && (b.left >= lastBox.right - 3 || b.right <= lastBox.left + 3) && Math.min(b.bottom, lastBox.bottom) - Math.max(b.top, lastBox.top) > 0.5 * Math.min(b.bottom - b.top, lastBox.bottom - lastBox.top) ? BESIDE : LINE;
    isNew = false;
    if (b) lastBox = b;
    return how;
  };
  const put = it => { letters += (it[3]?.length ?? 0) + (it[5]?.length ?? 0) + 8; out.push(it); if (letters > mostLetters) isWhole = false; };
  const flush = level => {
    const s = line(text, 4000);
    text = '';
    if (/[\p{L}\p{N}\p{S}]/u.test(s)) put(level ? [follows(textBox), 'Header', 0, s, textSeen ? SEEN : 0, null, '', '', '', 0, level] : [follows(textBox), 'Text', 0, s, textSeen ? SEEN : 0]);
  };
  const isOver = () => !isWhole || nodes++ % 64 === 0 && performance.now() - began > mostMs && !(isWhole = false);

  // c: what is known from above: {x, y} the corner of its frame, clip, hand (the pointer is one already), level of the heading, block (its box), label (its text is the name of a field)
  const walk = (node, c) => {
    if (isOver()) return;
    if (node.nodeType === 3) {
      if (c.label || c.hidden) return;
      const s = node.data;
      if (!s.trim()) { if (text) text += ' '; return; }
      if (!text) { textBox = c.block; textSeen = c.seen; }
      text += s;
      return;
    }
    if (node.nodeType !== 1 || skipped.has(node.tagName)) return;
    const tag = node.tagName;
    if (tag === 'BR') { if (text) { flush(c.level); isNew = true; } return; }
    const style = styleOf(node), display = style.display;
    if (display === 'none') { if (tag === 'INPUT' && node.type === 'file') file(node, c); return; }
    const isInline = display.startsWith('inline') && display === 'inline', isNone = display === 'contents';
    const r = node.getBoundingClientRect(), b = { left: r.left + c.x, top: r.top + c.y, right: r.right + c.x, bottom: r.bottom + c.y, width: r.width, height: r.height };
    const has = b.width > 0 && b.height > 0, position = style.position;
    if (position === 'fixed' || position === 'sticky') { if (has && !c.frame) layers.push(node); }
    let clip = position === 'fixed' || position === 'absolute' && !c.clipStands ? null : c.clip, clipStands = c.clipStands;
    if (has && !isNone) {
      // Nobody can scroll to what lies left of or above the page, or right of all there is.
      if (b.right + sx <= 0 || b.bottom + sy <= 0 || b.left + sx >= fullWide + 2) return;
      if (clip && (b.right <= clip.left || b.left >= clip.right || b.bottom <= clip.top || b.top >= clip.bottom)) return;
      if (isHuge && (b.bottom < -range || b.top > high + range) && tag !== 'BODY' && tag !== 'HTML') { c.left.n++; return; }
    }
    const isClipped = style.overflowX !== 'visible' || style.overflowY !== 'visible';
    if (isClipped && !isNone && (b.width <= 1 || b.height <= 1) && !(tag === 'HTML' || tag === 'BODY') && !standIn(node)) return;
    const isUnseen = isClear(style, b);
    const kind = kindOf(node, style, c.hand);
    if (kind) {
      if (use(node, kind, style, b, c, isInline, isUnseen)) return;
    }
    if (isUnseen) { for (const k of node.querySelectorAll?.('input,select') ?? []) if (standIn(k)) one(k, c); return; }
    if (attr(node, 'aria-hidden') === 'true' && !node.querySelector(usable)) {
      if (isDrawn(node)) return;
      const s = spoken(node);
      if (s !== null) { if (c.label) return; if (!text) { textBox = c.block; textSeen = c.seen; } text += ` ${s} `; return; }
    }

    if (tag === 'IFRAME' || tag === 'FRAME') return frame(node, b, c);
    if (tag === 'IMG' || tag === 'svg' || tag === 'CANVAS' || tag === 'VIDEO' || role(node) === 'img') return picture(node, tag, b, c);
    if (tag === 'PROGRESS' || tag === 'METER' || role(node) === 'progressbar') { flush(c.level); isNew = true; put([follows(b), 'Progress', 0, nameOf(node), seen(b) ? SEEN : 0, tag === 'PROGRESS' && node.position >= 0 ? `${Math.round(node.position * 100)} %` : attr(node, 'aria-valuetext') || attr(node, 'aria-valuenow') || '']); isNew = true; return; }

    const isBlock = !isInline && !isNone, level = /^H[1-6]$/.test(tag) ? +tag[1] : role(node) === 'heading' ? +attr(node, 'aria-level') || 2 : c.level;
    const scrolls = has && (style.overflowY === 'auto' || style.overflowY === 'scroll' || style.overflowX === 'auto' || style.overflowX === 'scroll') && tag !== 'HTML' && tag !== 'BODY';
    if (isClipped && !scrolls && has && tag !== 'HTML' && tag !== 'BODY') { clip = clip ? { left: Math.max(clip.left, b.left), top: Math.max(clip.top, b.top), right: Math.min(clip.right, b.right), bottom: Math.min(clip.bottom, b.bottom) } : b; clipStands = position !== 'static'; }
    if (scrolls) { clip = null; }
    if (isBlock) { flush(c.level); isNew = true; }
    // What a label says is told as the name of its field.
    const names = tag === 'LABEL' && node.control && (isShown(node.control) || standIn(node.control)) && !node.querySelector('a[href],button');
    const next = { ...c, clip, clipStands, level, block: isBlock && has ? b : c.block, seen: isBlock && has ? seen(b) : c.seen, hand: style.cursor === 'pointer', hidden: style.visibility !== 'visible', label: c.label || names };
    const shadow = shadowOf(node);
    if (shadow) watch(shadow);
    else if (tag.includes('-') && W.shut.length < 50 && !W.asked.has(node)) W.shut.push(node);
    const kids = kidsOf(node);
    if (isHuge && kids.length > 300) near(kids, next); else for (const k of kids) { walk(k, next); if (!isWhole) break; }
    if (isBlock) { flush(level); isNew = true; }
    if (scrolls) more(node, b);
  };

  // Of a list with thousands of things only those near the screen are looked for: they lie in order.
  const near = (kids, c) => {
    const place = i => { for (; i < kids.length; i++) if (kids[i].nodeType === 1) { const r = kids[i].getBoundingClientRect(); if (r.height) return [r.top + c.y, r.bottom + c.y]; } return [Infinity, Infinity]; };
    let [a, z] = [0, kids.length];
    while (a < z) { const m = (a + z) >> 1; if (place(m)[1] < -range) a = m + 1; else z = m; }
    if (a) c.left.n++;
    let far = 0;
    for (let i = Math.max(0, a - 2); i < kids.length && isWhole; i++) { const had = out.length; walk(kids[i], c); if (kids[i].nodeType !== 1 || out.length !== had) far = 0; else if (++far > 40 && place(i)[0] > high + range) { c.left.n++; break; } }
  };
  // The rest of a part that scrolls by itself is reached by scrolling there.
  const more = (node, b) => {
    const [down, across] = [node.scrollHeight - node.clientHeight, node.scrollWidth - node.clientWidth];
    if (!(down > 40 && node.clientHeight > 40) && !(across > 80 && node.clientWidth > 80)) return;
    const isDown = down > 40, all = isDown ? Math.ceil(node.scrollHeight / node.clientHeight) : Math.ceil(node.scrollWidth / node.clientWidth), here = isDown ? Math.round(node.scrollTop / node.clientHeight) + 1 : Math.round(node.scrollLeft / node.clientWidth) + 1;
    put([follows(b), 'Pane', numberOf(node), line(attr(node, 'aria-label') || byIds(node, attr(node, 'aria-labelledby')), 80), seen(b) ? SEEN : 0, null, `scrolls ${isDown ? 'down' : 'sideways'}, screen ${here} of ${all}`]);
    isNew = true;
  };
  const file = (node, c) => { if (standIn(node)) one(node, c); };
  const one = (node, c) => { const kind = kindOf(node, null, true); if (kind) { flush(c.level); const b = boxOf(standIn(node) ?? node); put(told(node, kind, follows(b), c.level, seen(b))); } };

  const use = (node, kind, style, b, c, isInline, isUnseen) => {
    const tag = node.tagName, isNative = ['SELECT', 'INPUT', 'TEXTAREA'].includes(tag);
    const stand = isNative ? standIn(node) : null;
    if (!stand && (isUnseen || style.visibility !== 'visible' || !(b.width > 1 && b.height > 1) && !(tag === 'A' && node.childElementCount))) return isNative || !node.childElementCount;
    const has = node.childElementCount && !isNative && !node.isContentEditable ? [...node.querySelectorAll(usable)] : [];
    // A list that is made of something else than the browser's own is not a control but holds some, and so does a card that can be pressed and has buttons in it.
    if (has.length && !['A', 'BUTTON', 'SUMMARY'].includes(tag) && !['TreeItem', 'MenuItem', 'Dropdown', 'Tab', 'Item'].includes(kind)) return false;
    // A sheet that closes something when it is pressed is not for reading.
    if (kind === 'Button' && !kinds[role(node)] && !['BUTTON', 'INPUT', 'SUMMARY', 'A'].includes(tag)) {
      if (!node.childNodes.length && b.width * b.height > wide * high / 6) return true;
      if ((node.textContent?.length ?? 0) > 400) return false;
    }
    if (tag === 'A' && !(b.width > 1 && b.height > 1)) { const in1 = [...node.children].some(k => { const r = k.getBoundingClientRect(); return r.width > 1 && r.height > 1; }); if (!in1) return true; }
    flush(c.level);
    // A word in the middle of a line, or something that stands by itself.
    const isAlone = !isInline && style.display !== 'inline-block' && style.display !== 'inline-flex';
    if (isAlone) isNew = true;
    const box = stand && stand !== node ? boxOf(stand) : b;
    put(told(node, kind, follows(box), c.level, seen(box)));
    if (isAlone) isNew = true;
    for (const k of has) if (!has.some(o => o !== k && holds(o, k))) { isNew = true; walk(k, { ...c, label: true, hand: true, level: 0, block: b }); }
    return true;
  };

  const picture = (node, tag, b, c) => {
    const name = line(attr(node, 'aria-label') || (tag === 'IMG' ? node.alt : tag === 'svg' ? svgTitle(node) : nameOf(node)), 160);
    const isFilm = tag === 'CANVAS' || tag === 'VIDEO';
    // One that has not come shows its words instead.
    if (c.label || !(name && tag === 'IMG' && node.complete && !node.naturalWidth) && (b.width < (isFilm ? 100 : 24) || b.height < (isFilm ? 60 : 24)) || !name && !isFilm) return;
    flush(c.level);
    put([follows(b), 'Image', isFilm ? numberOf(node) : 0, name, seen(b) ? SEEN : 0, null, isFilm ? tag.toLowerCase() : '']);
  };
  const frame = (node, b, c) => {
    // Ones that cannot be seen are for counting visitors.
    if (b.width < 30 || b.height < 20 || c.depth > 4) return;
    flush(c.level);
    isNew = true;
    let doc = null;
    try { doc = node.contentDocument; } catch { }
    if (doc) {
      const body = inside(node) && (own(doc, 'body') ?? doc.documentElement);
      // Whether it is to be told at all is judged in private.rs.
      out.push([LINE, 'page', 0, line(own(doc, 'title')), 0, '', '', doc.URL]);
      if (body) walk(body, { ...c, x: b.left + node.clientLeft, y: b.top + node.clientTop, clip: null, block: b, frame: true, hand: false, depth: (c.depth ?? 0) + 1, address: doc.URL });
      flush(0);
      out.push([LINE, 'end']);
    } else {
      put([follows(b), 'frame', 0, line(node.title || node.name, 80), seen(b) ? SEEN : 0, pathOf(node.contentWindow), '', cut(node.src, 300)]);
    }
    isNew = true;
  };

  const top = self === self.top ? layerOver() : null, body = own(document, 'body') ?? document.documentElement;
  const c = { x: 0, y: 0, clip: null, clipStands: false, hand: false, level: 0, block: null, seen: true, label: false, hidden: false, frame: false, depth: 0, left: { n: 0 } };
  W.shut = [];
  const lacks = W.lacks;
  W.lacks = null;
  if (top) walk(top, c);
  else if (body) walk(body, c);
  flush(0);
  if (c.left.n) isWhole = false;
  return JSON.stringify({ ...where(), path: pathOf(self), items: out, whole: isWhole, screen: Math.floor((sy + high / 2) / high) + 1, screens: Math.max(1, Math.ceil(fullHigh / high)), layer: top ? line(nameOfLayer(top), 120) || 'without a name' : null, asks: asksOf(layers, top, out), lacks, changes: W.count(), shut: W.shut.length, status: performance.getEntriesByType('navigation')[0]?.responseStatus ?? 0, took: +(performance.now() - began).toFixed(1) });
};
const nameOfLayer = e => { const d = e.matches(layerNames) ? e : e.querySelector(layerNames) ?? e; return line(byIds(d, attr(d, 'aria-labelledby')) || attr(d, 'aria-label')) || line(d.querySelector('h1,h2,h3,[role=heading]')?.innerText); };
const where = () => ({ title: line(own(document, 'title')), address: location.href });

const cookies = /cookie|kakor|consent|samtyck|evästee|einwillig|datenschutz|informasjonskaps|ciasteczk|süti|slapuk|küpsis|sīkdat|galletas|testimoni/i, robots = /captcha|not a robot|are you human|you are human|human verification|unusual traffic|challenge-platform|just a moment|checking your browser/i;
// 1 a sign-in, 2 cookies, 4 whether one is a person.
const asksOf = (layers, top, out) => {
  let n = 0;
  const words = own(document, 'title') + ' ' + out.slice(0, 30).map(i => i[3]).join(' ').slice(0, 900);
  const secret = out.some(i => i[1] === 'Field' && i[4] & SECRET && !/cc-/.test(i[8] ?? '')), user = out.some(i => /username|webauthn/.test(i[8] ?? ''));
  const isDoor = /(^|[./_-])(log-?in|sign-?in|signin|logon|sso|auth|authorize|oauth2?|logga-?in|anmelden|accounts?|identity)([./_?-]|$)/i.test(location.hostname + location.pathname);
  const fields = out.filter(i => i[1] === 'Field').length, said = out.reduce((a, i) => a + (i[1] === 'Text' ? i[3].length : 0), 0);
  if ((secret || user || isDoor && fields) && fields < 7 && (isDoor || said < 1500)) n |= 1;
  for (const e of new Set([...layers, ...(top ? [top] : []), ...document.querySelectorAll('[id*=cookie i],[class*=cookie i],[id*=consent i],[class*=consent i]')])) {
    if (e === own(document, 'body') || e === document.documentElement || !isShown(e)) continue;
    // What holds all of the page is no question.
    const s = (e.textContent?.length ?? 0) < 60000 ? e.innerText ?? '' : '';
    if (s.length > 20 && s.length < 5000 && cookies.test(s) && e.querySelector('button,a,[role=button],input[type=button],input[type=submit]') && e.getBoundingClientRect().height > 30) { n |= 2; break; }
  }
  for (const f of document.querySelectorAll('iframe')) { const s = `${f.src} ${f.title}`, b = f.getBoundingClientRect(); if (b.width < 60 || b.height < 40 || !isShown(f)) continue; if (/captcha|challenges\.|arkose|funcaptcha/i.test(s) && (b.height > 150 || /checkbox|anchor|turnstile|challenges\./i.test(s))) n |= 4; if (/consent|cookie/i.test(s)) n |= 2; }
  if (robots.test(words) && said < 1500) n |= 4;
  if (self !== self.top && n === 0 && said < 3000 && cookies.test(words)) n |= 2;
  return n;
};

// ---- before something is done

const isIt = (e, top) => !!top && (holds(e, top) || holds(top, e) && !top.matches?.('body,html') && (top.contains(e) && (e.offsetWidth ?? 0) < 2 || top.tagName === 'LABEL') || labels(e).some(l => holds(l, top)));
const words = e => { const n = nameOf(e); return n || line(e.innerText, 60) || e.tagName.toLowerCase(); };
// Where it can be pressed, once it is there, usable, still, and nothing lies over it. Else why not.
W.ready = async (n, most, forKeys) => {
  const until = now() + most;
  let why = null, before = null, tries = 0, isMid = false;
  for (;; await later(tries < 5 ? 16 : 40)) {
    const e = at(n);
    if (!e) return { why: 'gone' };
    if (tries++ && now() > until) return why;
    if (flagsOf(e, '') & OFF) { why = { why: 'off' }; continue; }
    let on = standIn(e) ?? e;
    if (!isShown(on) && !(on === e && standIn(e)) && !forKeys) {
      // Some only come up when one gets there.
      if (tries === 1 && on.checkVisibility({ visibilityProperty: true })) on.scrollIntoView({ block: 'center', behavior: 'instant' });
      why = { why: 'unseen' };
      continue;
    }
    let b = boxOf(on);
    if (b.width < 1 || b.height < 1) { const k = [...on.children].find(k => k.getBoundingClientRect().height > 1); if (k) b = boxOf(on = k); else if (!forKeys) { why = { why: 'unseen' }; continue; } }
    if (b.top < 0 || b.left < 0 || b.bottom > innerHeight || b.right > innerWidth || tries === 1 && !insideAll(on)) { on.scrollIntoView({ block: b.height > innerHeight ? 'nearest' : 'center', inline: 'nearest', behavior: 'instant' }); b = boxOf(on); }
    // One that is on its way somewhere is waited for.
    const place = `${Math.round(b.left)},${Math.round(b.top)},${Math.round(b.width)}`;
    if (before !== place && (before !== null || moving())) { before = place; why = { why: 'moving' }; continue; }
    before = place;
    const [l, t, r, d] = [Math.max(b.left, 0), Math.max(b.top, 0), Math.min(b.right, innerWidth), Math.min(b.bottom, innerHeight)];
    // The middle, and when something small lies over that, somewhere else on it.
    let over = null;
    for (const [fx, fy] of [[.5, .5], [.25, .5], [.75, .5], [.5, .2], [.5, .8]]) {
      const x = l + (r - l) * fx, y = t + (d - t) * fy, top = r > l && d > t ? topAt(x, y) : null;
      if (isIt(on, top) || isIt(e, top)) return { x, y, name: nameOf(e), kind: kindOf(e, styleOf(e), false) ?? 'Text', secret: isSecret(e) };
      over ??= top;
    }
    if (forKeys) return { x: -1, y: -1, name: nameOf(e), secret: isSecret(e) };
    // It may only lie under a bar that stands still while the page moves.
    if (!isMid) { isMid = true; before = null; on.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' }); continue; }
    let by = over;
    for (let u = over; u && !u.matches?.('body,html'); u = above(u)) if (styleOf(u).position === 'fixed' || u.matches?.(layerNames)) by = u;
    why = { why: 'covered', by: by ? line(nameOfLayer(by) || words(by), 80) : '' };
  }
};
// Whether each part around it that scrolls shows it.
const insideAll = e => { const b = e.getBoundingClientRect(); for (let u = above(e); u; u = above(u)) { if (u.scrollHeight > u.clientHeight + 1 || u.scrollWidth > u.clientWidth + 1) { const p = u.getBoundingClientRect(); if (u !== document.documentElement && u !== document.body && (b.top < p.top - 1 || b.bottom > p.bottom + 1 || b.left < p.left - 1 || b.right > p.right + 1)) return false; } } return true; };
// Whether a press there would land on it, now that the pointer has come: something may have opened under it.
W.hits = (n, x, y) => { const e = at(n), top = topAt(x, y); return !!e && (isIt(e, top) || isIt(standIn(e) ?? e, top)); };
// The same asked of the page around, about a frame that is spoken to by itself.
const framed = path => { for (const e of everything()) if ((e.tagName === 'IFRAME' || e.tagName === 'FRAME') && pathOf(e.contentWindow) === path) return e; return null; };
// What is in a frame out of sight is not drawn, and cannot be asked what lies where.
W.showFrame = path => { const f = framed(path); if (!f) return false; const b = boxOf(f); if (b.top < 0 || b.left < 0 || b.bottom > innerHeight || b.right > innerWidth || !insideAll(f)) f.scrollIntoView({ block: b.height > innerHeight ? 'start' : 'center', inline: 'nearest', behavior: 'instant' }); return true; };
W.frameAt = async (path, x, y, show) => { let r; for (let i = 0; i < 25; i++) { r = frameAt(path, x, y, show); if (!r || r.on || r.by) break; await later(20); } return r; };
const frameAt = (path, x, y, show) => {
  const f = framed(path);
  if (!f) return null;
  let b = boxOf(f);
  const place = () => [b.left + f.clientLeft + x, b.top + f.clientTop + y];
  let [px, py] = place();
  if (show && (px < 0 || py < 0 || px >= innerWidth || py >= innerHeight)) { scrollBy({ left: px < 0 || px >= innerWidth ? px - innerWidth / 2 : 0, top: py < 0 || py >= innerHeight ? py - innerHeight / 2 : 0, behavior: 'instant' }); b = boxOf(f); [px, py] = place(); if (px < 0 || py < 0 || px >= innerWidth || py >= innerHeight) { f.scrollIntoView({ block: 'center', behavior: 'instant' }); b = boxOf(f); [px, py] = place(); } }
  const top = topAt(px, py);
  return { x: px, y: py, on: top === f, by: top && top !== f ? words(top) : '' };
};
// Which of the frames beside each other it is, from the outermost in: "0.2". That may be asked across sites, so it says which is which.
const pathOf = w => { const p = []; try { for (; w && w !== w.parent; w = w.parent) { let i = 0; while (i < w.parent.length && w.parent[i] !== w) i++; p.unshift(i); } } catch { } return p.join('.'); };

// ---- what is judged

const dialogOf = e => { for (let u = above(e); u; u = above(u)) if (u.matches(layerNames)) return u; return null; };
// What stands closest to it. In a dialog all of it counts, for the buttons often have a row of their own there.
const around = e => {
  const enough = nameOf(e).length + 12, end = own(e.ownerDocument, 'body'), dialog = dialogOf(e) ?? (self !== self.top ? end : null);
  let near = '';
  for (let u = above(e); u && !near; u = u === end || u === dialog ? null : above(u)) { const s = line(u.innerText, 600); if (s.length > enough || u === dialog || u.matches('form')) near = s; }
  const all = dialog ? line(dialog.innerText, 20000) : '';
  return all.length <= 2500 ? all || near : `${near} … ${all.slice(0, 300)} … ${all.slice(-300)}`;
};
const elementsOf = form => form ? [...Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, 'elements').get.call(form)] : [];
// The button that Enter presses. In a field of several lines it makes a new line instead.
const sends = e => {
  if (!isText(e) || e.tagName === 'TEXTAREA' || e.isContentEditable) return '';
  const b = elementsOf(e.form).find(b => (b.tagName === 'BUTTON' && b.type === 'submit' || b.tagName === 'INPUT' && ['submit', 'image'].includes(b.type)) && !b.disabled);
  return b ? nameOf(b) : '';
};
const about = e => { const kind = kindOf(e, styleOf(e), false) ?? 'Text', b = boxOf(standIn(e) ?? e), it = told(e, kind, 0, 0, b.bottom > 0 && b.top < innerHeight); if (kind === 'Text' && !it[3]) it[3] = line(e.innerText, 300); return { item: it, around: around(e), sends: sends(e) }; };
W.about = n => { const e = at(n); return e ? about(e) : null; };
W.focused = () => { const e = active(); return !e ? null : e.tagName === 'IFRAME' || e.tagName === 'FRAME' ? { frame: W.kept?.length ? 'kept' : pathOf(e.contentWindow) } : about(e); };

// Everything there is, also in shadow roots and frames, in order.
function* everything(doc = document) {
  for (const e of doc.querySelectorAll('*')) {
    yield e;
    const s = shadowOf(e);
    if (s) yield* everything(s);
    if (e.tagName === 'IFRAME' || e.tagName === 'FRAME') { const d = inside(e); if (d) yield* everything(d); }
  }
}
// By CSS, or by words that stand somewhere and are no control: the innermost thing that says just that.
W.search = (what, isCss) => {
  const found = [];
  if (isCss) {
    try { document.createElement('i').matches(what); } catch { return null; }
    for (const e of everything()) if (e.matches(what) && e.checkVisibility()) { found.push(e); if (found.length > 20) break; }
  } else {
    const plain = s => line(s, 400).toLowerCase().replace(/[’‘`]/g, "'").replace(/[“”„]/g, '"').replace(/[–—]/g, '-').replace(/[.:*\s…]+$/, ''), said = plain(what), all = [];
    if (!said) return [];
    for (const e of everything()) {
      if (skipped.has(e.tagName) || e.childElementCount > 12 || (e.textContent?.length ?? 0) > said.length * 3 + 200) continue;
      // Asked in the quick way first.
      if (!plain(e.textContent ?? '').startsWith(said) && !(e.childElementCount && plain(e.textContent).includes(said))) continue;
      const s = plain(e.innerText ?? '');
      if (!s.startsWith(said) || !isShown(e)) continue;
      if (s === said) found.push(e); else if (!/[\p{L}\p{N}]/u.test(s[said.length] ?? '')) all.push(e);
    }
    if (!found.length) found.push(...all);
  }
  // Nobody can get at what lies under a layer.
  const over = self === self.top ? layerOver() : null;
  const inner = (isCss ? found : found.filter(e => !found.some(o => o !== e && holds(e, o)))).filter(e => !over || holds(over, e));
  return inner.slice(0, 20).map(e => { const u = e.closest(usable); return about(!isCss && u && isShown(u) ? u : e); });
};
// Whether some text can be seen.
W.says = what => { const s = line(what, 400).toLowerCase(); for (const d of docs()) if (line(own(d, 'body')?.innerText, 5e6).toLowerCase().includes(s) || own(d, 'title').toLowerCase().includes(s)) return true; for (const e of everything()) { const r = shadowOf(e); if (r && [...r.children].some(k => line(k.innerText, 1e5).toLowerCase().includes(s))) return true; } return false; };
const docs = () => { const all = [document]; for (const f of document.querySelectorAll('iframe,frame')) { const d = inside(f); if (d) all.push(d); } return all; };

// ---- setting

const tell = (e, ...what) => { for (const w of what) e.dispatchEvent(new Event(w, { bubbles: true, composed: w === 'input' })); };
const put = (e, v) => { const of = e.tagName === 'TEXTAREA' ? HTMLTextAreaElement : e.tagName === 'SELECT' ? HTMLSelectElement : HTMLInputElement; Object.getOwnPropertyDescriptor(of.prototype, 'value').set.call(e, v); };
// What kind of setting it takes.
W.howSet = n => {
  const e = at(n);
  if (!e) return { how: 'gone' };
  const kind = kindOf(e, styleOf(e), false), flags = flagsOf(e, kind), r = role(e);
  const how = flags & SECRET ? 'secret' : flags & OFF ? 'off' : flags & FIXED ? 'fixed' : e.tagName === 'SELECT' ? 'select' : e.type === 'file' ? 'file' : e.tagName === 'INPUT' && e.type in written ? 'date' : e.type === 'range' ? 'range' : e.type === 'color' ? 'color' :
    ['Checkbox', 'Radio', 'Switch'].includes(kind) || attr(e, 'aria-pressed') ? 'tick' : e.isContentEditable ? 'editor' : isText(e) ? (r === 'combobox' || attr(e, 'aria-autocomplete') || attr(e, 'aria-haspopup') === 'listbox' ? 'combo' : 'text') :
    kind === 'Slider' ? 'slider' : kind === 'Number' ? 'slider' : kind === 'Dropdown' || attr(e, 'aria-haspopup') === 'listbox' ? 'drop' : e.querySelector('input:not([type=hidden]):not([type=checkbox]):not([type=radio]),textarea') ? 'inner' : 'none';
  return { how, name: nameOf(e), kind, value: flags & SECRET ? null : valueOf(e, kind, 5000), ticked: !!(flags & TICKED), like: written[e.type] ?? '', placeholder: attr(e, 'placeholder') ?? '', lines: e.tagName === 'TEXTAREA' || e.isContentEditable, inner: how === 'inner' ? numberOf(e.querySelector('input:not([type=hidden]):not([type=checkbox]):not([type=radio]),textarea')) : 0, search: e.type === 'search' || r === 'searchbox' || attr(e, 'enterkeyhint') === 'search' || !!e.closest('form[role=search],[role=search],search'), has: isText(e) && !(flags & SECRET) && !!(e.isContentEditable ? e.innerText.trim() : e.value) };
};
W.value = n => { const e = at(n); if (!e) return null; const k = kindOf(e, styleOf(e), false); return isSecret(e) ? null : { value: valueOf(e, k, 5000), ticked: !!(flagsOf(e, k) & TICKED), bad: e.matches(':user-invalid') ? line(e.validationMessage, 160) : '' }; };
W.select = n => {
  const e = at(n);
  if (!e) return false;
  e.focus({ preventScroll: true });
  if (e.isContentEditable) { const s = e.ownerDocument.defaultView.getSelection(); s.selectAllChildren(e); } else e.select?.();
  return active() === e || holds(e, active());
};
const same = s => line(s).toLowerCase();
W.pick = (n, wanted) => {
  const e = at(n);
  if (!e) return { why: 'gone' };
  const all = [...e.options].filter(o => !o.disabled), names = e.multiple ? wanted.split(/\s*[,;]\s*/) : [wanted], picked = [];
  for (const w of names) {
    const starts = all.filter(o => same(o.text).startsWith(same(w)) && !/[\p{L}\p{N}]/u.test(same(o.text)[same(w).length] ?? ''));
    const o = all.find(o => same(o.text) === same(w)) ?? all.find(o => o.value === w || o.label && same(o.label) === same(w)) ?? (starts.length === 1 ? starts[0] : null);
    if (!o) return { why: starts.length ? 'several' : 'none', choices: (starts.length ? starts : all).slice(0, 40).map(o => line(o.text, 60)), all: all.length };
    picked.push(o);
  }
  if (all.every(o => o.selected === picked.includes(o))) return { chosen: valueOf(e, 'Dropdown'), same: true };
  e.focus({ preventScroll: true });
  if (e.multiple) for (const o of e.options) o.selected = picked.includes(o); else { put(e, picked[0].value); picked[0].selected = true; }
  tell(e, 'input', 'change');
  return { chosen: valueOf(e, 'Dropdown') };
};
W.put = (n, v) => {
  const e = at(n);
  if (!e) return { why: 'gone' };
  const before = e.value;
  // So much of the way.
  if (e.type === 'range' && v.endsWith('%')) v = String((+e.min || 0) + ((e.max === '' ? 100 : +e.max) - (+e.min || 0)) * parseFloat(v) / 100);
  put(e, v);
  if (v && !e.value) { put(e, before); return { why: 'not taken' }; }
  if (e.value !== before) tell(e, 'input', 'change');
  return { value: e.value };
};
// As if it had been pasted, without the clipboard: for editors that take several lines that way.
W.paste = (n, v) => { const e = at(n); if (!e) return false; const d = new DataTransfer(); d.setData('text/plain', v); const w = W.changes; return !(active() ?? e).dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true, composed: true })) || W.changes !== w; };
// The choices that have come up for it: those it names itself, else those on top that were not there before.
const rootsOf = () => document.getElementsByTagName('*').length > 20000 ? [document] : [document, ...[...everything()].map(shadowOf).filter(Boolean)];
const choicesIn = lists => { const all = []; for (const l of lists) for (const o of l.querySelectorAll('[role=option],[role=menuitem],[role=menuitemradio],[role=menuitemcheckbox],[role=treeitem]')) if (isShown(o) && o.getBoundingClientRect().height > 1 && !o.closest('select')) all.push(o); return all; };
W.options = n => {
  const e = at(n), all = [], ids = `${attr(e ?? document.body, 'aria-controls') ?? ''} ${attr(e ?? document.body, 'aria-owns') ?? ''}`.split(/\s+/).filter(Boolean);
  const lists = ids.map(id => e.getRootNode().getElementById?.(id) ?? document.getElementById(id)).filter(l => l && isShown(l));
  if (lists.length) all.push(...choicesIn(lists));
  else { const here = choicesIn(rootsOf()), news = here.filter(o => !W.had?.has(o)); all.push(...(news.length || ids.length ? news : here)); }
  if (!all.length) for (const l of lists) for (const o of l.querySelectorAll('li,button,a,div')) if (isShown(o) && !o.childElementCount && o.innerText?.trim()) all.push(o);
  return all.slice(0, 200).map(o => [numberOf(o), nameOf(o) || line(o.innerText, 120), yes(o, 'aria-disabled') ? 1 : 0]);
};
W.scroll = (n, screens, isTo) => {
  let e = n ? at(n) : null;
  if (n && !e) return { why: 'gone' };
  if (e && isTo) { e.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' }); return { moved: true, at: Math.floor((scrollY + innerHeight / 2) / innerHeight) + 1 }; }
  const can = u => u.scrollHeight > u.clientHeight + 4 && /auto|scroll/.test(styleOf(u).overflowY);
  while (e && !can(e)) e = above(e);
  // A page that keeps still while a part of it fills the screen and scrolls.
  const page = document.scrollingElement ?? document.documentElement;
  if (!e && page.scrollHeight <= innerHeight + 4) { for (let u = topAt(innerWidth / 2, innerHeight / 2); u; u = above(u)) if (can(u)) { e = u; break; } e ??= [...document.querySelectorAll('*')].filter(can).sort((a, b) => b.clientHeight * b.clientWidth - a.clientHeight * a.clientWidth)[0]; }
  e ??= page;
  const high = e === page ? innerHeight : e.clientHeight, was = e.scrollTop;
  e.scrollBy({ top: Math.abs(screens) > 900 ? Math.sign(screens) * 1e9 : screens * high * 0.85, behavior: 'instant' });
  return { moved: e.scrollTop !== was, at: Math.round(e.scrollTop / high) + 1, all: Math.max(1, Math.ceil(e.scrollHeight / high)), left: e.scrollHeight - e.scrollTop - high > 4 };
};
W.element = n => at(n);
W.placeOf = n => { const e = at(n); if (!e) return null; const b = boxOf(standIn(e) ?? e); return { x: (Math.max(b.left, 0) + Math.min(b.right, innerWidth)) / 2, y: (Math.max(b.top, 0) + Math.min(b.bottom, innerHeight)) / 2 }; };
W.focus = n => { const e = at(n); if (e && active() !== e && !holds(e, active())) e.focus({ preventScroll: true }); return !!e; };
W.takesFiles = n => { const e = at(n); return e?.tagName === 'INPUT' && e.type === 'file' ? e.multiple ? 2 : 1 : 0; };
// Further down in a list that has come up: whether there was more.
W.further = n => { let u = at(n); while (u && !(u.scrollHeight > u.clientHeight + 4 && /auto|scroll/.test(styleOf(u).overflowY))) u = above(u); if (!u || u === document.documentElement || u === document.body) return false; const was = u.scrollTop; u.scrollBy({ top: u.clientHeight * 0.8, behavior: 'instant' }); return u.scrollTop > was; };
W.shutHosts = () => { for (const h of W.shut) W.asked.add(h); return W.shut; };
W.adopt = (host, shadow) => { (W.closed ??= new WeakMap()).set(host, shadow); watch(shadow); };
// Nobody is to read a card number off a picture.
W.hide = (on, also) => { if (!on) { for (const [e, was] of W.hid ?? []) e.style.webkitTextSecurity = was; W.hid = null; return; } W.hid = []; const all = new Set(also.map(at).filter(Boolean)); for (const e of everything()) if (e.tagName === 'INPUT' && e.type !== 'password' && (all.has(e) || isSecret(e))) { W.hid.push([e, e.style.webkitTextSecurity]); e.style.webkitTextSecurity = 'disc'; } };

// ---- the main text

// The page as plain HTML of what can be seen, for main_text.rs, which knows what of it matters.
W.source = most => {
  let s = '';
  const esc = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;'), quote = t => esc(t).replace(/"/g, '&quot;');
  const keep = ['id', 'class', 'role', 'href', 'alt', 'aria-label', 'colspan', 'title', 'datetime', 'aria-level'];
  const go = node => {
    if (s.length > most) return;
    if (node.nodeType === 3) { s += esc(node.data); return; }
    if (node.nodeType !== 1 || skipped.has(node.tagName) && !/^(RT|RP|WBR)$/.test(node.tagName) || node.tagName === 'svg') return;
    const tag = node.tagName.toLowerCase();
    if (tag === 'br' || tag === 'hr') { s += `<${tag}>`; return; }
    if (tag === 'iframe') { const d = inside(node), b = node.getBoundingClientRect(); if (d && b.width > 200 && b.height > 100) { s += '<section>'; go(own(d, 'body')); s += '</section>'; } return; }
    if (!node.checkVisibility({ visibilityProperty: true }) || !node.checkVisibility({ opacityProperty: true }) && isClear(styleOf(node))) return;
    if (node.childNodes.length) { const b = node.getBoundingClientRect(); if (b.width <= 1 && b.height <= 1 && b.width + b.height > 0) return; }
    if (attr(node, 'aria-hidden') === 'true') { if (isDrawn(node)) return; const t = spoken(node); if (t !== null) { s += ` ${esc(t)} `; return; } }
    s += `<${tag}`;
    for (const a of keep) { const v = attr(node, a); if (v) s += ` ${a}="${quote(a === 'href' ? node.href?.toString() ?? v : a === 'class' ? v.slice(0, 200) : v)}"`; }
    s += '>';
    if (tag === 'img' || tag === 'input') return;
    for (const k of kidsOf(node)) go(k);
    s += `</${tag}>`;
  };
  if (document.documentElement) go(own(document, 'body') ?? document.documentElement);
  return { title: line(own(document, 'title')), address: location.href, html: s };
};
})();
