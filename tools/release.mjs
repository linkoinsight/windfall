// Everything that is published of a version, made in one go into dist/ and checked against itself. It publishes nothing: at the end it prints the one command that would.
//
//   node tools/release.mjs --key <private.pem>   builds, packs for 0.17's updater, signs for our own, and checks
//   node tools/release.mjs --check               only looks at what lies in dist/
//
// dist/
//   program/Windfall.exe, LICENSE, THIRD-PARTY-NOTICES.md      what goes into the package for 0.17
//   Windfall-Setup.exe                                         the same program: it installs itself
//   velopack/releases.win.json, Windfall.Desktop-<v>-full.nupkg   what 0.17 looks for
//   stable.json, stable.json.sig                               what 0.18 and later look for
//   release.json                                               which commit it was made from
//
// docs/RELEASING.md says what comes before and after. The private key is only ever given on to tools/sign.mjs as a path.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { spawnSync } from 'node:child_process';
import { homedir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { look } from './notices.mjs';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIST = path.join(ROOT, 'dist');
const REPO = 'linkoinsight/windfall';
// The one that 0.17 was made with, and that its own Update.exe is of.
const VPK = '1.2.161';
const VPK_AT = path.join(ROOT, 'target', `vpk-${VPK}`);

const fail = why => { console.error(why); process.exit(1); };
const at = (...p) => path.join(DIST, ...p);
const shown = p => path.relative(ROOT, p);
const sum = (b, how = 'sha256') => crypto.createHash(how).update(b).digest('hex');
const env = { ...process.env, PATH: `${path.join(homedir(), '.cargo', 'bin')}${path.delimiter}${process.env.PATH}`, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? '4', DOTNET_ROLL_FORWARD: 'Major', DOTNET_CLI_TELEMETRY_OPTOUT: '1', DOTNET_NOLOGO: '1' };
function run(what, args) {
  console.log(`> ${[path.basename(what), ...args].join(' ')}`);
  const r = spawnSync(what, args, { cwd: ROOT, env, stdio: 'inherit', windowsHide: true });
  if (r.status !== 0) fail(`${path.basename(what)} did not do it (${r.status ?? r.error?.message})`);
}
const asked = (what, args) => { const r = spawnSync(what, args, { cwd: ROOT, env, encoding: 'utf8', windowsHide: true, timeout: 60_000 }); return r.status === 0 ? r.stdout.trim() : null; };
const versionHere = () => /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8').replace(/\r\n/g, '\n'))?.[1] ?? fail('Cargo.toml says no version');
const packageOf = v => `Windfall.Desktop-${v}-full.nupkg`;
const addressOf = v => `https://github.com/${REPO}/releases/download/v${v}/Windfall-Setup.exe`;
/** What goes up, in this order. */
const files = v => [at('Windfall-Setup.exe'), at('velopack', 'releases.win.json'), at('velopack', packageOf(v)), at('stable.json'), at('stable.json.sig'), at('THIRD-PARTY-NOTICES.md')];

// ---- made

function make(key) {
  if (!key || !fs.existsSync(key)) fail('usage: node tools/release.mjs --key <private.pem>  |  --check\nThe key is made once, by: node tools/sign.mjs new <private.pem>');
  // Whatever is published can be found again.
  if (asked('git', ['status', '--porcelain', '--untracked-files=no']) !== '') fail('there are changes that are in no commit');
  const v = versionHere(), missing = look().wrong;
  if (missing.length) fail(`${missing.join('\n')}\nTHIRD-PARTY-NOTICES.md is not whole: node tools/notices.mjs`);
  if (fs.existsSync(DIST) && fs.readdirSync(DIST).length && !fs.existsSync(at('release.json')) && !fs.existsSync(at('program'))) fail(`${DIST} holds something that was not made here`);
  const vpk = path.join(VPK_AT, 'vpk.exe');
  if (!fs.existsSync(vpk)) run('dotnet', ['tool', 'install', 'vpk', '--tool-path', VPK_AT, '--version', VPK]);

  run('cargo', ['build', '-p', 'windfall', '--release', '--locked']);
  fs.rmSync(DIST, { recursive: true, force: true });
  fs.mkdirSync(at('program'), { recursive: true });
  const built = path.join(process.env.CARGO_TARGET_DIR ?? path.join(ROOT, 'target'), 'release', 'windfall.exe');
  for (const to of [at('program', 'Windfall.exe'), at('Windfall-Setup.exe')]) fs.copyFileSync(built, to);
  for (const f of ['LICENSE', 'THIRD-PARTY-NOTICES.md']) fs.copyFileSync(path.join(ROOT, f), at('program', f));
  fs.copyFileSync(path.join(ROOT, 'THIRD-PARTY-NOTICES.md'), at('THIRD-PARTY-NOTICES.md'));

  // The options are those of 0.17's own scripts/pack.ps1: another place for the shortcut would leave two of them.
  run(vpk, ['pack', '--packId', 'Windfall.Desktop', '--packVersion', v, '--packDir', at('program'), '--mainExe', 'Windfall.exe', '--packTitle', 'Windfall', '--packAuthors', 'Linko Insight', '--icon', path.join(ROOT, 'crates', 'windfall', 'res', 'windfall.ico'), '--shortcuts', 'StartMenuRoot', '--noPortable', '--outputDir', at('velopack')]);
  // Velopack's own installer would put 0.18 into 0.17's place, without the page where the languages are chosen. Nobody is to upload it by mistake, nor its other lists.
  for (const f of fs.readdirSync(at('velopack'))) if (f !== 'releases.win.json' && f !== packageOf(v)) fs.rmSync(at('velopack', f), { recursive: true });

  run(process.execPath, [path.join(ROOT, 'tools', 'sign.mjs'), key, at('Windfall-Setup.exe'), '--url', addressOf(v), '--channel', 'stable', '--out', DIST]);
  fs.writeFileSync(at('release.json'), JSON.stringify({ version: v, commit: asked('git', ['rev-parse', 'HEAD']), sha256: sum(fs.readFileSync(at('Windfall-Setup.exe'))) }, null, 2) + '\n');
}

// ---- looked at

/** What lies in a zip, by name. */
function unzip(b) {
  const end = b.lastIndexOf(Buffer.from('PK\x05\x06', 'latin1')), all = new Map();
  let p = b.readUInt32LE(end + 16);
  for (let i = b.readUInt16LE(end + 10); i > 0; i--) {
    const [how, packed, n, x, c, from] = [b.readUInt16LE(p + 10), b.readUInt32LE(p + 20), b.readUInt16LE(p + 28), b.readUInt16LE(p + 30), b.readUInt16LE(p + 32), b.readUInt32LE(p + 42)];
    const start = from + 30 + b.readUInt16LE(from + 26) + b.readUInt16LE(from + 28), part = b.subarray(start, start + packed);
    all.set(b.toString('utf8', p + 46, p + 46 + n).replaceAll('\\', '/'), () => how === 0 ? part : zlib.inflateRawSync(part));
    p += 46 + n + x + c;
  }
  return all;
}

function check() {
  let wrong = 0;
  const is = (what, good, more = '') => { if (!good) wrong++; console.log(`${good ? 'ok   ' : 'WRONG'} ${what}${good || !more ? '' : `: ${more}`}`); };
  const v = versionHere();
  const wanted = [...files(v), at('release.json'), at('program', 'Windfall.exe'), at('program', 'LICENSE'), at('program', 'THIRD-PARTY-NOTICES.md')];
  const lost = wanted.filter(f => !fs.existsSync(f));
  is('every file is there', !lost.length, lost.map(shown).join(', '));
  if (lost.length) return fail('Made with: node tools/release.mjs --key <private.pem>');
  const over = fs.readdirSync(DIST, { recursive: true, withFileTypes: true }).filter(e => e.isFile()).map(e => path.join(e.parentPath, e.name)).filter(f => !wanted.includes(f));
  is('and nothing else, above all no installer of Velopack\'s', !over.length, over.map(shown).join(', '));

  const setup = fs.readFileSync(at('Windfall-Setup.exe')), its = sum(setup);
  console.log(`      Windfall ${v}, ${setup.length} bytes, ${its}`);
  is('the program in the package for 0.17 is the same', sum(fs.readFileSync(at('program', 'Windfall.exe'))) === its);
  const said = asked(at('Windfall-Setup.exe'), ['--are-you-well']);
  is(`it starts and says it is ${v}`, said === v, String(said));
  const made = JSON.parse(fs.readFileSync(at('release.json'), 'utf8')), head = asked('git', ['rev-parse', 'HEAD']);
  // What is written about the program afterwards, such as its results, is not in it, and no more are the tests.
  is('it was made from what lies here', made.version === v && made.sha256 === its && (made.commit === head || asked('git', ['diff', '--stat', made.commit, head, '--', '.', ':!public', ':!docs', ':!tools', ':!crates/*/src/tests/*']) === '') && asked('git', ['status', '--porcelain', '--untracked-files=no']) === '', `made from ${made.commit}, and here is ${head}`);

  // For our own updater.
  const key = /pub const KEY: &str = "([^"]*)";/.exec(fs.readFileSync(path.join(ROOT, 'crates/wf-setup/src/new.rs'), 'utf8'))?.[1] ?? '';
  const [word, signature, point] = [fs.readFileSync(at('stable.json')), Buffer.from(fs.readFileSync(at('stable.json.sig'), 'utf8').trim(), 'base64'), Buffer.from(key, 'base64')];
  const j = JSON.parse(word);
  is('stable.json is about this very file', j.version === v && j.channel === 'stable' && j.bytes === setup.length && j.sha256 === its && j.url === addressOf(v), JSON.stringify(j));
  let good = false;
  try { good = crypto.verify('sha256', word, { key: crypto.createPublicKey({ format: 'jwk', key: { kty: 'EC', crv: 'P-256', x: point.subarray(0, 32).toString('base64url'), y: point.subarray(32).toString('base64url') } }), dsaEncoding: 'ieee-p1363' }, signature); } catch { /* no key, or none on the curve */ }
  is('and signed so that KEY in new.rs believes it', point.length === 64 && signature.length === 64 && good);
  is('and that key is in the program', key.length === 88 && setup.includes(Buffer.from(key, 'latin1')));

  // For 0.17's.
  const list = JSON.parse(fs.readFileSync(at('velopack', 'releases.win.json'), 'utf8').replace(/^\uFEFF/, '')).Assets ?? [], pack = fs.readFileSync(at('velopack', packageOf(v)));
  const a = list[0] ?? {};
  is('releases.win.json names this one package and nothing else', list.length === 1 && a.PackageId === 'Windfall.Desktop' && a.Version === v && a.Type === 'Full' && a.FileName === packageOf(v), JSON.stringify(list));
  is('with its size and its sums', a.Size === pack.length && a.SHA256?.toLowerCase() === sum(pack) && a.SHA1?.toLowerCase() === sum(pack, 'sha1'));
  const inside = unzip(pack), file = n => { const f = inside.get(`lib/app/${n}`); return f ? sum(f()) : null; };
  is('the package holds this very program', file('Windfall.exe') === its);
  const spec = [...inside].find(([n]) => n.endsWith('.nuspec'))?.[1]().toString('utf8') ?? '';
  is('it says of itself what 0.17 goes by', ['<id>Windfall.Desktop</id>', `<version>${v}</version>`, '<mainExe>Windfall.exe</mainExe>', '<shortcutLocations>StartMenuRoot</shortcutLocations>'].every(t => spec.includes(t)), spec);

  // Those whose work it is.
  const same = (a, b) => sum(fs.readFileSync(a)) === sum(fs.readFileSync(b));
  is('the licences are those of this folder, in every place', ['LICENSE', 'THIRD-PARTY-NOTICES.md'].every(f => same(path.join(ROOT, f), at('program', f)) && file(f) === sum(fs.readFileSync(at('program', f)))) && same(path.join(ROOT, 'THIRD-PARTY-NOTICES.md'), at('THIRD-PARTY-NOTICES.md')));
  const missing = look().wrong;
  is('nobody is missing in THIRD-PARTY-NOTICES.md', !missing.length, missing.join('; '));
  if (wrong) fail(`\n${wrong} wrong: nothing of this is to be published`);
  console.log(`\nAll of it fits together, and nothing has been published. What would publish it, when docs/RELEASING.md has been gone through (in PowerShell, from ${ROOT}):\n\ngh release create v${v} ${files(v).map(shown).join(' ')} --repo ${REPO} --title "Windfall ${v}" --notes "Windfall ${v}" --latest\n`);
}

const args = process.argv.slice(2);
if (args[0] === '--check' && args.length === 1) check();
else if (args[0] === '--key' && args.length === 2) { make(args[1]); check(); }
else fail('usage: node tools/release.mjs --key <private.pem>  |  --check');
