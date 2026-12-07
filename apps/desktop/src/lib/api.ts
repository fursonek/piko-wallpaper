// Typed wrappers around the Tauri commands in src-tauri/src/lib.rs. Every command forwards
// one request to the daemon; failures reject with a human-readable string.
//
// Outside Tauri (plain `pnpm dev` in a browser) a dev-only in-memory mock answers instead,
// so the UI can be designed and tested without the native shell.

import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type {
  Clock,
  Rotation,
  Config,
  DownloadProgress,
  FitMode,
  ImportOutcome,
  OnlineItem,
  OnlinePage,
  OnlineQuery,
  Status,
  TomlValue,
  WallpaperEntry,
} from './types';

export const inTauri = isTauri();

declare const __APP_VERSION__: string;
/** Version of the app, from package.json. */
export const APP_VERSION = __APP_VERSION__;

const mock = !inTauri && import.meta.env.DEV ? await import('./mock') : null;

type Args = Record<string, unknown>;

function call<T>(command: string, args?: Args): Promise<T> {
  if (inTauri) return invoke<T>(command, args);
  if (mock) return mock.mockInvoke(command, args ?? {}) as Promise<T>;
  return Promise.reject('Piko Wallpaper must run inside its desktop shell');
}

export const api = {
  status: () => call<Status>('status'),
  listWallpapers: () => call<WallpaperEntry[]>('list_wallpapers'),
  /** `monitor: null` assigns to every monitor. */
  setWallpaper: (wallpaper: string, monitor: string | null) =>
    call<void>('set_wallpaper', { wallpaper, monitor }),
  /** `monitor: null` clears every monitor. */
  clearWallpaper: (monitor: string | null) => call<void>('clear_wallpaper', { monitor }),
  import: (paths: string[]) => call<ImportOutcome[]>('import', { paths }),
  remove: (wallpaper: string) => call<void>('remove', { wallpaper }),
  pause: () => call<void>('pause'),
  resume: () => call<void>('resume'),
  getConfig: () => call<Config>('get_config'),
  setConfig: (config: Config) => call<void>('set_config', { config }),
  /** Saves general and playback settings; monitor assignments are left alone. */
  updateSettings: (general: Config['general'], playback: Config['playback']) =>
    call<void>('update_settings', { general, playback }),
  /** `monitor: null` changes every monitor. */
  setFit: (fit: FitMode, monitor: string | null) => call<void>('set_fit', { fit, monitor }),
  setClock: (clock: Clock) => call<void>('set_clock', { clock }),
  setRotation: (rotation: Rotation) => call<void>('set_rotation', { rotation }),
  /** Moves on to the next wallpaper of the playlist. */
  nextWallpaper: () => call<void>('next_wallpaper'),
  /** Sets one property of a wallpaper; `null` puts it back to its default. */
  setProperty: (wallpaper: string, name: string, value: TomlValue | null) =>
    call<void>('set_property', { wallpaper, name, value }),
  /** Puts every property of a wallpaper back to its default. */
  resetProperties: (wallpaper: string) => call<void>('reset_properties', { wallpaper }),
  /** Names of the installed fonts the clock can use. */
  listFonts: () => call<string[]>('list_fonts'),
  /** Searches one source of wallpapers. */
  /** Looks for a newer version of the app; `null` when this is the newest. */
  checkUpdate: () => call<{ version: string; current: string } | null>('check_update'),
  /** Downloads and installs the newer version; the app restarts. */
  installUpdate: () => call<void>('install_update'),
  onlineSearch: (query: OnlineQuery) => call<OnlinePage>('online_search', { query }),
  /** Downloads a search result and adds it to the library. */
  onlineAdd: (item: OnlineItem, variant: number) => call<WallpaperEntry>('online_add', { item, variant }),
  /** Opens an `https` address in the user's browser. */
  openExternal: (url: string): Promise<void> => {
    if (inTauri) return invoke<void>('open_external', { url });
    window.open(url, '_blank', 'noopener');
    return Promise.resolve();
  },
  /** Starts the daemon if needed; resolves `true` when it had to be started. */
  ensureDaemon: () => call<boolean>('ensure_daemon'),
};

/** Calls `handler` with the progress of every download. Returns a function that stops it. */
export function onDownloadProgress(handler: (progress: DownloadProgress) => void): () => void {
  if (inTauri) {
    const unlisten = listen<DownloadProgress>('online-progress', (event) => handler(event.payload));
    return () => void unlisten.then((stop) => stop());
  }
  const listener = (event: Event) => handler((event as CustomEvent<DownloadProgress>).detail);
  window.addEventListener('online-progress', listener);
  return () => window.removeEventListener('online-progress', listener);
}

/** URL the webview can load for an absolute file path (Tauri asset protocol). */
export function fileSrc(path: string): string {
  if (inTauri) return convertFileSrc(path);
  return mock?.mockFileSrc(path) ?? '';
}

/** Normalizes a rejected command (a string from Rust, or an Error) to a message. */
export function errorMessage(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

/** Mock-only helpers for the browser preview (drag and drop without real paths). */
export const devMock = mock;
