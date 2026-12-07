// Updates of the app: looking for a newer version and installing it.

import { api, errorMessage, inTauri } from './api';
import { t } from './i18n.svelte';
import { toast } from './toasts.svelte';

export type UpdateState = 'idle' | 'checking' | 'current' | 'available' | 'installing' | 'error';

const AUTO_KEY = 'piko.updates';
/** After the window is up, so the check never slows the start. */
const STARTUP_DELAY_MS = 4000;

function loadAuto(): boolean {
  try {
    return localStorage.getItem(AUTO_KEY) !== 'off';
  } catch {
    return true;
  }
}

class Updates {
  state = $state<UpdateState>('idle');
  /** The newer version, once one was found. */
  version = $state<string | null>(null);
  /** Look for updates when the app starts. */
  auto = $state(loadAuto());
  error = $state<string | null>(null);

  /** Called once on startup. */
  init() {
    if (!inTauri || !this.auto) return;
    setTimeout(() => void this.check(true), STARTUP_DELAY_MS);
  }

  setAuto(value: boolean) {
    this.auto = value;
    try {
      localStorage.setItem(AUTO_KEY, value ? 'on' : 'off');
    } catch {
      // Not persisted; still applied for this session.
    }
  }

  /** `quiet` checks say nothing unless there is an update. */
  async check(quiet = false) {
    if (this.state === 'checking' || this.state === 'installing') return;
    this.state = 'checking';
    this.error = null;
    try {
      const update = await api.checkUpdate();
      if (update) {
        this.version = update.version;
        this.state = 'available';
        if (quiet) toast('info', t('update.toast', { version: update.version }));
      } else {
        this.state = 'current';
      }
    } catch (error) {
      // Offline, or the release has no update file yet: not worth a message at startup.
      this.state = quiet ? 'idle' : 'error';
      this.error = errorMessage(error);
    }
  }

  async install() {
    if (this.state !== 'available') return;
    this.state = 'installing';
    try {
      // On success the installer takes over and the app restarts; this never returns.
      await api.installUpdate();
    } catch (error) {
      this.state = 'error';
      this.error = errorMessage(error);
      toast('error', t('update.failed', { error: this.error }));
    }
  }
}

export const updates = new Updates();
