// Draws the Piko, Lively and Wallpaper Engine chart in the README: `node docs/images/footprint.mjs`.
//
// The numbers are typed in below (see "How light is it?" in the README). Piko and Lively are
// measured; Wallpaper Engine is an estimate from published numbers, drawn hatched with an
// asterisk. The script writes one SVG for GitHub's light theme and one for its dark theme.

import { writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Megabytes: [video memory, commit size], every process each app starts added up.
// `we` is null where nothing published says what Wallpaper Engine would hold.
const ROWS = [
  { label: 'Running, nothing on screen', piko: [0, 2.9], lively: [36.3, 141.8], we: null },
  { label: 'A 4K photo on 3 monitors', piko: [0, 7.4], lively: [664.2, 1144.8], we: null },
  { label: 'A video on 1 monitor', piko: [126.7, 116.8], lively: [262.0, 499.3], we: [150, 250] },
  { label: 'The same video on 3 monitors', piko: [196.7, 116.1], lively: [637.4, 1145.8], we: [400, 450] },
  { label: 'That video, paused for 10 s', piko: [0, 9.8], lively: [636.9, 1127.6], we: [400, 450] },
];

const PANELS = [
  { title: 'Video memory', max: 800, step: 200 },
  { title: 'Memory (commit size)', max: 1400, step: 400 },
];

const THEMES = {
  light: { text: '#1f2328', muted: '#59636e', grid: '#d1d9e0', surface: '#ffffff', piko: '#4f5bd5', lively: '#afb8c1', we: '#bc4c00' },
  dark: { text: '#f0f6fc', muted: '#9198a1', grid: '#3d444d', surface: '#0d1117', piko: '#9aa2ff', lively: '#59636e', we: '#f0883e' },
};

const W = 880;
const PAD = 24;
const LABEL_W = 236;
const GAP = 36;
const TOP = 104;
const ROW = 64;
const BAR = 12;
const FONT = "'Segoe UI', system-ui, -apple-system, 'Helvetica Neue', Arial, sans-serif";

const panelWidth = (W - PAD * 2 - LABEL_W - GAP) / 2;
const panelX = (i) => PAD + LABEL_W + i * (panelWidth + GAP);
const fmt = (mb) => Math.round(mb).toLocaleString('en-US');
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');

function draw(theme) {
  const t = THEMES[theme];
  const plotH = ROWS.length * ROW;
  const axisY = TOP + plotH;
  const H = axisY + 104;
  const out = [];
  const text = (x, y, s, { size = 13, fill = t.text, weight = 400, anchor = 'start', halo = false } = {}) =>
    out.push(`<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${fill}" text-anchor="${anchor}"${halo ? ` stroke="${t.surface}" stroke-width="4" paint-order="stroke"` : ''}>${esc(s)}</text>`);
  const estimate = (x, y, w, h) =>
    out.push(`<rect x="${x + 0.75}" y="${y + 0.75}" width="${Math.max(w - 1.5, 2)}" height="${h - 1.5}" rx="2" fill="url(#hatch)" stroke="${t.we}" stroke-width="1.5" stroke-dasharray="4 2"/>`);

  out.push(`<defs><pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="6" height="6" fill="${t.surface}"/><line x1="0" y1="0" x2="0" y2="6" stroke="${t.we}" stroke-width="2" opacity="0.55"/></pattern></defs>`);

  text(PAD, 34, 'What each app holds, in MB (less is better)', { size: 19, weight: 600 });
  out.push(`<rect x="${PAD}" y="52" width="12" height="12" rx="3" fill="${t.piko}"/>`);
  text(PAD + 18, 62, 'Piko Wallpaper', { fill: t.muted });
  out.push(`<rect x="${PAD + 132}" y="52" width="12" height="12" rx="3" fill="${t.lively}"/>`);
  text(PAD + 150, 62, 'Lively Wallpaper 2.2.1', { fill: t.muted });
  estimate(PAD + 318, 52, 12, 12);
  text(PAD + 336, 62, 'Wallpaper Engine, estimated*', { fill: t.muted });

  PANELS.forEach((panel, p) => {
    const x0 = panelX(p);
    const width = (mb) => (Math.min(mb, panel.max) / panel.max) * panelWidth;
    text(x0, TOP - 14, panel.title, { weight: 600 });
    for (let v = 0; v <= panel.max; v += panel.step) {
      const x = x0 + width(v);
      out.push(`<line x1="${x}" y1="${TOP - 4}" x2="${x}" y2="${axisY}" stroke="${t.grid}" stroke-width="1"/>`);
      text(x, axisY + 18, fmt(v), { size: 11, fill: t.muted, anchor: 'middle' });
    }
    ROWS.forEach((row, r) => {
      const y0 = TOP + r * ROW + (ROW - BAR * 3 - 4) / 2;
      [['piko', y0], ['lively', y0 + BAR + 2]].forEach(([app, y]) => {
        const w = width(row[app][p]);
        if (w > 0) out.push(`<rect x="${x0}" y="${y}" width="${Math.max(w, 2)}" height="${BAR}" rx="2" fill="${t[app]}"/>`);
        text(x0 + w + 6, y + BAR - 2, fmt(row[app][p]), { size: 11, weight: app === 'piko' ? 600 : 400, fill: app === 'piko' ? t.text : t.muted, halo: true });
      });
      const y = y0 + (BAR + 2) * 2;
      if (row.we) {
        const w = width(row.we[p]);
        estimate(x0, y, w, BAR);
        text(x0 + w + 6, y + BAR - 2, `~${fmt(row.we[p])}*`, { size: 11, fill: t.muted, halo: true });
      } else {
        text(x0, y + BAR - 2, 'no published data', { size: 11, fill: t.muted });
      }
    });
  });

  ROWS.forEach((row, r) => text(PAD, TOP + r * ROW + ROW / 2 + 5, row.label, { size: 14 }));

  text(PAD, axisY + 48, 'Piko and Lively measured on one PC: Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11, a 2560×1440 and two 1920×1080', { size: 12, fill: t.muted });
  text(PAD, axisY + 66, 'monitors, with the same 1080p H.264 video at 30 fps and the same 4K JPEG. Every process each app starts is counted.', { size: 12, fill: t.muted });
  text(PAD, axisY + 84, '* Not measured: estimated from numbers published online and Wallpaper Engine\'s own documentation, default settings.', { size: 12, fill: t.muted });

  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}" font-family="${FONT}" role="img" aria-label="Memory and video memory Piko Wallpaper and Lively Wallpaper use in five situations on the same PC, with estimates for Wallpaper Engine">\n${out.join('\n')}\n</svg>\n`;
}

const here = dirname(fileURLToPath(import.meta.url));
for (const theme of Object.keys(THEMES)) {
  await writeFile(join(here, `footprint-${theme}.svg`), draw(theme));
}
