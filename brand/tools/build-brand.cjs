const fs = require("fs");
const path = require("path");
const opentype = require("./opentype.min.js");

// Reproducible generator. Run: node brand/tools/build-brand.cjs
const ROOT = path.resolve(__dirname, "..");
const SRC = path.join(__dirname, "src");
const OUT = path.join(__dirname, "out");
fs.mkdirSync(OUT, { recursive: true });

// ---------- load fonts ----------
function loadFont(file) {
  const b = fs.readFileSync(file);
  return opentype.parse(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength));
}
const sora = loadFont(path.join(SRC, "Sora-600.ttf"));
const manrope = loadFont(path.join(SRC, "Manrope-600.ttf"));

// ---------- geometry helpers ----------
const f = (n) => (Math.round(n * 100) / 100).toString();

/** Four-point concave spark centred at 0,0 (local coords). */
function sparkPath(R, k = 0.18) {
  const c = R * k;
  return [
    `M0 ${f(-R)}`,
    `C${f(c)} ${f(-c)} ${f(c)} ${f(-c)} ${f(R)} 0`,
    `C${f(c)} ${f(c)} ${f(c)} ${f(c)} 0 ${f(R)}`,
    `C${f(-c)} ${f(c)} ${f(-c)} ${f(c)} ${f(-R)} 0`,
    `C${f(-c)} ${f(-c)} ${f(-c)} ${f(-c)} 0 ${f(-R)}Z`,
  ].join(" ");
}

// ---------- wordmark glyph outlines (Sora SemiBold, converted to paths) ----------
function glyphD(glyph, ox) {
  return glyph.path.commands
    .map((c) => {
      const X = (v) => f(v + ox);
      const Y = (v) => f(-v);
      switch (c.type) {
        case "M": return `M${X(c.x)} ${Y(c.y)}`;
        case "L": return `L${X(c.x)} ${Y(c.y)}`;
        case "Q": return `Q${X(c.x1)} ${Y(c.y1)} ${X(c.x)} ${Y(c.y)}`;
        case "C": return `C${X(c.x1)} ${Y(c.y1)} ${X(c.x2)} ${Y(c.y2)} ${X(c.x)} ${Y(c.y)}`;
        case "Z": return "Z";
        default: return "";
      }
    })
    .join(" ");
}

const WORD = "liora";
const glyphs = sora.stringToGlyphs(WORD);
let gx = 0;
const placed = [];
for (let i = 0; i < glyphs.length; i++) {
  const g = glyphs[i];
  if (i > 0) gx += sora.getKerningValue(glyphs[i - 1], g);
  placed.push({ ch: WORD[i], x: gx, glyph: g });
  gx += g.advanceWidth;
}
const letters = {};
let sparkCenter = { x: 0, y: 0 };
for (const p of placed) {
  if (p.ch === "i") {
    // Remove the font's dot contour (everything after the 2nd contour).
    let zSeen = 0, cut = p.glyph.path.commands.length;
    for (let i = 0; i < p.glyph.path.commands.length; i++) {
      if (p.glyph.path.commands[i].type === "Z") {
        zSeen++;
        if (zSeen === 2) { cut = i + 1; break; }
      }
    }
    const stem = { path: { commands: p.glyph.path.commands.slice(0, cut) } };
    // glyphD expects a glyph-like object with .path.commands
    letters.i = glyphD(stem, p.x);
    const dotCommands = p.glyph.path.commands.slice(cut);
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const c of dotCommands) {
      for (const k of ["x", "x1", "x2"]) if (c[k] !== undefined) { minX = Math.min(minX, c[k]); maxX = Math.max(maxX, c[k]); }
      for (const k of ["y", "y1", "y2"]) if (c[k] !== undefined) { minY = Math.min(minY, c[k]); maxY = Math.max(maxY, c[k]); }
    }
    // optical centre above the glyph's main stem (raw stem spans x=105..244)
    sparkCenter = { x: p.x + (105 + 244) / 2, y: -((minY + maxY) / 2) };
  } else {
    letters[p.ch] = glyphD(p.glyph, p.x);
  }
}
const WORD_SPARK_R = 94;
const wordmarkLettersSvg = (fill, sparkFill) => `
      <path d="${letters.l}"/>
      <path d="${letters.i}"/>
      <path d="${letters.o}"/>
      <path d="${letters.r}"/>
      <path d="${letters.a}"/>
      <g transform="translate(${f(sparkCenter.x)} ${f(sparkCenter.y)})"><path d="${sparkPath(WORD_SPARK_R)}" fill="${sparkFill}"/></g>`;

