// Is everybody named in THIRD-PARTY-NOTICES.md whose work is in the program or is fetched by it?
//
//   node tools/notices.mjs           says what is missing, wrong or no longer there, and ends with 1 then
//   node tools/notices.mjs --write   puts the table of crates right, from Cargo.lock; what is fetched is written by hand, since its licence has to be read at its source
//
// The crates and their licences come from cargo itself; what is fetched from crates/wf-voice/src/packs.rs.
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const FILE = path.join(ROOT, 'THIRD-PARTY-NOTICES.md');
const [FROM, TO] = ['<!-- crates: node tools/notices.mjs --write -->', '<!-- /crates -->'];

/** Every crate that `windfall.exe` is built from and that is not ours: name, version, licence, and whether any of it is in the program or it only helps to build it. */
export function cratesOf(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map(n => [n.id, n])), packages = new Map(metadata.packages.map(p => [p.id, p]));
  const start = metadata.packages.find(p => p.name === 'windfall').id;
  const isMacro = p => p.targets.some(t => t.kind.includes('proc-macro'));
  const inside = new Set(), all = new Set();
  const walk = (id, isIn) => {
    if (isIn ? inside.has(id) : all.has(id)) return;
    all.add(id);
    if (isIn) inside.add(id);
    for (const d of nodes.get(id).deps) {
      const kinds = d.dep_kinds.map(k => k.kind);
      const normal = kinds.includes(null);
      if (!normal && !kinds.includes('build')) continue;
      walk(d.pkg, isIn && normal && !isMacro(packages.get(d.pkg)));
    }
  };
  walk(start, true);
  // Ours lie in crates/; what lies in vendor/ is somebody else's.
  return [...all].map(id => packages.get(id)).filter(p => p.source || /[\\/]vendor[\\/]/.test(p.manifest_path))
    .map(p => ({ name: p.name, version: p.version, licence: p.license ?? '', isIn: inside.has(p.id), isVendored: !p.source })).sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
}
export const rowOf = c => `| ${c.name} | ${c.version} | ${c.licence} | ${c.isIn ? 'is in the program' : 'only helps to build it'}${c.isVendored ? ', changed by us: vendor/README.md' : ''} |`;
/** The last part of every address that something is fetched from. */
export function fetchedIn(packs) {
  const code = packs.split('#[cfg(test)]')[0], all = new Set();
  for (const re of [/tiny!\("[^"]+", "([^"]+)"/g, /super3!\("([^"]+)"/g, /exact!\("[^"]+", "([^"]+)"/g, /\burl: "([^"]+)"/g]) for (const m of code.matchAll(re)) all.add(m[1].split('/').pop());
  return [...all];
}
export function wrongIn(notices, crates, fetched) {
  const wrong = [];
  const table = notices.split(FROM)[1]?.split(TO)[0];
  if (table === undefined) return ['the table of crates is not there'];
  const rows = table.split(/\r?\n/).filter(l => l.startsWith('| ') && !l.startsWith('| Crate') && !l.startsWith('| :'));
  const want = crates.map(rowOf);
  for (const r of want) if (!rows.includes(r)) wrong.push(`missing: ${r}`);
  for (const r of rows) if (!want.includes(r)) wrong.push(`not so any more: ${r}`);
  for (const c of crates) if (!c.licence) wrong.push(`${c.name} says nothing of its licence`);
  for (const f of fetched) if (!notices.includes(`\`${f}\``)) wrong.push(`fetched and not named: ${f}`);
  return wrong;
}
const tableOf = crates => [FROM, '| Crate | Version | Licence | |', '| :--- | :--- | :--- | :--- |', ...crates.map(rowOf), TO].join('\n');

export function look() {
  const env = { ...process.env, PATH: `${path.join(homedir(), '.cargo', 'bin')}${path.delimiter}${process.env.PATH}` };
  const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc'], { cwd: ROOT, env, maxBuffer: 256 << 20 }));
  const crates = cratesOf(metadata), fetched = fetchedIn(readFileSync(path.join(ROOT, 'crates/wf-voice/src/packs.rs'), 'utf8'));
  return { crates, fetched, wrong: wrongIn(readFileSync(FILE, 'utf8'), crates, fetched) };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  let r = look();
  if (process.argv[2] === '--write') {
    const t = readFileSync(FILE, 'utf8'), at = [t.indexOf(FROM), t.indexOf(TO)];
    if (at[0] < 0 || at[1] < at[0]) throw new Error('the table of crates has lost its marks');
    writeFileSync(FILE, t.slice(0, at[0]) + tableOf(r.crates) + t.slice(at[1] + TO.length));
    r = look();
  }
  for (const w of r.wrong) console.error(w);
  console.log(`${r.crates.length} crates and ${r.fetched.length} fetched files, ${r.wrong.length} wrong`);
  process.exitCode = r.wrong.length ? 1 : 0;
}
