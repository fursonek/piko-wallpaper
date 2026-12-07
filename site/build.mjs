// Assembles the project site into one folder: `node site/build.mjs [out-dir]`.
//
// The page itself is plain HTML, CSS and JS. This only gathers what it shows from the rest
// of the repository, so the screenshots and the shaders exist in one place: the README's
// images, the app icon, and the bundled wallpapers the page runs with WebGPU.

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
await cp(join(repo, 'apps/desktop/app-icon.svg'), join(out, 'icon.svg'));
for (const image of ['library.webp', 'details.webp', 'clock.webp', 'wallpapers.webp']) {
  await cp(join(repo, 'docs/images', image), join(out, 'images', image));
}

// Sorted by id, which is also the order of the cells in docs/images/wallpapers.webp.
const examples = join(repo, 'examples/wallpapers');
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
  });
}
await writeFile(join(out, 'wallpapers.json'), JSON.stringify(wallpapers));

// GitHub Pages would otherwise run the folder through Jekyll.
await writeFile(join(out, '.nojekyll'), '');

console.log(`${wallpapers.length} wallpapers, site written to ${out}`);