// ---------- tagline outlines (Manrope SemiBold) ----------
const TAGLINE = "Yours alone. Nearby.";
function outlineText(font, text, size, tracking = 0) {
  const upm = font.unitsPerEm;
  const gs = font.stringToGlyphs(text);
  let x = 0;
  const cmds = [];
  for (let i = 0; i < gs.length; i++) {
    if (i > 0) x += font.getKerningValue(gs[i - 1], gs[i]) * size / upm;
    const gp = gs[i].getPath(x, 0, size);
    cmds.push(...gp.commands);
    x += gs[i].advanceWidth * size / upm + tracking;
  }
  const p = new opentype.Path();
  p.commands = cmds;
  const bb = p.getBoundingBox();
  return { d: p.toPathData(1), width: bb.x2 - bb.x1, x1: bb.x1, x2: bb.x2, y1: bb.y1, y2: bb.y2 };
}
const tagline = outlineText(manrope, TAGLINE, 31, 0.75);

// ---------- shared mark definitions ----------
const R_MARK = 112;
const MARK_SPARK = sparkPath(R_MARK);
const ARCS = `
      <path d="M305.7 418.58A170 170 0 0 0 305.7 93.42"/>
      <path d="M206.3 418.58A170 170 0 0 1 206.3 93.42"/>`;

const markDefs = (prefix = "") => `
    <linearGradient id="${prefix}beam" x1="70" y1="70" x2="442" y2="442" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#6E5BFF"/>
      <stop offset="0.48" stop-color="#5B8CFF"/>
      <stop offset="1" stop-color="#3DF5C5"/>
    </linearGradient>
    <linearGradient id="${prefix}spark" x1="150" y1="140" x2="362" y2="372" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="0.52" stop-color="#E8FFF9"/>
      <stop offset="1" stop-color="#7BF9DA"/>
    </linearGradient>
    <radialGradient id="${prefix}glow" cx="256" cy="256" r="170" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#3DF5C5" stop-opacity="0.20"/>
      <stop offset="0.45" stop-color="#6E5BFF" stop-opacity="0.10"/>
      <stop offset="1" stop-color="#6E5BFF" stop-opacity="0"/>
    </radialGradient>`;

const markBody = (prefix = "", withGlow = true) => `
    ${withGlow ? `<circle cx="256" cy="256" r="170" fill="url(#${prefix}glow)"/>` : ""}
    <g fill="none" stroke="url(#${prefix}beam)" stroke-width="38" stroke-linecap="round">${ARCS}
    </g>
    <g transform="translate(256 256)"><path d="${MARK_SPARK}" fill="url(#${prefix}spark)"/></g>`;

// ---------- 1. liora-mark.svg ----------
const markSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512" role="img" aria-labelledby="lmTitle lmDesc">
  <title id="lmTitle">Liora symbol — the Seal and the Spark</title>
  <desc id="lmDesc">Two facing arcs in a violet-to-mint beam gradient surround a four-point white-to-mint spark.</desc>
  <defs>${markDefs()}
  </defs>${markBody()}
</svg>
`;
fs.writeFileSync(`${ROOT}/liora-mark.svg`, markSvg);

// ---------- 2. liora-mark-mono.svg ----------
const markMonoSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512" color="#0B1020" role="img" aria-labelledby="lmmTitle lmmDesc">
  <title id="lmmTitle">Liora symbol — monochrome</title>
  <desc id="lmmDesc">Single-colour Seal and Spark symbol; inherits CSS color when inlined.</desc>
  <g fill="none" stroke="currentColor" stroke-width="42" stroke-linecap="round">${ARCS}
  </g>
  <g transform="translate(256 256)"><path d="${sparkPath(116)}" fill="currentColor"/></g>
</svg>
`;
fs.writeFileSync(`${ROOT}/liora-mark-mono.svg`, markMonoSvg);

