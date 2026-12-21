<!--
  The stage: the user's displays, drawn to scale from their real desktop coordinates, each
  showing what it is playing. A display is picked by clicking it (click again, or the empty
  stage, to go back to all displays) and takes a wallpaper dragged onto it.
-->
<script lang="ts">
  import { ChevronDown, MonitorOff, Pause, TriangleAlert } from '@lucide/svelte';
  import { fade } from 'svelte/transition';
  import { duration } from '../theme.svelte';
  import { app } from '../app.svelte';
  import { displayColor, displayNumber } from '../displays';
  import { drag } from '../drag.svelte';
  import { t } from '../i18n.svelte';
  import type { MonitorStatus } from '../types';
  import type { FitMode } from '../types';
  import Preview from './Preview.svelte';

  const MAP_HEIGHT = 124;
  const GAP = 6;

  let mapWidth = $state(0);

  const layout = $derived.by(() => {
    const monitors = app.monitors;
    if (!monitors.length || !mapWidth) return { width: 0, height: 0, items: [] };
    const minX = Math.min(...monitors.map((m) => m.x));
    const minY = Math.min(...monitors.map((m) => m.y));
    const maxX = Math.max(...monitors.map((m) => m.x + m.width));
    const maxY = Math.max(...monitors.map((m) => m.y + m.height));
    // 40px: the horizontal padding of the stage.
    const scale = Math.min(MAP_HEIGHT / (maxY - minY), (mapWidth - 40) / (maxX - minX));
    return {
      width: (maxX - minX) * scale,
      height: (maxY - minY) * scale,
      items: monitors.map((monitor) => ({
        monitor,
        left: (monitor.x - minX) * scale + GAP / 2,
        top: (monitor.y - minY) * scale + GAP / 2,
        width: monitor.width * scale - GAP,
        height: monitor.height * scale - GAP,
      })),
    };
  });

  const target = $derived(app.monitors.find((m) => m.id === app.targetMonitor) ?? null);
  // One that could not be shown is still assigned, and may be tried again.
  const canClear = $derived(
    app.connection === 'connected' && (target ? [target] : app.monitors).some((m) => m.wallpaper || m.error),
  );

  const fitOptions = $derived<{ value: string; label: string }[]>([
    { value: 'cover', label: t('fit.cover') },
    { value: 'contain', label: t('fit.contain') },
    { value: 'stretch', label: t('fit.stretch') },
    { value: 'center', label: t('fit.center') },
  ]);
  // With all displays targeted, show a mode only if they agree.
  const currentFit = $derived.by(() => {
    if (target) return target.fit;
    const fits = new Set(app.monitors.map((m) => m.fit));
    return fits.size === 1 ? [...fits][0] : null;
  });

  function entryFor(monitor: MonitorStatus) {
    return monitor.wallpaper ? app.wallpapers.find((w) => w.manifest.id === monitor.wallpaper) : undefined;
  }

  function select(id: string) {
    app.targetMonitor = app.targetMonitor === id ? null : id;
  }

  function summary(monitors: MonitorStatus[]): string {
    const names = [...new Set(monitors.map((m) => m.wallpaper).filter(Boolean))].map(
      (id) => app.wallpapers.find((w) => w.manifest.id === id)?.manifest.name ?? id,
    );
    return names.length ? names.join(', ') : t('state.idle');
  }
</script>

