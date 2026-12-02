import { fileSrc } from './api';
import type { WallpaperEntry } from './types';

const VIDEO_EXTENSIONS = new Set(['mp4', 'webm', 'mkv', 'mov', 'm4v', 'avi', 'wmv']);

export type PreviewSource = { kind: 'image' | 'video'; url: string } | null;

/** Joins a manifest-relative path onto the wallpaper directory, using its separator. */
function join(dir: string, relative: string): string {
  const sep = dir.includes('\\') ? '\\' : '/';
  return dir.replace(/[\\/]+$/, '') + sep + relative.replace(/^[.][\\/]/, '').replace(/[\\/]/g, sep);
}

function extension(path: string): string {
  const dot = path.lastIndexOf('.');
  return dot >= 0 ? path.slice(dot + 1).toLowerCase() : '';
}

/**
 * What to show as a wallpaper's thumbnail: its declared preview, otherwise the entry file
 * itself for image and video wallpapers, otherwise nothing (a generated placeholder).
 */
export function previewSource(entry: WallpaperEntry): PreviewSource {
  const { manifest, dir } = entry;
  const file = manifest.preview ?? (manifest.type === 'image' || manifest.type === 'video' ? manifest.entry : null);
  if (!file) return null;
  const url = fileSrc(join(dir, file));
  if (!url) return null;
  return { kind: VIDEO_EXTENSIONS.has(extension(file)) ? 'video' : 'image', url };
}

function hash(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

/** A calm two-tone gradient derived from the wallpaper id, for wallpapers without a preview. */
export function placeholderBackground(id: string): string {
  const h = hash(id);
  const hue = h % 360;
  const hue2 = (hue + 35 + ((h >>> 9) % 50)) % 360;
  const angle = 120 + ((h >>> 17) % 90);
  return [
    `radial-gradient(120% 90% at 85% 10%, oklch(0.72 0.13 ${hue2} / 0.55), transparent 60%)`,
    `linear-gradient(${angle}deg, oklch(0.32 0.09 ${hue}), oklch(0.5 0.12 ${hue2}))`,
  ].join(', ');
}