// ---------- 3/4. horizontal lockups ----------
function horizontalLockup({ fill, sparkFill, gradientStops, light = false, withGlow = !light }) {
  const beamStops = light
    ? `<stop offset="0" stop-color="#5646E5"/><stop offset="0.48" stop-color="#5B8CFF"/><stop offset="1" stop-color="#14C9A3"/>`
    : `<stop offset="0" stop-color="#6E5BFF"/><stop offset="0.48" stop-color="#5B8CFF"/><stop offset="1" stop-color="#3DF5C5"/>`;
  const markSparkStops = light
    ? `<stop offset="0" stop-color="#5646E5"/><stop offset="0.52" stop-color="#5B8CFF"/><stop offset="1" stop-color="#14C9A3"/>`
    : `<stop offset="0" stop-color="#FFFFFF"/><stop offset="0.52" stop-color="#E8FFF9"/><stop offset="1" stop-color="#7BF9DA"/>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="360" viewBox="0 0 1100 360" role="img" aria-labelledby="lwTitle lwDesc">
  <title id="lwTitle">Liora — horizontal lockup</title>
  <desc id="lwDesc">The Seal and Spark symbol beside the lowercase liora wordmark with a spark dot on the i.</desc>
  <defs>
    <linearGradient id="lwBeam" x1="70" y1="70" x2="442" y2="442" gradientUnits="userSpaceOnUse">
      ${beamStops}
    </linearGradient>
    <linearGradient id="lwSpark" x1="150" y1="140" x2="362" y2="372" gradientUnits="userSpaceOnUse">
      ${markSparkStops}
    </linearGradient>
    <linearGradient id="lwGlow" cx="256" cy="256" r="170" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#3DF5C5" stop-opacity="0.20"/>
      <stop offset="0.45" stop-color="#6E5BFF" stop-opacity="0.10"/>
      <stop offset="1" stop-color="#6E5BFF" stop-opacity="0"/>
    </linearGradient>
    <linearGradient id="lwWordSpark" x1="0" y1="0" x2="1" y2="1">
      ${gradientStops}
    </linearGradient>
  </defs>
  <g transform="translate(0 10) scale(0.6640625)">
    ${withGlow ? `<circle cx="256" cy="256" r="170" fill="url(#lwGlow)"/>` : ""}
    <g fill="none" stroke="url(#lwBeam)" stroke-width="38" stroke-linecap="round">${ARCS}
    </g>
    <g transform="translate(256 256)"><path d="${MARK_SPARK}" fill="url(#lwSpark)"/></g>
  </g>
  <g transform="translate(346 299.85) scale(0.32)" fill="${fill}">${wordmarkLettersSvg(fill, "url(#lwWordSpark)")}
  </g>
</svg>
`;
}
fs.writeFileSync(`${ROOT}/liora-wordmark.svg`, horizontalLockup({
  fill: "#0B1020",
  sparkFill: "url(#lwWordSpark)",
  gradientStops: `<stop offset="0" stop-color="#6E5BFF"/><stop offset="0.55" stop-color="#5B8CFF"/><stop offset="1" stop-color="#14C9A3"/>`,
  light: true,
}));
fs.writeFileSync(`${ROOT}/liora-wordmark-dark.svg`, horizontalLockup({
  fill: "#F2F5FF",
  sparkFill: "url(#lwWordSpark)",
  gradientStops: `<stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#7BF9DA"/>`,
}));

