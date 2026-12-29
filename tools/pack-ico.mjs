import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const dir = process.argv[2];
const sizes = [16, 24, 32, 48, 64, 128, 256];
const entries = sizes.map((s) => ({ size: s, data: readFileSync(join(dir, s + '.png')) }));

const header = Buffer.alloc(6);
header.writeUInt16LE(0, 0);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(entries.length, 4);

const dirEntries = [];
let offset = 6 + entries.length * 16;
for (const e of entries) {
  const b = Buffer.alloc(16);
  b.writeUInt8(e.size >= 256 ? 0 : e.size, 0);
  b.writeUInt8(e.size >= 256 ? 0 : e.size, 1);
  b.writeUInt8(0, 2);
  b.writeUInt8(0, 3);
  b.writeUInt16LE(1, 4);
  b.writeUInt16LE(32, 6);
  b.writeUInt32LE(e.data.length, 8);
  b.writeUInt32LE(offset, 12);
  offset += e.data.length;
  dirEntries.push(b);
}

const ico = Buffer.concat([header, ...dirEntries, ...entries.map((e) => e.data)]);
writeFileSync(join(dir, 'icon.ico'), ico);
console.log('icon.ico written,', ico.length, 'bytes');
