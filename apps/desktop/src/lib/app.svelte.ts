// Application state: connection to the engine, status polling, library, configuration.

import { api, errorMessage } from './api';
import { i18n, resolveLanguage, t, tn } from './i18n.svelte';
import { dismiss, toast, updateToast } from './toasts.svelte';
import {
  PROTOCOL_VERSION,
  type Clock,
  type Rotation,
  type Config,
  type MonitorStatus,
  type Status,
  type TomlValue,
  type WallpaperEntry,
  type FitMode,
  type WallpaperKind,
} from './types';

export type Connection = 'connecting' | 'connected' | 'starting' | 'disconnected';
export type View = 'library' | 'discover' | 'settings';
export type SettingsTab = 'general' | 'rotation' | 'clock' | 'performance' | 'about';
export type SaveState = 'idle' | 'saving' | 'saved' | 'error';

const POLL_MS = 1000;
const SAVE_DEBOUNCE_MS = 400;
/** Short, so the clock on the desktop follows the controls almost live. */
const CLOCK_DEBOUNCE_MS = 120;
/** The same for the wallpaper while its properties are dragged. */
const PROPERTY_DEBOUNCE_MS = 80;
/** The engine keeps trying a wallpaper that fails; the same error is not reported each time. */
const REPEAT_ERROR_MS = 120_000;

class AppState {
  connection = $state<Connection>('connecting');
  status = $state<Status | null>(null);
  wallpapers = $state<WallpaperEntry[]>([]);
  /** Whether the engine has listed the library yet; until then an empty one means nothing. */
  loaded = $state(false);
  config = $state<Config | null>(null);
  saveState = $state<SaveState>('idle');
  view = $state<View>('library');
  /** The page of Settings that is open; kept while the app runs. */
  settingsTab = $state<SettingsTab>('general');
  selectedId = $state<string | null>(null);
  /** Monitor the next "Set wallpaper" targets; `null` means all monitors. */
  targetMonitor = $state<string | null>(null);
  /** Library filter by wallpaper type; chosen in the sidebar. */
  kindFilter = $state<WallpaperKind | 'all'>('all');
  lastError = $state<string | null>(null);
  /** Why the last attempt to start the engine failed; more useful than the poll error. */
  startError = $state<string | null>(null);

  selected = $derived(this.wallpapers.find((w) => w.manifest.id === this.selectedId) ?? null);
  monitors = $derived<MonitorStatus[]>(this.status?.monitors ?? []);