// ---------- 5. stacked lockup (symbol + wordmark + tagline) ----------
const STACK_W = 760, STACK_H = 740;
const tagX = (STACK_W - tagline.width) / 2;
const stackedSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="${STACK_W}" height="${STACK_H}" viewBox="0 0 ${STACK_W} ${STACK_H}" role="img" aria-labelledby="lsTitle lsDesc">
  <title id="lsTitle">Liora — stacked lockup</title>
  <desc id="lsDesc">The Seal and Spark symbol above the liora wordmark and the tagline Yours alone. Nearby.</desc>
  <defs>${markDefs("ls-")}
    <linearGradient id="lsWordSpark" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#7BF9DA"/>
    </linearGradient>
  </defs>
  <g transform="translate(180 42) scale(0.78125)">${markBody("ls-")}
  </g>
  <g transform="translate(86.33 645.68) scale(0.26)" fill="#F2F5FF">${wordmarkLettersSvg("#F2F5FF", "url(#lsWordSpark)")}
  </g>
  <path transform="translate(${f(tagX)} 702)" d="${tagline.d}" fill="#9AA4BE"/>
</svg>
`;
fs.writeFileSync(`${ROOT}/liora-stacked.svg`, stackedSvg);

// ---------- 6. app icon ----------
const iconSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512" role="img" aria-labelledby="liTitle liDesc">
  <title id="liTitle">Liora app icon</title>
  <desc id="liDesc">Ink rounded-square tile with a violet and mint glow and the Beam-gradient Seal and Spark symbol.</desc>
  <defs>
    <clipPath id="liClip"><rect x="0" y="0" width="512" height="512" rx="114.69"/></clipPath>
    <radialGradient id="liGlowA" cx="0.2" cy="0.14" r="0.85">
      <stop offset="0" stop-color="#6E5BFF" stop-opacity="0.42"/>
      <stop offset="0.55" stop-color="#6E5BFF" stop-opacity="0.08"/>
      <stop offset="1" stop-color="#6E5BFF" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="liGlowB" cx="0.84" cy="0.9" r="0.72">
      <stop offset="0" stop-color="#3DF5C5" stop-opacity="0.26"/>
      <stop offset="0.6" stop-color="#3DF5C5" stop-opacity="0.04"/>
      <stop offset="1" stop-color="#3DF5C5" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="liStroke" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.22"/>
      <stop offset="1" stop-color="#FFFFFF" stop-opacity="0.04"/>
    </linearGradient>${markDefs("li-")}
  </defs>
  <g clip-path="url(#liClip)">
    <rect width="512" height="512" fill="#0B1020"/>
    <rect width="512" height="512" fill="url(#liGlowA)"/>
    <rect width="512" height="512" fill="url(#liGlowB)"/>
    <g transform="translate(41 41) scale(0.83984)">${markBody("li-", true)}
    </g>
    <rect x="1" y="1" width="510" height="510" rx="113.69" fill="none" stroke="url(#liStroke)" stroke-width="2"/>
  </g>
</svg>
`;
fs.writeFileSync(`${ROOT}/liora-app-icon.svg`, iconSvg);

// ---------- 7. monochrome app icon (themed / small) ----------
const iconMonoSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512" color="#0B1020" role="img" aria-labelledby="limTitle limDesc">
  <title id="limTitle">Liora app icon — monochrome</title>
  <desc id="limDesc">Single-colour rounded tile with cut-out Seal and Spark symbol for themed icons.</desc>
  <mask id="limMask">
    <rect width="512" height="512" fill="white"/>
    <g transform="translate(41 41) scale(0.83984)">
      <g fill="none" stroke="black" stroke-width="38" stroke-linecap="round">${ARCS}
      </g>
      <g transform="translate(256 256)"><path d="${MARK_SPARK}" fill="black"/></g>
    </g>
  </mask>
  <rect width="512" height="512" rx="114.69" fill="currentColor" mask="url(#limMask)"/>
