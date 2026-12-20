// Runs in a world of its own in each part of a page: it sees the page, and the page's own scripts neither see nor change it.
(() => {
  const W = globalThis.windfall ??= { next: 1, numbers: new WeakMap(), elements: new Map(), changes: 0, changedAt: performance.now() };
  if (!W.watcher) {
    W.watcher = new MutationObserver(() => { W.changes++; W.changedAt = performance.now(); });
    W.watcher.observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
  }

  const numberOf = element => {
    let n = W.numbers.get(element);
    if (!n) { n = W.next++; W.numbers.set(element, n); W.elements.set(n, new WeakRef(element)); }
    return n;
  };
  const line = (text, most = 200) => { const s = (text ?? '').replace(/\s+/g, ' ').trim(); return s.length > most ? s.slice(0, most - 1) + '…' : s; };
  const byId = (root, ids) => (ids ?? '').split(/\s+/).filter(Boolean).map(id => root.getRootNode().getElementById?.(id)?.textContent ?? '').join(' ');

  const tagRoles = { A: 'link', BUTTON: 'button', SELECT: 'combobox', TEXTAREA: 'textbox', SUMMARY: 'button', OPTION: 'option' };
  const inputRoles = { button: 'button', submit: 'button', reset: 'button', image: 'button', checkbox: 'checkbox', radio: 'radio', range: 'slider', number: 'spinbutton', file: 'file', color: 'color', search: 'searchbox' };
  const roleOf = e => {
    if (e.tagName === 'INPUT' && e.type === 'file') return 'file';
    const given = (e.computedRole || e.getAttribute('role') || '').split(' ')[0];
    if (given && !['generic', 'none', 'presentation'].includes(given)) return given;
    if (e.isContentEditable) return 'textbox';
    return e.tagName === 'INPUT' ? inputRoles[e.type] ?? 'textbox' : tagRoles[e.tagName] ?? 'button';
  };
  const nameOf = e => line(e.computedName || e.getAttribute('aria-label') || byId(e, e.getAttribute('aria-labelledby')) || [...(e.labels ?? [])].map(l => l.textContent).join(' ') ||
    e.getAttribute('placeholder') || (e.tagName === 'INPUT' && ['submit', 'button', 'reset'].includes(e.type) ? e.value : '') || (isField(e) ? '' : e.innerText) || e.querySelector?.('img[alt]')?.alt || e.title || '');

  const isField = e => e.isContentEditable || e.tagName === 'TEXTAREA' || e.tagName === 'INPUT' && !['button', 'submit', 'reset', 'image', 'checkbox', 'radio', 'range', 'file', 'color', 'hidden'].includes(e.type);
  // What the browser itself says the field is for counts for more than what the page calls it.
  const isSecret = e => isField(e) && (e.type === 'password' || W.secrets?.has(e) || /password|one-time-code|cc-(number|csc|exp)/.test(e.autocomplete ?? '') || (getComputedStyle(e).webkitTextSecurity ?? 'none') !== 'none');

  const pressable = /^(button|link|checkbox|radio|tab|menuitem|menuitemcheckbox|menuitemradio|option|switch|combobox|listbox|textbox|searchbox|slider|spinbutton|treeitem)$/;
  const canBeUsed = (e, style) => {
    if (e.tagName === 'INPUT') return e.type !== 'hidden';
    if (e.tagName === 'A') return e.hasAttribute('href') || e.hasAttribute('onclick') || e.hasAttribute('role');
    if (['BUTTON', 'SELECT', 'TEXTAREA', 'SUMMARY'].includes(e.tagName)) return true;
    if (e.isContentEditable) return !e.parentElement?.isContentEditable;
    if (pressable.test(e.getAttribute('role') ?? '')) return true;
    if (e.hasAttribute('onclick')) return true;
    // Something that is pressed without saying so still shows the hand.
    return style.cursor === 'pointer' && e.tagName !== 'LABEL' && e.tagName !== 'HTML' && e.tagName !== 'BODY' && e.parentElement && getComputedStyle(e.parentElement).cursor !== 'pointer';
  };

  const topAt = (x, y) => {
    let at = document.elementFromPoint(x, y);
    while (at?.shadowRoot) { const inner = at.shadowRoot.elementFromPoint(x, y); if (!inner || inner === at) break; at = inner; }
    return at;
  };
  const holds = (outer, inner) => { for (let e = inner; e; e = e.parentElement ?? e.getRootNode()?.host) if (e === outer) return true; return false; };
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

  const told = e => {
    const role = roleOf(e), name = nameOf(e), n = numberOf(e), said = `[${n}] `, quoted = name ? ` "${name}"` : '', off = e.disabled || e.getAttribute('aria-disabled') === 'true' ? ' (cannot be used now)' : '';
    if (isSecret(e)) return `${said}secret field${quoted}: only the user fills it in`;
    if (role === 'file') return `${said}file upload${quoted}: not possible here`;
    if (e.tagName === 'SELECT') {
      const all = [...e.options].map(o => line(o.text, 60));
      return `${said}list${quoted}: "${line(e.selectedOptions[0]?.text, 60)}"${off} (choices: ${all.slice(0, 20).join(', ')}${all.length > 20 ? `, and ${all.length - 20} more` : ''})`;
    }
    if (isField(e)) return `${said}field${quoted}: ${line(e.isContentEditable ? e.innerText : e.value, 300) ? `"${line(e.isContentEditable ? e.innerText : e.value, 300)}"` : 'empty'}${off}`;
    const ticked = e.checked ?? (e.getAttribute('aria-checked') === 'true' || e.getAttribute('aria-selected') === 'true' || e.getAttribute('aria-pressed') === 'true');
    const open = e.getAttribute('aria-expanded') === 'true' || e.tagName === 'SUMMARY' && e.parentElement?.open;
    return `${said}${role}${quoted}${ticked ? ' (on)' : ''}${open ? ' (open)' : ''}${off}`;
  };

  W.read = (whole, most) => {
    const out = [], height = innerHeight;
    let text = '', size = 0, isFull = false, used = 0;
    const put = s => { if (isFull || !s) return; if (size + s.length > most) { isFull = true; return; } out.push(s); size += s.length + 1; };
    const flush = () => { const s = text.replace(/[ \t\n\r]+/g, ' ').replace(/( \|)+ ?$/, '').trim(); text = ''; if (s) put(s); };
    const isOutside = box => !whole && box.height > 0 && (box.bottom < -20 || box.top > height * 1.5);

    const walk = node => {
      if (isFull) return;
      if (node.nodeType === Node.TEXT_NODE) { text += node.data; return; }
      if (node.nodeType !== Node.ELEMENT_NODE || ['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'SVG', 'svg', 'CANVAS', 'VIDEO', 'AUDIO', 'OBJECT', 'IFRAME', 'FRAME'].includes(node.tagName) && !node.hasAttribute('onclick')) return;
      const style = getComputedStyle(node);
      if (style.display === 'none' || node.getAttribute('aria-hidden') === 'true' && !node.contains(document.activeElement) && !node.querySelector('a,button,input')) return;
      const box = node.getBoundingClientRect(), isInline = style.display.startsWith('inline') || style.display === 'contents';
      if (isOutside(box) && node.tagName !== 'BODY' && node.tagName !== 'HTML') return;

      if (canBeUsed(node, style) && style.visibility === 'visible') {
        // A tick box is often drawn by its label, with the real one made invisible.
        const isReal = box.width > 1 && box.height > 1 && isShown(node), byLabel = !isReal && [...(node.labels ?? [])].some(l => isShown(l) && l.getBoundingClientRect().height > 1);
        if (isReal || byLabel) {
          if (isReal && isCovered(node)) return;
          used++;
          const isLink = isInline && roleOf(node) === 'link' && text.trim().length > 0;
          if (isLink) { text += ` [${numberOf(node)}] "${nameOf(node)}" `; return; }
          flush(); put(told(node)); return;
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
      for (const child of children) walk(child);
      if (isCell) text += ' | ';
      if (isBlock) flush();
    };

    // While a dialog is open, the rest of the page cannot be used.
    const dialogs = [...document.querySelectorAll('dialog[open],[aria-modal="true"]')].filter(d => isShown(d) && d.getBoundingClientRect().height > 1);
    const dialog = dialogs.at(-1);
    walk(dialog ?? document.body ?? document.documentElement);
    flush();
    const tall = Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0);
    return { text: out.join('\n'), title: document.title, address: location.href, screen: Math.floor((scrollY + height / 2) / height) + 1, screens: Math.max(1, Math.ceil(tall / height)), isFull, isDialog: !!dialog, used, height };
  };

  const questionBy = e => {
    for (let up = e.parentElement; up && up !== document.body; up = up.parentElement) {
      const s = line(up.innerText, 600);
      if (up.matches('dialog,[role=dialog],[role=alertdialog],form') || s.length > nameOf(e).length + 12) return s;
    }
    return '';
  };
  const sender = form => [...(form?.elements ?? [])].find(e => (e.tagName === 'BUTTON' && e.type === 'submit' || e.tagName === 'INPUT' && ['submit', 'image'].includes(e.type)) && !e.disabled);

  const about = e => ({
    role: roleOf(e), name: nameOf(e), id: e.id || e.getAttribute('name') || '', isField: isField(e), isSecret: isSecret(e), isList: e.tagName === 'SELECT', isOff: !!e.disabled || e.getAttribute('aria-disabled') === 'true',
    question: questionBy(e), value: isSecret(e) ? '' : line(e.isContentEditable ? e.innerText : e.value ?? '', 2000)
  });
  const find = n => { const e = W.elements.get(n)?.deref(); return e?.isConnected ? e : null; };

  // Before something is done to it: brings it into view and says what it is now.
  W.look = n => {
    const e = find(n);
    if (!e) return { isGone: true };
    let seen = e;
    if (!isShown(e) || e.getBoundingClientRect().width <= 1) seen = [...(e.labels ?? [])].find(l => isShown(l)) ?? e;
    const box = seen.getBoundingClientRect();
    if (box.top < 0 || box.left < 0 || box.bottom > innerHeight || box.right > innerWidth) seen.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    const at = middleOf(seen), send = isField(e) ? sender(e.form) : null;
    return { ...about(e), x: at.x, y: at.y, isSeen: isShown(seen) && at.box.width > 0 && at.x >= 0 && at.y >= 0 && at.x < innerWidth && at.y < innerHeight, isCovered: isCovered(seen), sends: send ? about(send) : null };
  };

  // What has the keyboard, for a key without a field.
  W.focused = () => {
    let e = document.activeElement;
    while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement;
    if (!e || e === document.body || e === document.documentElement) return null;
    return { ...about(e), isFrame: e.tagName === 'IFRAME' || e.tagName === 'FRAME', sends: isField(e) && e.tagName !== 'TEXTAREA' && !e.isContentEditable ? (s => s && about(s))(sender(e.form)) : null };
  };

  W.select = n => {
    const e = find(n);
    if (!e) return false;
    e.focus();
    if (e.isContentEditable) getSelection().selectAllChildren(e); else e.select?.();
    return true;
  };

  W.choose = (n, wanted) => {
    const e = find(n), same = s => line(s).toLowerCase();
    if (!e || e.tagName !== 'SELECT') return { isWrong: true };
    const all = [...e.options].filter(o => !o.disabled), one = all.find(o => same(o.text) === same(wanted)) ?? all.find(o => o.value === wanted) ?? (some => some.length === 1 ? some[0] : null)(all.filter(o => same(o.text).includes(same(wanted))));
    if (!one) return { choices: all.slice(0, 40).map(o => line(o.text, 60)) };
    e.value = one.value;
    one.selected = true;
    e.dispatchEvent(new Event('input', { bubbles: true }));
    e.dispatchEvent(new Event('change', { bubbles: true }));
    return { chosen: line(one.text) };
  };

  W.state = () => ({ changes: W.changes, address: location.href, title: document.title, y: scrollY, focus: numberOf(document.activeElement ?? document), on: [...document.querySelectorAll('input:checked')].length });

  // Until nothing has changed for a while.
  W.quiet = (stillMs, mostMs) => new Promise(done => {
    const from = performance.now();
    const check = () => { const now = performance.now(); if (now - Math.max(W.changedAt, from) >= stillMs && document.readyState !== 'loading' || now - from >= mostMs) done(true); else setTimeout(check, 30); };
    check();
  });
  return true;
})()
