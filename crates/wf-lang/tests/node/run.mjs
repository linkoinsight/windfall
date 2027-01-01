// Runs programs in Node and tells what each of them did, one JSON line for each: {name, src, out: [...], end}.
// node run.mjs <seed> <how many random ones>
import fs from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { random } from "./random.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const list = Object.getPrototypeOf([][Symbol.iterator]()), known = ["TypeError", "RangeError", "SyntaxError", "ReferenceError", "URIError"];

/** One text for every value, the same as the one in node.rs. */
export function told(v, depth = 0) {
  if (depth > 20) return "…";
  const all = a => a.map(x => told(x, depth + 1)).join(",");
  if (v === undefined || v === null || typeof v === "boolean") return String(v);
  if (typeof v === "number") return Object.is(v, -0) ? "-0" : String(v);
  if (typeof v === "string") return JSON.stringify(v.toWellFormed());
  if (typeof v !== "object") return "function";
  if (Array.isArray(v)) return `[${all(Array.from(v))}]`;
  // What gives one after the other is a list there.
  if (typeof v.next === "function") return `[${all([...v])}]`;
  if (v instanceof Set) return `Set(${all([...v])})`;
  if (v instanceof Map) return `Map(${all([...v])})`;
  if (v instanceof Date) return `Date(${v.getTime()})`;
  if (v instanceof RegExp) return `Regex(${v})`;
  if (v instanceof Error) return known.includes(v.name) ? v.name : `${v.name}(${v.message})`;
  return `{${Object.entries(v).map(([k, x]) => JSON.stringify(k) + ":" + told(x, depth + 1)).join(",")}}`;
}

const Async = Object.getPrototypeOf(async () => { }).constructor;
async function run(src) {
  const did = [];
  const before = new Set(Object.getOwnPropertyNames(globalThis));
  let end = "";
  try { end = "ended"; await new Async("out", src)((...all) => { did.push(all.map(x => told(x)).join(" ")); }); } catch (e) { end = told(e); }
  for (const k of Object.getOwnPropertyNames(globalThis)) if (!before.has(k)) delete globalThis[k];
  return { out: did, end };
}

const programs = [];
for (const [i, l] of fs.readFileSync(join(here, "lines.js"), "utf8").split("\n").entries()) if (l.trim() && !l.startsWith("//#")) programs.push({ name: `lines.js:${i + 1}`, src: `out(${l});` });
for (const p of fs.readFileSync(join(here, "programs.js"), "utf8").split(/^\/\/# /m).slice(1)) { const n = p.indexOf("\n"); programs.push({ name: p.slice(0, n).trim(), src: p.slice(n + 1) }); }
const [seed, many] = process.argv.slice(2).map(Number);
programs.push(...random(seed || 1, many || 0));

let said = [];
process.on("unhandledRejection", () => { });
for (const p of programs) said.push(JSON.stringify({ ...p, ...await run(p.src) }));
fs.writeSync(1, said.join("\n") + "\n");
