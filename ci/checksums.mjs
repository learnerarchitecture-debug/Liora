#!/usr/bin/env node
// Writes SHA256SUMS (`<hex>  <name>` per line, sorted) for every file in the
// given directory (default: dist). Excludes SHA256SUMS itself.
// Usage: node ci/checksums.mjs [directory]
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';

const dir = path.resolve(process.argv[2] || 'dist');
if (!fs.existsSync(dir)) {
  console.error(`Directory not found: ${dir}`);
  process.exit(1);
}

const files = fs
  .readdirSync(dir, { withFileTypes: true })
  .filter((e) => e.isFile() && e.name !== 'SHA256SUMS')
  .map((e) => e.name)
  .sort((a, b) => a.localeCompare(b));

if (files.length === 0) {
  console.error(`No files to checksum in ${dir}`);
  process.exit(1);
}

const lines = [];
for (const name of files) {
  const buf = fs.readFileSync(path.join(dir, name));
  const hash = crypto.createHash('sha256').update(buf).digest('hex');
  lines.push(`${hash}  ${name}`);
}
const out = path.join(dir, 'SHA256SUMS');
fs.writeFileSync(out, lines.join('\n') + '\n');
console.log(`SHA256SUMS written: ${out} (${files.length} files)`);
