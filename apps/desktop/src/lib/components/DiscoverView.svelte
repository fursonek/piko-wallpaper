<!--
  Discover: search wallpapers on online sources (and among the ones Wallpaper Engine already
  put on this computer) and add them to the library.
-->
<script lang="ts">
  import { CircleAlert, ExternalLink, KeyRound, LoaderCircle, Search, X } from '@lucide/svelte';
  import { cubicOut } from 'svelte/easing';
  import { fly } from 'svelte/transition';
  import { api } from '../api';
  import { app } from '../app.svelte';
  import { discover, SOURCES } from '../discover.svelte';
  import { t, tn } from '../i18n.svelte';
  import coverrOnDark from '../../assets/coverr-on-dark.svg';
  import coverrOnLight from '../../assets/coverr-on-light.svg';
  import { duration, theme } from '../theme.svelte';
  import DiscoverCard from './DiscoverCard.svelte';
  import EngineOffline from './EngineOffline.svelte';
  import Segmented from './Segmented.svelte';

  const SEARCH_DEBOUNCE_MS = 450;

  let searchInput = $state<HTMLInputElement>();
  let sentinel = $state<HTMLDivElement>();
  let keyDraft = $state('');
  let timer: ReturnType<typeof setTimeout> | null = null;

  const light = $derived(theme.preference === 'light' || (theme.preference === 'system' && !theme.systemDark));
  const sourceOptions = SOURCES.map((s) => ({ value: s.id, label: s.name }));
  const suggestions = $derived(
    discover.info.kind === 'local'
      ? []
      : t('discover.suggestions')
          .split(',')
          .map((s) => s.trim()),
  );

  // First visit: show what the source has without making the user type.
  $effect(() => {
    if (app.connection === 'connected' && !discover.searched && !discover.loading && !discover.needsKey) {
      void discover.search();
    }
  });

  // Reaching the end of the grid loads the next page.
  $effect(() => {
    if (!sentinel) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) void discover.loadMore();
      },
      { rootMargin: '600px' },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  });

  function schedule() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(run, SEARCH_DEBOUNCE_MS);
  }

  function run() {
    if (timer) clearTimeout(timer);
    timer = null;
    void discover.search();
  }

  function pick(text: string) {
    discover.query = text;
    run();
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (app.view !== 'discover') return;
    const target = event.target as HTMLElement;
    const typing = target.tagName === 'INPUT' || target.tagName === 'TEXTAREA';
    if ((event.key === 'f' && (event.ctrlKey || event.metaKey)) || (event.key === '/' && !typing)) {
      event.preventDefault();
      searchInput?.focus();
      searchInput?.select();
    }
  }

  function saveKey(event: SubmitEvent) {
    event.preventDefault();
    discover.setKey(discover.source, keyDraft);
    keyDraft = '';
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
  {#if app.connection === 'disconnected'}
    <EngineOffline />
  {:else}
    <div class="flex shrink-0 flex-col gap-3 px-5 pt-4 pb-1">
      <div class="flex items-end justify-between gap-4">
        <div class="min-w-0">
          <h1 class="display text-[22px]">{t('discover.title')}</h1>
          <p class="mt-0.5 truncate text-[12px] text-faint" title={t(`discover.note.${discover.source}`)}>
            {t(`discover.note.${discover.source}`)}
          </p>
        </div>
        {#if discover.info.credit}
          {const site = $derived(discover.info.credit)}
          <!-- Coverr asks apps that use its API to show its logo, linked to its site. -->
          <button
            type="button"
            class="ml-auto shrink-0 rounded-md px-2 py-1.5 opacity-80 transition-opacity hover:opacity-100"
            title={t('discover.credit', { name: discover.info.name })}
            aria-label={t('discover.credit', { name: discover.info.name })}
            onclick={() => api.openExternal(site)}
          >
            <img src={light ? coverrOnLight : coverrOnDark} alt={discover.info.name} class="h-[18px]" />
          </button>
        {/if}
        {#if discover.info.keyPage && !discover.needsKey}
          <button type="button" class="btn btn-ghost shrink-0 text-[12px]" onclick={() => discover.setKey(discover.source, '')}>
            <KeyRound size={13} />
            {t('discover.changeKey')}
          </button>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-3">
        <Segmented label={t('discover.source')} options={sourceOptions} value={discover.source} onchange={(v) => discover.setSource(v)} />
        <form
          class="relative min-w-48 flex-1"
          onsubmit={(e) => {
            e.preventDefault();
            run();
          }}
        >
          <Search size={14} class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-faint" />
          <input
            bind:this={searchInput}
            bind:value={discover.query}
            type="search"
            class="input w-full pr-8 pl-8 [&::-webkit-search-cancel-button]:hidden"
            placeholder={t('discover.search', { source: discover.info.name })}
            aria-label={t('discover.search', { source: discover.info.name })}
            spellcheck="false"
            disabled={discover.needsKey}
            oninput={schedule}
          />
          {#if discover.loading}
            <LoaderCircle size={14} class="absolute top-1/2 right-2.5 -translate-y-1/2 animate-spin text-faint" />
          {:else if discover.query}
            <button type="button" class="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-1 text-faint hover:text-fg" aria-label={t('library.clearFilters')} onclick={() => pick('')}>
              <X size={13} />
            </button>
          {/if}
        </form>
      </div>

      {#if suggestions.length && !discover.needsKey}
        <div class="flex flex-wrap items-center gap-1.5">
          {#each suggestions as suggestion (suggestion)}
            <button
              type="button"
              class="h-6 rounded-md border px-2 text-[11.5px] transition-colors duration-150
                {discover.query.trim().toLowerCase() === suggestion.toLowerCase()
                ? 'border-transparent bg-accent-soft text-accent-fg'
                : 'border-line bg-surface text-muted hover:bg-surface-2 hover:text-fg'}"
              onclick={() => pick(suggestion)}
            >
              {suggestion}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="flex min-h-0 flex-1 flex-col overflow-y-auto" style:scrollbar-gutter="stable">
      {#if discover.needsKey}
        <div class="flex flex-1 items-center justify-center px-8 py-10">
          <div class="card w-full max-w-md px-6 py-6">
            <div class="flex h-9 w-9 items-center justify-center rounded-lg bg-accent-soft text-accent-fg"><KeyRound size={17} /></div>
            <h2 class="display mt-3 text-[17px]">{t('discover.keyTitle', { source: discover.info.name })}</h2>
            <p class="mt-1.5 text-[12.5px] leading-relaxed text-muted">{t('discover.keyBody', { source: discover.info.name })}</p>
            <button type="button" class="btn btn-secondary mt-4" onclick={() => discover.info.keyPage && api.openExternal(discover.info.keyPage)}>
              <ExternalLink size={13} />
              {t('discover.keyGet', { source: discover.info.name })}
            </button>
            <form class="mt-3 flex gap-2" onsubmit={saveKey}>
              <input
                class="input min-w-0 flex-1 font-mono"
                type="password"
                placeholder={t('discover.keyPlaceholder')}
                aria-label={t('discover.keyPlaceholder')}
                autocomplete="off"
                spellcheck="false"
                bind:value={keyDraft}
              />
              <button type="submit" class="btn btn-primary" disabled={!keyDraft.trim()}>{t('discover.keySave')}</button>
            </form>
            <p class="mt-3 text-[11.5px] text-faint">{t('discover.keyPrivacy')}</p>
          </div>
        </div>
      {:else if discover.error}
        <div class="flex flex-1 flex-col items-center justify-center gap-3 px-10 py-14 text-center">
          <CircleAlert size={22} class="text-danger" />
          <p class="max-w-md text-muted">{t('discover.error', { source: discover.info.name })}</p>
          <p class="max-w-md text-[12px] text-faint">{discover.error}</p>
          <button type="button" class="btn btn-secondary mt-1" onclick={run}>{t('discover.retry')}</button>
        </div>
      {:else if discover.loading || !discover.searched}
        <div class="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-x-4 gap-y-5 px-5 pt-3 pb-6" aria-hidden="true">
          {#each { length: 12 }, index (index)}
            <div class="flex flex-col gap-2">
              <div class="skeleton aspect-video rounded-xl" style:animation-delay="{index * 60}ms"></div>
              <div class="skeleton h-3.5 w-2/3 rounded" style:animation-delay="{index * 60}ms"></div>
            </div>
          {/each}
        </div>
      {:else if discover.items.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center px-10 py-14 text-center text-muted">
          {#if discover.info.kind === 'local' && !discover.query}
            <h2 class="display text-[18px] text-fg">{t('discover.weEmptyTitle')}</h2>
            <p class="mt-2 max-w-md">{t('discover.weEmptyBody')}</p>
          {:else}
            <p>{t('library.noResults', { query: discover.query })}</p>
          {/if}
          {#if discover.unsupported > 0}
            <p class="mt-3 max-w-md text-[12px] text-faint">{tn('discover.unsupported', discover.unsupported)}</p>
          {/if}
        </div>
      {:else}
        <div class="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-x-4 gap-y-5 px-5 pt-3 pb-4">
          {#each discover.items as item, index (item.wallpaper_id)}
            <div in:fly={{ y: 14, duration: duration(360), delay: duration(Math.min(index % 24, 14) * 24), easing: cubicOut }}>
              <DiscoverCard {item} />
            </div>
          {/each}
        </div>
        <div bind:this={sentinel} class="flex min-h-12 shrink-0 items-center justify-center px-8 pb-6 text-center text-[12px] text-faint">
          {#if discover.loadingMore}
            <LoaderCircle size={15} class="animate-spin" />
          {:else if discover.next}
            <button type="button" class="btn btn-secondary" onclick={() => discover.loadMore()}>{t('discover.more')}</button>
          {:else if discover.unsupported > 0}
            {tn('discover.unsupported', discover.unsupported)}
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .skeleton {
    background: var(--surface-2);
    animation: skeleton 1.4s ease-in-out infinite;
  }
  @keyframes skeleton {
    50% {
      opacity: 0.45;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton {
      animation: none;
    }
  }
</style>