</svg>
`;
fs.writeFileSync(`${ROOT}/liora-app-icon-mono.svg`, iconMonoSvg);

// ---------- 8. hero inline lockup snippet (A1 Ignite) ----------
const heroSvg = `<svg class="hero-lockup" id="heroLockup" viewBox="0 0 1270 420" role="img" aria-labelledby="heroTitle heroDesc">
              <title id="heroTitle">Liora — Ignite logo animation</title>
              <desc id="heroDesc">The app icon tile fades in, two arcs draw upward around a spark that ignites, then the liora wordmark rises into place above the tagline Yours alone. Nearby.</desc>
              <defs>
                <clipPath id="hlTileClip"><rect x="20" y="30" width="360" height="360" rx="80.64"/></clipPath>
                <radialGradient id="hlGlowA" cx="0.2" cy="0.14" r="0.85">
                  <stop offset="0" stop-color="#6E5BFF" stop-opacity="0.44"/>
                  <stop offset="0.55" stop-color="#6E5BFF" stop-opacity="0.08"/>
                  <stop offset="1" stop-color="#6E5BFF" stop-opacity="0"/>
                </radialGradient>
                <radialGradient id="hlGlowB" cx="0.84" cy="0.9" r="0.72">
                  <stop offset="0" stop-color="#3DF5C5" stop-opacity="0.28"/>
                  <stop offset="0.6" stop-color="#3DF5C5" stop-opacity="0.04"/>
                  <stop offset="1" stop-color="#3DF5C5" stop-opacity="0"/>
                </radialGradient>
                <linearGradient id="hlStroke" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.24"/>
                  <stop offset="1" stop-color="#FFFFFF" stop-opacity="0.04"/>
                </linearGradient>
                ${markDefs("hl-")}
                <linearGradient id="hlWordSpark" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0" stop-color="#FFFFFF"/>
                  <stop offset="1" stop-color="#7BF9DA"/>
                </linearGradient>
              </defs>
              <g class="ig-tile">
                <g clip-path="url(#hlTileClip)">
                  <rect x="20" y="30" width="360" height="360" fill="#0B1020"/>
                  <rect x="20" y="30" width="360" height="360" fill="url(#hlGlowA)"/>
                  <rect x="20" y="30" width="360" height="360" fill="url(#hlGlowB)"/>
                </g>
                <rect x="21" y="31" width="358" height="358" rx="79.64" fill="none" stroke="url(#hlStroke)" stroke-width="2"/>
              </g>
              <g class="ig-mark" transform="translate(50 60) scale(0.5859375)">
                <circle cx="256" cy="256" r="170" fill="url(#hl-glow)"/>
                <g fill="none" stroke="url(#hl-beam)" stroke-width="38" stroke-linecap="round">
                  <path class="ig-arc ig-arc-r" pathLength="1" d="M305.7 418.58A170 170 0 0 0 305.7 93.42"/>
                  <path class="ig-arc ig-arc-l" pathLength="1" d="M206.3 418.58A170 170 0 0 1 206.3 93.42"/>
                </g>
                <g transform="translate(256 256)"><g class="ig-spark"><path d="${MARK_SPARK}" fill="url(#hl-spark)"/></g></g>
              </g>
              <g class="ig-word" transform="translate(436 344.8) scale(0.36)" fill="#F2F5FF">
                <g class="ig-letter" style="--i:0"><path d="${letters.l}"/></g>
                <g class="ig-letter" style="--i:1"><path d="${letters.i}"/></g>
                <g transform="translate(${f(sparkCenter.x)} ${f(sparkCenter.y)})"><g class="ig-wspark"><path d="${sparkPath(WORD_SPARK_R)}" fill="url(#hlWordSpark)"/></g></g>
                <g class="ig-letter" style="--i:2"><path d="${letters.o}"/></g>
                <g class="ig-letter" style="--i:3"><path d="${letters.r}"/></g>
                <g class="ig-letter" style="--i:4"><path d="${letters.a}"/></g>
              </g>
            </svg>`;
fs.writeFileSync(`${OUT}/hero-lockup.snippet.html`, heroSvg);

// ---------- 9. reusable static inline mark snippet for HTML ----------
const inlineMarkDefs = markDefs("bm-");
fs.writeFileSync(`${OUT}/inline-mark.snippet.html`, `<svg class="bm-inline" viewBox="0 0 512 512" aria-hidden="true"><defs>${inlineMarkDefs}</defs>${markBody("bm-")}</svg>`);

console.log("Wrote SVG assets to", ROOT);
console.log("tagline", { width: f(tagline.width), x: f(tagX), y1: f(tagline.y1), y2: f(tagline.y2) });
console.log("word spark center", sparkCenter);
