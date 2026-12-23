#!/usr/bin/env node
// Generates a CycloneDX 1.5 SBOM (JSON) for the Rust + Dart dependency graph
// from the committed lockfiles. No network access; deterministic component
// ordering. Usage: node ci/generate-sbom.mjs [outputPath] [version]
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const outPath = path.resolve(process.argv[2] || path.join(root, 'dist', 'liora-sbom.cdx.json'));
const version = process.argv[3] || process.env.LIORA_VERSION || '0.1.0';

const components = [];
const seen = new Set();

function add(kind, name, ver) {
  if (!name || !ver) return;
  const key = `${kind}:${name}@${ver}`;
  if (seen.has(key)) return;
  seen.add(key);
  const purl = `pkg:${kind}/${encodeURIComponent(name).replace(/%40/g, '@')}@${encodeURIComponent(ver)}`;
  components.push({
    type: 'library',
    'bom-ref': key,
    name,
    version: ver,
    purl,
    properties: [{ name: 'liora:ecosystem', value: kind }],
  });
}

function parseCargoLock(lockPath) {
  if (!fs.existsSync(lockPath)) return;
  const text = fs.readFileSync(lockPath, 'utf8');
  const blocks = text.split('[[package]]').slice(1);
  for (const block of blocks) {
    const name = block.match(/^\s*name\s*=\s*"([^"]+)"/m)?.[1];
    const ver = block.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1];
    add('cargo', name, ver);
  }
}

function parsePubspecLock(lockPath) {
  if (!fs.existsSync(lockPath)) return;
  const lines = fs.readFileSync(lockPath, 'utf8').split(/\r?\n/);
  let inPackages = false;
  let current = null;
  for (const line of lines) {
    if (/^packages:\s*$/.test(line)) {
      inPackages = true;
      current = null;
      continue;
    }
    if (inPackages && /^\S/.test(line)) {
      inPackages = false;
      current = null;
      continue;
    }
    if (!inPackages) continue;
    const pkg = line.match(/^  ([A-Za-z0-9_]+):\s*$/);
    if (pkg) {
      current = pkg[1];
      continue;
    }
    const ver = line.match(/^    version:\s*"([^"]+)"/);
    if (ver && current) {
      add('pub', current, ver[1]);
      current = null;
    }
  }
}

parseCargoLock(path.join(root, 'core', 'Cargo.lock'));
parseCargoLock(path.join(root, 'desktop', 'Cargo.lock'));
parsePubspecLock(path.join(root, 'android', 'pubspec.lock'));

components.sort((a, b) =>
  a.properties[0].value.localeCompare(b.properties[0].value) ||
  a.name.localeCompare(b.name) ||
  a.version.localeCompare(b.version),
);

const bom = {
  bomFormat: 'CycloneDX',
  specVersion: '1.5',
  serialNumber: `urn:uuid:${crypto.randomUUID()}`,
  version: 1,
  metadata: {
    timestamp: new Date().toISOString(),
    tools: {
      components: [
        { type: 'application', name: 'liora-ci-scripts', version: '1.0.0' },
      ],
    },
    component: {
      type: 'application',
      name: 'liora',
      version,
      description: 'Liora — private LAN encrypted file transfer (Android, Windows, Linux)',
    },
  },
  components,
};

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, JSON.stringify(bom, null, 2) + '\n');
console.log(`SBOM written: ${outPath} (${components.length} components)`);
