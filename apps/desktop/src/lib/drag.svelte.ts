/*
  Dragging a wallpaper onto a display. Built on pointer events rather than HTML drag and drop,
  because the window's native file-drop handler (which gives us real paths for imports)
  disables HTML drag and drop inside the webview.

  Drop targets mark themselves with `data-display="<monitor id>"`.
*/
import { app } from './app.svelte';
import type { WallpaperEntry } from './types';

/** Pixels the pointer must travel before a press becomes a drag. */
const THRESHOLD = 6;

export const drag = $state<{
  /** The wallpaper being dragged, once the threshold is passed. */
  entry: WallpaperEntry | null;
  x: number;
  y: number;
  /** Id of the display under the pointer, if any. */
  over: string | null;
}>({ entry: null, x: 0, y: 0, over: null });

/** True for one event-loop turn after a drag ends, so the release does not also select. */
let justDragged = false;
export function consumeDragClick(): boolean {
  return justDragged;
}

export function startDrag(event: PointerEvent, entry: WallpaperEntry) {
  if (event.button !== 0 || app.connection !== 'connected') return;
  const startX = event.clientX;
  const startY = event.clientY;

  const move = (e: PointerEvent) => {
    if (!drag.entry) {
      if (Math.hypot(e.clientX - startX, e.clientY - startY) < THRESHOLD) return;
      drag.entry = entry;
    }
    drag.x = e.clientX;
    drag.y = e.clientY;
    const target = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-display]');
    drag.over = target?.dataset.display ?? null;
  };

  const finish = (drop: boolean) => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
    window.removeEventListener('keydown', key, true);
    if (drag.entry) {
      justDragged = true;
      setTimeout(() => (justDragged = false));
      if (drop && drag.over) void app.setWallpaper(drag.entry, drag.over);
    }
    drag.entry = null;
    drag.over = null;
  };
  const up = () => finish(true);
  const cancel = () => finish(false);
  const key = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      finish(false);
    }
  };

  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', cancel);
  window.addEventListener('keydown', key, true);
}
