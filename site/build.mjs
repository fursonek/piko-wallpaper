// Assembles the project site into one folder: `node site/build.mjs [out-dir]`.
//
// The page itself is plain HTML, CSS and JS. This only gathers what it shows from the rest
// of the repository, so nothing is kept twice: the sheet of wallpaper stills, the app icon,
// and the bundled wallpapers the page runs with WebGPU.

import { cp, mkdir, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const site = dirname(fileURLToPath(import.meta.url));
const repo = resolve(site, '..');
const out = resolve(process.argv[2] ?? join(repo, '_site'));

await rm(out, { recursive: true, force: true });
await mkdir(join(out, 'images'), { recursive: true });
await mkdir(join(out, 'wallpapers'), { recursive: true });

for (const file of ['index.html', 'style.css', 'main.js']) {
  await cp(join(site, file), join(out, file));
}
await cp(join(site, 'fonts'), join(out, 'fonts'), { recursive: true });
await cp(join(repo, 'apps/desktop/app-icon.svg'), join(out, 'icon.svg'));
for (const image of ['library.webp', 'wallpapers.webp']) {
  await cp(join(repo, 'docs/images', image), join(out, 'images', image));
}

// Sorted by id, which is also the order of the cells in docs/images/wallpapers.webp.
const examples = join(repo, 'examples/wallpapers');
// The manifests only use a small, regular part of TOML, so a few lines read them: top-level
// strings, and one [properties.<name>] table per setting the wallpaper offers.
function properties(toml) {
  const found = [];
  let current = null;
  for (const line of toml.split(/\r?\n/)) {
    const table = line.match(/^\[(.+)\]\s*$/);
    if (table) {
      const name = table[1].match(/^properties\.([a-z][a-z0-9_]*)$/)?.[1];
      current = name ? { name } : null;
      if (current) found.push(current);
      continue;
    }
    const pair = current && line.match(/^(\w+)\s*=\s*(.+?)\s*$/);
    if (pair) current[pair[1]] = JSON.parse(pair[2]);
  }
  // Sorted by name, the order the engine lays the fields of `piko_props` out in.
  return found.filter((p) => p.type !== 'text').sort((a, b) => (a.name < b.name ? -1 : 1));
}

const field = (toml, key) => toml.match(new RegExp(`^${key}\\s*=\\s*"(.*)"\\s*$`, 'm'))?.[1] ?? '';
const wallpapers = [];
for (const id of (await readdir(examples)).sort()) {
  const manifest = await readFile(join(examples, id, 'wallpaper.toml'), 'utf8');
  if (field(manifest, 'type') !== 'shader') continue;
  const shader = join(examples, id, field(manifest, 'entry'));
  await cp(shader, join(out, 'wallpapers', `${id}.wgsl`));
  wallpapers.push({
    id,
    name: field(manifest, 'name'),
    description: field(manifest, 'description'),
    bytes: (await stat(shader)).size,
    properties: properties(manifest),
    interactive: /^tags\s*=.*"interactive"/m.test(manifest),
  });
}
await writeFile(join(out, 'wallpapers.json'), JSON.stringify(wallpapers));

// GitHub Pages would otherwise run the folder through Jekyll.
await writeFile(join(out, '.nojekyll'), '');

console.log(`${wallpapers.length} wallpapers, site written to ${out}`);