  #timer: ReturnType<typeof setInterval> | null = null;
  #polling = false;
  #warnedProtocol = false;
  /** What was last said about a monitor's wallpaper not being shown, by monitor id. */
  #reported = new Map<string, { error: string; at: number }>();
  /** Last configuration the engine accepted, for rollback. */
  #savedConfig: Config | null = null;
  #saveTimer: ReturnType<typeof setTimeout> | null = null;
  #clockTimer: ReturnType<typeof setTimeout> | null = null;
  #rotationTimer: ReturnType<typeof setTimeout> | null = null;
  /** Pending property saves, by wallpaper id and property name. */
  #propertyTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /** Called once on startup: connect, start the engine if needed, begin polling. */
  async init() {
    document.addEventListener('visibilitychange', () => this.#updatePolling());
    window.addEventListener('focus', () => {
      if (this.connection !== 'connected') return;
      void this.refreshLibrary();
      if (!this.#editing()) void this.loadConfig();
    });
    const ok = await this.poll();
    if (!ok) await this.startEngine({ quiet: true });
    this.#updatePolling();
  }

  #updatePolling() {
    const visible = document.visibilityState === 'visible';
    if (visible && !this.#timer) {
      this.#timer = setInterval(() => void this.poll(), POLL_MS);
      void this.poll();
    } else if (!visible && this.#timer) {
      clearInterval(this.#timer);
      this.#timer = null;
    }
  }

  /** Fetches the status once. Returns whether the engine answered. */
  async poll(): Promise<boolean> {
    if (this.#polling) return this.connection === 'connected';
    this.#polling = true;
    try {
      const status = await api.status();
      const wasConnected = this.connection === 'connected';
      this.status = status;
      this.connection = 'connected';
      this.lastError = null;
      this.startError = null;
      if (!wasConnected) await this.#onConnected(status);
      else if (!this.loaded || status.monitors.some((m) => m.wallpaper && !this.#known(m.wallpaper))) {
        // The first listing failed, or something was imported from elsewhere (the CLI).
        await this.refreshLibrary();
      }
      if (this.targetMonitor && !status.monitors.some((m) => m.id === this.targetMonitor)) {
        this.targetMonitor = null;
      }
      this.#reportFailures(status);
      return true;
    } catch (error) {
      if (this.connection !== 'starting') this.connection = 'disconnected';
      this.lastError = errorMessage(error);
      return false;
    } finally {
      this.#polling = false;
    }
  }

  /** Says once why a monitor stays empty although it was given a wallpaper. */
  #reportFailures(status: Status) {
    const now = Date.now();
    const failed = new Map<string, string[]>();
    for (const { id, error } of status.monitors) {
      if (!error) continue;
      const last = this.#reported.get(id);
      if (last?.error === error && now - last.at < REPEAT_ERROR_MS) continue;
      this.#reported.set(id, { error, at: now });
      failed.set(error, [...(failed.get(error) ?? []), id]);
    }
    for (const [error, ids] of failed) {
      const target =
        ids.length === status.monitors.length ? t('monitors.all') : ids.map((id) => this.monitorLabel(id)).join(', ');
      toast('error', t('monitors.failed', { target, error }));
    }
  }

  #known(id: string) {
    return this.wallpapers.some((w) => w.manifest.id === id);
  }

  async #onConnected(status: Status) {
    if (status.protocol !== PROTOCOL_VERSION && !this.#warnedProtocol) {
      this.#warnedProtocol = true;
      toast('error', t('engine.protocolMismatch', { expected: PROTOCOL_VERSION, found: status.protocol }));
    }
    await Promise.all([this.refreshLibrary(), this.loadConfig()]);
  }

  async startEngine({ quiet = false } = {}) {
    this.connection = 'starting';
    try {
      const started = await api.ensureDaemon();
      this.connection = 'connecting';
      await this.poll();
      if (started && !quiet) toast('success', t('engine.started'));
    } catch (error) {
      this.connection = 'disconnected';
      this.startError = errorMessage(error);
      if (!quiet) toast('error', `${t('engine.startFailed')}: ${errorMessage(error)}`);
    }
  }

  async refreshLibrary() {
    try {
      this.wallpapers = await api.listWallpapers();
      this.loaded = true;
      if (this.selectedId && !this.#known(this.selectedId)) this.selectedId = null;
    } catch (error) {
      this.lastError = errorMessage(error);
    }
  }

  /** `true` while something the user changed here has not reached the engine yet. */
  #editing() {
    return (
      this.saveState === 'saving' ||
      !!(this.#saveTimer || this.#clockTimer || this.#rotationTimer) ||
      this.#propertyTimers.size > 0
    );
  }

  /** Reads the configuration, which the command line may have changed too. */
  async loadConfig() {
    try {
      const config = await api.getConfig();
      if (this.config && this.#editing()) return;
      config.properties ??= {};
      // An engine from before playlists does not send this.
      config.rotation ??= { mode: 'off', wallpapers: [], interval_minutes: 30, shuffle: false, schedule: [] };
      this.#savedConfig = structuredClone(config);
      this.config = config;
      i18n.lang = resolveLanguage(config.general.language);
    } catch (error) {
      this.lastError = errorMessage(error);
    }
  }

  // ------------------------------------------------------------ playback

  async togglePause() {
    const status = this.status;
    if (!status) return;
    const pausing = !status.paused;
    status.paused = pausing; // optimistic
    try {
      await (pausing ? api.pause() : api.resume());
      toast('info', t(pausing ? 'playback.paused' : 'playback.resumed'));
    } catch (error) {
      status.paused = !pausing;
      toast('error', errorMessage(error));
    }
    void this.poll();
  }

  monitorLabel(id: string | null): string {
    if (id === null) return t('monitors.all');
    return this.monitors.find((m) => m.id === id)?.name ?? id;
  }

  async setWallpaper(entry: WallpaperEntry, monitor: string | null = this.targetMonitor) {
    this.#reported.clear();
    try {
      await api.setWallpaper(entry.manifest.id, monitor);
      toast('success', t('details.setDone', { name: entry.manifest.name, target: this.monitorLabel(monitor) }));
    } catch (error) {
      toast('error', errorMessage(error));
    }
    await this.poll();
  }

  async clearWallpaper(monitor: string | null) {
    try {
      await api.clearWallpaper(monitor);
      toast('info', t('monitors.cleared', { target: this.monitorLabel(monitor) }));
    } catch (error) {
      toast('error', errorMessage(error));
    }
    await this.poll();
  }

  // ------------------------------------------------------------ library

  async importPaths(paths: string[]) {
    if (paths.length === 0) return;
    const progress = toast('progress', tn('import.progress', paths.length));
    try {
      const outcomes = await api.import(paths);
      const added = outcomes.filter((o) => !o.error);
      const failed = outcomes.filter((o) => o.error);
      await this.refreshLibrary();
      if (added.length) {
        updateToast(progress, 'success', tn('import.done', added.length));
        const first = added.find((o) => o.wallpaper)?.wallpaper;
        if (first) {
          this.selectedId = first.manifest.id;
          this.view = 'library';
        }
      } else {
        dismiss(progress);
      }
      for (const failure of failed) {
        const name = failure.path.split(/[\\/]/).pop() || failure.path;
        toast('error', t('import.failed', { name, error: failure.error ?? '' }));
      }
    } catch (error) {
      updateToast(progress, 'error', errorMessage(error));
    }
  }

  async remove(entry: WallpaperEntry) {
    try {
      await api.remove(entry.manifest.id);
      if (this.selectedId === entry.manifest.id) this.selectedId = null;
      toast('info', t('details.removed', { name: entry.manifest.name }));
    } catch (error) {
      toast('error', errorMessage(error));
    }
    await this.refreshLibrary();
    await this.poll();
  }

  /** Changes how wallpapers are fitted on the target monitor (or on all of them). */
  async setFit(fit: FitMode, monitor: string | null = this.targetMonitor) {
    try {
      await api.setFit(fit, monitor);
    } catch (error) {
      toast('error', errorMessage(error));
    }
    await this.poll();
  }

  // ------------------------------------------------------------ settings

  /** Applies a change locally right away and saves it shortly after (debounced). */
  updateConfig(mutate: (config: Config) => void) {
    if (!this.config) return;
    mutate(this.config);
    i18n.lang = resolveLanguage(this.config.general.language);
    this.saveState = 'saving';
    if (this.#saveTimer) clearTimeout(this.#saveTimer);
    this.#saveTimer = setTimeout(() => void this.#save(), SAVE_DEBOUNCE_MS);
  }

  /** Changes the clock over the wallpaper; applied on the desktop right away. */
  updateClock(mutate: (clock: Clock) => void) {
    if (!this.config) return;
    mutate(this.config.clock);
    this.saveState = 'saving';
    if (this.#clockTimer) clearTimeout(this.#clockTimer);
    this.#clockTimer = setTimeout(() => void this.#saveClock(), CLOCK_DEBOUNCE_MS);
  }

  async #saveClock() {
    this.#clockTimer = null;
    if (!this.config) return;
    const clock = $state.snapshot(this.config.clock as unknown) as Clock;
    try {
      await api.setClock(clock);
      if (this.#savedConfig) this.#savedConfig.clock = clock;
      if (!this.#clockTimer && !this.#saveTimer) this.saveState = 'saved';
    } catch (error) {
      if (this.#savedConfig) this.config.clock = structuredClone(this.#savedConfig.clock);
      this.saveState = 'error';
      toast('error', t('settings.saveFailed', { error: errorMessage(error) }));
    }
  }

  /** Changes the playlist or the schedule. */
  updateRotation(mutate: (rotation: Rotation) => void) {
    if (!this.config) return;
    mutate(this.config.rotation);
    this.saveState = 'saving';
    if (this.#rotationTimer) clearTimeout(this.#rotationTimer);
    this.#rotationTimer = setTimeout(() => void this.#saveRotation(), SAVE_DEBOUNCE_MS);
  }

  async #saveRotation() {
    this.#rotationTimer = null;
    if (!this.config) return;
    const rotation = $state.snapshot(this.config.rotation as unknown) as Rotation;
    try {
      await api.setRotation(rotation);
      if (this.#savedConfig) this.#savedConfig.rotation = rotation;
      if (!this.#rotationTimer && !this.#saveTimer) this.saveState = 'saved';
      // A schedule may have changed what is on the desktop.
      await this.poll();
    } catch (error) {
      if (this.#savedConfig) this.config.rotation = structuredClone(this.#savedConfig.rotation);
      this.saveState = 'error';
      toast('error', t('settings.saveFailed', { error: errorMessage(error) }));
    }
  }

  /** Moves on to the next wallpaper of the playlist. */
  async nextWallpaper() {
    try {
      await api.nextWallpaper();
    } catch (error) {
      toast('error', errorMessage(error));
    }
    await this.poll();
  }

  /** Changes one property of a wallpaper; the wallpaper on the desktop follows right away. */
  setProperty(wallpaper: string, name: string, value: TomlValue) {
    if (!this.config) return;
    (this.config.properties[wallpaper] ??= {})[name] = value;
    const key = `${wallpaper}\n${name}`;
    clearTimeout(this.#propertyTimers.get(key));
    this.#propertyTimers.set(
      key,
      setTimeout(() => {
        this.#propertyTimers.delete(key);
        void this.#saveProperty(wallpaper, name);
      }, PROPERTY_DEBOUNCE_MS),
    );
  }

  async #saveProperty(wallpaper: string, name: string) {
    const value = this.config?.properties[wallpaper]?.[name];
    if (value === undefined) return;
    try {
      await api.setProperty(wallpaper, name, value);
      if (this.#savedConfig) (this.#savedConfig.properties[wallpaper] ??= {})[name] = value;
    } catch (error) {
      this.#restoreProperties(wallpaper);
      toast('error', t('settings.saveFailed', { error: errorMessage(error) }));
    }
  }

  /** Puts every property of a wallpaper back to its default. */
  async resetProperties(wallpaper: string) {
    if (!this.config) return;
    for (const [key, timer] of this.#propertyTimers) {
      if (key.startsWith(`${wallpaper}\n`)) {
        clearTimeout(timer);
        this.#propertyTimers.delete(key);
      }
    }
    delete this.config.properties[wallpaper];
    try {
      await api.resetProperties(wallpaper);
      if (this.#savedConfig) delete this.#savedConfig.properties[wallpaper];
    } catch (error) {
      this.#restoreProperties(wallpaper);
      toast('error', t('settings.saveFailed', { error: errorMessage(error) }));
    }
  }

  /** Goes back to the values the engine last accepted for a wallpaper. */
  #restoreProperties(wallpaper: string) {
    if (!this.config) return;
    const saved = this.#savedConfig?.properties[wallpaper];
    if (saved) this.config.properties[wallpaper] = structuredClone(saved);
    else delete this.config.properties[wallpaper];
  }

  async #save() {
    this.#saveTimer = null;
    if (!this.config) return;
    const snapshot = $state.snapshot(this.config as unknown) as Config;
    try {
      // Only what this view owns: the rest has requests of its own, or may have been changed
      // by the command line since it was read.
      await api.updateSettings(snapshot.general, snapshot.playback);
      this.#savedConfig = snapshot;
      if (!this.#saveTimer) this.saveState = 'saved';
    } catch (error) {
      if (this.#saveTimer) clearTimeout(this.#saveTimer);
      this.#saveTimer = null;
      if (this.#savedConfig) {
        this.config = structuredClone(this.#savedConfig);
        i18n.lang = resolveLanguage(this.config.general.language);
      }
      this.saveState = 'error';
      toast('error', t('settings.saveFailed', { error: errorMessage(error) }));
    }
  }
}

export const app = new AppState();
