export type ToastKind = 'info' | 'success' | 'error' | 'progress';

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

let nextId = 1;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export const toasts = $state<Toast[]>([]);

const DURATION: Record<ToastKind, number> = { info: 3500, success: 3500, error: 7000, progress: 0 };

export function dismiss(id: number) {
  clearTimeout(timers.get(id));
  timers.delete(id);
  const index = toasts.findIndex((t) => t.id === id);
  if (index >= 0) toasts.splice(index, 1);
}

/** Shows a toast. `progress` toasts stay until updated or dismissed. Returns its id. */
export function toast(kind: ToastKind, message: string): number {
  const id = nextId++;
  toasts.push({ id, kind, message });
  if (toasts.length > 5) dismiss(toasts[0].id);
  schedule(id, kind);
  return id;
}

/** Replaces a toast's content in place (e.g. progress -> success). */
export function updateToast(id: number, kind: ToastKind, message: string) {
  const existing = toasts.find((t) => t.id === id);
  if (!existing) {
    toast(kind, message);
    return;
  }
  existing.kind = kind;
  existing.message = message;
  schedule(id, kind);
}

function schedule(id: number, kind: ToastKind) {
  clearTimeout(timers.get(id));
  const duration = DURATION[kind];
  if (duration) timers.set(id, setTimeout(() => dismiss(id), duration));
}
