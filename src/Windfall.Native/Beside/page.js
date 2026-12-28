// Runs in a world of its own in each part of a page: it sees the page, and the page's own scripts neither see nor change it.
(() => {
  const W = globalThis.windfall ??= { next: 1, numbers: new WeakMap(), elements: new Map(), secrets: new WeakSet(), changes: 0, changedAt: performance.now() };
  if (!W.watcher) {
    // Something that only moves or changes colour can go on for ever, and is not waited for.
    W.watcher = new MutationObserver(all => {
      W.changes++;
      // "Show password" makes an ordinary field of it, with the password in it.
      for (const m of all) if (m.attributeName === 'type' && /^password$/i.test(m.oldValue ?? '')) W.secrets.add(m.target);
      if (all.some(m => m.type !== 'attributes')) W.changedAt = performance.now();
    });
    W.watcher.observe(document, { subtree: true, childList: true, characterData: true, attributes: true, attributeOldValue: true });
    addEventListener('mousemove', e => { if (e.isTrusted) W.over = e.composedPath()[0]; }, true);
  }
  // A form or a page has its fields as properties too, so one that is called "title" or "elements" would stand in the way of the real ones.
  const own = name => Object.getOwnPropertyDescriptor(Document.prototype, name).get.call(document);
  const elementsOf = form => form ? [...Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, 'elements').get.call(form)] : [];
  const parentGetter = Object.getOwnPropertyDescriptor(Node.prototype, 'parentElement').get;
  const kidsOf = node => [...node.childNodes].filter(k => k.nodeType === Node.ELEMENT_NODE);
  const parentOf = e => parentGetter.call(e), above = e => parentOf(e) ?? Node.prototype.getRootNode.call(e)?.host ?? null;

  const numberOf = element => {
    let n = W.numbers.get(element);
    if (!n) { n = W.next++; W.numbers.set(element, n); W.elements.set(n, new WeakRef(element)); }
    return n;
  };
  // Windfall's own numbers are written with signs that a page cannot use, so that nothing on the page can pass for one of them.
  const mark = n => `\uE000${n}\uE001`;
  const noNumbers = text => text.replace(/\[\s*(\d+)\s*\]/g, '($1)');
  const plain = text => noNumbers(String(text ?? '').replace(/[\uE000-\uE003]/g, ''));
  const line = (text, most = 200) => { const s = plain(text).replace(/\s+/g, ' ').trim(); return s.length > most ? s.slice(0, most - 1) + '…' : s; };
  const byId = (root, ids) => (ids ?? '').split(/\s+/).filter(Boolean).map(id => root.getRootNode().getElementById?.(id)?.textContent ?? '').join(' ');

  const tagRoles = { A: 'link', BUTTON: 'button', SELECT: 'combobox', TEXTAREA: 'textbox', SUMMARY: 'button', OPTION: 'option' };
  const inputRoles = { button: 'button', submit: 'button', reset: 'button', image: 'button', checkbox: 'checkbox', radio: 'radio', range: 'slider', number: 'spinbutton', file: 'file', color: 'color', search: 'searchbox' };
  const roleOf = e => {
    if (e.tagName === 'INPUT' && e.type === 'file') return 'file';
    const given = plain(e.computedRole || e.getAttribute('role')).split(' ')[0];
    if (given && !['generic', 'none', 'presentation'].includes(given)) return given;
    if (e.isContentEditable) return 'textbox';
    return e.tagName === 'INPUT' ? inputRoles[e.type] ?? 'textbox' : tagRoles[e.tagName] ?? 'button';
  };
  // A field for files is called after the file it holds too.
  const nameOf = e => line(e.type === 'file' && e.labels?.[0]?.textContent || e.computedName || e.getAttribute('aria-label') || byId(e, e.getAttribute('aria-labelledby')) || [...(e.labels ?? [])].map(l => l.textContent).join(' ') ||
    e.getAttribute('placeholder') || (e.tagName === 'INPUT' && ['submit', 'button', 'reset'].includes(e.type) ? e.value : '') || (isField(e) ? '' : e.innerText) || e.querySelector?.('img[alt]')?.alt || e.title || '');

  const isField = e => e.isContentEditable || e.tagName === 'TEXTAREA' || e.tagName === 'INPUT' && !['button', 'submit', 'reset', 'image', 'checkbox', 'radio', 'range', 'file', 'color', 'hidden'].includes(e.type);
  // What the browser itself says the field is for counts for more than what the page calls it.
  const isSecret = e => isField(e) && (e.type === 'password' && !!W.secrets.add(e) || W.secrets.has(e) || /password|one-time-code|cc-(number|csc|exp)/.test(e.autocomplete ?? '') || (getComputedStyle(e).webkitTextSecurity ?? 'none') !== 'none');

  const pressable = /^(button|link|checkbox|radio|tab|menuitem|menuitemcheckbox|menuitemradio|option|switch|combobox|listbox|textbox|searchbox|slider|spinbutton|treeitem)$/;
  const usable = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=option],[role=menuitem],[role=treeitem],[role=checkbox],[role=radio],[role=switch],[role=tab],[contenteditable=true]';
  // A list that is made of something else than the browser's own is not a control but holds some, and so does a card that can be pressed and has buttons in it.
  const isHolder = e => !['SELECT', 'INPUT', 'TEXTAREA', 'A', 'BUTTON', 'SUMMARY'].includes(e.tagName) && !/^(treeitem|menuitem)/.test(e.getAttribute('role') ?? '') && !e.isContentEditable && !!e.querySelector(usable);
  const canBeUsed = (e, style) => {
    if (isHolder(e)) return false;
    if (e.tagName === 'INPUT') return e.type !== 'hidden';
    if (e.tagName === 'A') return e.hasAttribute('href') || e.hasAttribute('onclick') || e.hasAttribute('role');
    if (['BUTTON', 'SELECT', 'TEXTAREA', 'SUMMARY'].includes(e.tagName)) return true;
    if (e.isContentEditable) return !parentOf(e)?.isContentEditable;
    if (pressable.test(e.getAttribute('role') ?? '')) return true;
    if (e.hasAttribute('onclick')) return true;
    // Something that is pressed without saying so still shows the hand.
    return style.cursor === 'pointer' && e.tagName !== 'LABEL' && e.tagName !== 'HTML' && e.tagName !== 'BODY' && parentOf(e) && getComputedStyle(parentOf(e)).cursor !== 'pointer';
  };

  const topAt = (x, y) => {
    let at = document.elementFromPoint(x, y);
    while (at?.shadowRoot) { const inner = at.shadowRoot.elementFromPoint(x, y); if (!inner || inner === at) break; at = inner; }
    return at;
  };
  const holds = (outer, inner) => { for (let e = inner; e; e = above(e)) if (e === outer) return true; return false; };
  const middleOf = e => {
    const box = [...e.getClientRects()].find(r => r.width > 1 && r.height > 1) ?? e.getBoundingClientRect();
    return { x: (Math.max(box.left, 0) + Math.min(box.right, innerWidth)) / 2, y: (Math.max(box.top, 0) + Math.min(box.bottom, innerHeight)) / 2, box };
  };
  const isCovered = e => {
    const { x, y } = middleOf(e);
    if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return false;
    const top = topAt(x, y);
    return !!top && !holds(e, top) && !holds(top, e) && ![...(e.labels ?? [])].some(l => holds(l, top));
  };
  const isShown = e => e.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true });
  // Many pages draw a tick box or a list of their own and lay the real one over it, invisible. That is what a press lands on.
  const isDrawn = e => {
    if (e.tagName !== 'SELECT' && !(e.tagName === 'INPUT' && ['checkbox', 'radio'].includes(e.type))) return false;
    const box = e.getBoundingClientRect(), around = above(e);
    return box.width > 7 && box.height > 7 && getComputedStyle(e).opacity < 0.1 && e.checkVisibility({ visibilityProperty: true, contentVisibilityAuto: true }) && !!around && isShown(around);
  };

  const idOf = e => line(e.id || e.getAttribute('name'), 80);

  const told = e => {
    const role = roleOf(e), name = nameOf(e), said = `${mark(numberOf(e))} `, quoted = name ? ` "${name}"` : '', off = e.disabled || e.getAttribute('aria-disabled') === 'true' ? ' (cannot be used now)' : '';
    if (isSecret(e)) return `${said}secret field${quoted}: only the user fills it in`;
    if (role === 'file') return `${said}file upload${quoted}: not possible here`;
    if (e.tagName === 'SELECT') {
      const all = [...e.options].map(o => line(o.text, 60));
      return `${said}list${quoted}: "${line(e.selectedOptions[0]?.text, 60)}"${off} (choices: ${all.slice(0, 20).join(', ')}${all.length > 20 ? `, and ${all.length - 20} more` : ''})`;
    }
    // Whether its name is that of a secret is for Windfall to say, which knows the words for it. Until then, what it holds is kept apart.
    if (isField(e)) return `${said}\uE002${[name, idOf(e), line(e.isContentEditable ? e.innerText : e.value, 300), off].join('\uE002')}\uE003`;
    const ticked = e.checked ?? (e.getAttribute('aria-checked') === 'true' || e.getAttribute('aria-selected') === 'true' || e.getAttribute('aria-pressed') === 'true');
    const open = e.getAttribute('aria-expanded') === 'true' || e.tagName === 'SUMMARY' && parentOf(e)?.open;
    return `${said}${role}${quoted}${ticked ? ' (on)' : ''}${open ? ' (open)' : ''}${off}`;
  };

  W.read = (whole, most) => {
    const out = [], height = innerHeight;
    let text = '', size = 0, isFull = false, used = 0;
    const put = s => { if (isFull || !s) return; if (size + s.length > most) { isFull = true; return; } out.push(s); size += s.length + 1; };
    const flush = () => { const s = noNumbers(text.replace(/[ \t\n\r]+/g, ' ')).replace(/( \|)+ ?$/, '').trim(); text = ''; if (/[^-#|\s]/.test(s)) put(s); };
    const isOutside = box => !whole && box.height > 0 && (box.bottom < -20 || box.top > height * 1.5);

    const walkUsable = node => {
      if (node.matches(usable)) walk(node, true);
      else if (getComputedStyle(node).display !== 'none') for (const child of kidsOf(node)) walkUsable(child);
    };
    const walk = (node, isLabel) => {
      if (isFull) return;
      if (node.nodeType === Node.TEXT_NODE) { if (isLabel) return; text += plain(node.data); return; }
      if (node.nodeType !== Node.ELEMENT_NODE || ['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'SVG', 'svg', 'CANVAS', 'VIDEO', 'AUDIO', 'OBJECT', 'IFRAME', 'FRAME'].includes(node.tagName) && !node.hasAttribute('onclick')) return;
      const style = getComputedStyle(node);
      if (style.display === 'none' || node.getAttribute('aria-hidden') === 'true' && !node.contains(document.activeElement) && !node.querySelector('a,button,input')) return;
      const box = node.getBoundingClientRect(), isInline = style.display.startsWith('inline') || style.display === 'contents';
      if (isOutside(box) && node.tagName !== 'BODY' && node.tagName !== 'HTML') return;

      if (canBeUsed(node, style) && style.visibility === 'visible') {
        // A tick box is often drawn by its label, with the real one made invisible.
        const isReal = box.width > 1 && box.height > 1 && isShown(node), byLabel = !isReal && [...(node.labels ?? [])].some(l => isShown(l) && l.getBoundingClientRect().height > 1);
        if (isReal || byLabel || isDrawn(node)) {
          if (!byLabel && isCovered(node)) return;
          used++;
          const isLink = isInline && roleOf(node) === 'link' && text.trim().length > 0;
          if (isLink) { text += ` ${mark(numberOf(node))} "${nameOf(node)}" `; return; }
          const lead = /^\s*(-|#+)\s*$/.exec(text)?.[1];
          flush(); put(`${lead ? lead + ' ' : ''}${told(node)}`);
          // A link around a whole product can have a button of its own in it, and a branch of a tree has more branches.
          if (node.childElementCount && node.tagName !== 'SELECT' && node.querySelector(usable)) for (const child of kidsOf(node)) walkUsable(child);
          return;
        }
      }
      if (style.visibility !== 'visible' && !node.childElementCount) return;
      if (node.tagName === 'IMG') { if (node.alt && box.width > 60) text += ` (picture: ${line(node.alt, 120)}) `; return; }
      if (node.tagName === 'BR') { flush(); return; }

      const isCell = style.display === 'table-cell', isBlock = !isInline && !isCell, level = /^H([1-6])$/.exec(node.tagName)?.[1] ?? (node.getAttribute('role') === 'heading' ? node.ariaLevel || 2 : 0);
      if (isBlock) flush();
      if (level) text += '#'.repeat(+level) + ' ';
      else if (node.tagName === 'LI') text += '- ';
      const children = node.shadowRoot ? node.shadowRoot.childNodes : node.tagName === 'SLOT' && node.assignedNodes().length ? node.assignedNodes() : node.childNodes;
      // What a label says is told as the name of its field.
      const labels = isLabel || node.tagName === 'LABEL' && !!node.control && !node.querySelector('a') && nameOf(node.control).length > 0;
      const from = out.length;
      for (const child of children) walk(child, labels);
      if (isCell) text += ' | ';
      if (isBlock) flush();
      // What stands side by side, such as a product and its price, is told on one line.
      const many = out.length - from;
      if (many > 1 && many <= 6 && style.display.endsWith('flex') && style.flexDirection.startsWith('row')) {
        const beside = out.slice(from);
        if (beside.every(s => !/^(\uE000|#|- )|\n/.test(s)) && beside.join('').length <= 160) out.splice(from, many, beside.join(' | '));
      }
    };

    // While a dialog is open, the rest of the page cannot be used.
    const dialogs = [...document.querySelectorAll('dialog[open],[aria-modal="true"]')].filter(d => isShown(d) && d.getBoundingClientRect().height > 1);
    const dialog = dialogs.at(-1);
    // A page can have emptied itself.
    const all = dialog ?? own('body') ?? document.documentElement;
    if (all) walk(all);
    flush();
    const tall = Math.max(document.documentElement?.scrollHeight ?? 0, own('body')?.scrollHeight ?? 0);
    return { text: out.join('\n'), ...W.where(), screen: Math.floor((scrollY + height / 2) / height) + 1, screens: Math.max(1, Math.ceil(tall / height)), isFull, isDialog: !!dialog, used, height };
  };

  // What stands closest to it. In a dialog all of it counts, for the buttons often have a row of their own there.
  const dialogOf = e => { for (let up = above(e); up; up = above(up)) if (up.matches('dialog,[role=dialog],[role=alertdialog],[aria-modal=true]')) return up; return null; };
  const questionBy = e => {
    // What another site has put there, such as a notice about cookies, is a small page of its own: all of it is what is asked.
    const enough = nameOf(e).length + 12, top = own('body'), dialog = dialogOf(e) ?? (self !== window.top ? top : null);
    let near = '';
    for (let up = above(e); up && !near; up = up === top || up === dialog ? null : above(up)) { const s = line(up.innerText, 600); if (s.length > enough || up === dialog || up.matches('form')) near = s; }
    const whole = dialog ? line(dialog.innerText, 20_000) : '';
    return whole.length <= 2500 ? whole || near : `${near} … ${whole.slice(0, 300)} … ${whole.slice(-300)}`;
  };
  const sender = form => elementsOf(form).find(e => (e.tagName === 'BUTTON' && e.type === 'submit' || e.tagName === 'INPUT' && ['submit', 'image'].includes(e.type)) && !e.disabled);

  // The part of the page it belongs to is as wide as a sum that stands at the other end of the line.
  const place = e => {
    let part = e;
    while (parentOf(part) && part.getBoundingClientRect().width < 420) part = parentOf(part);
    const wide = part.getBoundingClientRect(), { x, y, box } = middleOf(e), corner = getComputedStyle(e).borderTopLeftRadius;
    return { x, y, left: wide.left, width: wide.width, box: [box.left, box.top, box.width, box.height], round: Math.min(0.5, (parseFloat(corner) || 0) / (corner.includes('%') ? 100 : Math.max(1, box.height))), isSeen: (isShown(e) || isDrawn(e)) && box.width > 0 && x >= 0 && y >= 0 && x < innerWidth && y < innerHeight };
  };
  const about = e => ({
    ...place(e), role: roleOf(e), name: nameOf(e), id: idOf(e), isField: isField(e), isSecret: isSecret(e), isList: e.tagName === 'SELECT', isInDialog: !!dialogOf(e), isOff: !!e.disabled || e.getAttribute('aria-disabled') === 'true',
    question: questionBy(e), value: isSecret(e) ? '' : line(e.isContentEditable ? e.innerText : e.value ?? '', 2000)
  });
  const find = n => { const e = W.elements.get(n)?.deref(); return e?.isConnected ? e : null; };

  // The button that Enter presses. In a field of several lines it makes a new line instead.
  const sends = e => { const button = isField(e) && e.tagName !== 'TEXTAREA' && !e.isContentEditable ? sender(e.form) : null; return button ? about(button) : null; };

  const leadsTo = e => e.tagName === 'A' && !e.hasAttribute('onclick') && /^https?:/.test(e.href) && !/^\s*(#|$)/.test(e.getAttribute('href')) ? e.href : null;

  // The one that is called that. None is 0, and -1 is that there are several. The picture and the headline of one story lead to the same place and are as good as one, which "Remove" in every row is not.
  // A shop puts "In 100+ people's carts, " in front of its name for a thing. Anything looser would take "Don't save the changes" for "Save the changes".
  W.called = name => {
    const said = line(name).toLowerCase().replace(/…$/, ''), isLong = said.length >= 20;
    let one = null;
    for (const e of said ? document.querySelectorAll(usable) : []) {
      if (!isShown(e) || isHolder(e)) continue;
      const now = nameOf(e).toLowerCase();
      if (now !== said && !(isLong && (now.startsWith(said) || now.includes(', ' + said) || now.includes(': ' + said)))) continue;
      if (one && !(isLong && leadsTo(e) && leadsTo(e) === leadsTo(one))) return -1;
      one ??= e;
    }
    return one ? numberOf(one) : 0;
  };

  // Before something is done to it: brings it into view and says what it is now.
  W.look = n => {
    const e = find(n);
    if (!e) return { isGone: true };
    W.over = null;
    let seen = e;
    const into = { block: 'center', inline: 'nearest', behavior: 'instant' }, isOwn = isShown(e) && e.getBoundingClientRect().width > 1;
    // A label can have a link in it, so the real one is better when it can be reached.
    if (!isOwn && isDrawn(e)) e.scrollIntoView(into);
    if (!isOwn && !(isDrawn(e) && !isCovered(e))) seen = [...(e.labels ?? [])].find(l => isShown(l)) ?? e;
    const box = seen.getBoundingClientRect();
    // In a part of its own it can be in view there, and out of view on the page around it.
    if (self !== top || box.top < 0 || box.left < 0 || box.bottom > innerHeight || box.right > innerWidth) seen.scrollIntoView(into);
    return { ...about(e), ...place(seen), isCovered: isCovered(seen), sends: sends(e), leads: leadsTo(e) };
  };

  // Where the pointer has come to. In a part of its own it has to have been felt there.
  W.pointed = (n, x, y, isPart) => {
    const e = find(n), isIt = t => !!t && (holds(e, t) || holds(t, e) || [...(e.labels ?? [])].some(l => holds(l, t)));
    return !e ? 'gone' : !isIt(topAt(x, y)) ? 'covered' : !isPart || isIt(W.over) ? 'there' : 'waiting';
  };

  // What has the keyboard, for a key without a field.
  const active = () => {
    let e = own('activeElement');
    while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement;
    return e;
  };
  W.focused = () => {
    const e = active();
    if (!e || e === own('body') || e === document.documentElement) return null;
    return { ...about(e), isFrame: e.tagName === 'IFRAME' || e.tagName === 'FRAME', sends: sends(e) };
  };

  W.select = n => {
    const e = find(n);
    if (!e) return false;
    e.focus();
    if (e.isContentEditable) getSelection().selectAllChildren(e); else e.select?.();
    return true;
  };

  // A field that the browser has a picker for takes no words that are put in it, only a value written its own way.
  const written = { date: '2026-12-24', time: '14:30', 'datetime-local': '2026-12-24T14:30', month: '2026-12', week: '2026-W52' };
  // null is that it is a field like any other, and is typed in.
  W.set = (n, text) => {
    const e = find(n), like = e?.tagName === 'INPUT' && !e.readOnly ? written[e.type] : null;
    if (!like) return null;
    const before = e.value;
    e.value = text = text.trim().replace(/^(\d{4}-\d\d-\d\d) (?=\d)/, '$1T');
    if (text && !e.value) { e.value = before; return { like }; }
    if (e.value !== before) for (const kind of ['input', 'change']) e.dispatchEvent(new Event(kind, { bubbles: true, composed: kind === 'input' }));
    return {};
  };

  // Asked of the page around, about a part that has a page of its own in it.
  W.lies = (part, x, y) => topAt(x, y) === part;
  W.hasKeyboard = part => active() === part;

  W.where = () => ({ title: String(own('title')), address: location.href });

  W.choice = (n, wanted) => {
    const e = find(n), same = s => line(s).toLowerCase();
    if (!e || e.tagName !== 'SELECT') return { isWrong: true };
    const all = [...e.options].filter(o => !o.disabled), one = all.find(o => same(o.text) === same(wanted)) ?? all.find(o => o.value === wanted) ?? (some => some.length === 1 ? some[0] : null)(all.filter(o => same(o.text).includes(same(wanted))));
    return one ? { chosen: line(one.text), at: one.index } : { choices: all.slice(0, 40).map(o => line(o.text, 60)) };
  };
  W.choose = (n, at, text) => {
    const e = find(n), one = e?.options?.[at];
    if (!one || one.disabled || line(one.text) !== text) return false;
    e.value = one.value;
    one.selected = true;
    e.dispatchEvent(new Event('input', { bubbles: true }));
    e.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  };

  W.state = () => ({ changes: W.changes, ...W.where(), y: scrollY, focus: numberOf(active() ?? document), on: [...document.querySelectorAll('input:checked')].length });

  // Until nothing has changed for a while.
  W.quiet = (stillMs, mostMs) => new Promise(done => {
    const from = performance.now();
    const check = () => { const now = performance.now(); if (now - Math.max(W.changedAt, from) >= stillMs && document.readyState !== 'loading' || now - from >= mostMs) done(true); else setTimeout(check, 30); };
    check();
  });
  return true;
})()
