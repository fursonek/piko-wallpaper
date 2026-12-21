// State of the Discover view: which source is searched, the results, API keys and downloads.

import { api, errorMessage, onDownloadProgress } from './api';
import { app } from './app.svelte';
import { t } from './i18n.svelte';
import { toast } from './toasts.svelte';
import type { OnlineItem, OnlineSource, WallpaperEntry } from './types';

export interface SourceInfo {
  id: OnlineSource;
  name: string;
  /** `local` sources read this computer instead of the network. */
  kind: 'video' | 'image' | 'local';
  /** Where a free API key is issued, for sources that need one. */
  keyPage?: string;
  /** The source's site, for sources that ask to be credited with their logo. */
  credit?: string;
}

export const SOURCES: readonly SourceInfo[] = [
  { id: 'motionbgs', name: 'MotionBGs', kind: 'video' },
  { id: 'lw4f', name: 'LiveWallpapers4Free', kind: 'video' },
  { id: 'desktophut', name: 'DesktopHut', kind: 'video' },
  { id: 'wallhaven', name: 'Wallhaven', kind: 'image' },
  { id: 'pexels', name: 'Pexels', kind: 'video', keyPage: 'https://www.pexels.com/api/' },
  { id: 'pixabay', name: 'Pixabay', kind: 'video', keyPage: 'https://pixabay.com/api/docs/' },
  { id: 'coverr', name: 'Coverr', kind: 'video', keyPage: 'https://coverr.co/developers', credit: 'https://coverr.co' },
  { id: 'wallpaper-engine', name: 'Wallpaper Engine', kind: 'local' },
];

const SOURCE_KEY = 'piko.discover.source';
const apiKeyName = (source: OnlineSource) => `piko.key.${source}`;

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Kept for this session only.
  }
}

export interface Download {
  /** `0..=1`, or `null` while the size is unknown. */
  fraction: number | null;
  /** Put it on the desktop once it is there. */
  show: boolean;
}

class DiscoverState {
  source = $state<OnlineSource>(SOURCES.find((s) => s.id === stored(SOURCE_KEY))?.id ?? 'motionbgs');
  query = $state('');
  items = $state<OnlineItem[]>([]);
  next = $state<string | null>(null);
  unsupported = $state(0);
  loading = $state(false);
  loadingMore = $state(false);
  error = $state<string | null>(null);
  /** `true` once the current source and query have been searched. */
  searched = $state(false);
  /** API keys by source; an empty string means none. */
  keys = $state<Partial<Record<OnlineSource, string>>>(
    Object.fromEntries(SOURCES.filter((s) => s.keyPage).map((s) => [s.id, stored(apiKeyName(s.id)) ?? ''])),
  );
  downloads = $state<Record<string, Download>>({});

  info = $derived(SOURCES.find((s) => s.id === this.source)!);
  needsKey = $derived(!!this.info.keyPage && !this.keys[this.source]);

  /** Bumped by every search, so answers of an abandoned search are dropped. */
  #generation = 0;
  #listening = false;

  #listen() {
    if (this.#listening) return;
    this.#listening = true;
    onDownloadProgress(({ id, received, total }) => {
      const download = this.downloads[id];
      if (download) download.fraction = total ? Math.min(1, received / total) : null;
    });
  }

  setSource(source: OnlineSource) {
    if (source === this.source) return;
    this.source = source;
    store(SOURCE_KEY, source);
    void this.search();
  }

  setKey(source: OnlineSource, key: string) {
    const value = key.trim();
    this.keys[source] = value;
    store(apiKeyName(source), value || null);
    if (source === this.source) void this.search();
  }

  /** Runs the current query against the current source from the first page. */
  async search() {
    const generation = ++this.#generation;
    this.items = [];
    this.next = null;
    this.unsupported = 0;
    this.error = null;
    this.loadingMore = false;
    if (this.needsKey) {
      this.loading = false;
      this.searched = false;
      return;
    }
    this.loading = true;
    try {
      const page = await api.onlineSearch({
        source: this.source,
        text: this.query,
        cursor: null,
        key: this.keys[this.source] || null,
      });
      if (generation !== this.#generation) return;
      this.items = page.items;
      this.next = page.next;
      this.unsupported = page.unsupported;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.error = errorMessage(error);
    } finally {
      if (generation === this.#generation) {
        this.loading = false;
        this.searched = true;
      }
    }
  }

  async loadMore() {
    if (!this.next || this.loading || this.loadingMore) return;
    const generation = this.#generation;
    this.loadingMore = true;
    try {
      const page = await api.onlineSearch({
        source: this.source,
        text: this.query,
        cursor: this.next,
        key: this.keys[this.source] || null,
      });
      if (generation !== this.#generation) return;
      const known = new Set(this.items.map((item) => item.wallpaper_id));
      this.items.push(...page.items.filter((item) => !known.has(item.wallpaper_id)));
      this.next = page.next;
    } catch (error) {
      if (generation !== this.#generation) return;
      this.next = null;
      toast('error', errorMessage(error));
    } finally {
      if (generation === this.#generation) this.loadingMore = false;
    }
  }

  /** The library entry of a result that has already been added. */
  installed(item: OnlineItem): WallpaperEntry | null {
    return app.wallpapers.find((w) => w.manifest.id === item.wallpaper_id) ?? null;
  }

  /**
   * Adds a result to the library; with `show`, puts it on the desktop as well, also when it is
   * already being downloaded.
   */
  async add(item: OnlineItem, variant = item.default_variant, show = false): Promise<void> {
    const id = item.wallpaper_id;
    const running = this.downloads[id];
    if (running) {
      running.show ||= show;
      return;
    }
    let entry = this.installed(item);
    if (!entry) {
      this.#listen();
      this.downloads[id] = { fraction: item.thumb_is_file ? null : 0, show };
      try {
        entry = await api.onlineAdd($state.snapshot(item) as OnlineItem, variant);
        await app.refreshLibrary();
        show = this.downloads[id].show;
        if (!show) toast('success', t('discover.added', { name: item.title }));
      } catch (error) {
        toast('error', t('discover.failed', { name: item.title, error: errorMessage(error) }));
        return;
      } finally {
        delete this.downloads[id];
      }
    }
    if (show && entry) await app.setWallpaper(entry);
  }

  /** Opens the library with the wallpaper of `item` selected. */
  reveal(item: OnlineItem) {
    const entry = this.installed(item);
    if (!entry) return;
    app.kindFilter = 'all';
    app.selectedId = entry.manifest.id;
    app.view = 'library';
  }
}

export const discover = new DiscoverState();
