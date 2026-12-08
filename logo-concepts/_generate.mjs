// Generates the final Diskravel app icon (06) and kept alternative (10).
// Run: node _generate.mjs
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const dir = dirname(fileURLToPath(import.meta.url));

const NAVY = "#060b18";
const MINT = "#4ee7c4";
const BLUE = "#0f7bff";

const shell = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <radialGradient id="bg" cx="50%" cy="32%" r="82%">
      <stop offset="0" stop-color="#0d2148"/>
      <stop offset="0.52" stop-color="#07132b"/>
      <stop offset="1" stop-color="#03070f"/>
    </radialGradient>
    <linearGradient id="acc" x1="0.1" y1="0" x2="0.9" y2="1">
      <stop offset="0" stop-color="#7af7dc"/>
      <stop offset="0.45" stop-color="${MINT}"/>
      <stop offset="1" stop-color="${BLUE}"/>
    </linearGradient>
    <radialGradient id="halo" cx="50%" cy="50%" r="50%">
      <stop offset="0" stop-color="${MINT}" stop-opacity="0.22"/>
      <stop offset="1" stop-color="${MINT}" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1024" height="1024" rx="232" fill="url(#bg)"/>
  <rect x="2" y="2" width="1020" height="1020" rx="230" fill="none" stroke="#ffffff" stroke-opacity="0.07" stroke-width="3"/>
${body}
</svg>
`;

// 06 — Solid Rings: three fused hoops with a single break each. Final icon.
const solidRings = `<g>
  <circle cx="512" cy="512" r="330" fill="url(#halo)" opacity="0.75"/>
  <circle cx="512" cy="512" r="300" fill="none" stroke="${MINT}" stroke-opacity="0.9" stroke-width="46"
          stroke-linecap="round" stroke-dasharray="1735 150" transform="rotate(-90 512 512)"/>
  <circle cx="512" cy="512" r="214" fill="none" stroke="${BLUE}" stroke-opacity="0.75" stroke-width="54"
          stroke-linecap="round" stroke-dasharray="1205 140" transform="rotate(28 512 512)"/>
  <circle cx="512" cy="512" r="126" fill="none" stroke="${MINT}" stroke-opacity="0.6" stroke-width="62"
          stroke-linecap="round" stroke-dasharray="672 120" transform="rotate(-48 512 512)"/>
  <circle cx="512" cy="512" r="36" fill="url(#acc)"/>
</g>`;

// 10 — Dot Matrix: pure dotted rings. Kept as an alternative.
const dotMatrix = (() => {
  const rings = [
    { r: 332, n: 36, size: 10 },
    { r: 254, n: 26, size: 13 },
    { r: 180, n: 18, size: 16 },
    { r: 110, n: 12, size: 19 },
  ];
  const dots = [];
  rings.forEach(({ r, n, size }, ring) => {
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 - Math.PI / 2;
      const x = 512 + Math.cos(a) * r;
      const y = 512 + Math.sin(a) * r;
      const blue = (i + ring) % 4 === 0;
      const o = [0.9, 0.55, 0.8][i % 3];
      dots.push(`  <circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${size}" fill="${blue ? BLUE : MINT}" fill-opacity="${o}"/>`);
    }
  });
  return `<g>
  <circle cx="512" cy="512" r="380" fill="url(#halo)" opacity="0.55"/>
${dots.join("\n")}
  <circle cx="512" cy="512" r="34" fill="url(#acc)"/>
</g>`;
})();

const icons = [
  ["06-solid-rings", solidRings],
  ["10-dot-matrix", dotMatrix],
];

for (const [name, body] of icons) {
  writeFileSync(join(dir, `${name}.svg`), shell(body), "utf8");
}

const cards = [
  ["06-solid-rings", "Solid Rings · выбрана", "Финальная иконка: три сплошных кольца с разрывами, жирный «прицел» — читается в 16 px.", true],
  ["10-dot-matrix", "Dot Matrix · альтернатива", "Только точки в концентрических кольцах — отсылка к режиму Dots.", false],
];

