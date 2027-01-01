//# totals by customer
const rows = [["Anna", 100], ["Bo", 50], ["Anna", 25.5]];
const totals = {};
for (const [name, amount] of rows) {
  totals[name] = (totals[name] || 0) + amount;
}
const sorted = Object.entries(totals).sort((a, b) => b[1] - a[1]);
for (const [name, sum] of sorted) out(`${name}: ${sum.toFixed(2)}`);
out(totals);
//# csv to objects
const csv = "name,age,city\nAnna,34,Oslo\nBo,41,\"Bergen, West\"\n";
const [head, ...lines] = csv.trim().split("\n");
const keys = head.split(",");
const parse = line => { const cells = []; let cell = "", quoted = false; for (const c of line) { if (c === '"') quoted = !quoted; else if (c === "," && !quoted) { cells.push(cell); cell = ""; } else cell += c; } cells.push(cell); return cells; };
const people = lines.map(l => Object.fromEntries(parse(l).map((v, i) => [keys[i], v])));
out(people);
out(people.filter(p => Number(p.age) > 35).map(p => p.name));
//# word count
const text = "The cat and the dog and THE bird.";
const counts = new Map();
for (const w of text.toLowerCase().match(/[a-z]+/g)) counts.set(w, (counts.get(w) ?? 0) + 1);
out([...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, 3));
//# first missing number
const nums = [3, 4, -1, 1];
let n = 1;
while (nums.includes(n)) n++;
out(n);
//# fizz
let s = "";
for (let i = 1; i <= 15; i++) s += (i % 15 === 0 ? "FizzBuzz" : i % 3 === 0 ? "Fizz" : i % 5 === 0 ? "Buzz" : i) + (i < 15 ? "," : "");
out(s);
//# primes with a label
const primes = [];
outer: for (let i = 2; i < 40; i++) {
  for (let j = 2; j * j <= i; j++) if (i % j === 0) continue outer;
  primes.push(i);
}
out(primes);
//# break out of two loops
let found = null;
search:
for (const [y, row] of [[1, 2], [3, 4], [5, 6]].entries()) {
  for (const [x, v] of row.entries()) {
    if (v === 4) { found = { x, y }; break search; }
  }
}
out(found);
//# a labelled block
let steps = [];
block: { steps.push(1); if (steps.length) break block; steps.push(2); }
out(steps);
//# closures count
function makeCounter(start = 0) { let n = start; return { up() { return ++n; }, down() { return --n; }, value: () => n }; }
const a = makeCounter(), b = makeCounter(10);
a.up(); a.up(); b.down();
out([a.value(), b.value()]);
//# each round has its own names
const fs = [];
for (let i = 0; i < 3; i++) fs.push(() => i);
for (const x of ["a", "b"]) fs.push(() => x);
for (var v = 0; v < 2; v++) fs.push(() => v);
out(fs.map(f => f()));
//# changing the counter in a closure round
const gs = [];
for (let i = 0; i < 4; i++) { gs.push(() => i); i++; }
out(gs.map(g => g()));
//# hoisting
out(typeof later, later());
function later() { return inner(); function inner() { return "in"; } }
out(x1);
var x1 = 5;
out(x1);
//# functions in blocks
if (true) { function hi() { return "hi"; } out(hi()); }
{ out(low()); function low() { return "low"; } }
out(hi());
//# try and finally
function f(k) {
  try {
    if (k === 1) return "return";
    if (k === 2) throw new Error("bad");
    return "end";
  } catch (e) {
    return "caught " + e.message;
  } finally {
    out("finally " + k);
  }
}
out(f(1), f(2), f(3));
//# finally wins
function g() { try { return 1; } finally { return 2; } }
function h() { for (const x of [1, 2, 3]) { try { continue; } finally { if (x === 2) return x; } } }
function k() { while (true) { try { return "a"; } finally { break; } } return "b"; }
out(g(), h(), k());
//# rethrown and nested
try {
  try { null.x; } catch (e) { out(e instanceof TypeError); throw new Error("outer", { cause: e }); } finally { out("f"); }
} catch (e) { out(e.message, e.cause instanceof TypeError); }
//# what can be thrown
for (const t of [1, "s", null, undefined, { a: 1 }, new RangeError("r")]) { try { throw t; } catch (e) { out(e); } }
//# catch without a name
let ok = true;
try { JSON.parse("{"); } catch { ok = false; }
out(ok);
//# an error of my own
class_ = 1;
function NotFound(what) { const e = new Error(what + " not found"); e.name = "NotFound"; e.what = what; return e; }
try { throw NotFound("cat"); } catch (e) { out(e.name, e.message, e.what, String(e), `${e}`); }
//# errors end it
out(1);
null.foo;
out(2);
//# an error that is thrown ends it
out(1);
throw new Error("stop here");
//# unknown names
out("before");
nope();
//# a constant
const c = 1;
try { c = 2; } catch (e) { out(e.name); }
out(c);
//# switch
function kind(x) {
  switch (typeof x) {
    case "number": case "bigint": return "n";
    case "string": { const l = x.length; return "s" + l; }
    default: return "?";
    case "boolean": return "b";
  }
}
out([1, "abc", true, null].map(kind));
//# switch falls through
const got = [];
for (const x of [1, 2, 3, 9]) {
  switch (x) { case 1: got.push("one"); case 2: got.push("two"); break; default: got.push("other"); case 3: got.push("three"); }
}
out(got);
//# switch on true
const age = 42;
switch (true) { case age < 18: out("child"); break; case age < 65: out("adult"); break; default: out("old"); }
//# do while
let i = 0;
do { i += 3; if (i === 6) continue; out(i); } while (i < 10);
//# while with break
let q = [1, 2, 3], sum = 0;
while (q.length) { const x = q.shift(); if (x === 3) break; sum += x; q.push(x + 1); if (sum > 20) break; }
out(sum, q);
//# for with several names
for (let i = 0, j = 10; i < j; i += 3, j--) out([i, j]);
//# for without anything
let z = 0;
for (;;) { if (++z > 3) break; }
out(z);
//# for in
const o1 = { b: 1, a: 2, 2: "x", 1: "y" };
for (const k in o1) out(k, o1[k]);
for (const i in ["p", "q"]) out(typeof i, i);
for (const i in "ab") out(i);
//# for of over everything
for (const c of "å1") out(c);
for (const [k, v] of new Map([["a", 1], ["b", 2]])) out(k + v);
for (const x of new Set([3, 3, 4])) out(x);
for (const [k, v] of Object.entries({ x: { y: 1 } })) out(k, v.y);
let last; for (last of [1, 2]); out(last);
//# a list that grows
const grow = [1];
for (const x of grow) if (x < 6) grow.push(x * 2);
out(grow);
//# a set that changes
const seen = new Set([1, 2, 3]);
for (const x of seen) { out(x); if (x === 1) seen.delete(2); if (x < 5) seen.add(x + 4); }
out([...seen]);
//# a map that changes
const mm = new Map([["a", 1], ["b", 2]]);
mm.forEach((v, k) => { out(k); if (k === "a") { mm.delete("b"); mm.set("c", 3); } });
out(mm.size);
//# destructuring
const { name, address: { city = "none", zip } = {}, tags: [first, ...more] = [], ...others } = { name: "Eva", address: { zip: 123 }, tags: ["x", "y", "z"], age: 5, ok: true };
out(name, city, zip, first, more, others);
let p = 1, r = 2;
[p, r] = [r, p];
out(p, r);
const obj = {};
({ a: obj.first, b: [obj.second] } = { a: 1, b: [2] });
out(obj);
//# defaults see each other
const area = ({ w = 2, h = w * 2 } = {}) => w * h;
out(area(), area({ w: 3 }), area({ h: 1 }));
function withDefault(a, b = () => a) { a = 5; return b(); }
out(withDefault(1));
//# spread and rest
const base = { a: 1, b: { c: 2 } };
const copy = { ...base, a: 9, d: 4 };
copy.b.c = 7;
out(base, copy);
const add = (...xs) => xs.reduce((s, x) => s + x, 0);
out(add(), add(...[1, 2], 3, ...new Set([4])));
//# optional things
const cfg = { a: { list: [1, 2], fn: x => x + 1 }, zero: 0, empty: "" };
out(cfg.a?.list?.[1], cfg.b?.list?.[1].x.y, cfg.a.fn?.(1), cfg.a.no?.(1), cfg.zero ?? 5, cfg.empty || "x", cfg?.["a"]?.list.length);
let count = 0;
const cnt = () => ++count;
null?.[cnt()];
undefined?.x(cnt());
out(count);
//# assignments with a condition
let u, w = 0, t = "x";
u ??= 5; u ??= 6; w ||= 7; t &&= "y";
const m1 = { a: 1 };
m1.b ??= []; m1.b.push(1); m1.a &&= 0; m1.a ||= 3;
out(u, w, t, m1);
//# what is worked out once and in what order
const log = [];
const step = (n, v) => { log.push(n); return v; };
const arr = [1, 2, 3];
let idx = 0;
arr[idx++] += 10;
arr[idx++]++;
step(1, arr)[step(2, 2)] = step(3, 99);
step(4, { x: 1 }).x += step(5, 1);
out(arr, idx, log);
//# order of arguments
const order = [];
const l = x => { order.push(x); return x; };
out(l(1) + l(2) * l(3), [l(4), l(5)].length, { [l(6)]: l(7) });
out(order);
//# truth
const vals = [0, -0, NaN, "", " ", "0", null, undefined, [], {}, false, "false"];
out(vals.map(v => v ? 1 : 0).join(""));
out(vals.filter(Boolean).length);
//# template texts
const nested = `a${[1, 2].map(x => `<${x}>`).join("")}b${`c${"d"}`}`;
out(nested, `line1
line2`, `\${not}`, `${1 + 1}${"a"}`, `{}}{`);
//# String.raw
out(String.raw`C:\temp\new${1 + 1}\u`, String.raw`a\`b`);
//# tagged
const tag = (parts, ...vals) => parts.length + ":" + vals.join("|");
out(tag`a${1}b${2}c`, tag``);
//# this in methods
const person = { name: "Ola", hi() { return "hi " + this.name; }, late: function () { return [1].map(() => this.name)[0]; } };
out(person.hi(), person.late());
const other = { name: "Pia", hi: person.hi };
out(other.hi());
//# made with new
function Point(x, y) { this.x = x; this.y = y; }
const pt = new Point(1, 2);
out(pt.x + pt.y, Object.keys(pt));
//# memo
const memo = {};
const fib = n => n < 2 ? n : memo[n] ?? (memo[n] = fib(n - 1) + fib(n - 2));
out(fib(50), Object.keys(memo).length);
//# recursion over a tree
const tree = { v: 1, kids: [{ v: 2, kids: [{ v: 3 }] }, { v: 4 }] };
const walk = (n, d = 0) => [" ".repeat(d) + n.v, ...(n.kids ?? []).flatMap(k => walk(k, d + 1))];
out(walk(tree).join("\n"));
const total = n => n.v + (n.kids || []).reduce((s, k) => s + total(k), 0);
out(total(tree));
//# mutual recursion
function even(n) { return n === 0 ? true : odd(n - 1); }
function odd(n) { return n === 0 ? false : even(n - 1); }
out(even(10), odd(7));
//# curry and compose
const compose = (...fs) => x => fs.reduceRight((v, f) => f(v), x);
const inc = x => x + 1, dbl = x => x * 2;
out(compose(inc, dbl)(5), [1, 2, 3].map(compose(dbl, inc)));
//# group by month
const invoices = [{ date: "2026-11-03", sum: 100 }, { date: "2026-12-01", sum: 50 }, { date: "2026-11-20", sum: 25 }];
const byMonth = invoices.reduce((acc, { date, sum }) => { const k = date.slice(0, 7); (acc[k] ??= []).push(sum); return acc; }, {});
out(byMonth);
for (const [k, v] of Object.entries(byMonth)) out(`${k}: ${v.reduce((a, b) => a + b, 0)}`);
//# days between
const d1 = new Date("2026-03-01"), d2 = new Date("2026-04-01");
out((d2 - d1) / 86400000, Math.round((d2 - d1) / (1000 * 60 * 60 * 24)));
const due = new Date(d1); due.setDate(due.getDate() + 30);
out(due.toISOString().slice(0, 10), d1.toISOString().slice(0, 10));
//# last day of each month
const ends = Array.from({ length: 12 }, (_, m) => new Date(2028, m + 1, 0).getDate());
out(ends);
//# format a date by hand
const day = new Date(2026, 0, 5, 7, 3, 9);
const pad = n => String(n).padStart(2, "0");
out(`${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())} ${pad(day.getHours())}:${pad(day.getMinutes())}:${pad(day.getSeconds())}`);
out(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][day.getDay()]);
//# week number
function week(d) { const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate())); t.setUTCDate(t.getUTCDate() + 4 - (t.getUTCDay() || 7)); const y = new Date(Date.UTC(t.getUTCFullYear(), 0, 1)); return Math.ceil(((t - y) / 86400000 + 1) / 7); }
out(week(new Date(2026, 11, 30)), week(new Date(2027, 0, 1)), week(new Date(2026, 0, 1)));
//# sort by several keys
const items = [{ n: "pen", p: 2, c: "b" }, { n: "cup", p: 5, c: "a" }, { n: "bag", p: 2, c: "a" }, { n: "hat", p: 5, c: "b" }];
out(items.toSorted((a, b) => b.p - a.p || a.n.localeCompare(b.n)).map(i => i.n));
out([...items].sort((a, b) => (a.c > b.c) - (a.c < b.c)).map(i => i.n));
items.sort((a, b) => a.p < b.p ? -1 : a.p > b.p ? 1 : 0);
out(items.map(i => i.n));
//# stable sort
out(Array.from({ length: 30 }, (_, i) => ({ i, k: i % 3 })).sort((a, b) => a.k - b.k).map(x => x.i).join(" "));
//# sort numbers as texts by mistake
out([1, 5, 10, 25, 100, 2].sort(), [1, 5, 10, 25].sort((a, b) => a < b), [3, 1, 2].sort(() => 0));
//# unique and chunks
const uniq = a => [...new Set(a)];
const chunk = (a, n) => a.length ? [a.slice(0, n), ...chunk(a.slice(n), n)] : [];
out(uniq([1, 2, 2, 3, 1]), chunk([1, 2, 3, 4, 5], 2));
//# zip and transpose
const matrix = [[1, 2, 3], [4, 5, 6]];
out(matrix[0].map((_, i) => matrix.map(r => r[i])));
out(["a", "b"].map((k, i) => [k, [1, 2][i]]));
//# markdown table
const data = [{ Name: "Anna", Sum: 10 }, { Name: "Bo", Sum: 2000 }];
const cols = Object.keys(data[0]);
const width = cols.map(c => Math.max(c.length, ...data.map(r => String(r[c]).length)));
const line = cells => "| " + cells.map((c, i) => String(c).padEnd(width[i])).join(" | ") + " |";
out([line(cols), line(width.map(w => "-".repeat(w))), ...data.map(r => line(cols.map(c => r[c])))].join("\n"));
//# parse an address
const m2 = "https://www.example.com:8080/a/b?x=1&y=two#top".match(/^(\w+):\/\/([^/:]+)(?::(\d+))?(\/[^?#]*)?(?:\?([^#]*))?(?:#(.*))?$/);
out(m2.slice(1));
out(Object.fromEntries(m2[5].split("&").map(kv => kv.split("="))));
//# replace with a table
const table = { "&": "&amp;", "<": "&lt;", ">": "&gt;" };
out("a<b & c>d".replace(/[&<>]/g, c => table[c]));
out("Hi {name}, you are {age}".replace(/\{(\w+)\}/g, (_, k) => ({ name: "Bo", age: 5 })[k] ?? "?"));
//# loop with exec
const re = /(\w)(\d)/g;
let hit;
while ((hit = re.exec("a1 b2 c3")) !== null) out(hit[1] + hit[2], hit.index, re.lastIndex);
out(re.lastIndex);
//# test with g keeps its place
const rg = /a/g;
out(rg.test("aa"), rg.lastIndex, rg.test("aa"), rg.test("aa"), rg.lastIndex);
//# file names
const files = ["report.PDF", "photo.jpeg", "archive.tar.gz", "README", ".hidden"];
out(files.map(f => f.includes(".") ? f.slice(f.lastIndexOf(".") + 1).toLowerCase() : ""));
out(files.map(f => f.replace(/\.[^.]+$/, "")));
out(files.filter(f => /\.(pdf|jpe?g)$/i.test(f)));
//# paths
const path = "C:/Users/me/Documents/a file.txt";
const parts = path.split("/");
out(parts.pop(), parts.at(-1), parts.join("\\"));
//# money
const parseMoney = s => parseFloat(s.replace(/[^\d,.-]/g, "").replace(/\.(?=\d{3})/g, "").replace(",", "."));
out(["1.234,50 kr", "99", "-12,5", "SEK 1 000"].map(parseMoney));
//# vat
const net = [100, 249.9, 0.1 + 0.2];
out(net.map(x => Math.round(x * 125) / 100), net.map(x => (x * 1.25).toFixed(2)), net.reduce((a, b) => a + b));
//# binary and back
out((13).toString(2).padStart(8, "0"), parseInt("00001101", 2), [..."Hi"].map(c => c.charCodeAt(0).toString(16)).join(" "));
//# roman numbers
const roman = n => [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]].reduce((s, [v, r]) => { while (n >= v) { s += r; n -= v; } return s; }, "");
out([1994, 2026, 49].map(roman));
//# palindromes
const isPal = s => { const t = s.toLowerCase().replace(/[^a-zåäö]/g, ""); return t === [...t].reverse().join(""); };
out(isPal("Ni talar bra latin"), isPal("no"));
//# caesar
const caesar = (s, k) => s.replace(/[a-z]/gi, c => { const b = c <= "Z" ? 65 : 97; return String.fromCharCode((c.charCodeAt(0) - b + k + 26) % 26 + b); });
out(caesar("Hello, World", 3), caesar(caesar("abc", 5), -5));
//# bubble sort
const bs = [5, 1, 4, 2, 8];
for (let i = 0; i < bs.length; i++) for (let j = 0; j < bs.length - i - 1; j++) if (bs[j] > bs[j + 1]) [bs[j], bs[j + 1]] = [bs[j + 1], bs[j]];
out(bs);
//# binary search
const bin = (a, x) => { let lo = 0, hi = a.length - 1; while (lo <= hi) { const mid = (lo + hi) >> 1; if (a[mid] === x) return mid; if (a[mid] < x) lo = mid + 1; else hi = mid - 1; } return -1; };
out(bin([1, 3, 5, 7, 9], 7), bin([1, 3], 2));
//# a queue of work
const jobs = [{ id: 1, needs: [] }, { id: 2, needs: [1] }, { id: 3, needs: [1, 2] }, { id: 4, needs: [9] }];
const done = new Set();
let moved = true;
while (moved) { moved = false; for (const j of jobs) if (!done.has(j.id) && j.needs.every(n => done.has(n))) { done.add(j.id); moved = true; } }
out([...done], jobs.filter(j => !done.has(j.id)).map(j => j.id));
//# async one after the other
const wait = ms => new Promise(r => setTimeout(r, ms));
async function work(n) { await wait(1); return n * 2; }
const results = [];
for (const n of [1, 2, 3]) results.push(await work(n));
out(results);
out(await Promise.all([1, 2].map(work)));
out(await Promise.all([1, 2].map(async x => { const y = await work(x); return y + 1; })));
//# async errors
async function fails(x) { if (x) throw new Error("no " + x); return "yes"; }
try { await fails(1); } catch (e) { out(e.message); }
out(await fails(2).catch(e => "c:" + e.message), await fails(0));
const settled = await Promise.allSettled([fails(3), fails(0)]);
out(settled.map(s => s.status), settled[0].reason.message, settled[1].value);
//# async errors in a list
const probe = async x => { if (x % 2) throw new Error("odd " + x); return x; };
const all = await Promise.allSettled([1, 2, 3].map(probe));
out(all.filter(r => r.status === "fulfilled").map(r => r.value), all.filter(r => r.status === "rejected").map(r => r.reason.message));
try { await Promise.all([2, 3, 5].map(probe)); } catch (e) { out(e.message); }
//# a promise kept and waited for later
async function bad() { throw new Error("late"); }
const pr = bad();
out("goes on");
try { await pr; } catch (e) { out(e.message); }
//# jobs pushed and waited for
const later2 = [];
for (const x of [1, 2, 3]) later2.push((async () => { if (x === 2) throw new Error("two"); return x; })());
out((await Promise.allSettled(later2)).map(r => r.value ?? r.reason.message));
//# try again
let tries = 0;
async function flaky() { if (++tries < 3) throw new Error("again"); return "done after " + tries; }
async function retry(f, n) { for (let i = 0; i < n; i++) { try { return await f(); } catch (e) { if (i === n - 1) throw e; } } }
out(await retry(flaky, 5));
//# new Promise that rejects
const rej = () => new Promise((ok, no) => no(new Error("r")));
out(await rej().catch(e => e.message));
try { await rej(); } catch (e) { out("c " + e.message); }
out(await new Promise(ok => { ok(1); ok(2); }));
//# implicit names
total2 = 0
for (x of [1, 2, 3]) total2 += x
out(total2, x)
//# no semicolons
const aa = [1, 2, 3]
const bb = aa.map(x => x * 2)
let cc = bb.length
cc++
out(aa, bb)
out(cc)
if (cc > 3) out("yes")
else out("no")
//# a return without a value on its line
function ret() {
  return
  5;
}
out(ret());
//# comma and void
let ci = 0;
for (let a = 0, b = 5; a < b; a++, b--) ci += a * b;
out((ci++, ci), void ci);
//# strings compared
out(["b", "a", "C", "Å", "å", "10", "9"].sort(), ["b", "a", "C", "Å", "å", "10", "9"].sort((x, y) => x < y ? -1 : x > y ? 1 : 0));
//# numbers from texts
const raw = "Temp: 21.5C, 19C; -3.2C";
const temps = raw.match(/-?\d+(\.\d+)?/g).map(Number);
out(temps, Math.max(...temps), Math.min(...temps), (temps.reduce((a, b) => a + b) / temps.length).toFixed(2));
//# lines
const report = `
  Name: Anna
  Age:  34

  City: Oslo
`;
const info = Object.fromEntries(report.split("\n").map(l => l.trim()).filter(Boolean).map(l => { const [k, ...v] = l.split(":"); return [k.toLowerCase(), v.join(":").trim()]; }));
out(info);
//# keys that are numbers
const byYear = { 2026: "a", 2024: "b", x: "c", 2025: "d" };
out(Object.keys(byYear), Object.values(byYear), JSON.stringify(byYear));
byYear["1"] = "e"; delete byYear[2024];
out(Object.entries(byYear));
//# lists by reference
const ref = [1, 2]; const same = ref; same.push(3);
const shallow = [...ref]; shallow.push(4);
out(ref, shallow, ref === same, ref === shallow);
//# length changed
const len = [1, 2, 3, 4]; len.length = 2; len[4] = 9; out(len.length, len[4], len[3]); len.length = 0; out(len);
//# a map of lists
const groups = new Map();
for (const w of ["apple", "bob", "cat", "ape"]) { const k = w[0]; if (!groups.has(k)) groups.set(k, []); groups.get(k).push(w); }
out([...groups.entries()], groups.size, Object.fromEntries(groups));
//# objects as keys
const k1 = {}, k2 = {}; const mk = new Map([[k1, 1], [k2, 2]]);
out(mk.get(k1), mk.get(k2), mk.get({}), mk.has(k1));
//# typeof and checks
const check = v => Array.isArray(v) ? "list" : v === null ? "null" : typeof v;
out([[], null, {}, "", 0, undefined, () => 1].map(check));
//# numbers with a sign and thousands
const fmt = n => (n < 0 ? "-" : "") + Math.abs(n).toFixed(2).replace(/\B(?=(\d{3})+\.)/g, " ").replace(".", ",");
out([0, 5, 1234.5, -1234567.891].map(fmt));
//# deep equal
const eq = (a, b) => a === b || (typeof a === "object" && typeof b === "object" && a && b && Object.keys(a).length === Object.keys(b).length && Object.keys(a).every(k => eq(a[k], b[k])));
out(eq({ a: [1, { b: 2 }] }, { a: [1, { b: 2 }] }), eq({ a: 1 }, { a: 2 }), eq([], []), eq(null, {}));
//# json there and back
const state = { list: [1, 2, { x: null }], when: new Date(0), t: "ö\"\\" };
const back = JSON.parse(JSON.stringify(state));
out(back, typeof back.when, back.list[2].x);
//# lots of ifs
function size(n) { if (n < 10) { return "small"; } else if (n < 100) { return "medium"; } else { return "large"; } }
out(size(5), size(50), size(500));
if (false) out("no"); else if (null) { out("no"); } else out("else");
//# arguments
function sumAll() { let s = 0; for (let i = 0; i < arguments.length; i++) s += arguments[i]; return s; }
out(sumAll(1, 2, 3), sumAll());
//# getters of length
out([].length, "".length, [[]].length, "abc"["length"], [1, 2, 3]["length"]);
//# reduce to an object
out(["a", "b"].reduce((o, k, i) => ({ ...o, [k]: i }), {}), [["x", 1]].reduce((m, [k, v]) => m.set(k, v), new Map()));
//# nested loops with functions
const mul = [];
for (let r = 1; r <= 3; r++) { const row = []; for (let c = 1; c <= 3; c++) row.push(r * c); mul.push(row); }
out(mul);
//# a statement of every kind in one block
{
  let a = 1; const b = [2];
  if (a) { a++; } else { a--; }
  for (const x of b) { a += x; }
  while (a < 10) a *= 2;
  try { a.b.c; } catch (e) { a = -a; } finally { a--; }
  switch (a) { case -17: a = "s"; break; default: a = "d"; }
  out(a);
}
//# loops in loops while it is written
for (const g of ["x", "y"]) {
  out("start " + g);
  for (let i = 0; i < 2; i++) {
    if (i === 1 && g === "x") { out("skip"); continue; }
    out(g + i);
  }
  let j = 0;
  while (j < 2) { j++; if (j === 2) break; out("w" + j); }
  do { out("d"); } while (false);
  out("end " + g);
}
//# try in a loop
for (const x of [1, 0, 2]) {
  try {
    if (x === 0) throw new Error("zero");
    out(10 / x);
  } catch (e) {
    out(e.message);
    continue;
  } finally {
    out("f" + x);
  }
  out("after " + x);
}
//# an error deep inside of blocks
if (true) {
  for (const x of [1, 2]) {
    out(x);
    if (x === 2) {
      out("deep");
      undefined.boom;
    }
  }
}
out("never");
//# a function that stands below, used inside of a block
if (1) {
  for (const x of [1, 2]) {
    out(help(x));
  }
}
function help(x) { return more1(x) + 1; }
function more1(x) { return x * 100; }
//# return at the top
out(1);
if (true) { return; }
out(2);
//# return out of a loop at the top
for (const x of [1, 2, 3]) { out(x); if (x === 2) return x; }
out("no");
//# throw in finally
try { try { throw new Error("a"); } finally { throw new Error("b"); } } catch (e) { out(e.message); }
//# var in a loop and out of it
for (var vi = 0; vi < 3; vi++) { var inside = vi * 2; }
out(vi, inside);
function hoisted() { if (false) { var never = 1; } return never; }
out(hoisted());
//# shadowing
const sh = 1;
{ const sh = 2; { const sh = 3; out(sh); } out(sh); }
out(sh);
const shf = (sh) => { { let sh = 5; } return sh; };
out(shf(9));
//# functions as values
const ops = { "+": (a, b) => a + b, "-": (a, b) => a - b, "*": (a, b) => a * b };
const rpn = s => s.split(" ").reduce((st, t) => { if (ops[t]) { const b = st.pop(), a = st.pop(); st.push(ops[t](a, b)); } else st.push(+t); return st; }, [])[0];
out(rpn("3 4 + 2 *"), rpn("5 1 2 + 4 * + 3 -"));
//# iterate with index backwards
const bw = [1, 2, 3];
for (let i = bw.length - 1; i >= 0; i--) if (bw[i] % 2) bw.splice(i, 1);
out(bw);
//# list of what is common
const A = [1, 2, 3, 4], B = [3, 4, 5];
out(A.filter(x => B.includes(x)), A.filter(x => !B.includes(x)), [...new Set([...A, ...B])]);
//# percent and rounding
const part = [33, 33, 34], whole = part.reduce((a, b) => a + b);
out(part.map(p => `${((p / whole) * 100).toFixed(1)}%`), Math.round(66.5), Math.round(-0.5));
//# numbers from different texts
out(["1,5", "1.5", " 2 ", "", "abc", null, undefined, true, [], [3], "0x10", "1e2"].map(x => Number(x)), ["12abc", "3.9", "", " 7 "].map(x => parseInt(x, 10)));
//# lines with tabs
const tsv = "a\tb\n1\t2\n3\t4";
out(tsv.split("\n").map(r => r.split("\t")), tsv.split(/\s/));
//# conditional chains
const grade = s => s >= 90 ? "A" : s >= 80 ? "B" : s >= 70 ? "C" : "F";
out([95, 85, 75, 10].map(grade));
//# a small template engine
const tpl = "{{#each items}}- {{name}}: {{price}}\n{{/each}}";
const items2 = [{ name: "Pen", price: 2 }, { name: "Cup", price: 5 }];
out(tpl.replace(/\{\{#each (\w+)\}\}([\s\S]*?)\{\{\/each\}\}/g, (_, k, body) => ({ items: items2 })[k].map(i => body.replace(/\{\{(\w+)\}\}/g, (_, f) => i[f])).join("")));
//# bits
let flags = 0; flags |= 1 << 2; flags |= 1; out(flags, !!(flags & 4), !!(flags & 2), flags ^ 1, flags << 3); flags &= ~1; out(flags); flags <<= 2; flags >>= 1; flags ^= 3; flags **= 2; flags %= 7; out(flags);
//# long chains
out(Array.from({ length: 20 }, (_, i) => i + 1).filter(n => n % 2).map(n => n ** 2).filter(n => n > 50).reduce((a, b) => a + b, 0));
//# text of functions and lists in texts
out(`${[1, [2, 3]]}`, `${() => 1}`, "" + [null], [undefined, null] + "", [] + 1, [{}] + "");
//# delete while going through
const del = { a: 1, b: 2, c: 3 };
for (const k of Object.keys(del)) if (del[k] === 2) delete del[k];
out(del, "b" in del);
//# dates in order
const ds = ["2026-05-01", "2025-01-15", "2026-01-01"].map(d => new Date(d)).sort((a, b) => a - b);
out(ds.map(d => d.toISOString().slice(0, 10)), ds[0] < ds[1], Math.max(...ds) === ds[2].getTime());
//# age
const ageAt = (birth, at) => { let a = at.getFullYear() - birth.getFullYear(); const m = at.getMonth() - birth.getMonth(); if (m < 0 || (m === 0 && at.getDate() < birth.getDate())) a--; return a; };
out(ageAt(new Date(1990, 5, 15), new Date(2026, 5, 14)), ageAt(new Date(1990, 5, 15), new Date(2026, 5, 15)));
//# workdays
let wd = new Date(2026, 11, 30), left = 3;
while (left) { wd.setDate(wd.getDate() + 1); if (wd.getDay() % 6) left--; }
out(wd.getMonth() + 1, wd.getDate());
//# minutes as hours
const hm = m => `${Math.floor(m / 60)}h ${m % 60}m`;
out([5, 60, 135].map(hm), "1:30".split(":").reduce((h, m) => h * 60 + +m, 0));
//# many names in one
let na = 1, nb = na + 1, nc; const nd = [na, nb, nc];
out(nd);
//# empty things
;;; if (1) ; else ; for (const x of []) out(x); while (0); out({}, [], "", {}.x);
//# comments everywhere
// first
/* second */ out(/* in */ 1 /* after */); // last
/* over
   lines */
out(2) /* a */ /* b */
out("// no comment", "/* nor this */", 4 / 2 / 1);
//# regex or divide
const four = 4, gg = 2, ii = 1;
out(four / gg / ii, [1] / 1, (4) / 2, /=/.test("="), "a/b".split(/\//), four /2);
//# an object that starts a line
const ob = { if: 1, class: 2, "a-b": 3, new: 4 };
out(ob.if + ob.class + ob["a-b"] + ob.new);
({ x: ob.y } = { x: 5 });
out(ob.y);
//# immediately called
(function () { out("iife"); })();
(() => { out("arrow"); })();
(async () => { out("async"); })();
!function () { out("bang"); }();
//# a very long expression
out(1 + 2 * 3 - 4 / 2 + 5 % 3 - (6 + 7) * 2 ** 2 + (8 > 7 ? 1 : 0) - +"3" + -"2" + ~1 + !0);
//# the name of an unknown error
try { undefinedName; } catch (e) { out(e.name, e instanceof ReferenceError); }
try { (void 0)(); } catch (e) { out(e.name); }
try { [].reduce((a, b) => a); } catch (e) { out(e.name); }
try { new Array(-1); } catch (e) { out(e.name); }
try { "x".repeat(-1); } catch (e) { out(e.name); }
try { (1).toFixed(101); } catch (e) { out(e.name); }
try { null[0]; } catch (e) { out(e.name); }
try { const { a } = null; } catch (e) { out(e.name); }
try { const [a] = 5; } catch (e) { out(e.name); }
try { new Date(NaN).toISOString(); } catch (e) { out(e.name); }
try { decodeURIComponent("%"); } catch (e) { out(e.name); }
try { ({}).x.y; } catch (e) { out(e.name); }
try { (5)(); } catch (e) { out(e.name); }
try { for (const x of 5); } catch (e) { out(e.name); }
try { [].at.x.y; } catch (e) { out(e.name); }
try { new RegExp("["); } catch (e) { out(e.name); }
try { JSON.parse(undefined); } catch (e) { out(e.name); }
try { const a = {}; a.a = a; JSON.stringify(a); } catch (e) { out(e.name); }
try { let f = () => f(); f(); } catch (e) { out(e.name); }
//# a return with its value on the next line
function f() {
  return
  5;
}
out(f());
//# new lines before brackets and signs
const a = [1, 2, 3]
const b = a
[1]
out(b);
let i = 1
let j = i
++j
out(i, j);
const g = x => x
(5)
out(typeof g);
//# var in blocks that do not run
if (false) { var late = 1; }
out(late);
for (var k = 0; k < 2; k++) { var inside = k; }
out(k, inside);
{ var deep = "d"; }
out(deep);
//# functions in blocks
if (true) { function inBlock() { return "b"; } out(inBlock()); }
{ out(typeof later); function later() { } }
for (const n of [1, 2]) { function twice() { return n * 2; } out(twice()); }
//# the same name inside and outside
let x = "outer";
{ let x = "inner"; out(x); { const x = "innermost"; out(x); } out(x); }
out(x);
for (let x = 0; x < 1; x++) out(x);
(x => out(x))("argument");
out(x);
//# continue in all loops
for (let i = 0; i < 4; i++) { if (i % 2) continue; out(i); }
let w = 0; while (w < 4) { w++; if (w % 2) continue; out(w); }
let d = 0; do { d++; if (d === 2) continue; out(d); } while (d < 3);
for (const c of "abc") { if (c === "b") continue; out(c); }
for (const key in { a: 1, b: 2, c: 3 }) { if (key === "b") continue; out(key); }
//# labels
rows: for (let r = 0; r < 3; r++) { for (let c = 0; c < 3; c++) { if (c === 1) continue rows; if (r === 2) break rows; out(r, c); } }
block: { out("in"); if (true) break block; out("never"); }
out("after");
//# a switch in a loop with continue and break
for (const t of ["a", "b", "c", "d"]) { switch (t) { case "a": continue; case "b": out("b"); break; case "c": out("c"); default: out("fell", t); } out("end", t); }
//# a switch with names of its own
switch (2) { case 1: { const v = 1; out(v); break; } case 2: { const v = 2; out(v); } case 3: out("on"); }
switch ("x") { }
switch ("x") { default: out("only"); }
switch (NaN) { case NaN: out("no"); break; default: out("NaN is nothing"); }
//# finally wins
function t1() { try { return "try"; } finally { out("finally"); } }
function t2() { try { throw new Error("x"); } catch (e) { return "caught"; } finally { out("finally 2"); } }
function t3() { for (const x of [1, 2]) { try { continue; } finally { out("f", x); } } return "end"; }
function t4() { try { return "a"; } finally { return "b"; } }
out(t1(), t2(), t3(), t4());
//# an error in a catch, and one thrown on
try { try { throw new Error("one"); } catch (e) { throw new Error(e.message + " two"); } finally { out("f"); } } catch (e) { out(e.message); }
try { try { null.x; } catch (e) { if (!(e instanceof RangeError)) throw e; } } catch (e) { out(e.name); }
//# changing a list while it is gone through
const q = [1, 2, 3];
for (const v of q) { out(v); if (v === 1) q.push(9); if (v === 2) q.shift(); }
out(q);
const s = new Set([1, 2]); for (const v of s) { out(v); if (v < 5) s.add(v + 3); }
const m = new Map([["a", 1]]); for (const [k, v] of m) { out(k, v); if (v < 3) m.set(k + v, v + 1); m.delete("a"); }
//# closures keep their own
const fs = []; for (let i = 0; i < 3; i++) { let own = i * 10; fs.push(() => own++ + i); }
out(fs.map(f => f()), fs.map(f => f()));
const counter = () => { let c = 0; return { up: () => ++c, get: () => c }; };
const c1 = counter(), c2 = counter(); c1.up(); c1.up(); c2.up(); out(c1.get(), c2.get());
//# a loop variable that is changed in the body
for (let i = 0; i < 10; i++) { out(i); i += 3; }
for (let i = 0, n = 3; i < n; i++, n--) out(i, n);
for (let i = 3; i--;) out(i);
let z = 0; for (; ;) { if (z++ > 2) break; } out(z);
//# if and else without brackets
const kind = n => { if (n < 0) return "minus"; else if (n === 0) return "zero"; else return "plus"; };
out([-1, 0, 1].map(kind));
if (1) if (0) out("a"); else out("the nearest if");
if (0) ; else out("empty");
//# remarks everywhere
/* a */ out(/* b */ 1 /* c */, // d
  2 /* e
  f */); // g
out("not // a remark", 'nor /* this */', `nor // ${"this" /* but this */}`);
//# patterns and dividing
const n1 = 12, g1 = 2, i1 = 3;
out(n1 / g1 / i1, n1 /g1/ i1, (n1) / g1, [n1][0] / g1);
out(/[/]/.test("/"), "a/b".split(/\//), /a/g.flags);
const half = x => x / 2; out(half(8) / 2);
//# texts in texts in texts
const names = ["a", "b"];
out(`<${names.map(n => `[${n.toUpperCase() + `${n}`}]`).join("")}>`);
out(`line 1
line ${1 + 1}`, `\${not}`, `\``, `${"}"}`, `${{ a: 1 }.a}`);
//# destructuring in heads
for (const [k, { v }] of Object.entries({ a: { v: 1 }, b: { v: 2 } })) out(k, v);
for (const { id, tags: [first = "none"] = [] } of [{ id: 1, tags: ["x"] }, { id: 2, tags: [] }, { id: 3 }]) out(id, first);
const sum = ({ a, b } = { a: 1, b: 2 }) => a + b; out(sum(), sum({ a: 5, b: 5 }));
let p, r; ({ p, r = p } = { p: 7 }); out(p, r); [p, r] = [r + 1, p]; out(p, r);
const { length } = "four"; out(length); const { 0: zero, [1]: one } = ["z", "o"]; out(zero, one);
//# spread
const base = { a: 1, b: 2 }; out({ ...base, b: 3 }, { b: 3, ...base }, { ...null, ...undefined, ...[1, 2], ..."hi" });
out([...[1, 2], ..."ab", ...new Set([3])], Math.max(...[1, 9, 3], 5), [...new Map([[1, 2]])]);
//# words of the language as keys
const words = { if: 1, for: 2, new: 3, class: 4, default: 5, return: 6, in: 7 }; out(words.if + words.for + words.new + words.class + words.default + words.return + words.in);
const { if: cond, for: loop } = words; out(cond, loop); out("if" in words, words["new"]);
//# numbers as they are written
out(0xFF, 0b11, 0o17, 1e3, 1E-3, .5, 5., 1_000, 0.1 + 0.2, 1e21, 1e-7, 123456789.123, -0, [-0], `${-0}`, 1 / -0);
out(5..toString(), 5 .toFixed(1), 1.5.toFixed(), (5).toString().length);
//# order in which things are worked out
const seen = []; const see = x => { seen.push(x); return x; };
see(1) + see(2) * see(3); const ob = { [see("k")]: see("v") }; ob[see("p")] = see("q"); [see("x")][see(0)]; see(f => f)(see("arg"));
see(null) ?? see("right"); see(0) && see("never"); see(1) || see("never"); see(true) ? see("yes") : see("no");
out(seen.map(x => typeof x === "function" ? "f" : x));
//# a table of a page
const text = `Invoice\tCustomer\tAmount\n1001\tNordic AB\t1 250,50\n1002\tSjö & Co\t99,00\n\n1003\t"Quoted, Ltd"\t-10,5`;
const [head, ...lines] = text.split("\n").filter(Boolean).map(l => l.split("\t"));
const rowsOf = lines.map(l => Object.fromEntries(l.map((c, i) => [head[i].toLowerCase(), c.replace(/^"|"$/g, "")])));
const amount = s => Number(s.replace(/\s/g, "").replace(",", "."));
out(rowsOf, rowsOf.reduce((s, r) => s + amount(r.amount), 0).toFixed(2), rowsOf.toSorted((a, b) => amount(b.amount) - amount(a.amount)).map(r => r.invoice));
//# a small reader of CSV
function parse(csv) { const rows = [[]]; let cell = "", quoted = false; for (let i = 0; i < csv.length; i++) { const c = csv[i]; if (quoted) { if (c === '"') { if (csv[i + 1] === '"') { cell += '"'; i++; } else quoted = false; } else cell += c; } else if (c === '"') quoted = true; else if (c === ",") { rows.at(-1).push(cell); cell = ""; } else if (c === "\n") { rows.at(-1).push(cell); cell = ""; rows.push([]); } else cell += c; } rows.at(-1).push(cell); return rows; }
out(parse('a,"b, ""c""",d\n1,,"x\ny"'));
//# working days between two dates
const from = new Date(2026, 11, 21), to = new Date(2027, 0, 4); let days = 0;
for (const d = new Date(from); d <= to; d.setDate(d.getDate() + 1)) if (![0, 6].includes(d.getDay())) days++;
out(days, `${from.getFullYear()}-${String(from.getMonth() + 1).padStart(2, "0")}-${String(from.getDate()).padStart(2, "0")}`);
//# names of files made safe and unlike each other
const taken = new Set(); const safe = n => { let s = n.normalize("NFKD").replace(/[^\w.-]+/g, "_").replace(/^_+|_+$/g, ""), t = s, i = 1; while (taken.has(t.toLowerCase())) t = s.replace(/(\.\w+)?$/, ` (${++i})$1`); taken.add(t.toLowerCase()); return t; };
out(["Å b.txt", "A b.txt", "a B.TXT", "?*.doc", "x"].map(safe));
//# asking again until it is there
let tries = 0; const flaky = async () => { if (++tries < 3) throw new Error("not yet " + tries); return "there"; };
const again = async (f, n) => { for (let i = 1; ; i++) { try { return await f(); } catch (e) { out(e.message); if (i >= n) throw e; } } };
out(await again(flaky, 5), tries);
//# a tree gone through and drawn
const tree = { name: "root", kids: [{ name: "a", kids: [{ name: "a1" }] }, { name: "b" }] };
const draw = (n, depth = 0) => ["  ".repeat(depth) + n.name, ...(n.kids ?? []).flatMap(k => draw(k, depth + 1))]; out(draw(tree).join("\n"));
const count = ({ kids = [] }) => 1 + kids.reduce((s, k) => s + count(k), 0); out(count(tree));
//# a queue with what waits for what
const needs = { app: ["db", "log"], db: ["log"], log: [], web: ["app"] }; const done = [];
const visit = (n, path = []) => { if (path.includes(n)) throw new Error("circle"); if (done.includes(n)) return; needs[n].forEach(d => visit(d, [...path, n])); done.push(n); }; Object.keys(needs).forEach(n => visit(n)); out(done);
//# two lists compared
const old = [{ id: 1, n: "a" }, { id: 2, n: "b" }, { id: 3, n: "c" }], now = [{ id: 2, n: "B" }, { id: 3, n: "c" }, { id: 4, n: "d" }];
const byId = new Map(old.map(o => [o.id, o])); const diff = { added: [], changed: [], removed: [] };
for (const o of now) { const was = byId.get(o.id); if (!was) diff.added.push(o.id); else if (was.n !== o.n) diff.changed.push(o.id); byId.delete(o.id); } diff.removed = [...byId.keys()]; out(diff);
//# methods taken from what they belong to
const l = [3, 1]; const push = l.push.bind(l), { map, length } = l; push(5); out(l, map.call(l, x => x * 2), length, Array.prototype.slice.call("abc"), l.push.apply(l, [7, 8]));
try { map(x => x); } catch (e) { out(e.name); }
const max = Math.max.bind(null, 5), has = Object.prototype.hasOwnProperty; out(max(1, 9), max(1), has.call({ a: 1 }, "a"), [" a ", "b "].map(s => String.prototype.trim.call(s)));
//# each kind of value shown its own way
const flatten = x => x.forEach ? x.flatMap(flatten) : [x]; out(flatten([1, [2, [3]]]));
for (const [k, v] of Object.entries({ tags: ["a", "b"], text: "hello", n: 5 })) out(k, v.join ? v.join("+") : v.slice ? v.slice(0, 2) : v);
//# names that are made early and late
var fs = []; for (var i = 0; i < 3; i++) { fs.push(() => i); } out(fs.map(f => f())); let ls = []; for (let i = 0; i < 3; i++) { ls.push(() => i); i += 0; } out(ls.map(f => f()));
if (true) { function inner() { return "in"; } } out(inner(), typeof later, later2()); var later = 1; function later2() { return typeof later; }
let n = 0; do { n++; if (n === 2) continue; if (n > 4) break; } while (n < 10); out(n);
//# lists, Sets, Maps and objects that change while they are gone through
const s = new Set([1, 2]); for (const x of s) { if (x < 5) s.add(x + 2); } out([...s]);
const m = new Map([["a", 1]]); for (const [k, v] of m) { if (m.size < 4) m.set(k + "x", v + 1); m.delete("a"); } out([...m]);
const a = [1, 2, 3, 4]; for (const x of a) { if (x === 2) a.splice(0, 1); out(x); }
const o = { b: 1, a: 2, 1: 3, 0: 4 }; for (const k in o) { if (k === "b") delete o.a; out(k); }
//# finally has the last word
function f() { try { return "a"; } finally { out("f"); } } out(f());
function g() { for (const x of [1, 2, 3]) { try { if (x === 2) return x; } finally { if (x === 2) break; } } return "end"; } out(g());
const h = () => { try { throw new TypeError("t"); } catch (e) { return e instanceof TypeError && e instanceof Error; } finally { out("h"); } }; out(h());
//# the smallest distance between two words
const lev = (a, b) => { const d = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array(b.length).fill(0)]); for (let j = 1; j <= b.length; j++) d[0][j] = j; for (let i = 1; i <= a.length; i++) for (let j = 1; j <= b.length; j++) d[i][j] = Math.min(d[i - 1][j] + 1, d[i][j - 1] + 1, d[i - 1][j - 1] + (a[i - 1] !== b[j - 1])); return d[a.length][b.length]; };
out(lev("kitten", "sitting"), lev("", "abc"));
//# an invoice read out of a text
const text = `Invoice 1042
Date: 2026-11-05
Total: SEK 1,250.00
Due in 30 days`; const get = (re, d = null) => text.match(re)?.[1] ?? d; out(get(/Invoice (\d+)/), get(/Total: \w+ ([\d.,]+)/), get(/VAT: (.*)/, "-"));
out(Object.fromEntries(text.split("\n").map(l => l.trim()).filter(l => /:/.test(l)).map(l => l.split(/:\s*/))), parseFloat("1,250.00".replace(/,/g, "")), "1.250,00".replace(/\./g, "").replace(",", ".") * 1, (1250).toString().replace(/\B(?=(\d{3})+(?!\d))/g, " "));
//# an object with all sorts of keys that does things to itself
const store = { items: [], add(x) { this.items.push(x); return this; }, async load() { return this.items.length; }, ["k" + 1]: 2, "quoted key": 3, 5: "five", if: 1, of: 2 }; store.add(1).add(2); out(await store.load(), store.k1, store["quoted key"], store[5], store.if, store.of, Object.keys(store));
//# very long texts looked for in each other, taken apart and put together
const a = "ab".repeat(4e4), b = a + "c" + a; out(b.indexOf(a), b.indexOf(a, 1), b.lastIndexOf(a), b.lastIndexOf(a, 80000), b.lastIndexOf(a, 5), b.indexOf(a + "d"), b.startsWith(a + "x"), b.startsWith(a, 80001), b.endsWith(a), b.split(a).length, b.replaceAll(a, "x"), a.indexOf(b));
const s = "x".repeat(2e6), l = s + "y"; out([s, 1, null, s, "q"].join("-").slice(1999998, 2000006), s.concat("a", s, 1).slice(-3), `${1}a${s}b${s}c`.slice(-3), `${1}a${s}b${s}c${2}`.length, (l + s).replace("y", "[$&]").length, (l + s).split("y").map(x => x.length), /y(x*)/.exec(l + s)[1].length, l.indexOf(s + "y"), l.lastIndexOf("x".repeat(15e5) + "y"), l.indexOf(s + "z"), (l + l).lastIndexOf(l), (l + l).indexOf(l, 1));
for (const c of [" ", "\n", "\r\n", "\u00a0"]) { const t = c.repeat(5000); out((t + "a b" + t).trim(), (t + "a" + t).trimStart().length, (t + "a" + t).trimEnd().length, t.trim().length, Number(t), Number(t + "12" + t), parseInt(t + "7px"), parseFloat(t + "7.5px"), +(t + "1 2")); }
out(encodeURIComponent("å ä".repeat(3e4)).length, decodeURIComponent(encodeURIComponent("å €".repeat(3e4))) === "å €".repeat(3e4), Number("0".repeat(300) + "12"), JSON.parse("1".repeat(400)), new Error(a).message.length);
//# patterns that go on from where they were, and letters that are not what they look like
const re = /k*|x/y, s = "kkakx"; out(s.replace(re, "<$&>"), re.lastIndex, s.replace(re, "<$&>"), s.match(re), re.lastIndex); re.lastIndex = 9; out(s.replace(re, "!"), re.lastIndex, s.match(/a/y), s.replace(/k/gy, "-"), s.split(/k/y));
out(/i/i.test("ı"), /s/i.test("ſ"), /[a-z]/i.test("ı"), /\w/i.test("ſ"), /ä/i.test("Ä"), /[à-ö]/i.test("Å"), "İstanbul ırmak".replace(/i/gi, "_"), /ß/i.test("SS"), /É/i.test("é"));
