// Dev-only in-memory stand-in for the daemon, used when the UI runs in a plain browser.
// Mirrors crates/piko-ipc/examples/mock_daemon.rs. Never bundled into production builds.

import { DEFAULT_CLOCK } from './clock';
import {
  ALL_MONITORS,
  PROTOCOL_VERSION,
  type Config,
  type ImportOutcome,
  type MonitorStatus,
  type Status,
  type WallpaperEntry,
  type WallpaperKind,
} from './types';

const svg = (top: string, middle: string, glow: string) =>
  'data:image/svg+xml;charset=utf-8,' +
  encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 900">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${middle}"/></linearGradient>
<radialGradient id="r" cx="0.7" cy="0.35" r="0.6"><stop offset="0" stop-color="${glow}" stop-opacity="0.7"/><stop offset="1" stop-color="${glow}" stop-opacity="0"/></radialGradient></defs>
<rect width="1600" height="900" fill="url(#g)"/><rect width="1600" height="900" fill="url(#r)"/>
<path d="M0 700 Q 400 560 800 690 T 1600 640 V 900 H 0 Z" fill="${top}" opacity="0.65"/>
<path d="M0 780 Q 500 690 900 780 T 1600 760 V 900 H 0 Z" fill="${top}" opacity="0.9"/></svg>`);

const files = new Map<string, string>();
const ROOT = 'C:\\Users\\you\\AppData\\Roaming\\piko\\PikoWallpaper\\data\\wallpapers';

function entry(
  id: string,
  name: string,
  type: WallpaperKind,
  file: string,
  extra: Partial<WallpaperEntry['manifest']> = {},
  image?: string,
): WallpaperEntry {
  const dir = `${ROOT}\\${id}`;
  if (image) files.set(`${dir}\\${file}`, image);
  return {
    dir,
    manifest: {
      spec: 1,
      id,
      name,
      version: '1.0.0',
      type,
      entry: file,
      ...(image ? { preview: file } : {}),
      ...extra,
    },
  };
}

let wallpapers: WallpaperEntry[] = [
  entry('dev.piko.aurora', 'Aurora', 'image', 'aurora.svg', {
    author: 'Piko Wallpaper',
    license: 'CC0-1.0',
    tags: ['calm', 'night'],
    description: 'Soft northern lights over a still horizon.',
  }, svg('#0b1026', '#1f6f78', '#7ee8a2')),
  entry('dev.piko.dunes', 'Dunes at Dusk', 'image', 'dunes.svg', {
    author: 'Piko Wallpaper',
    license: 'CC0-1.0',
    tags: ['landscape', 'warm'],
    description: 'Layered sand dunes in the last light of the day.',
  }, svg('#2b1638', '#c8553d', '#f6c28b')),
  entry('dev.piko.glacier', 'Glacier', 'image', 'glacier.svg', {
    author: 'Mira K.',
    license: 'CC-BY-4.0',
    tags: ['cold', 'landscape'],
  }, svg('#0d1b2a', '#415a77', '#e0e1dd')),
  entry('dev.piko.plasma', 'Plasma Flow', 'shader', 'main.wgsl', {
    author: 'Piko Wallpaper',
    license: 'MIT',
    tags: ['abstract', 'colorful'],
    description: 'A classic plasma effect with slowly drifting colours. Reacts to audio when allowed.',
    permissions: ['audio'],
    properties: {
      speed: { type: 'slider', label: 'Speed', min: 0.1, max: 3, default: 1, step: 0.1 },
      tint: { type: 'color', label: 'Tint', default: '#6672f5' },
      glow: { type: 'bool', label: 'Glow', default: true },
      palette: { type: 'select', label: 'Palette', options: ['sunset', 'ocean', 'neon'], default: 'sunset' },
    },
  }),
  entry('dev.piko.clock', 'Minimal Clock', 'web', 'index.html', {
    author: 'Piko Wallpaper',
    tags: ['clock', 'minimal'],
    properties: {
      greeting: { type: 'text', label: 'Greeting', default: 'Good evening' },
      seconds: { type: 'bool', label: 'Seconds', default: false },
    },
  }),
  entry('dev.piko.ocean', 'Ocean Loop', 'video', 'ocean.mp4', {
    tags: ['nature'],
    description: 'https://www.example.com/wallpapers/ocean-loop',
  }),
  entry('dev.piko.forest', 'Forest Morning', 'image', 'forest.svg', {
    tags: ['nature', 'green'],
  }, svg('#10261c', '#2d6a4f', '#d8f3dc')),
  entry('dev.piko.galaxy', 'Spiral Galaxy', 'scene', 'scene.json', {
    author: 'Orbit Studio',
    license: 'CC-BY-SA-4.0',
    tags: ['space'],
  }),
];

const monitors: Omit<MonitorStatus, 'wallpaper' | 'state' | 'fit'>[] = [
  { id: '\\\\.\\DISPLAY1', name: 'DELL U2723QE', x: 0, y: 0, width: 2560, height: 1440, refresh_hz: 60, scale: 1.5, primary: true },
  { id: '\\\\.\\DISPLAY2', name: 'LG 24GN600', x: 2560, y: 180, width: 1920, height: 1080, refresh_hz: 144, scale: 1, primary: false },
];

let config: Config = {
  general: { language: 'system', autostart: false },
  clock: { ...DEFAULT_CLOCK },
  playback: {
    fps_limit: 60,
    throttled_fps: 15,
    volume: 0,
    on_fullscreen: 'pause',
    on_maximized: 'pause',
    on_battery: 'throttle',
    on_battery_saver: 'pause',
    on_locked: 'pause',
    on_remote_session: 'pause',
    pause_for_apps: ['eldenring.exe'],
  },
  rotation: { mode: 'off', wallpapers: [], interval_minutes: 30, shuffle: false, schedule: [] },
  monitors: { [ALL_MONITORS]: { wallpaper: 'dev.piko.aurora', fit: 'cover' } },
  properties: {},
};
let paused = false;
// Query switches for designing edge states:
//   ?daemon=stopped  engine not running, "Start engine" starts it
//   ?daemon=missing  engine not running and cannot be started
//   ?library=empty   no wallpapers installed
//   ?broken=1        the second display cannot show its wallpaper
const params = new URLSearchParams(location.search);
const daemonParam = params.get('daemon');
const connected = daemonParam !== 'stopped' && daemonParam !== 'missing';
if (params.get('library') === 'empty') wallpapers = [];
let running = connected;

function monitorWallpaper(id: string): string | null {
  const wallpaper = (config.monitors[id] ?? config.monitors[ALL_MONITORS])?.wallpaper ?? null;
  return wallpaper && wallpapers.some((w) => w.manifest.id === wallpaper) ? wallpaper : null;
}

function status(): Status {
  return {
    version: '0.4.0 (browser mock)',
    protocol: PROTOCOL_VERSION,
    paused,
    monitors: monitors.map((m, i) => {
      const broken = i === 1 && params.has('broken');
      const wallpaper = broken ? null : monitorWallpaper(m.id);
      return {
        ...m,
        wallpaper,
        fit: (config.monitors[m.id] ?? config.monitors[ALL_MONITORS])?.fit ?? 'cover',
        state: !wallpaper ? 'idle' : paused ? 'paused' : i === 1 ? 'throttled' : 'running',
        ...(broken ? { error: 'unsupported video format or codec (HRESULT 0xC00D36C4)' } : {}),
      };
    }),
  };
}

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));
const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v));

function importPath(path: string): ImportOutcome {
  const name = path.split(/[\\/]/).pop() ?? path;
  const dot = name.lastIndexOf('.');
  const ext = dot > 0 ? name.slice(dot + 1).toLowerCase() : '';
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const kinds: Record<string, WallpaperKind> = {
    png: 'image', jpg: 'image', jpeg: 'image', webp: 'image', gif: 'image', bmp: 'image',
    mp4: 'video', webm: 'video', mkv: 'video', mov: 'video',
    wgsl: 'shader', glsl: 'shader', frag: 'shader', html: 'web', htm: 'web',
  };
  const type = kinds[ext];
  if (!type) return { path, wallpaper: null, error: `unsupported file type \`.${ext}\`` };
  const slug = stem.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'wallpaper';
  let id = `local.${slug}`;
  for (let n = 2; wallpapers.some((w) => w.manifest.id === id); n++) id = `local.${slug}-${n}`;
  const hue = [...id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);
  const image =
    type === 'image' ? svg(`hsl(${hue} 45% 14%)`, `hsl(${(hue + 40) % 360} 50% 38%)`, `hsl(${(hue + 80) % 360} 80% 75%)`) : undefined;
  const created = entry(id, stem, type, name, {}, image);
  wallpapers = [...wallpapers, created].sort((a, b) =>
    a.manifest.name.toLowerCase().localeCompare(b.manifest.name.toLowerCase()),
  );
  return { path, wallpaper: created, error: null };
}

