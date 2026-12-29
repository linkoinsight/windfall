// node --test site/plan/build.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { escape, firstWords, sort, card, column, between, fillPlan, fillFront } from './build.mjs';

const at = path => new URL(path, import.meta.url), read = path => readFileSync(at(path), 'utf8');
const issues = JSON.parse(read('./example-issues.json')), page = read('./index.html'), front = read('../index.html');
const made = (n, more = {}) => ({ number: n, title: `Thing ${n}`, body: 'Words.', labels: [{ name: 'plan' }], state: 'CLOSED', stateReason: 'COMPLETED', milestone: { title: '0.16' }, closedAt: `2026-12-${10 + n}T10:00:00Z`, reactionGroups: [], ...more });
const count = (text, what) => text.split(what).length - 1;

test('the ten planned things stand in their lists, by version and then by votes', () => {
  const { now, next, done } = sort(issues);
  assert.deepEqual(now.map(i => i.number), [201, 203, 202]);
  assert.deepEqual(next.map(i => i.number), [204, 207, 205, 206, 208, 209, 210]);
  assert.equal(done.length, 0);
});

test('an issue without the label "plan" is not on the plan', () => {
  assert.deepEqual(sort([{ ...made(1), state: 'OPEN', labels: [{ name: 'now' }, { name: 'bug' }] }]), { now: [], next: [], done: [] });
});

test('of what is done, the latest six are shown, and nothing that was turned down', () => {
  const { done } = sort([...Array.from({ length: 8 }, (_, i) => made(i + 1)), made(9, { stateReason: 'NOT_PLANNED' }), made(10, { stateReason: 'DUPLICATE' })]);
  assert.deepEqual(done.map(i => i.number), [8, 7, 6, 5, 4, 3]);
});

test('a card has its first paragraph, its version, its votes and its own address', () => {
  const html = card(issues[3], 'next');
  assert.match(html, /<h3>Its own library of skills, picked by hand<\/h3><p>A few good ones instead of a thousand\.<\/p>/);
  assert.match(html, /<span>After 0\.17<\/span>/);
  assert.match(html, /href="https:\/\/github\.com\/linkoinsight\/windfall\/issues\/204"/);
  assert.match(html, /<span>12 votes<\/span>/);
  assert.match(card(issues[2], 'now'), /<span>For 0\.17<\/span>.*<span>1 vote<\/span>/);
  const done = card(made(1), 'done');
  assert.match(done, /In 0\.16/); assert.doesNotMatch(done, /Vote/);
});

test('what somebody writes in an issue never becomes HTML or an address on the page', () => {
  const bad = { ...issues[0], title: '<img src=x onerror=alert(1)> "quoted"', body: '<script>alert(1)</script> hi & [here](javascript:alert(1)) <b onclick="x">bold</b>', milestone: { title: '"><script>' }, url: 'javascript:alert(1)' };
  const html = card(bad, 'now');
  assert.doesNotMatch(html, /<script|<img|<b |javascript:/i);
  assert.match(html, /&lt;img src=x onerror=alert\(1\)&gt; &quot;quoted&quot;/);
  assert.equal(escape(`<a href='x'>&`), '&lt;a href=&#39;x&#39;&gt;&amp;');
});

test('the text of a card skips headings, lists, pictures and hidden notes, and is not long', () => {
  assert.equal(firstWords('<!-- note\nto self -->\n# Why\n\n![x](y.png)\n\n- a list\n\nThe **first** words, [with a link](https://x.y).\nAnd more.\n\nSecond.'), 'The first words, with a link. And more.');
  assert.equal(firstWords(null), '');
  const long = firstWords('word '.repeat(80));
  assert.ok(long.length <= 153 && long.endsWith(' …'), long);
});

test('more than four cards are folded away behind "and three more"', () => {
  const html = column(sort(issues).next, 'next');
  assert.match(html, /<summary>and three more<\/summary>/);
  assert.equal(count(html.split('<details>')[0], '<li>'), 4);
  assert.equal(count(html, '<li>'), 7);
  assert.doesNotMatch(column(sort(issues).now, 'now'), /<details>/);
  assert.match(column([], 'done'), /Nothing here right now/);
});

test('both pages are filled between their marks, and filling twice changes nothing more', () => {
  const once = fillPlan(page, issues), f = fillFront(front, issues);
  assert.equal(fillPlan(once, issues), once); assert.equal(fillFront(f, issues), f);
  assert.match(f, /<!-- plan:front -->\s*<li>Line up several big jobs<\/li>/);
  assert.equal(fillFront(front, []), front);
  assert.ok(once.includes('Working on now') && once.includes('Done lately'));
  assert.ok(once.includes('“Undo that” goes for files too'), 'what was done before stays until a planned issue is closed');
  assert.ok(!fillPlan(page, [...issues, made(1)]).includes('“Undo that” goes for files too'));
  assert.throws(() => between('no marks', 'now', ''), /missing/);
});

test('every work that is ready is also in the list for those without scripts, and has its pictures', () => {
  const window = {}; new Function('window', read('../works.js'))(window);
  for (const w of window.WORKS) {
    for (const file of [w.thumb, w.still, w.film].filter(Boolean)) assert.ok(existsSync(fileURLToPath(at('../' + file))), `${w.id}: ${file}`);
    if (w.ready) assert.ok(front.includes(`<li><a href="https://linkoinsight.github.io/${w.page}/">`), `${w.id} is missing in index.html`);
  }
});

test('nothing on the two pages is fetched from anybody else, and every file they name is there', () => {
  for (const [name, html, base] of [['front', front, '../'], ['plan', page, './']]) {
    for (const [, attr, url] of html.matchAll(/<(?:link|script|img|video|source|iframe)[^>]*?\s(href|src|data-src|data-poster)="([^"#]+)"/g)) {
      if (/rel="canonical"/.test(html.slice(html.indexOf(url) - 60, html.indexOf(url)))) continue;
      assert.doesNotMatch(url, /^(https?:)?\/\//, `${name}: ${attr} ${url}`);
      assert.ok(existsSync(fileURLToPath(at(base + url))), `${name}: ${url} is missing`);
    }
  }
});
