<!--
  Picks the typeface of the clock: one of Piko's four styles, or any font installed on this
  computer. Every name is shown in its own font.
-->
<script lang="ts" module>
  import { api } from '../api';

  /** The installed fonts, asked for once. */
  let installed: Promise<string[]> | null = null;
  const loadFonts = () => (installed ??= api.listFonts().catch(() => []));
</script>

<script lang="ts">
  import { Check, ChevronDown, Search } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { CLOCK_STYLES, cssFamily, styleFace } from '../clock';
  import { t } from '../i18n.svelte';
  import type { ClockStyle } from '../types';

  let {
    font,
    style,
    onpick,
  }: {
    /** Family name, or empty when a style is in use. */
    font: string;
    style: ClockStyle;
    onpick: (choice: { style: ClockStyle } | { font: string }) => void;
  } = $props();

  let open = $state(false);
  let query = $state('');
  let fonts = $state<string[]>([]);
  let root = $state<HTMLDivElement>();
  let search = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();

  const needle = $derived(query.trim().toLowerCase());
  const styles = $derived(CLOCK_STYLES.filter((s) => !needle || t(`clock.style.${s}`).toLowerCase().includes(needle)));
  const matches = $derived(needle ? fonts.filter((name) => name.toLowerCase().includes(needle)) : fonts);
  const current = $derived(font ? { label: font, family: cssFamily(font) } : { label: t(`clock.style.${style}`), family: styleFace(style).family });

  async function toggle() {
    open = !open;
    if (!open) return;
    query = '';
    void loadFonts().then((names) => (fonts = names));
    await tick();
    search?.focus();
    list?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'center' });
  }

  function close(refocus = true) {
    open = false;
    if (refocus) root?.querySelector<HTMLButtonElement>('[data-toggle]')?.focus();
  }

  function pick(choice: { style: ClockStyle } | { font: string }) {
    onpick(choice);
    close();
  }

  function options() {
    return [...(list?.querySelectorAll<HTMLButtonElement>('[role=option]') ?? [])];
  }

  function onkeydown(event: KeyboardEvent) {
    if (!open) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    const items = options();
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const next = event.key === 'ArrowDown' ? at + 1 : at - 1;
      if (next < 0) search?.focus();
      else items[Math.min(next, items.length - 1)]?.focus();
    } else if (event.key === 'Enter' && document.activeElement === search) {
      event.preventDefault();
      items[0]?.click();
    }
  }

  function onWindowPointerdown(event: PointerEvent) {
    if (open && root && !root.contains(event.target as Node)) close(false);
  }
</script>

<svelte:window onpointerdown={onWindowPointerdown} />

{#snippet option(label: string, family: string, weight: number, selected: boolean, choose: () => void)}
  <button
    type="button"
    role="option"
    aria-selected={selected}
    class="font-option flex h-8 w-full shrink-0 items-center gap-2 rounded-md px-2 text-left text-[14px] outline-none hover:bg-surface-2 focus-visible:bg-surface-3
      {selected ? 'text-accent-fg' : ''}"
    onclick={choose}
  >
    <span class="min-w-0 flex-1 truncate" style:font-family={family} style:font-weight={weight}>{label}</span>
    {#if selected}<Check size={13} class="shrink-0" />{/if}
  </button>
{/snippet}

<div bind:this={root} class="relative" role="presentation" {onkeydown}>
  <button
    type="button"
    data-toggle
    class="input flex w-full items-center gap-2 text-left"
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={t('clock.font')}
    onclick={toggle}
  >
    <span class="min-w-0 flex-1 truncate text-[14px]" style:font-family={current.family}>{current.label}</span>
    <ChevronDown size={14} class="shrink-0 text-faint transition-transform duration-200 {open ? 'rotate-180' : ''}" />
  </button>

  {#if open}
    <div class="glass absolute top-full right-0 left-0 z-30 mt-1.5 flex max-h-[320px] flex-col overflow-hidden rounded-lg">
      <div class="relative shrink-0 border-b border-line p-1.5">
        <Search size={13} class="pointer-events-none absolute top-1/2 left-4 -translate-y-1/2 text-faint" />
        <input
          bind:this={search}
          bind:value={query}
          type="text"
          class="input w-full pl-8"
          placeholder={t('clock.fontSearch')}
          aria-label={t('clock.fontSearch')}
          spellcheck="false"
          autocomplete="off"
        />
      </div>
      <div bind:this={list} role="listbox" aria-label={t('clock.font')} class="flex min-h-0 flex-col overflow-y-auto p-1.5">
        {#if styles.length}
          <div class="px-2 pt-1 pb-1 text-[11px] font-semibold text-faint">{t('clock.fontPresets')}</div>
          {#each styles as preset (preset)}
            {@render option(t(`clock.style.${preset}`), styleFace(preset).family, styleFace(preset).weight, !font && style === preset, () => pick({ style: preset }))}
          {/each}
        {/if}
        {#if matches.length}
          <div class="px-2 pt-2.5 pb-1 text-[11px] font-semibold text-faint">{t('clock.fontInstalled')}</div>
          {#each matches as name (name)}
            {@render option(name, cssFamily(name), 400, font === name, () => pick({ font: name }))}
          {/each}
        {:else if !styles.length}
          <div class="px-2 py-4 text-center text-[12px] text-faint">{t('clock.fontNone', { query: query.trim() })}</div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  /* Off-screen rows are not laid out, so a few hundred fonts are not all loaded at once. */
  .font-option {
    content-visibility: auto;
    contain-intrinsic-size: auto 32px;
  }
</style>
