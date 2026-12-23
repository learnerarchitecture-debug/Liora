#!/usr/bin/env node
// Extracts the CHANGELOG section for a version into a release-notes file.
// Usage: node ci/release-notes.mjs <version> [outputPath]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const version = (process.argv[2] || '').trim().replace(/^v/i, '');
const outPath = process.argv[3] || 'release-notes.md';
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const changelog = path.join(root, 'CHANGELOG.md');

let notes = '';
if (version && fs.existsSync(changelog)) {
  const lines = fs.readFileSync(changelog, 'utf8').split(/\r?\n/);
  let collecting = false;
  const out = [];
  for (const line of lines) {
    const heading = line.match(/^##\s+(.*)$/);
    if (heading) {
      if (collecting) break;
      const label = heading[1].replace(/^\[|\].*$/g, '').trim();
      if (label === version) collecting = true;
      continue;
    }
    if (collecting) out.push(line);
  }
  notes = out.join('\n').trim();
}

if (!notes) {
  notes = `Liora ${version || '(unreleased)'}\n\nSee the assets below for the Windows installer and Android APK. Verify downloads against SHA256SUMS.`;
}
fs.writeFileSync(outPath, notes + '\n');
console.log(`Release notes written: ${outPath}`);
