#!/usr/bin/env node
/**
 * Liora brand raster exporter.
 * Renders SVG assets to transparent PNGs with a local Chromium browser (Edge/Chrome),
 * builds a multi-size Windows .ico and populates Android/Linux icon folders.
 *
 * Usage: node brand/tools/export-assets.cjs
 * Optional: set BROWSER_PATH to a Chromium-based browser executable.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawnSync } = require('child_process');
const { pathToFileURL } = require('url');

const BRAND = path.resolve(__dirname, '..');
const OUT = path.join(BRAND, 'exports');
const TMP = path.join(__dirname, 'out');
fs.mkdirSync(TMP, { recursive: true });

function findBrowser() {
  if (process.env.BROWSER_PATH && fs.existsSync(process.env.BROWSER_PATH)) return process.env.BROWSER_PATH;
  const candidates = [];
  if (process.platform === 'win32') {
    const bases = [process.env['ProgramFiles(x86)'], process.env.ProgramFiles, process.env.LOCALAPPDATA].filter(Boolean);
    for (const base of bases) {
      candidates.push(path.join(base, 'Microsoft', 'Edge', 'Application', 'msedge.exe'));
      candidates.push(path.join(base, 'Google', 'Chrome', 'Application', 'chrome.exe'));
      candidates.push(path.join(base, 'Chromium', 'Application', 'chrome.exe'));
    }
  } else if (process.platform === 'darwin') {
    candidates.push('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome');
    candidates.push('/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge');
    candidates.push('/Applications/Chromium.app/Contents/MacOS/Chromium');
  } else {
    candidates.push('/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/usr/bin/microsoft-edge');
  }
  return candidates.find((p) => fs.existsSync(p));
}

const browser = findBrowser();
if (!browser) {
  console.error('No Chromium browser found. Set BROWSER_PATH to Edge, Chrome or Chromium.');
  process.exit(1);
}

let renderSeq = 0;
// Minimal RGBA PNG codec (8-bit, colour type 6, non-interlaced) for validation and resampling.
const zlib = require('zlib');
function decodePng(file) {
  const b = fs.readFileSync(file);
  const w = b.readUInt32BE(16), h = b.readUInt32BE(20);
  if (b[24] !== 8 || b[25] !== 6) throw new Error('Expected RGBA8 PNG: ' + file);
  const idats = [];
  for (let o = 8; o < b.length;) {
    const len = b.readUInt32BE(o); const type = b.toString('ascii', o + 4, o + 8);
    if (type === 'IDAT') idats.push(b.subarray(o + 8, o + 8 + len));
    o += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(idats));
  const stride = w * 4, rows = Buffer.alloc(stride * h);
  for (let y = 0; y < h; y++) {
    const ft = raw[y * (stride + 1)];
    const src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    const dst = rows.subarray(y * stride, (y + 1) * stride);
    const prev = y > 0 ? rows.subarray((y - 1) * stride, y * stride) : Buffer.alloc(stride);
    for (let x = 0; x < stride; x++) {
      const a = x >= 4 ? dst[x - 4] : 0, up = prev[x], c = x >= 4 ? prev[x - 4] : 0;
      let v = src[x];
      if (ft === 1) v += a; else if (ft === 2) v += up; else if (ft === 3) v += (a + up) >> 1;
      else if (ft === 4) { const p = a + up - c, pa = Math.abs(p - a), pb = Math.abs(p - up), pc = Math.abs(p - c); v += (pa <= pb && pa <= pc) ? a : (pb <= pc ? up : c); }
      dst[x] = v & 255;
    }
  }
  return { w, h, rows };
}
let crcTableCache;
function crc32(buf) {
  if (!crcTableCache) {
    crcTableCache = new Uint32Array(256);
    for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; crcTableCache[n] = c >>> 0; }
  }
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = crcTableCache[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function encodePng(file, w, h, rows) {
  const stride = w * 4;
  const raw = Buffer.alloc((stride + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (stride + 1)] = 0; rows.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride); }
  function chunk(type, data) {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
    const c = Buffer.alloc(4); c.writeUInt32BE(crc32(td));
    return Buffer.concat([len, td, c]);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  const png = Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0)),
  ]);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, png);
}
// Area-average resampler with premultiplied alpha. Always derive every icon
// size from the single 512x512 render: headless Chromium enforces a minimum
// window width, so small `--window-size` screenshots crop the artwork instead
// of scaling it (this was the cause of the half-shown Windows/installer icon).
function resizePng(src, dst, size) {
  const img = decodePng(src);
  const out = Buffer.alloc(size * size * 4);
  const scaleX = img.w / size, scaleY = img.h / size;
  for (let y = 0; y < size; y++) {
    const y0 = y * scaleY, y1 = (y + 1) * scaleY;
    for (let x = 0; x < size; x++) {
      const x0 = x * scaleX, x1 = (x + 1) * scaleX;
      let r = 0, g = 0, b = 0, a = 0, area = 0;
      for (let sy = Math.floor(y0); sy < Math.ceil(y1); sy++) {
        const cy = Math.min(sy + 1, y1) - Math.max(sy, y0);
        if (cy <= 0) continue;
        for (let sx = Math.floor(x0); sx < Math.ceil(x1); sx++) {
          const cx = Math.min(sx + 1, x1) - Math.max(sx, x0);
          if (cx <= 0) continue;
          const w = cx * cy;
          const i = (sy * img.w + sx) * 4;
          const alpha = img.rows[i + 3] / 255;
          r += img.rows[i] * alpha * w;
          g += img.rows[i + 1] * alpha * w;
          b += img.rows[i + 2] * alpha * w;
          a += img.rows[i + 3] * w;
          area += w;
        }
      }
      const o = (y * size + x) * 4;
      if (a > 0) {
        const inv = 255 / a;
        out[o] = Math.max(0, Math.min(255, Math.round(r * inv)));
        out[o + 1] = Math.max(0, Math.min(255, Math.round(g * inv)));
        out[o + 2] = Math.max(0, Math.min(255, Math.round(b * inv)));
      }
      out[o + 3] = Math.max(0, Math.min(255, Math.round(a / area)));
    }
  }
  encodePng(dst, size, size, out);
  return dst;
}
function pngCoverage(file) {
  const img = decodePng(file);
  let ink = 0;
  for (let i = 3; i < img.rows.length; i += 4) if (img.rows[i] > 8) ink++;
  return ink / (img.w * img.h);
}
function renderHtml(html, outFile, w, h) {
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  for (let attempt = 1; attempt <= 3; attempt++) {
    const tag = String(++renderSeq);
    const wrap = path.join(TMP, `_render_${tag}.html`);
    const prof = path.join(TMP, `_profile_${tag}`);
    fs.writeFileSync(wrap, html, 'utf8');
    try { fs.unlinkSync(outFile); } catch (e) {}
    const args = [
      '--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--no-default-browser-check',
      '--disable-extensions', '--disable-background-networking', '--force-device-scale-factor=1',
      '--default-background-color=00000000', '--virtual-time-budget=1200',
      '--user-data-dir=' + prof,
      `--window-size=${w},${h}`,
      '--screenshot=' + outFile,
      pathToFileURL(wrap).href,
    ];
    const r = spawnSync(browser, args, { encoding: 'utf8', timeout: 60000 });
    let cov = 0;
    if (fs.existsSync(outFile)) { try { cov = pngCoverage(outFile); } catch (e) {} }
    try { fs.rmSync(prof, { recursive: true, force: true }); } catch (e) {}
    if (cov > 0.002) return outFile;
    if (attempt === 3) throw new Error(`Render failed or blank for ${outFile}: ${r.stderr || r.error || 'coverage ' + cov}`);
  }
}

const svgHtml = (svg, w, h) => `<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:transparent;overflow:hidden}img{display:block;width:100vw;height:100vh}</style><img src="${pathToFileURL(path.join(BRAND, svg)).href}" alt="">`;

// Pure Node PNG render of a flat background (used for Android adaptive background layer).
function solidPng(file, w, h, rgba) {
  const zlib = require('zlib');
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) {
    raw[y * (w * 4 + 1)] = 0;
    for (let x = 0; x < w; x++) {
      const o = y * (w * 4 + 1) + 1 + x * 4;
      raw[o] = rgba[0]; raw[o + 1] = rgba[1]; raw[o + 2] = rgba[2]; raw[o + 3] = rgba[3];
    }
  }
  const crcTable = new Uint32Array(256);
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; crcTable[n] = c >>> 0; }
  const crc = (buf) => { let c = 0xffffffff; for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  function chunk(type, data) {
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
    const c = Buffer.alloc(4); c.writeUInt32BE(crc(td));
    return Buffer.concat([len, td, c]);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  const png = Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0)),
  ]);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, png);
}

// Multi-size ICO container holding PNG-compressed images (Windows Vista+).
function buildIco(files, outFile) {
  const images = files.map((f) => fs.readFileSync(f));
  const count = images.length;
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0); header.writeUInt16LE(1, 2); header.writeUInt16LE(count, 4);
  const entries = [];
  let offset = 6 + 16 * count;
  files.forEach((file, i) => {
    const size = path.basename(file).match(/(\d+)/);
    const px = parseInt(size ? size[1] : '0', 10);
    const e = Buffer.alloc(16);
    e[0] = px >= 256 ? 0 : px; e[1] = px >= 256 ? 0 : px; e[2] = 0; e[3] = 0;
    e.writeUInt16LE(1, 4); e.writeUInt16LE(32, 6);
    e.writeUInt32LE(images[i].length, 8); e.writeUInt32LE(offset, 12);
    entries.push(e); offset += images[i].length;
  });
  fs.mkdirSync(path.dirname(outFile), { recursive: true });
  fs.writeFileSync(outFile, Buffer.concat([header, ...entries, ...images]));
}

const pngDir = path.join(OUT, 'png');
const winDir = path.join(OUT, 'windows');
const linDir = path.join(OUT, 'linux', 'hicolor');
const andDir = path.join(OUT, 'android');

console.log('Using browser:', browser);
const made = {};
function render(svg, key, w, h) {
  const out = path.join(TMP, `_${key}_${w}.png`);
  renderHtml(svgHtml(svg, w, h), out, w, h);
  made[key + '_' + w] = out;
  console.log('rendered', key, `${w}x${h}`);
  return out;
}

// Core transparent PNGs
const app512 = render('liora-app-icon.svg', 'app', 512, 512);
const mark512 = render('liora-mark.svg', 'mark', 512, 512);
const wordDark = render('liora-wordmark-dark.svg', 'word-dark', 1100, 360);
const wordLight = render('liora-wordmark.svg', 'word-light', 1100, 360);
const stacked = render('liora-stacked.svg', 'stacked', 760, 740);
const markMono = render('liora-mark-mono.svg', 'mark-mono', 512, 512);
const appMono = render('liora-app-icon-mono.svg', 'app-mono', 512, 512);
function copy(src, dst) { fs.mkdirSync(path.dirname(dst), { recursive: true }); fs.copyFileSync(src, dst); }
copy(app512, path.join(pngDir, 'liora-app-icon-512.png'));
copy(mark512, path.join(pngDir, 'liora-mark-512.png'));
copy(wordDark, path.join(pngDir, 'liora-wordmark-dark-1100x360.png'));
copy(wordLight, path.join(pngDir, 'liora-wordmark-light-1100x360.png'));
copy(stacked, path.join(pngDir, 'liora-stacked-760x740.png'));
copy(markMono, path.join(pngDir, 'liora-mark-mono-navy-512.png'));
copy(appMono, path.join(pngDir, 'liora-app-icon-mono-navy-512.png'));

// Windows icons + ICO. Every size is area-resampled from the single 512px
// render so small sizes are never cropped by Chromium's minimum window width.
const winSizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
const winFiles = [];
for (const s of winSizes) {
  const dst = path.join(winDir, `icon-${s}.png`);
  resizePng(app512, dst, s);
  winFiles.push(dst);
}
buildIco(winFiles, path.join(winDir, 'liora.ico'));
console.log('built', path.join(winDir, 'liora.ico'));

// Linux hicolor icon theme
for (const s of [16, 24, 32, 48, 64, 128, 256, 512]) {
  const src = s === 512 ? app512 : path.join(winDir, `icon-${s}.png`);
  copy(src, path.join(linDir, `${s}x${s}`, 'apps', 'liora.png'));
}

// Android store icon + adaptive layers (108dp canvas = 432px at xxxhdpi, 66dp safe zone = 264px)
copy(app512, path.join(andDir, 'ic_launcher-playstore-512.png'));
const fgHtml = `<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:transparent;overflow:hidden}.wrap{width:432px;height:432px;display:grid;place-items:center}.wrap img{display:block;width:358px;height:358px}</style><div class="wrap"><img src="${pathToFileURL(path.join(BRAND, 'liora-mark.svg')).href}" alt=""></div>`;
renderHtml(fgHtml, path.join(andDir, 'ic_launcher_foreground-432.png'), 432, 432);
// Themed-icon alpha mask: use the glow-free single-colour symbol forced to white.
const monoMark = fs.readFileSync(path.join(BRAND, 'liora-mark-mono.svg'), 'utf8')
  .replace('color="#0B1020"', 'style="color:#ffffff"');
const monoHtml = `<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:transparent;overflow:hidden}.wrap{width:432px;height:432px;display:grid;place-items:center}.wrap svg{display:block;width:352px;height:352px}</style><div class="wrap">${monoMark}</div>`;
renderHtml(monoHtml, path.join(andDir, 'ic_launcher_monochrome-432.png'), 432, 432);
solidPng(path.join(andDir, 'ic_launcher_background-432.png'), 432, 432, [11, 16, 32, 255]);
console.log('android layers written (foreground, monochrome, background)');
console.log('Done. Exports at', OUT);