const gallery = `<!doctype html>
<html lang="ru">
<meta charset="utf-8">
<title>Diskravel — иконка</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body {
    margin: 0; padding: 48px 32px 72px;
    background: radial-gradient(circle at 50% 0%, #0c1d3f 0%, #060b18 55%, #03060d 100%);
    color: #e7f1ff;
    font: 15px/1.5 -apple-system, "Segoe UI", Inter, sans-serif;
  }
  header { max-width: 760px; margin: 0 auto 36px; }
  h1 { margin: 0 0 8px; font-size: 30px; letter-spacing: -0.02em; }
  p.lead { margin: 0; color: #8fa6c4; max-width: 640px; }
  .badges { margin-top: 16px; display: flex; gap: 10px; flex-wrap: wrap; }
  .badge {
    display: inline-flex; align-items: center; gap: 8px;
    padding: 6px 12px; border-radius: 999px; font-size: 12.5px;
    background: rgba(78, 231, 196, 0.08);
    border: 1px solid rgba(78, 231, 196, 0.25); color: #bfefdf;
  }
  .swatch { width: 12px; height: 12px; border-radius: 4px; }
  .grid {
    max-width: 760px; margin: 0 auto;
    display: grid; gap: 22px;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
  }
  figure {
    margin: 0; padding: 22px 22px 20px; border-radius: 22px;
    background: linear-gradient(180deg, rgba(255,255,255,0.05), rgba(255,255,255,0.015));
    border: 1px solid rgba(255,255,255,0.08);
    box-shadow: 0 24px 60px -32px rgba(0,0,0,0.9);
  }
  figure.final { border-color: rgba(78, 231, 196, 0.45); }
  figure img { width: 100%; aspect-ratio: 1; display: block; border-radius: 26px; }
  figcaption { margin-top: 16px; }
  .name { font-weight: 650; font-size: 16px; }
  .desc { color: #8fa6c4; font-size: 13.5px; margin-top: 4px; }
  code { color: #7af7dc; font-size: 12px; }
  .sizes { display: flex; align-items: flex-end; gap: 12px; margin-top: 14px; }
  .sizes img { border-radius: 6px; }
  .note { max-width: 760px; margin: 36px auto 0; color: #6f88a8; font-size: 13px; }
</style>
<header>
  <h1>Diskravel — иконка приложения</h1>
  <p class="lead">Финальный знак — 06 Solid Rings; вариант 10 Dot Matrix оставлен как альтернатива. Вектор 1024×1024, без текста.</p>
  <div class="badges">
    <span class="badge"><span class="swatch" style="background:#060b18"></span>#060B18</span>
    <span class="badge"><span class="swatch" style="background:#4ee7c4"></span>#4EE7C4</span>
    <span class="badge"><span class="swatch" style="background:#0f7bff"></span>#0F7BFF</span>
  </div>
</header>
<main class="grid">
${cards
  .map(
    ([file, name, desc, final]) => `  <figure${final ? ' class="final"' : ""}>
    <img src="${file}.svg" alt="${name}">
    <figcaption>
      <div class="name">${name}</div>
      <div class="desc">${desc}</div>
      <div class="sizes">
        <img src="${file}.svg" width="16" height="16" alt="">
        <img src="${file}.svg" width="32" height="32" alt="">
        <img src="${file}.svg" width="64" height="64" alt="">
        <span><code>${file}.svg</code></span>
      </div>
    </figcaption>
  </figure>`
  )
  .join("\n")}
</main>
<p class="note">Готовые PNG/ICO/ICNS лежат в <code>apps/gui/icons/</code>. Пересобрать SVG: <code>node _generate.mjs</code>.</p>
</html>
`;

writeFileSync(join(dir, "index.html"), gallery, "utf8");
console.log("written:", icons.map(([n]) => n).join(", "));
