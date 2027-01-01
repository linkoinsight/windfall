// sign.mjs: the word about a new version, signed, so that every Windfall that is out there believes it.
//   node tools/sign.mjs new <private.pem>
//       makes a pair of keys. The private one goes into that file and nowhere else; the public half is printed, for KEY in crates/wf-setup/src/new.rs.
//   node tools/sign.mjs <private.pem> <Windfall.exe> --url https://… [--channel stable,early] [--out dist] [--version 0.18.1]
//       writes <channel>.json and <channel>.json.sig for each channel. They go up beside the program, all of them in one go.
// The version is asked of the program itself (--are-you-well); one given by hand has to be the same.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const fail = why => { console.error(why); process.exit(1); };
const half = key => { const j = crypto.createPublicKey(key).export({ format: 'jwk' }); if (j.crv !== 'P-256') fail('that is no P-256 key'); return Buffer.concat([Buffer.from(j.x, 'base64url'), Buffer.from(j.y, 'base64url')]).toString('base64'); };
const inGit = file => { for (let d = path.dirname(path.resolve(file)); ; d = path.dirname(d)) { if (fs.existsSync(path.join(d, '.git'))) return true; if (d === path.dirname(d)) return false; } };

const [first, second, ...rest] = process.argv.slice(2);
if (!first || !second) fail('usage: sign.mjs new <private.pem>  |  sign.mjs <private.pem> <Windfall.exe> --url https://… [--channel stable,early] [--out dist] [--version x.y.z]');

if (first === 'new') {
  if (inGit(second)) fail('not into a folder that git looks after: the private key must never be committed');
  const { privateKey } = crypto.generateKeyPairSync('ec', { namedCurve: 'P-256' });
  try { fs.writeFileSync(second, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx', mode: 0o600 }); } catch (e) { fail(e.code === 'EEXIST' ? 'that file is there already, and is not written over' : String(e.message)); }
  console.log(`pub const KEY: &str = "${half(privateKey)}";`);
  process.exit(0);
}

const given = {};
for (let i = 0; i < rest.length; i += 2) { const k = rest[i]?.replace(/^--/, ''); if (!['url', 'channel', 'out', 'version'].includes(k) || rest[i + 1] === undefined) fail(`what is ${rest[i]}?`); given[k] = rest[i + 1]; }
let key;
try { key = crypto.createPrivateKey(fs.readFileSync(first)); } catch (e) { fail(`the private key cannot be read: ${e.message}`); }
const bytes = fs.readFileSync(second);
if (!/^https:\/\/[^\s]+$/.test(given.url ?? '')) fail('--url has to be an https address, with the version in it: what is there must never change');
const said = spawnSync(path.resolve(second), ['--are-you-well'], { timeout: 20_000, windowsHide: true, encoding: 'utf8' });
const version = given.version ?? said.stdout?.trim();
if (said.status !== 0 || said.stdout.trim() !== version) fail(`the program says "${(said.stdout ?? '').trim()}" (${said.status ?? said.error?.message}): every Windfall would refuse it`);
if (!/^\d{1,9}(\.\d{1,9}){1,3}$/.test(version)) fail(`"${version}" is no version`);

const out = given.out ?? '.';
fs.mkdirSync(out, { recursive: true });
for (const channel of (given.channel ?? 'stable').split(',')) {
  if (!/^[a-z]+$/.test(channel)) fail(`"${channel}" is no channel`);
  const word = Buffer.from(JSON.stringify({ version, url: given.url, bytes: bytes.length, sha256: crypto.createHash('sha256').update(bytes).digest('hex'), channel }, null, 2) + '\n');
  const signature = crypto.sign('sha256', word, { key, dsaEncoding: 'ieee-p1363' });
  if (signature.length !== 64 || !crypto.verify('sha256', word, { key: crypto.createPublicKey(key), dsaEncoding: 'ieee-p1363' }, signature)) fail('the signature did not come out right');
  fs.writeFileSync(path.join(out, `${channel}.json`), word);
  fs.writeFileSync(path.join(out, `${channel}.json.sig`), signature.toString('base64') + '\n');
  console.log(`${channel}: ${version}, ${bytes.length} bytes`);
}
console.log(`believed by those with KEY = "${half(key)}"`);
