<!--
  A wallpaper in the library grid. Hovering lifts it and a highlight follows the pointer;
  dragging it onto a display on the stage puts it there.
-->
<script lang="ts">
  import { app } from '../app.svelte';
  import { displayColor, displayNumber } from '../displays';
  import { consumeDragClick, drag, startDrag } from '../drag.svelte';
  import { t } from '../i18n.svelte';
  import type { WallpaperEntry } from '../types';
  import Preview from './Preview.svelte';

  let {
    entry,
    selected,
    active,
    focusable,
    element = $bindable(),
    onselect,
    onactivate,
    onkeydown,
  }: {
    entry: WallpaperEntry;
    selected: boolean;
    /** Currently shown on at least one monitor. */
    active: boolean;
    /** Roving tab stop of the grid. */
    focusable: boolean;
    element?: HTMLDivElement;
    onselect: () => void;
    onactivate: () => void;
    onkeydown: (event: KeyboardEvent) => void;
  } = $props();

  let hovering = $state(false);

  const showingOn = $derived(
    active
      ? app.monitors
          .filter((m) => m.wallpaper === entry.manifest.id)
          .map((m) => ({ id: m.id, name: m.name, number: displayNumber(m, app.monitors) }))
          .sort((a, b) => a.number - b.number)
      : [],
  );
  const dragged = $derived(drag.entry?.manifest.id === entry.manifest.id);

  // Feeds the pointer position to the `.sheen` highlight.
  function onpointermove(event: PointerEvent) {
    const frame = (event.currentTarget as HTMLElement).firstElementChild as HTMLElement;
    const rect = frame.getBoundingClientRect();
    frame.style.setProperty('--mx', `${event.clientX - rect.left}px`);
    frame.style.setProperty('--my', `${event.clientY - rect.top}px`);
  }
</script>

<div
  bind:this={element}
  role="option"
  aria-selected={selected}
  tabindex={focusable ? 0 : -1}
  class="group flex cursor-default flex-col gap-2 text-left outline-none transition-opacity duration-200 {dragged ? 'opacity-40' : ''}"
  onclick={() => {
    if (!consumeDragClick()) onselect();
  }}
  ondblclick={onactivate}
  {onkeydown}
  {onpointermove}
  onpointerdown={(e) => startDrag(e, entry)}
  onpointerenter={() => (hovering = true)}
  onpointerleave={() => (hovering = false)}
  onfocus={() => (hovering = false)}
>
  <div
    class="relative aspect-video overflow-hidden rounded-xl bg-surface transition-[transform,box-shadow] duration-300 ease-spring
      group-hover:-translate-y-0.5 group-hover:scale-[1.025] group-hover:shadow-lift group-active:scale-[0.985]
      group-focus-visible:ring-2 group-focus-visible:ring-[var(--ring)] group-focus-visible:ring-offset-2 group-focus-visible:ring-offset-transparent
      {selected ? 'shadow-[0_0_0_2px_var(--accent),0_0_0_5px_var(--accent-soft),var(--shadow-lift)]' : 'shadow-[0_0_0_1px_var(--border)]'}"
  >
    <div class="absolute inset-0 transition-transform duration-700 ease-out-soft group-hover:scale-[1.06]">
      <Preview {entry} {hovering} />
    </div>
    <div class="sheen pointer-events-none absolute inset-0 opacity-0 transition-opacity duration-300 group-hover:opacity-100"></div>
    <div class="pointer-events-none absolute inset-0 rounded-[inherit] shadow-[inset_0_1px_0_rgb(255_255_255/0.22)]"></div>
    {#if showingOn.length}
      <div class="absolute top-2 left-2 flex gap-1" aria-label={t('library.onDisplay')}>
        {#each showingOn as display (display.id)}
          <span class="display-chip shadow-[0_2px_6px_rgb(0_0_0/0.4)]" style:--chip={displayColor(display.number)} title={display.name}>
            {display.number}
          </span>
        {/each}
      </div>
    {/if}
  </div>
  <div class="flex items-baseline gap-2 px-1">
    <span class="min-w-0 flex-1 truncate text-[13px] {selected ? 'font-semibold' : 'font-medium'}" title={entry.manifest.name}>
      {entry.manifest.name}
    </span>
    <span class="shrink-0 text-[11.5px] text-faint">{t(`kind.${entry.manifest.type}`)}</span>
  </div>
</div>
