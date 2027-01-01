// package-for-017.mjs: the new Windfall in the wrapping that 0.17's own updater (Velopack) fetches, so that those who have 0.17 get it without doing anything.
//   node crates/wf-setup/tools/package-for-017.mjs <Windfall.exe> [--out dist] [--version 0.18.1]
// Writes Windfall.Desktop-<version>-full.nupkg and releases.win.json. Both go up on GitHub with the release. 0.17 looks at the ten newest releases, so every later release carries them too.
// What is in it: the program alone. Velopack lays it in 0.17's place and starts it there; the program sees where it is (Here::OldPlace), moves itself and takes 0.17 away.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { spawnSync } from 'node:child_process';

const fail = why => { console.error(why); process.exit(1); };
const [exe, ...rest] = process.argv.slice(2), given = {};
if (!exe) fail('usage: package-for-017.mjs <Windfall.exe> [--out dist] [--version x.y.z]');
for (let i = 0; i < rest.length; i += 2) { const k = rest[i].replace(/^--/, ''); if (!['out', 'version'].includes(k) || !rest[i + 1]) fail(`what is ${rest[i]}?`); given[k] = rest[i + 1]; }
const said = spawnSync(path.resolve(exe), ['--are-you-well'], { timeout: 60_000, windowsHide: true, encoding: 'utf8' });
const version = given.version ?? said.stdout?.trim();
if (said.status !== 0 || said.stdout.trim() !== version) fail(`the program says "${(said.stdout ?? '').trim()}" (${said.status ?? said.error?.message})`);
// Velopack wants three numbers.
if (!/^\d+\.\d+\.\d+$/.test(version)) fail(`"${version}" is not of the form 1.2.3`);

const id = 'Windfall.Desktop';
const files = [
  [`${id}.nuspec`, `<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2010/07/nuspec.xsd">
  <metadata>
    <id>${id}</id>
    <title>Windfall</title>
    <description>Windfall</description>
    <authors>Linko Insight</authors>
    <version>${version}</version>
    <channel>win</channel>
    <mainExe>Windfall.exe</mainExe>
    <os>win</os>
    <rid>win-x64</rid>
    <machineArchitecture>x64</machineArchitecture>
    <shortcutLocations>StartMenuRoot</shortcutLocations>
  </metadata>
</package>
`],
  ['[Content_Types].xml', '<?xml version="1.0" encoding="utf-8"?>\n<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml" /><Default Extension="nuspec" ContentType="application/octet" /><Default Extension="exe" ContentType="application/octet" /></Types>\n'],
  ['_rels/.rels', `<?xml version="1.0" encoding="utf-8"?>\n<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="http://schemas.microsoft.com/packaging/2010/07/manifest" Target="/${id}.nuspec" Id="R1" /></Relationships>\n`],
  ['lib/app/Windfall.exe', fs.readFileSync(exe)],
];

const parts = [], index = [];
let at = 0;
for (const [name, content] of files) {
  const raw = Buffer.from(content), packed = zlib.deflateRawSync(raw, { level: 9 }), n = Buffer.from(name);
  const head = Buffer.alloc(26);
  // Version 2.0, names in UTF-8, deflated, 1 January 2026: the same program always gives the same package.
  head.writeUInt16LE(20, 0); head.writeUInt16LE(0x0800, 2); head.writeUInt16LE(8, 4); head.writeUInt16LE(0, 6); head.writeUInt16LE((2026 - 1980) << 9 | 1 << 5 | 1, 8);
  head.writeUInt32LE(zlib.crc32(raw), 10); head.writeUInt32LE(packed.length, 14); head.writeUInt32LE(raw.length, 18); head.writeUInt16LE(n.length, 22); head.writeUInt16LE(0, 24);
  parts.push(Buffer.from('PK\x03\x04', 'latin1'), head, n, packed);
  const more = Buffer.alloc(14); more.writeUInt32LE(at, 10);
  index.push(Buffer.concat([Buffer.from('PK\x01\x02\x14\x00', 'latin1'), head, more, n]));
  at += 4 + head.length + n.length + packed.length;
}
const list = Buffer.concat(index), end = Buffer.alloc(18);
end.writeUInt16LE(files.length, 4); end.writeUInt16LE(files.length, 6); end.writeUInt32LE(list.length, 8); end.writeUInt32LE(at, 12);
const all = Buffer.concat([...parts, list, Buffer.from('PK\x05\x06', 'latin1'), end]);

const out = given.out ?? '.', name = `${id}-${version}-full.nupkg`, sum = kind => crypto.createHash(kind).update(all).digest('hex').toUpperCase();
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(path.join(out, name), all);
fs.writeFileSync(path.join(out, 'releases.win.json'), JSON.stringify({ Assets: [{ PackageId: id, Version: version, Type: 'Full', FileName: name, SHA1: sum('sha1'), SHA256: sum('sha256'), Size: all.length }] }));
console.log(`${name}: ${all.length} bytes`);
