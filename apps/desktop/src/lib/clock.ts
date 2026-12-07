// What the clock looks like, for the preview in the settings. Mirrors crates/piko-clock.

import type { Clock, ClockStyle } from './types';

/** `Clock::default()`. */
export const DEFAULT_CLOCK: Clock = {
  enabled: false,
  position: 'top',
  offset_x: 0,
  offset_y: 0,
  style: 'modern',
  font: '',
  weight: 0,
  italic: false,
  size: 1,
  spacing: 0,
  color: '#ffffff',
  shadow: 0.5,
  backdrop: 0,
  hours: 'system',
  seconds: false,
  date: true,
  date_format: 'long',
  date_pattern: '',
  date_size: 1,
  date_color: '',
  date_above: false,
  date_uppercase: false,
  opacity: 1,
  monitors: 'primary',
};

export const CLOCK_STYLES: readonly ClockStyle[] = ['modern', 'thin', 'serif', 'mono'];

interface Typeface {
  family: string;
  weight: number;
  dateWeight: number;
}

const STYLE_FACES: Record<ClockStyle, Typeface> = {
  modern: { family: '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif', weight: 600, dateWeight: 500 },
  thin: { family: '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif', weight: 300, dateWeight: 400 },
  serif: { family: '"Sitka Display", "Sitka Text", Georgia, serif', weight: 500, dateWeight: 400 },
  mono: { family: '"Cascadia Mono", Consolas, monospace', weight: 400, dateWeight: 400 },
};

/** CSS `font-family` value that shows the installed font `name`. */
export const cssFamily = (name: string) => `"${name.replace(/["\\]/g, '')}", "Segoe UI", sans-serif`;

/** The face the engine draws `clock` in: a font of the user's, or the one of its style. */
export function typeface(clock: Pick<Clock, 'style' | 'font' | 'weight'>): Typeface {
  const face = clock.font ? { family: cssFamily(clock.font), weight: 400, dateWeight: 400 } : STYLE_FACES[clock.style];
  if (!clock.weight) return face;
  return { family: face.family, weight: clock.weight, dateWeight: Math.min(600, Math.max(300, clock.weight)) };
}

export const styleFace = (style: ClockStyle) => STYLE_FACES[style];

export function formatTime(clock: Clock, now: Date): string {
  return new Intl.DateTimeFormat(undefined, {
    hour: clock.hours === '12' ? 'numeric' : '2-digit',
    minute: '2-digit',
    second: clock.seconds ? '2-digit' : undefined,
    hour12: clock.hours === 'system' ? undefined : clock.hours === '12',
  }).format(now);
}

const capitalize = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** Formats a Windows date picture (`dddd, d MMMM yyyy`) closely enough for a preview. */
export function formatPicture(picture: string, date: Date): string {
  const part = (options: Intl.DateTimeFormatOptions, type: Intl.DateTimeFormatPartTypes) =>
    new Intl.DateTimeFormat(undefined, options).formatToParts(date).find((p) => p.type === type)?.value ?? '';
  const pad = (n: number) => String(n).padStart(2, '0');
  return picture.replace(/'([^']*)'|d{1,4}|M{1,4}|y{1,5}|g+/g, (match, literal: string | undefined) => {
    if (literal !== undefined) return literal;
    switch (match) {
      case 'd':
        return String(date.getDate());
      case 'dd':
        return pad(date.getDate());
      case 'ddd':
        return part({ weekday: 'short' }, 'weekday');
      case 'dddd':
        return part({ weekday: 'long' }, 'weekday');
      case 'M':
        return String(date.getMonth() + 1);
      case 'MM':
        return pad(date.getMonth() + 1);
      case 'MMM':
        return part({ day: 'numeric', month: 'short' }, 'month');
      case 'MMMM':
        // Next to a day number, so languages with cases give the form used in dates.
        return part({ day: 'numeric', month: 'long' }, 'month');
      case 'y':
      case 'yy':
        return pad(date.getFullYear() % 100);
      default:
        return match[0] === 'y' ? String(date.getFullYear()) : '';
    }
  });
}

export function formatDate(clock: Clock, now: Date): string {
  const custom = clock.date_pattern.trim();
  let text: string;
  if (clock.date_format === 'numeric') {
    text = new Intl.DateTimeFormat().format(now);
  } else if (clock.date_format === 'custom' && custom) {
    text = formatPicture(custom, now);
  } else {
    const length = clock.date_format === 'short' ? 'short' : 'long';
    text = capitalize(new Intl.DateTimeFormat(undefined, { weekday: length, day: 'numeric', month: length }).format(now));
  }
  return clock.date_uppercase ? text.toUpperCase() : text;
}
