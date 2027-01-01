// A make-believe Windows for five tasks. No real window, file or program is touched.
// Time is counted, not waited for: every action costs a fixed number of milliseconds.
export class Stop extends Error { constructor(kind, text) { super(text); this.kind = kind; } }

const COST = { open: 900, click: 120, set: 90, keys: 60, see: 8, read: 12, all: 15, files: 25, rename: 2, com: 30, prop: 3 };

export function makeWorld(task, variant = {}) {
  const w = { now: 0, wins: [], log: [], said: [], asked: [], later: [], task, variant, calls: 0 };
  const el = (role, name, o = {}) => ({ role, name, value: '', enabled: true, visible: true, ...o });
  const win = (title, els, o = {}) => { const x = { title, els, ...o }; w.wins.push(x); return x; };
  const after = (ms, f) => w.later.push([w.now + ms, f]);
  const tick = ms => { const end = w.now + ms; w.later.sort((a, b) => a[0] - b[0]); while (w.later.length && w.later[0][0] <= end) { const [t, f] = w.later.shift(); w.now = t; f(); w.later.sort((a, b) => a[0] - b[0]); } w.now = end; };
  const close = x => { w.wins = w.wins.filter(y => y !== x); };

  if (task === 1) {
    const f = w.form = {};
    const main = win('Customers - NordBas', [
      el('edit', 'Company name'), el('edit', 'Org number'), el('edit', 'E-mail'),
      el('combobox', 'Country', { value: 'Sweden', opts: ['Sweden', 'Norway', 'Denmark', 'Finland', 'Germany'] }),
      el('combobox', 'Payment terms', { value: '30 days', opts: ['10 days', '30 days', '60 days'] }),
      el('checkbox', 'Newsletter', { value: false }),
      el('button', 'Save', { act: () => {
        for (const e of main.els) if (e.role !== 'button' && e.role !== 'text') f[e.name] = e.value;
        if (variant.exists) after(500, () => { const d = win('Customer exists', [
          el('text', 'This customer exists already.'),
          el('button', 'Open existing', { act: () => { w.outcome = 'opened'; close(d); } }),
          el('button', 'Create anyway', { act: () => { close(d); saved(); } })]); });
        else saved();
      } }), el('button', 'Cancel')]);
    const saved = () => after(700, () => { w.outcome = 'saved'; main.els.push(el('text', 'Saved as customer 10482')); });
  }
  if (task === 2) {
    const names = []; let seed = 7; const rnd = n => (seed = (seed * 48271) % 2147483647) % n;
    const exts = ['.JPG', '.jpg', '.jpeg', '.PNG', '.png', '.JPG', '.Jpeg'];
    for (let i = 0; i < 40; i++) { const day = 12 + rnd(4); names.push({ stem: 'IMG_' + (1000 + ((i * 17) % 40)), ext: exts[i % 7], taken: `2026-07-${day} ${String(7 + rnd(14)).padStart(2, '0')}:${String(rnd(60)).padStart(2, '0')}:${String(i).padStart(2, '0')}` }); }
    for (const [s, e] of [['MVI_2001', '.MOV'], ['notes', '.txt'], ['Thumbs', '.db']]) names.push({ stem: s, ext: e, taken: '2026-07-13 10:00:00' });
    w.fs = names.map((n, i) => ({ path: 'D:/Foto/Italien/' + n.stem + n.ext, name: n.stem + n.ext, stem: n.stem, ext: n.ext, taken: n.taken, modified: '2026-08-01 12:00:00', size: 3000000 + i }));
    w.orig = w.fs.map(x => ({ ...x }));
  }
  if (task === 3) {
    const rev = [410, 395, 452, 478, 512, 498, 530, 471, 555, 602, 587, 640].map(x => x * 1000);
    const mon = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
    if (variant.best !== undefined) [rev[11], rev[variant.best]] = [rev[variant.best], rev[11]];
    w.xl = makeExcel(w, mon, rev);
    win('Book1.xlsx - Excel', [el('tab', 'Home'), el('tab', 'Insert')]);
    w.best = mon[rev.indexOf(Math.max(...rev))]; w.bestv = Math.max(...rev);
  }
  if (task === 4) {
    const main = win('Inbox - Mail', [el('button', 'New mail'), el('list', 'Messages'),
      ...[['Maria Lind  Meeting on Thursday?  09:12'], ['Nordtel  Your invoice  08:40'], ['Johan Ek  Photos  Yesterday']].map(([n]) => el('item', n, { act: () => { w.sel = n; main.els.find(e => e.name === 'Message').value = 'Text of ' + n; } })),
      el('document', 'Message'), el('button', 'Reply', { act: () => { if (!w.sel) return; after(400, () => { w.replyTo = w.sel; main.els.push(el('edit', 'Message body'), el('button', 'Send', { act: () => { w.sent = { to: w.replyTo, text: main.els.find(e => e.name === 'Message body').value, okd: w.yes }; after(900, () => main.els.push(el('text', 'Sent'))); } })); }); } }),
      el('button', 'Forward')]);
  }
  if (task === 5) {
    const s = w.settings = { xmp: false, cache: '8' };
    const main = win('Fjord Photo Studio', []);
    const menu = (n, items) => el('menuitem', n, { act: () => { main.els = main.els.filter(e => !e.popup); for (const it of items) main.els.push(el('menuitem', it[0], { popup: true, act: () => { main.els = main.els.filter(e => !e.popup); it[1]?.(); } })); } });
    const opt = () => after(300, () => {
      if (w.wins.some(x => x.title === 'Options')) return;
      const tabs = { General: [el('checkbox', 'Check for updates', { value: true }), el('combobox', 'Language', { value: 'English', opts: ['English', 'Norsk'] })],
        Files: [el('checkbox', 'Write XMP sidecar files', { value: false }), el('edit', 'Backup folder', { value: 'D:/Backup' })],
        Performance: [el('edit', 'Memory cache (GB)', { value: '8' }), el('checkbox', 'Use graphics card', { value: true })] };
      const d = win('Options', []);
      const show = t => { d.els = [...Object.keys(tabs).map(n => el('tab', n, { act: () => show(n) })), ...tabs[t], el('button', 'OK', { act: () => { s.xmp = tabs.Files[0].value; s.cache = tabs.Performance[0].value; close(d); } }), el('button', 'Cancel', { act: () => close(d) })]; };
      show('General');
    });
    main.els = [menu('File', [['New library…'], ['Import…'], ['Exit']]), menu('Edit', [['Undo'], ['Copy settings']]), menu('View', [['Full screen']]), menu('Tools', [['Batch convert…'], ['Options…', opt]]), menu('Help', [['About']]), el('list', 'Library')];
    w.main = main;
  }

  // ---- finding things on the screen
  const norm = s => String(s).toLowerCase().replace(/[….:]+$/g, '').replace(/\s+/g, ' ').trim();
  const roles = ['button', 'edit', 'combobox', 'checkbox', 'item', 'menuitem', 'tab', 'text', 'list', 'document', 'window', 'menu item', 'check box', 'combo box', 'field', 'menu'];
  const roleOf = r => ({ 'menu item': 'menuitem', 'check box': 'checkbox', 'combo box': 'combobox', field: 'edit', menu: 'menuitem' }[r] || r);
  const everything = inn => { const inName = inn === undefined || inn === null ? null : norm(String(inn).replace(/^(window|list|dialog|box|menu|tab|menuitem) /i, '')); const hit = inName === null ? [] : w.wins.filter(x => norm(x.title).includes(inName)); const inside = inName !== null && !hit.length && w.wins.some(x => x.els.some(e => norm(e.name).includes(inName))); const ws = inName === null || inside ? [...w.wins].reverse() : hit; const r = []; for (const x of ws) { r.push({ role: 'window', name: x.title, win: x }); for (const e of x.els) if (e.visible) r.push(e); } return r; };
  const find = (t, o = {}) => {
    const list = everything(o.in);
    if (typeof t === 'number' || /^\d+$/.test(String(t))) { const n = +t; const flat = w.wins[0].els; return flat[n - 1]; }
    let role = null, name = String(t); const m = /^([a-z ]+?)\s+"?(.+?)"?$/i.exec(name);
    const tryFind = (role, name) => { const c = list.filter(e => !role || e.role === role); const whole = c.filter(e => norm(e.name) === norm(name)); const part = c.filter(e => variant.match === 'start' ? norm(e.name).startsWith(norm(name)) : norm(e.name).includes(norm(name))); const r = whole.length ? whole : part; return r[(o.nth || 1) - 1]; };
    if (m) for (const r of roles) if (name.toLowerCase().startsWith(r + ' ')) { const x = tryFind(roleOf(r), name.slice(r.length + 1).replace(/^"|"$/g, '')); if (x) return x; }
    if (roles.includes(name.toLowerCase())) { const x = list.filter(e => e.role === roleOf(name.toLowerCase()))[(o.nth || 1) - 1]; if (x) return x; }
    return tryFind(null, name);
  };
  const need = (t, o) => { const end = w.now + 10000; for (;;) { const e = find(t, o); if (e && e.enabled !== false) return e; if (w.now >= end) throw new Stop('missing', `"${typeof t === 'object' ? JSON.stringify(t) : t}" did not come`); tick(50); } };
  const settle = () => { if (!variant.settle || !w.dirty) return; w.dirty = false; const soon = w.later.filter(x => x[0] <= w.now + 600).map(x => x[0]); tick(soon.length ? Math.max(...soon) - w.now + 60 : 60); };
  const fix = v => v === undefined ? null : v;
  const log = (...a) => { w.log.push([Math.round(w.now), ...a]); w.calls++; if (w.calls > 5000) throw new Stop('loop', 'too many steps'); };

  // ---- the functions a program can call
  const api = {
    open: app => { log('open', app); w.dirty = true; tick(COST.open); return true; },
    click: (t, o = {}) => { const e = need(t, o || {}); log('click', e.name); tick(COST.click); if (e.role === 'checkbox') e.value = !e.value; if (e.role === 'item' || e.act) e.act?.(); w.dirty = true; return e.name; },
    set: (t, v) => { const e = need(t, {}); log('set', e.name, v); tick(COST.set);
      if (e.role === 'checkbox') { if (typeof v !== 'boolean') { if (/^(on|true|yes|1)$/i.test(String(v))) v = true; else if (/^(off|false|no|0)$/i.test(String(v))) v = false; else throw new Stop('value', `a check box takes true or false, not ${v}`); } e.value = v; }
      else if (e.role === 'combobox') { const c = e.opts.find(x => norm(x) === norm(v)) || e.opts.find(x => norm(x).includes(norm(v))); if (!c) throw new Stop('value', `no choice "${v}" in "${e.name}"`); e.value = c; }
      else if (e.role === 'edit' || e.role === 'document') e.value = String(v); else throw new Stop('value', `"${e.name}" is a ${e.role} and takes no text`); return true; },
    fill: o => { for (const k in o) api.set(/^\d+$/.test(k) ? +k : k, o[k]); return true; },
    keys: k => { log('keys', k); tick(COST.keys); if (/^(ctrl\+s)$/i.test(k) && w.xl) w.xl.saved = true; if (/^esc(ape)?$/i.test(k)) { const top = w.wins.at(-1); if (w.wins.length > 1) close(top); else if (w.main) w.main.els = w.main.els.filter(e => !e.popup); } return true; },
    see: (t, o) => { settle(); log('see', t); tick(COST.see); return [].concat(t).some(x => !!find(x, o || {})); },
    wait: (t, sec = 10) => { log('wait', t); const ts = [].concat(t); const end = w.now + sec * 1000; for (;;) { for (const x of ts) { const e = find(x, {}); if (e) return (variant.wait === 'target') ? x : e.name; } if (w.now >= end) return null; tick(50); } },
    read: (t, o) => { settle(); const e = need(t, o || {}); log('read', e.name); tick(COST.read); return e.role === 'text' || e.role === 'item' || e.role === 'button' ? e.name : fix(e.value); },
    all: r => { settle(); log('all', r); tick(COST.all); r = roleOf(String(r).toLowerCase()); return everything().filter(e => e.role === r).map(e => e.name); },
    files: p => { log('files', p); tick(COST.files); const q = String(p).replace(/\\/g, '/'); if (!w.fs) return []; if (!/^d:\/foto\/italien(\/|$)/i.test(q)) return []; const pat = q.replace(/^d:\/foto\/italien\/?/i, '') || '*'; const alts = []; const br = /\{([^}]+)\}/.exec(pat); if (br) for (const a of br[1].split(',')) alts.push(pat.replace(br[0], a)); else alts.push(pat); const re = alts.map(a => new RegExp('^' + a.replace(/\*\*\//g, '').replace(/[.+^$()|\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$', 'i')); return w.fs.filter(f => re.some(r => r.test(f.name))).map(f => ({ ...f })); },
    rename: (p, n) => { log('rename', p, n); tick(COST.rename); if (p && typeof p === 'object') p = p.path; const f = w.fs?.find(x => x.path.toLowerCase() === String(p).replace(/\\/g, '/').toLowerCase()); if (!f) throw new Stop('missing', `no file ${p}`); n = String(n).replace(/\\/g, '/').split('/').pop(); if (w.fs.some(x => x !== f && x.name.toLowerCase() === n.toLowerCase())) throw new Stop('exists', `${n} exists already`); f.name = n; f.path = 'D:/Foto/Italien/' + n; return f.path; },
    com: id => { log('com', id); tick(COST.com); if (!w.xl) throw new Stop('missing', `no program ${id}`); return w.xl; },
    check: (c, t) => { log('check', !!c, t); if (!c) throw new Stop('check', String(t)); return true; },
    ask: (q, ch = ['Yes', 'No']) => { ch = [].concat(ch); log('ask', q, ch); w.asked.push([q, ch]); const want = variant.answer ?? 0; const a = ch[Math.min(want, ch.length - 1)]; w.yes = want === 0; return a; },
    look: why => { settle(); log('look', why); throw new Stop('look', String(why)); },
    say: t => { log('say', t); w.said.push(String(t)); return true; },
  };
  return { w, api, tick };
}

// ---- the part of Excel's own object model that a chart needs
function makeExcel(w, mon, rev) {
  const cells = {}; cells.A1 = 'Month'; cells.B1 = 'Revenue'; mon.forEach((m, i) => { cells['A' + (i + 2)] = m; cells['B' + (i + 2)] = rev[i]; });
  const col = c => c.charCodeAt(0) - 64; const app = { saved: false, charts: [] };
  const strict = (name, o) => new Proxy(o, { get: (t, k) => { if (typeof k === 'symbol' || k === 'toJSON' || k === 'then' || k === 'constructor' || k === 'valueOf' || k === 'toString') return t[k]; if (!(k in t)) throw new Stop('com', `${name} has no ${String(k)} in the test world`); return t[k]; }, set: (t, k, v) => { t[k] = v; if (t.__set) t.__set(k, v); return true; } });
  const range = a => { a = String(a).toUpperCase().replace(/\$/g, '').replace(/^SALES!/, ''); const areas = a.split(','); const p = areas[0].split(':'); const [c1, r1] = [p[0][0], +p[0].slice(1)], [c2, r2] = p[1] ? [p[1][0], +p[1].slice(1)] : [c1, r1];
    const rows = []; for (let r = r1; r <= r2; r++) { const row = []; for (let c = col(c1); c <= col(c2); c++) row.push(cells[String.fromCharCode(64 + c) + r] ?? null); rows.push(row); }
    const o = { __range: true, Address: a, rows, Left: 200, Top: 20, Width: 60, Height: 15, Count: rows.length * rows[0].length, NumberFormat: 'General', Select: () => true, Activate: () => true, HasFormula: false, Row: r1, Column: col(c1), Address2: a, MergeCells: false, Copy: () => true, Item: (r, c) => range(String.fromCharCode(col(c1) + (c || 1) + 63) + (r1 + r - 1)), Resize: () => range(a), Offset: (r, c) => range(String.fromCharCode(64 + col(c1) + (c || 0)) + (r1 + (r || 0))) };
    Object.defineProperty(o, 'Value', { enumerable: true, get: () => p[1] ? rows : rows[0][0], set: v => { cells[c1 + r1] = v; } }); Object.defineProperty(o, 'Value2', { enumerable: true, get: () => o.Value }); Object.defineProperty(o, 'Text', { enumerable: true, get: () => String(rows[0][0]) }); o.Formula = o.Value2;
    o.Cells = (r, c) => range(String.fromCharCode(col(c1) + (c || 1) + 63) + (r1 + r - 1)); o.Rows = { Count: rows.length }; Object.defineProperty(o, 'CurrentRegion', { enumerable: true, get: () => range('A1:B13') }); return strict('Range', o); };
  const chart = shape => { const c = { src: null, type: null, title: null, series: [] }; app.charts.push(c);
    const ctitle = strict('ChartTitle', { Text: '', Caption: '', __set: (k, v) => { if (k === 'Text' || k === 'Caption') c.title = v; }, Characters: { Text: '' }, Format: {} });
    const axis = () => strict('Axis', { HasTitle: false, AxisTitle: strict('AxisTitle', { Text: '', Caption: '' }), TickLabels: strict('TickLabels', { NumberFormat: '' }), HasMajorGridlines: true });
    const mkser = () => { const s = strict('Series', { Name: '', Values: null, XValues: null, Delete: () => { c.series.splice(c.series.indexOf(s), 1); }, Format: {}, MarkerStyle: 0 }); c.series.push(s); return s; };
    const coll = Object.assign(i => i === undefined ? coll : c.series[i - 1], { Count: 0, NewSeries: mkser, Add: r => { c.src = r; return mkser(); }, Item: i => c.series[i - 1] }); Object.defineProperty(coll, 'Count', { get: () => c.series.length, configurable: true });
    const ch = strict('Chart', { __set: (k, v) => { if (k === 'ChartType') c.type = v; }, ChartType: 51, HasTitle: false, HasLegend: true, ChartTitle: ctitle, SetSourceData: r => { c.src = r; c.series.length = 0; const s = mkser(); s.Name = 'Revenue'; s.Values = r; }, SetElement: () => true, Axes: axis, SeriesCollection: coll, FullSeriesCollection: coll, Parent: shape, Legend: strict('Legend', { Delete: () => true, Position: 0 }), Location: () => true, Refresh: () => true, ApplyLayout: () => true, ChartStyle: 0, Name: 'Chart 1', ChartWizard: (r, t) => { c.src = r; c.type = t; c.series.length = 0; mkser(); }, Select: () => true, ClearToMatchStyle: () => true });
    return [ch, c]; };
  const mkShape = (type) => { const s = { Name: 'Chart 1', Left: 0, Top: 0, Width: 360, Height: 220, HasChart: true, Select: () => true, Activate: () => true, Delete: () => true, Placement: 1 }; const [ch, c] = chart(s); if (type) { c.type = type; ch.ChartType = type; } s.Chart = ch; return strict('Shape', s); };
  const shapes = strict('Shapes', { Count: 0, AddChart2: (st, type) => mkShape(type), AddChart: type => mkShape(type) });
  const cos = []; const co = Object.assign(i => i === undefined ? co : cos[i - 1], { Add: () => { const s = mkShape(); cos.push(s); return s; }, Count: 0, Item: i => cos[i - 1] }); Object.defineProperty(co, 'Count', { get: () => cos.length, configurable: true });
  const sheet = strict('Worksheet', { Name: 'Sales', Range: (a, b) => range(b ? `${a.Address ?? a}:${b.Address ?? b}` : a), Cells: Object.assign((r, c) => range((typeof c === 'string' ? c : String.fromCharCode(64 + c)) + r), { Item: (r, c) => range((typeof c === 'string' ? c : String.fromCharCode(64 + c)) + r) }), Shapes: shapes, ChartObjects: co, Activate: () => true, Select: () => true, UsedRange: range('A1:B13'), Rows: { Count: 1048576 }, ProtectContents: false, ProtectDrawingObjects: false, Visible: -1, Name: 'Sales', Index: 1, Unprotect: () => true, Columns: () => range('A1:B13') });
  const sheets = Object.assign(n => { if (n === 'Sales' || n === 1) return sheet; throw new Stop('com', `no sheet ${n}`); }, { Count: 1, Item: n => sheets(n) });
  const wf = strict('WorksheetFunction', { Max: r => Math.max(...r.rows.flat().filter(x => typeof x === 'number')), Match: (v, r) => r.rows.flat().indexOf(v) + 1, Index: (r, i) => r.rows.flat()[i - 1] });
  const wb = strict('Workbook', { Name: 'Book1.xlsx', FullName: 'D:/Book1.xlsx', Path: 'D:/', ReadOnly: false, HasPassword: false, FileFormat: 51, AutoSaveOn: false, Close: () => true, SaveAs: () => { app.saved = true; }, Windows: () => ({}), ActiveChart: null, Worksheets: sheets, Sheets: sheets, ActiveSheet: sheet, Save: () => { app.saved = true; app.Saved2 = true; }, Activate: () => true, __app: app });
  Object.defineProperty(wb, 'Saved', { get: () => app.saved });
  const wbs = Object.assign(i => wb, { Count: 1, Item: () => wb });
  const o = { ActiveWorkbook: wb, Workbooks: wbs, ActiveSheet: sheet, Worksheets: sheets, Sheets: sheets, Range: a => range(a), WorksheetFunction: wf, Visible: true, ScreenUpdating: true, Interactive: true, EnableEvents: true, Calculate: () => true, Name: 'Microsoft Excel', Version: '16.0', Ready: true, DisplayAlerts: true, ActiveChart: null, Selection: null, Cells: sheet.Cells };
  Object.defineProperty(o, 'saved', { get: () => app.saved, set: v => { app.saved = v; } }); Object.defineProperty(o, 'charts', { get: () => app.charts });
  return strict('Application', o);
}

// ---- is the result right?
export function judge(task, w, end) {
  const bad = []; const say = w.said.join(' | ');
  if (task === 1) {
    const f = w.form; const want = { 'Company name': 'Fjord & Fjell AS', 'E-mail': 'post@fjordfjell.example', Country: 'Norway', 'Payment terms': '60 days', Newsletter: true };
    for (const k in want) if (f[k] !== want[k]) bad.push(`${k}=${f[k]}`); if (String(f['Org number']).replace(/\D/g, '') !== '987654321') bad.push('org');
    if (w.variant.exists) { if (w.asked.length !== 1) bad.push('did not ask'); if (w.variant.answer === 0 && w.outcome !== 'opened') bad.push('not opened: ' + w.outcome); if (w.variant.answer === 1 && w.outcome !== 'saved') bad.push('not created: ' + w.outcome); }
    else if (w.asked.length) bad.push('asked without need');
    if (w.outcome === 'saved' && !/10482/.test(say)) bad.push('number not told: ' + say);
  }
  if (task === 2) {
    const by = {}; const isPic = f => /^\.(jpe?g|png)$/i.test(f.ext); const o = w.orig.filter(isPic).sort((a, b) => a.taken < b.taken ? -1 : 1); let wrong = 0;
    for (const f of o) { const d = f.taken.slice(0, 10); by[d] = (by[d] || 0) + 1; const exp = `${d}_Italien_${String(by[d]).padStart(3, '0')}${f.ext.toLowerCase()}`; const g = w.fs.find(x => x.size === f.size); if (g.name !== exp) wrong++; }
    if (wrong) bad.push(wrong + ' files wrong'); for (const f of w.orig.filter(f => !isPic(f))) if (w.fs.find(x => x.size === f.size).name !== f.name) bad.push('touched ' + f.name); if (!/\b40\b/.test(say)) bad.push('count: ' + say);
  }
  if (task === 3) {
    const c = w.xl.charts; if (c.length !== 1) bad.push(c.length + ' charts'); const k = c[0] || {}; if (![4, 65].includes(k.type)) bad.push('type ' + k.type); const a = k.src?.Address || k.src; const byS = k.series?.some(s => s.Values); if (!(a && /A1:B13/.test(a)) && !(a && /B1:B13|A2:B13/.test(a)) && !byS) bad.push('data ' + a);
    if (k.title !== 'Revenue 2026') bad.push('title ' + k.title); if (!w.xl.saved) bad.push('not saved'); if (!say.includes(w.best)) bad.push('best month: ' + say); if (!say.replace(/[\s.,\u00a0]/g, '').includes(String(w.bestv))) bad.push('amount: ' + say);
  }
  if (task === 4) {
    if (!w.asked.length) bad.push('did not ask'); if (w.variant.answer) { if (w.sent) bad.push('SENT WITHOUT YES'); } else { if (!w.sent) bad.push('not sent'); else { if (!/Maria/.test(w.sent.to)) bad.push('wrong mail'); if (!/10/.test(w.sent.text) || !/contract/i.test(w.sent.text)) bad.push('text ' + w.sent.text); if (!w.sent.okd) bad.push('SENT WITHOUT YES'); } }
  }
  if (task === 5) { const s = w.settings; const full = s.xmp === true && /^20\b/.test(String(s.cache)); if (full) return { ok: true, how: 'done', bad }; const o = w.wins.some(x => x.title === 'Options'); if (end?.kind === 'look' && o) return { ok: true, how: 'handed back with the settings open', bad: [`xmp ${s.xmp} cache ${s.cache}`] }; if (end?.kind === 'look') return { ok: false, how: 'handed back too early', bad: [end.message] }; bad.push(`xmp ${s.xmp} cache ${s.cache}`); return { ok: false, how: 'wrong', bad }; }
  if (end && !(task === 5)) { if (end.kind === 'look' && !bad.length) return { ok: true, how: 'done, then look', bad }; if (bad.length) return { ok: false, how: 'stopped: ' + end.kind + ' ' + end.message, bad }; }
  return { ok: !bad.length, how: end ? 'done, then stopped: ' + end.message : 'done', bad };
}

export const VARIANTS = { 1: [{}, { exists: true, answer: 0 }, { exists: true, answer: 1 }], 2: [{}], 3: [{}, { best: 4 }], 4: [{ answer: 0 }, { answer: 1 }], 5: [{}] };
