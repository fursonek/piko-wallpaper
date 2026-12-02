import type { MonitorStatus } from './types';

/**
 * The number a display is known by: the one in its system id (`DISPLAY3` is 3), which is what
 * Windows shows in its own display settings. Falls back to the position in the list.
 */
export function displayNumber(monitor: MonitorStatus, monitors: MonitorStatus[]): number {
  const digits = monitor.id.match(/(\d+)\s*$/)?.[1];
  return digits ? Number(digits) : monitors.findIndex((m) => m.id === monitor.id) + 1;
}

/** The identity colour of a display number, as a CSS value. Six colours, then they repeat. */
export function displayColor(number: number): string {
  return `var(--display-${((Math.max(1, number) - 1) % 6) + 1})`;
}