<section class="card flex shrink-0 items-stretch overflow-hidden" aria-label={t('monitors.title')}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="flex min-w-0 flex-1 items-center px-5 py-4.5"
    bind:clientWidth={mapWidth}
    onclick={(e) => {
      if (e.target === e.currentTarget) app.targetMonitor = null;
    }}
  >
    {#if app.monitors.length === 0}
      <div class="flex items-center gap-2 text-faint" style:height="{MAP_HEIGHT}px">
        <MonitorOff size={16} />
        {t('monitors.none')}
      </div>
    {:else}
      <div class="relative shrink-0" style:width="{layout.width}px" style:height="{layout.height}px">
        {#each layout.items as item (item.monitor.id)}
          {const monitor = $derived(item.monitor)}
          {const entry = $derived(entryFor(monitor))}
          {const number = $derived(displayNumber(monitor, app.monitors))}
          {const selected = $derived(app.targetMonitor === monitor.id)}
          {const dropping = $derived(drag.entry !== null && drag.over === monitor.id)}
          <button
            type="button"
            data-display={monitor.id}
            class="absolute overflow-hidden rounded-md bg-surface-2 text-left transition-[transform,box-shadow,opacity] duration-300 ease-spring hover:scale-[1.03] active:scale-[0.98]
              {dropping ? 'scale-[1.06] shadow-[0_0_0_2px_var(--accent),0_0_0_6px_var(--accent-soft),var(--shadow-lift)]' : selected ? 'shadow-[0_0_0_2px_var(--accent),0_0_0_5px_var(--accent-soft)]' : 'shadow-[0_0_0_1px_var(--border-strong)]'}
              {drag.entry && !dropping ? 'opacity-60' : ''}"
            style:left="{item.left}px"
            style:top="{item.top}px"
            style:width="{item.width}px"
            style:height="{item.height}px"
            aria-pressed={selected}
            aria-label="{t('monitors.select', { name: monitor.name })}, {monitor.error ? t('state.failed') : t(`state.${monitor.state}`)}"
            title="{monitor.name}, {monitor.width}×{monitor.height}, {monitor.refresh_hz} Hz"
            onclick={() => select(monitor.id)}
          >
            {#if entry}
              {#key entry.manifest.id}
                <div
                  class="absolute inset-0 motion-safe:animate-[take-to-air_360ms_var(--ease-out-soft)]"
                >
                  <Preview {entry} hoverPlay={false} iconSize={14} />
                </div>
              {/key}
            {/if}
            <span class="display-chip absolute top-1 left-1 shadow-[0_2px_6px_rgb(0_0_0/0.4)]" style:--chip={displayColor(number)}>{number}</span>
            {#if monitor.state === 'paused' && entry}
              <span class="absolute right-1 bottom-1 flex h-[1.1rem] w-[1.1rem] items-center justify-center rounded-[5px] bg-black/55 text-white backdrop-blur-sm" title={t('state.paused')}><Pause size={9} fill="currentColor" /></span>
            {:else if monitor.error}
              <span class="absolute inset-0 flex items-center justify-center text-warning" title={monitor.error}><TriangleAlert size={18} /></span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if !app.selected}
  <div class="flex w-[300px] shrink-0 flex-col justify-between border-l border-line px-4.5 py-4" in:fade={{ duration: duration(200), delay: duration(200) }}>
    <div class="min-w-0">
      <h2 class="display truncate text-[15px] leading-tight">{target ? target.name : t('monitors.all')}</h2>
      {#if target}
        <p class="mt-1 text-[12px] text-muted">
          {target.width} × {target.height}, {target.refresh_hz} Hz, {Math.round(target.scale * 100)}%{target.primary ? `, ${t('monitors.primary').toLowerCase()}` : ''}
        </p>
        {#if target.error}
          <p class="mt-2 truncate text-[12.5px]" title={target.error}>
            <span class="text-warning">{t('state.failed')}:</span>
            {target.error}
          </p>
        {:else}
          <p class="mt-2 truncate text-[12.5px]">
            <span class="text-muted">{t(`state.${target.state}`)}:</span>
            {summary([target])}
          </p>
        {/if}
      {:else}
        <p class="mt-1 text-[12px] text-muted">{app.monitors.map((m) => `${m.width} × ${m.height}`).join(', ')}</p>
        {#if app.monitors.some((m) => m.wallpaper)}
          <p class="mt-2 truncate text-[12.5px]">{summary(app.monitors)}</p>
        {:else}
          <p class="mt-2 text-[12.5px] text-muted">{t('monitors.hint')}</p>
        {/if}
      {/if}
    </div>
    <label class="mt-3 flex items-center gap-2.5 text-[12px] text-muted">
      {t('fit.label')}
      <span class="relative">
        <select
          class="input h-7 appearance-none pr-7 text-[12px]"
          value={currentFit ?? ''}
          disabled={app.connection !== 'connected'}
          onchange={(e) => app.setFit(e.currentTarget.value as FitMode)}
        >
          {#if currentFit === null}
            <option value="" disabled>…</option>
          {/if}
          {#each fitOptions as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
        <ChevronDown size={13} class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-faint" />
      </span>
    </label>
    <div class="-ml-2 flex items-center gap-1">
      <button
        type="button"
        class="btn btn-ghost h-7 px-2 text-[12px]"
        disabled={!canClear}
        onclick={() => app.clearWallpaper(app.targetMonitor)}
      >
        {target ? t('monitors.clearOne', { name: target.name }) : t('monitors.clearAll')}
      </button>
      {#if target}
        <button type="button" class="btn btn-ghost h-7 px-2 text-[12px]" onclick={() => (app.targetMonitor = null)}>
          {t('monitors.all')}
        </button>
      {/if}
    </div>
  </div>
  {/if}
</section>
