// The make-believe Windows for the programs that models wrote. Line by line: which program is to run, then what it does, then what came of it.
import fs from "node:fs";
import vm from "node:vm";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { Stop, VARIANTS, judge, makeWorld } from "./world.mjs";

const all = JSON.parse(fs.readFileSync(join(dirname(fileURLToPath(import.meta.url)), "papers.json"), "utf8"));
const runs = all.flatMap(p => VARIANTS[p.task].flatMap(v => ["name", "target"].flatMap(wait => ["part", "start"].map(match => ({ ...p, v: { ...v, wait, match } })))));

/** What a program does in Node itself. */
function inNode({ src, task, v }) {
  const { w, api } = makeWorld(task, v);
  let end = null;
  try { new vm.Script(src).runInContext(vm.createContext({ ...api }), { timeout: 5000 }); } catch (e) { end = e instanceof Stop ? e : { kind: "run", message: e.message }; }
  return tell(task, w, end);
}
const tell = (task, w, end) => { const j = judge(task, w, end); return { log: w.log.map(([, ...what]) => JSON.stringify(what)), said: w.said, ok: j.ok, how: j.how, stopped: end instanceof Stop }; };

let held, here;
const put = v => v === undefined || v === null ? null : typeof v === "function" ? { $h: held.push(v) - 1 } : Array.isArray(v) ? v.map(put) : typeof v === "object" ? ("taken" in v && "ext" in v ? { ...v } : { $h: held.push(v) - 1 }) : v;
const get = v => v && typeof v === "object" ? ("$h" in v ? held[v.$h] : Array.isArray(v) ? v.map(get) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, get(x)]))) : v ?? undefined;
const stopped = e => { if (e instanceof Stop) here.last = e; return e instanceof Stop; };
function step(m) {
  if (m.begin !== undefined) { const r = runs[m.begin]; if (!r) return null; held = []; here = { ...makeWorld(r.task, r.v), r }; return { src: r.src, name: `${r.from} ${JSON.stringify(r.v)}` }; }
  if (m.end) return { here: tell(here.r.task, here.w, m.end === "done" ? null : m.stop ? here.last : { kind: "run", message: m.end }), node: inNode(here.r) };
  const a = m.a.map(get);
  if (m.f) return { v: put(here.api[m.f](...a)) };
  const o = held[m.h];
  if (m.op === "get") return { v: put(o[m.n]) };
  if (m.op === "set") { o[m.n] = a[0]; return { v: null }; }
  const f = m.n ? o[m.n] : o;
  return { v: put(typeof f === "function" ? f.apply(o, a) : f) };
}
createInterface({ input: process.stdin }).on("line", l => { let r; try { r = step(JSON.parse(l)); } catch (e) { r = { fault: e.message, stop: stopped(e) }; } fs.writeSync(1, JSON.stringify(r) + "\n"); });
