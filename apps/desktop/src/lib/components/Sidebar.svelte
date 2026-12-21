<!--
  The sidebar: navigation, library filters and the engine controls. It is the bare window
  material (no fill of its own), so the desktop shows through it most strongly. Its top area
  drags the window.
-->
<script lang="ts">
  import { Compass, Film, Globe, Image, Layers, LayoutGrid, LoaderCircle, Pause, Play, Power, Settings, Sparkles } from '@lucide/svelte';
  import type { Component } from 'svelte';
  import { app } from '../app.svelte';
  import { t } from '../i18n.svelte';
  import { WALLPAPER_KINDS, type WallpaperKind } from '../types';

  type Item = { key: string; label: string; icon: Component<{ size?: number }>; count?: number; indent?: boolean; go: () => void };

  const kindIcons: Record<WallpaperKind, Component<{ size?: number }>> = {
    image: Image,
    video: Film,
    shader: Sparkles,
    web: Globe,
    scene: Layers,
  };

  const counts = $derived.by(() => {
    const map = new Map<string, number>();
    for (const w of app.wallpapers) map.set(w.manifest.type, (map.get(w.manifest.type) ?? 0) + 1);
    return map;
  });

  const libraryItems = $derived<Item[]>([
    {
      key: 'library:all',
      label: t('nav.library'),
      icon: LayoutGrid,
      count: app.loaded ? app.wallpapers.length : undefined,
      go: () => show('all'),
    },
    ...(counts.size > 1 ? WALLPAPER_KINDS.filter((k) => counts.has(k)) : []).map((k) => ({
      key: `library:${k}`,
      label: t(`kind.${k}`),
      icon: kindIcons[k],
      count: counts.get(k),
      indent: true,
      go: () => show(k),
    })),
  ]);

  const discoverItem = $derived<Item>({
    key: 'discover',
    label: t('nav.discover'),
    icon: Compass,
    go: () => (app.view = 'discover'),
  });

  const settingsItem = $derived<Item>({
    key: 'settings',
    label: t('nav.settings'),
    icon: Settings,
    go: () => (app.view = 'settings'),
  });

  const activeKey = $derived(app.view === 'library' ? `library:${app.kindFilter}` : app.view);
  const paused = $derived(app.status?.paused ?? false);

  function show(kind: WallpaperKind | 'all') {
    app.view = 'library';
    app.kindFilter = kind;
  }

  // A type filter that no longer has its own entry falls back to the whole library.
  $effect(() => {
    if (app.kindFilter !== 'all' && (counts.size <= 1 || !counts.has(app.kindFilter))) app.kindFilter = 'all';
  });

  // The highlight is one element that slides between items, measured from the active one.
  let container = $state<HTMLElement>();
  const elements: Record<string, HTMLElement> = $state({});
  let indicator = $state({ top: 0, height: 0, ready: false });

  $effect(() => {
    const element = elements[activeKey];
    void libraryItems.length;
    if (!element || !container) return;
    const measure = () => {
      indicator = { top: element.offsetTop, height: element.offsetHeight, ready: true };
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(container);
    return () => observer.disconnect();
  });
</script>

{#snippet navItem(item: Item)}
  <button
    type="button"
    bind:this={elements[item.key]}
    class="group relative z-10 flex h-9 shrink-0 items-center gap-2.5 rounded-lg pr-2.5 text-left text-[13px] transition-colors duration-150
      {item.indent ? 'pl-8' : 'pl-2.5'}
      {activeKey === item.key ? 'text-fg' : 'text-muted hover:bg-surface hover:text-fg'}"
    aria-current={activeKey === item.key ? 'page' : undefined}
    onclick={item.go}
  >
    <span class="transition-transform duration-300 ease-spring group-active:scale-90 {activeKey === item.key ? 'text-accent-fg' : ''}">
      <item.icon size={item.indent ? 15 : 16} />
    </span>
    <span class="min-w-0 flex-1 truncate {activeKey === item.key ? 'font-semibold' : ''}">{item.label}</span>
    {#if item.count !== undefined}
      <span class="text-[11.5px] text-faint tabular-nums">{item.count}</span>
    {/if}
  </button>
{/snippet}

<aside class="flex w-[212px] shrink-0 flex-col" aria-label={t('app.name')}>
  <div class="flex h-12 shrink-0 items-center gap-2.5 px-4" data-tauri-drag-region>
    <img src="/icon.png" alt="" class="pointer-events-none h-5 w-5 rounded-md" draggable="false" />
    <span class="display pointer-events-none text-[13.5px]">{t('app.name')}</span>
  </div>

  <nav bind:this={container} class="relative flex min-h-0 flex-1 flex-col gap-0.5 px-2 pb-2" aria-label="Main">
    <span
      class="pointer-events-none absolute right-2 left-2 rounded-lg bg-surface-2 shadow-[var(--glass-edge)]
        {indicator.ready ? 'transition-[top,height] duration-[380ms] ease-spring' : 'opacity-0'}"
      style:top="{indicator.top}px"
      style:height="{indicator.height}px"
    >
      <span class="absolute top-1/2 left-0 h-4 w-[3px] -translate-y-1/2 rounded-full bg-accent"></span>
    </span>

    {#each libraryItems as item (item.key)}
      {@render navItem(item)}
    {/each}

    <div class="mx-1 my-1.5 h-px shrink-0 bg-line"></div>
    {@render navItem(discoverItem)}

    <div class="min-h-4 flex-1" data-tauri-drag-region></div>

    {@render navItem(settingsItem)}

    <div class="mx-1 my-2 h-px bg-line"></div>

    <div
      class="flex h-7 items-center gap-2 px-2.5 text-[12px] text-muted"
      role="status"
      aria-live="polite"
      title={app.connection === 'disconnected' ? (app.lastError ?? '') : app.status ? `v${app.status.version}` : ''}
    >
      {#if app.connection === 'connected'}
        <span class="relative flex h-2 w-2">
          <span class="absolute inset-0 rounded-full bg-success opacity-50 motion-safe:animate-ping [animation-duration:2.6s]"></span>
          <span class="relative h-2 w-2 rounded-full bg-success"></span>
        </span>
        {t('engine.connected')}
      {:else if app.connection === 'disconnected'}
        <span class="h-2 w-2 rounded-full bg-danger"></span>
        {t('engine.disconnected')}
      {:else}
        <LoaderCircle size={13} class="animate-spin" />
        {t(app.connection === 'starting' ? 'engine.starting' : 'engine.connecting')}
      {/if}
    </div>

    {#if app.connection === 'disconnected'}
      <button type="button" class="btn btn-primary mx-0.5 mt-1" onclick={() => app.startEngine()}>
        <Power size={14} />
        {t('engine.start')}
      </button>
    {:else}
      <button
        type="button"
        class="btn mx-0.5 mt-1 {paused ? 'btn-primary' : 'btn-secondary'}"
        disabled={app.connection !== 'connected'}
        aria-pressed={paused}
        title={t(paused ? 'playback.resumeAll' : 'playback.pauseAll')}
        onclick={() => app.togglePause()}
      >
        {#if paused}
          <Play size={13} fill="currentColor" />
          {t('playback.resume')}
        {:else}
          <Pause size={13} fill="currentColor" />
          {t('playback.pause')}
        {/if}
      </button>
    {/if}
  </nav>
</aside>
