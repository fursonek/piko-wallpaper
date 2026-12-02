// Appearance preferences: colour theme and window backdrop material. "system" follows the OS
// (light or dark). Stored in localStorage because they are UI-only, not engine configuration.

import { Effect, getCurrentWindow } from '@tauri-apps/api/window';
import { inTauri } from './api';

export type ThemePreference = 'system' | 'dark' | 'light';
/** The material Windows draws behind the window. */
export type Backdrop = 'acrylic' | 'mica' | 'solid';

const THEME_KEY = 'piko.theme';
const BACKDROP_KEY = 'piko.backdrop';

function load<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const value = localStorage.getItem(key);
    if (value && (allowed as readonly string[]).includes(value)) return value as T;
  } catch {
    // Storage unavailable: fall back to the default.
  }
  return fallback;
}

function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Not persisted; still applied for this session.
  }
}

const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');

export const theme = $state({
  preference: load<ThemePreference>(THEME_KEY, ['system', 'dark', 'light'], 'system'),
  // A browser tab has no system material behind it.
  backdrop: inTauri ? load<Backdrop>(BACKDROP_KEY, ['acrylic', 'mica', 'solid'], 'acrylic') : ('solid' as Backdrop),
  systemDark: darkQuery.matches,
});
darkQuery.addEventListener('change', (e) => (theme.systemDark = e.matches));

export function setTheme(preference: ThemePreference) {
  theme.preference = preference;
  save(THEME_KEY, preference);
}

export function setBackdrop(backdrop: Backdrop) {
  theme.backdrop = backdrop;
  save(BACKDROP_KEY, backdrop);
}

$effect.root(() => {
  $effect(() => {
    const { preference, backdrop } = theme;
    const dark = preference === 'system' ? theme.systemDark : preference === 'dark';
    const root = document.documentElement;
    if (preference === 'system') root.removeAttribute('data-theme');
    else root.setAttribute('data-theme', preference);
    root.setAttribute('data-backdrop', backdrop);

    if (!inTauri) return;
    const appWindow = getCurrentWindow();
    // Mica takes its tone from the window theme; Acrylic gets an explicit tint.
    appWindow.setTheme(preference === 'system' ? null : preference).catch(() => {});
    const applied =
      backdrop === 'acrylic'
        ? appWindow.setEffects({ effects: [Effect.Acrylic], color: dark ? [22, 22, 30, 150] : [244, 245, 250, 165] })
        : backdrop === 'mica'
          ? appWindow.setEffects({ effects: [Effect.Mica] })
          : appWindow.clearEffects();
    // If the system refuses the material, paint the window ourselves.
    applied.catch(() => root.setAttribute('data-backdrop', 'solid'));
  });
});

const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
const motion = $state({ reduced: reducedMotionQuery.matches });
reducedMotionQuery.addEventListener('change', (e) => (motion.reduced = e.matches));

/** Transition duration that collapses to 0 when the user prefers reduced motion. */
export function duration(ms: number): number {
  return motion.reduced ? 0 : ms;
}

export function prefersReducedMotion(): boolean {
  return motion.reduced;
}