export async function mockInvoke(command: string, args: Record<string, unknown>): Promise<unknown> {
  await delay(command === 'import' ? 700 : 40);
  if (command === 'ensure_daemon') {
    await delay(900);
    if (daemonParam === 'missing') {
      throw 'cannot find piko-daemon; install it next to the app or set PIKO_DAEMON_PATH';
    }
    const started = !running;
    running = true;
    return started;
  }
  if (!running) throw 'Piko Wallpaper daemon is not running';
  switch (command) {
    case 'status':
      return status();
    case 'list_wallpapers':
      return clone(wallpapers);
    case 'set_wallpaper': {
      const { wallpaper, monitor } = args as { wallpaper: string; monitor: string | null };
      if (!wallpapers.some((w) => w.manifest.id === wallpaper)) throw `unknown wallpaper \`${wallpaper}\``;
      if (monitor === null) {
        config.monitors = { [ALL_MONITORS]: { wallpaper, fit: 'cover' } };
      } else {
        config.monitors[monitor] = { ...(config.monitors[monitor] ?? { fit: 'cover' }), wallpaper };
      }
      return null;
    }
    case 'clear_wallpaper': {
      const { monitor } = args as { monitor: string | null };
      if (monitor === null) config.monitors = {};
      else config.monitors[monitor] = { ...(config.monitors[monitor] ?? { fit: 'cover' }), wallpaper: null };
      return null;
    }
    case 'import':
      return (args.paths as string[]).map(importPath);
    case 'remove': {
      const id = args.wallpaper as string;
      if (!wallpapers.some((w) => w.manifest.id === id)) throw `unknown wallpaper \`${id}\``;
      wallpapers = wallpapers.filter((w) => w.manifest.id !== id);
      return null;
    }
    case 'pause':
      paused = true;
      return null;
    case 'resume':
      paused = false;
      return null;
    case 'get_config':
      return clone(config);
    case 'set_config': {
      const next = args.config as Config;
      if (next.playback.pause_for_apps.some((a) => a.toLowerCase() === 'fail.exe')) {
        throw 'mock: refusing to save `fail.exe` (rollback test)';
      }
      config = clone(next);
      return null;
    }
    case 'update_settings': {
      const next = args as Pick<Config, 'general' | 'playback'>;
      if (next.playback.pause_for_apps.some((a) => a.toLowerCase() === 'fail.exe')) {
        throw 'mock: refusing to save `fail.exe` (rollback test)';
      }
      config = { ...config, general: clone(next.general), playback: clone(next.playback) };
      return null;
    }
    case 'list_fonts':
      return ['Arial', 'Bahnschrift', 'Cascadia Mono', 'Consolas', 'Georgia', 'Impact', 'Segoe Script', 'Segoe UI', 'Times New Roman', 'Verdana'];
    case 'set_property': {
      const { wallpaper, name, value } = args as { wallpaper: string; name: string; value: Config['properties'][string][string] | null };
      if (name === 'fail') throw 'mock: refusing to save `fail` (rollback test)';
      const values = { ...config.properties[wallpaper] };
      if (value === null) delete values[name];
      else values[name] = value;
      config = { ...config, properties: { ...config.properties, [wallpaper]: values } };
      return null;
    }
    case 'reset_properties': {
      const properties = { ...config.properties };
      delete properties[args.wallpaper as string];
      config = { ...config, properties };
      return null;
    }
    case 'check_update':
      await delay(600);
      return { version: '9.9.0', current: '0.0.0' };
    case 'install_update':
      await delay(1500);
      throw 'mock: there is no installer here';
    case 'set_rotation':
      config = { ...config, rotation: clone(args.rotation as Config['rotation']) };
      return null;
    case 'next_wallpaper':
      return null;
    case 'set_clock':
      config = { ...config, clock: clone(args.clock as Config['clock']) };
      return null;
    case 'online_search': {
      const { source, text, cursor } = args.query as { source: string; text: string; cursor: string | null };
      await delay(500);
      const page = Number(cursor ?? '0');
      const palette = [
        ['#0b1026', '#1f6f78', '#7ee8a2'],
        ['#1a0b2e', '#7a2c5a', '#ffb37a'],
        ['#061a2b', '#14506e', '#8fd3ff'],
        ['#231405', '#8a4b12', '#ffd27a'],
      ];
      const names = ['Rainy Street', 'Neon Skyline', 'Quiet Forest', 'Ocean Dawn', 'Night Drive', 'Snowy Peaks', 'City Lights', 'Deep Space'];
      const items = names
        .filter((name) => !text || name.toLowerCase().includes(text.toLowerCase()))
        .map((name, index) => {
          const colors = palette[(index + page) % palette.length];
          const slug = `${name.toLowerCase().replace(/ /g, '-')}-${page}`;
          return {
            source,
            wallpaper_id: `${source === 'wallpaper-engine' ? 'we' : source}.${slug}`,
            title: page ? `${name} ${page + 1}` : name,
            author: source === 'pexels' || source === 'pixabay' ? 'Jane Doe' : null,
            kind: source === 'wallhaven' ? 'image' : 'video',
            thumb: svg(colors[0], colors[1], colors[2]),
            thumb_is_file: false,
            preview_video: null,
            page: 'https://example.com/',
            license: null,
            tags: [],
            variants: [
              { label: 'Full HD', url: 'https://example.com/hd', width: 1920, height: 1080 },
              ...(index % 2 ? [] : [{ label: '4K', url: 'https://example.com/4k', width: 3840, height: 2160 }]),
            ],
            default_variant: 0,
          };
        });
      return { items, next: page < 2 && items.length ? String(page + 1) : null, unsupported: source === 'wallpaper-engine' ? 7 : 0 };
    }
    case 'online_add': {
      const item = args.item as { wallpaper_id: string; title: string; kind: WallpaperKind; thumb: string };
      for (let step = 1; step <= 8; step++) {
        await delay(150);
        window.dispatchEvent(new CustomEvent('online-progress', { detail: { id: item.wallpaper_id, received: step, total: 8 } }));
      }
      const existing = wallpapers.find((w) => w.manifest.id === item.wallpaper_id);
      if (existing) return clone(existing);
      const created = entry(item.wallpaper_id, item.title, item.kind, 'preview.svg', {}, item.thumb);
      wallpapers = [...wallpapers, created].sort((a, b) =>
        a.manifest.name.toLowerCase().localeCompare(b.manifest.name.toLowerCase()),
      );
      return clone(created);
    }
    case 'set_fit': {
      const { fit, monitor } = args as { fit: Config['monitors'][string]['fit']; monitor: string | null };
      const key = monitor ?? ALL_MONITORS;
      if (!monitor) for (const settings of Object.values(config.monitors)) settings.fit = fit;
      config.monitors[key] = { ...(config.monitors[key] ?? { wallpaper: null }), fit };
      return null;
    }
    default:
      throw `unknown command ${command}`;
  }
}

export function mockFileSrc(path: string): string {
  return files.get(path) ?? '';
}

/** Simulates the engine crashing, to test the disconnected state. */
export function mockStopDaemon() {
  running = false;
}
