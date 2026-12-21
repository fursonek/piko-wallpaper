<script lang="ts">
  import { LoaderCircle, Search, X } from '@lucide/svelte';
  import { flip } from 'svelte/animate';
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';
  import { duration } from '../theme.svelte';
  import { app } from '../app.svelte';
  import { t, tn } from '../i18n.svelte';
  import AddButton from './AddButton.svelte';
  import DetailsPanel from './DetailsPanel.svelte';
  import DragGhost from './DragGhost.svelte';
  import EngineOffline from './EngineOffline.svelte';
  import MonitorsStrip from './MonitorsStrip.svelte';
  import WallpaperCard from './WallpaperCard.svelte';

  let query = $state('');
  let searchInput = $state<HTMLInputElement>();
  let grid = $state<HTMLDivElement>();
  let cards: HTMLDivElement[] = $state([]);
  let focusIndex = $state(0);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return app.wallpapers.filter((w) => {
      if (app.kindFilter !== 'all' && w.manifest.type !== app.kindFilter) return false;
      if (!q) return true;
      const m = w.manifest;
      return [m.name, m.author, m.description, ...(m.tags ?? [])].some((s) => s?.toLowerCase().includes(q));
    });
  });

  const activeIds = $derived(new Set(app.monitors.map((m) => m.wallpaper).filter(Boolean)));

  // Keep the roving tab stop on a visible card.
  $effect(() => {
    if (focusIndex >= filtered.length) focusIndex = Math.max(0, filtered.length - 1);
  });

  function columns(): number {
    if (!grid) return 1;
    return getComputedStyle(grid).gridTemplateColumns.split(' ').filter(Boolean).length || 1;
  }

  function onCardKeydown(event: KeyboardEvent, index: number) {
    const cols = columns();
    const moves: Record<string, number> = {
      ArrowRight: 1,
      ArrowLeft: -1,
      ArrowDown: cols,
      ArrowUp: -cols,
      Home: -index,
      End: filtered.length - 1 - index,
    };
    if (event.key in moves) {
      event.preventDefault();
      const next = Math.min(filtered.length - 1, Math.max(0, index + moves[event.key]));
      focusIndex = next;
      cards[next]?.focus();
      cards[next]?.scrollIntoView({ block: 'nearest' });
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      const entry = filtered[index];
      if (event.key === 'Enter' && app.selectedId === entry.manifest.id) void app.setWallpaper(entry);
      else app.selectedId = entry.manifest.id;
    }
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (app.view !== 'library') return;
    const target = event.target as HTMLElement;
    const typing = target.tagName === 'INPUT' || target.tagName === 'TEXTAREA';
    if ((event.key === 'f' && (event.ctrlKey || event.metaKey)) || (event.key === '/' && !typing)) {
      event.preventDefault();
      searchInput?.focus();
      searchInput?.select();
    } else if (event.key === 'Escape') {
      if (typing && query) query = '';
      else if (app.selectedId) app.selectedId = null;
    }
  }

  function clearFilters() {
    query = '';
    app.kindFilter = 'all';
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
  {#if app.connection === 'disconnected' && app.wallpapers.length === 0}
    <EngineOffline />
  {:else if !app.loaded}
    <!-- Shown after a moment: a running engine answers sooner than that. -->
    <div class="appear-late flex flex-1 items-center justify-center gap-2 text-muted" role="status">
      <LoaderCircle size={15} class="animate-spin" />
      {t(app.connection === 'starting' ? 'engine.starting' : 'engine.connecting')}
    </div>
  {:else}
    <div class="shrink-0 px-5 pt-5 transition-[padding] duration-[420ms] ease-out-soft {app.selected ? 'pr-[364px]' : ''}">
      <MonitorsStrip />
    </div>

    {#if app.wallpapers.length > 0}
      <div class="flex shrink-0 items-center gap-3 px-5 pt-4 pb-1">
        <div class="relative w-64 shrink">
          <Search size={14} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-faint" />
          <input
            bind:this={searchInput}
            bind:value={query}
            type="search"
            class="input w-full pr-8 pl-8 [&::-webkit-search-cancel-button]:hidden"
            placeholder={t('library.search')}
            aria-label={t('library.search')}
            spellcheck="false"
          />
          {#if query}
            <button type="button" class="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-1 text-faint hover:text-fg" aria-label={t('library.clearFilters')} onclick={() => (query = '')}>
              <X size={13} />
            </button>
          {/if}
        </div>
        <span class="text-[12px] whitespace-nowrap text-faint tabular-nums">{tn('library.count', filtered.length)}</span>
        <div class="ml-auto shrink-0 transition-[margin] duration-[420ms] ease-out-soft {app.selected ? 'mr-[344px]' : ''}">
          <AddButton />
        </div>
      </div>
    {/if}

    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto" style:scrollbar-gutter="stable">
      {#if app.wallpapers.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center px-10 py-14 text-center">
          <h2 class="display text-[20px]">{t('library.emptyTitle')}</h2>
          <p class="mt-2 max-w-md text-muted">{t('library.emptyBody')}</p>
          <div class="mt-5"><AddButton size="lg" /></div>
          <p class="mt-5 text-[11.5px] text-faint">{t('library.emptyFormats')}</p>
        </div>
      {:else if filtered.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center px-10 py-14 text-center text-muted">
          <p>{query ? t('library.noResults', { query }) : t('library.noResultsKind')}</p>
          <button type="button" class="btn btn-secondary mt-4" onclick={clearFilters}>{t('library.clearFilters')}</button>
        </div>
      {:else}
        <div
          bind:this={grid}
          role="listbox"
          aria-label={t('nav.library')}
          class="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-x-4 gap-y-5 px-5 pt-3 pb-6 transition-[padding] duration-[420ms] ease-out-soft
            {app.selected ? 'pr-[364px]' : ''}"
        >
          {#each filtered as entry, index (entry.manifest.id)}
            <div
              animate:flip={{ duration: duration(380), easing: cubicOut }}
              in:fly={{ y: 14, duration: duration(380), delay: duration(Math.min(index, 14) * 28), easing: cubicOut }}
            >
              <WallpaperCard
                {entry}
                bind:element={cards[index]}
                selected={app.selectedId === entry.manifest.id}
                active={activeIds.has(entry.manifest.id)}
                focusable={index === focusIndex}
                onselect={() => {
                  focusIndex = index;
                  app.selectedId = entry.manifest.id;
                }}
                onactivate={() => app.setWallpaper(entry)}
                onkeydown={(e) => onCardKeydown(e, index)}
              />
            </div>
          {/each}
        </div>
      {/if}
    </div>

    {#if app.selected}
      {#key app.selected.manifest.id}
        <DetailsPanel entry={app.selected} />
      {/key}
    {/if}
  {/if}
</div>

<DragGhost />
