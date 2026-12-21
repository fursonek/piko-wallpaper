// Values of wallpaper properties, following `piko_core::properties`.

import type { Property, TomlValue } from './types';

/** Longest text a property holds, `MAX_TEXT` in piko-core. */
export const MAX_TEXT = 1024;

const COLOR = /^#[0-9a-f]{6}$/i;

/** The value in effect: the stored one when it fits the declaration, the default otherwise. */
export function currentValue(property: Property, stored: TomlValue | undefined): TomlValue {
  switch (property.type) {
    case 'slider': {
      const value = typeof stored === 'number' && Number.isFinite(stored) ? stored : property.default;
      return Math.min(Math.max(value, property.min), property.max);
    }
    case 'color': {
      const value = typeof stored === 'string' && COLOR.test(stored) ? stored : property.default;
      return COLOR.test(value) ? value.toLowerCase() : '#000000';
    }
    case 'bool':
      return typeof stored === 'boolean' ? stored : property.default;
    case 'select': {
      if (typeof stored === 'string' && property.options.includes(stored)) return stored;
      return property.options.includes(property.default) ? property.default : (property.options[0] ?? '');
    }
    case 'text':
      return typeof stored === 'string' ? stored : property.default;
  }
}

/** Step of a slider: the declared one, or a hundredth of its range. */
export function sliderStep(property: Extract<Property, { type: 'slider' }>): number {
  if (property.step && property.step > 0) return property.step;
  return (property.max - property.min) / 100 || 1;
}

/** A slider value with as many decimals as its step needs, at most three. */
export function formatSlider(value: number, step: number): string {
  const decimals = step >= 1 ? 0 : Math.min(3, Math.ceil(-Math.log10(step)));
  return value.toFixed(decimals);
}
