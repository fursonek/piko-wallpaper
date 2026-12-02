// Typed wrappers around the Tauri commands in src-tauri/src/lib.rs. Every command forwards
// one request to the daemon; failures reject with a human-readable string.
//
// Outside Tauri (plain `pnpm dev` in a browser) a dev-only in-memory mock answers instead,
// so the UI can be designed and tested without the native shell.

import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
import type { Config, FitMode, ImportOutcome, Status, WallpaperEntry } from './types';

export const inTauri = isTauri();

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
  /** Starts the daemon if needed; resolves `true` when it had to be started. */
  ensureDaemon: () => call<boolean>('ensure_daemon'),
};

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
