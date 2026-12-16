// Draws the before-and-after chart in the README: `node docs/images/footprint.mjs`.
//
// The numbers are measured by hand (see "How light is it?" in the README) and typed in
// below. The script writes one SVG for GitHub's light theme and one for its dark theme.

import { writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Megabytes: [video memory, commit size] for 0.3.0 and for the code on main.
const ROWS = [
  { label: 'The clock on every monitor', before: [39.9, 85.9], now: [0, 7.9] },
  { label: 'A picture on 3 monitors', before: [231.7, 291.8], now: [0, 7.4] },
  { label: 'A video on 1 monitor', before: [170.7, 118.1], now: [126.7, 116.8] },
  { label: 'The same video on 3 monitors', before: [457.3, 333.9], now: [196.7, 116.1] },
  { label: 'Video and clock on 3 monitors', before: [489.8, 414.7], now: [196.7, 121.9] },
  { label: '3 different videos', before: [487.3, 347.9], now: [443.3, 348.8] },
  { label: 'A shader on 3 monitors', before: [184.8, 226], now: [184.8, 226] },
  { label: 'Video and clock, paused 10 s', before: [494.3, 420.9], now: [0, 14.7] },
];

const PANELS = [
  { title: 'Video memory', max: 500, step: 100 },
  { title: 'Memory (commit size)', max: 500, step: 100 },
];

const THEMES = {
  light: { text: '#1f2328', muted: '#59636e', grid: '#d1d9e0', surface: '#ffffff', before: '#9aa2f8', now: '#4f5bd5' },
  dark: { text: '#f0f6fc', muted: '#9198a1', grid: '#3d444d', surface: '#0d1117', before: '#4a52a8', now: '#9aa2ff' },
};

const W = 880;
const PAD = 24;
const LABEL_W = 236;
const GAP = 36;
const TOP = 104;
const ROW = 40;
const FONT = "'Segoe UI', system-ui, -apple-system, 'Helvetica Neue', Arial, sans-serif";

const panelWidth = (W - PAD * 2 - LABEL_W - GAP) / 2;
const panelX = (i) => PAD + LABEL_W + i * (panelWidth + GAP);
const fmt = (mb) => String(Math.round(mb));
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');

function draw(theme) {
  const t = THEMES[theme];
  const plotH = ROWS.length * ROW;
  const axisY = TOP + plotH;
  const H = axisY + 86;
  const out = [];
  const text = (x, y, s, { size = 13, fill = t.text, weight = 400, anchor = 'start' } = {}) =>
    out.push(`<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}">${esc(s)}</text>`);

  text(PAD, 34, 'What the engine holds, in MB', { size: 19, weight: 600 });
  // Legend: one dot per version.
  out.push(`<circle cx="${PAD + 6}" cy="58" r="5" fill="${t.before}"/>`);
  text(PAD + 18, 62, 'Piko 0.3.0', { fill: t.muted });
  out.push(`<circle cx="${PAD + 110}" cy="58" r="5" fill="${t.now}"/>`);
  text(PAD + 122, 62, 'Now, on main', { fill: t.muted });

  PANELS.forEach((panel, p) => {
    const x0 = panelX(p);
    const scale = (mb) => x0 + (Math.min(mb, panel.max) / panel.max) * panelWidth;
    text(x0, TOP - 14, panel.title, { weight: 600 });
    for (let v = 0; v <= panel.max; v += panel.step) {
      const x = scale(v);
      out.push(`<line x1="${x}" y1="${TOP - 4}" x2="${x}" y2="${axisY}" stroke="${t.grid}" stroke-width="1"/>`);
      text(x, axisY + 18, String(v), { size: 11, fill: t.muted, anchor: 'middle' });
    }
    ROWS.forEach((row, r) => {
      const y = TOP + r * ROW + ROW / 2 + 6;
      const xb = scale(row.before[p]);
      const xn = scale(row.now[p]);
      if (Math.abs(xb - xn) > 1) {
        out.push(`<line x1="${xb}" y1="${y}" x2="${xn}" y2="${y}" stroke="${t.before}" stroke-width="2" stroke-linecap="round"/>`);
      }
      out.push(`<circle cx="${xb}" cy="${y}" r="5" fill="${t.before}"/>`);
      out.push(`<circle cx="${xn}" cy="${y}" r="6" fill="${t.now}" stroke="${t.surface}" stroke-width="2"/>`);
      // Only the new value is printed; the README's table has both.
      const anchor = xn - x0 < 10 ? 'start' : 'middle';
      text(anchor === 'start' ? x0 - 2 : xn, y - 11, fmt(row.now[p]), { size: 11, weight: 600, anchor });
    });
  });

  ROWS.forEach((row, r) => text(PAD, TOP + r * ROW + ROW / 2 + 10, row.label, { size: 14 }));

  text(PAD, axisY + 48, 'One PC: Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11, a 2560×1440 and two 1920×1080 monitors.', { size: 12, fill: t.muted });
  text(PAD, axisY + 66, 'Videos are 1080p H.264 at 30 fps. "Paused" means paused for more than ten seconds.', { size: 12, fill: t.muted });

  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" font-family="${FONT}" role="img" aria-label="Memory and video memory the engine uses in eight situations, in version 0.3.0 and now">\n${out.join('\n')}\n</svg>\n`;
}

const here = dirname(fileURLToPath(import.meta.url));
for (const theme of Object.keys(THEMES)) {
  await writeFile(join(here, `footprint-${theme}.svg`), draw(theme));
}
