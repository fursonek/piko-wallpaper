<!--
  One search result. Hovering plays its preview clip when the source has one and reveals the
  actions: add it to the library, or (double-click) add it and show it on the desktop.
-->
<script lang="ts">
  import { Check, Download, ExternalLink, LoaderCircle, MonitorUp } from '@lucide/svelte';
  import { api, fileSrc } from '../api';
  import { discover } from '../discover.svelte';
  import { t } from '../i18n.svelte';
  import { placeholderBackground } from '../media';
  import type { OnlineItem } from '../types';

  let { item }: { item: OnlineItem } = $props();

  let hovering = $state(false);
  let thumbFailed = $state(false);
  let clipFailed = $state(false);
  let clipReady = $state(false);

  const installed = $derived(discover.installed(item));
  const download = $derived(discover.downloads[item.wallpaper_id]);
  const thumb = $derived(item.thumb ? (item.thumb_is_file ? fileSrc(item.thumb) : item.thumb) : '');
  const best = $derived(item.variants.reduce((max, v) => Math.max(max, v.width ?? 0), 0));
  const badge = $derived(best >= 3840 ? '4K' : best >= 2560 ? '2K' : null);
  // The clip is only requested once the pointer rests on the card.
  const showClip = $derived(hovering && !!item.preview_video && !clipFailed);
  const others = $derived(
    item.variants.map((variant, index) => ({ variant, index })).filter(({ index }) => index !== item.default_variant),
  );

  function onpointermove(event: PointerEvent) {
    const frame = (event.currentTarget as HTMLElement).firstElementChild as HTMLElement;
    const rect = frame.getBoundingClientRect();
    frame.style.setProperty('--mx', `${event.clientX - rect.left}px`);
    frame.style.setProperty('--my', `${event.clientY - rect.top}px`);
  }

  function primary(event: MouseEvent) {
    // The second click of a double-click belongs to it.
    if (event.detail > 1) return;
    if (installed) discover.reveal(item);
    else void discover.add(item);
  }
</script>

<div
  role="group"
  aria-label={item.title}
  class="group flex flex-col gap-2 text-left"
  {onpointermove}
  onpointerenter={() => (hovering = true)}
  onpointerleave={() => {
    hovering = false;
    clipReady = false;
  }}
>
  <div
    class="relative aspect-video overflow-hidden rounded-xl bg-surface shadow-[0_0_0_1px_var(--border)] transition-[transform,box-shadow] duration-300 ease-spring
      group-focus-within:shadow-lift group-hover:-translate-y-0.5 group-hover:scale-[1.025] group-hover:shadow-lift"
  >
    <button
      type="button"
      class="absolute inset-0 cursor-default outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] focus-visible:ring-inset"
      aria-label={installed ? t('discover.showInLibrary') : t('discover.add')}
      aria-disabled={!!download}
      onclick={primary}
      ondblclick={() => discover.add(item, item.default_variant, true)}
    >
      <span class="absolute inset-0 transition-transform duration-700 ease-out-soft group-hover:scale-[1.06]">
        {#if thumb && !thumbFailed}
          <img src={thumb} alt="" draggable="false" loading="lazy" decoding="async" class="h-full w-full object-cover" onerror={() => (thumbFailed = true)} />
        {:else}
          <span class="block h-full w-full" style:background={placeholderBackground(item.wallpaper_id)}></span>
        {/if}
        {#if showClip}
          <video
            src={item.preview_video}
            muted
            loop
            autoplay
            playsinline
            class="absolute inset-0 h-full w-full object-cover transition-opacity duration-300 {clipReady ? 'opacity-100' : 'opacity-0'}"
            onplaying={() => (clipReady = true)}
            onerror={() => (clipFailed = true)}
          ></video>
        {/if}
      </span>
    </button>
    <div class="sheen pointer-events-none absolute inset-0 opacity-0 transition-opacity duration-300 group-hover:opacity-100"></div>
    <div class="pointer-events-none absolute inset-0 rounded-[inherit] shadow-[inset_0_1px_0_rgb(255_255_255/0.22)]"></div>

    {#if badge}
      <span class="pointer-events-none absolute top-2 right-2 rounded-md bg-black/55 px-1.5 py-0.5 text-[10.5px] font-semibold tracking-wide text-white backdrop-blur-sm">{badge}</span>
    {/if}
    {#if installed}
      <span class="pointer-events-none absolute top-2 left-2 inline-flex items-center gap-1 rounded-md bg-black/55 py-0.5 pr-1.5 pl-1 text-[10.5px] font-semibold text-white backdrop-blur-sm">
        <Check size={12} class="text-success" />
        {t('discover.inLibrary')}
      </span>
    {/if}

    {#if download}
      <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 bg-black/45 text-white backdrop-blur-[2px]">
        <LoaderCircle size={20} class="animate-spin" />
        <span class="text-[12px] font-medium tabular-nums">
          {download.fraction === null ? t('discover.adding') : `${Math.round(download.fraction * 100)}%`}
        </span>
      </div>
      <div class="pointer-events-none absolute right-0 bottom-0 left-0 h-[3px] bg-white/15">
        <div class="h-full bg-accent transition-[width] duration-200" style:width="{(download.fraction ?? 0) * 100}%"></div>
      </div>
    {:else}
      <!-- Actions slide up from the bottom edge on hover or keyboard focus. -->
      <div
        class="pointer-events-none absolute right-2 bottom-2 left-2 flex translate-y-2 items-center gap-1.5 opacity-0 transition-[opacity,transform] duration-200 ease-out-soft
          group-focus-within:translate-y-0 group-focus-within:opacity-100 group-hover:translate-y-0 group-hover:opacity-100 *:pointer-events-auto"
      >
        {#if installed}
          <button type="button" class="glass-chip" onclick={() => discover.add(item, item.default_variant, true)}>
            <MonitorUp size={13} />
            {t('details.set')}
          </button>
        {:else}
          <button type="button" class="glass-chip" title={t('discover.addHint')} onclick={() => discover.add(item)}>
            <Download size={13} />
            {item.variants.length > 1 ? item.variants[item.default_variant].label : t('discover.add')}
          </button>
          {#each others.slice(0, 2) as other (other.index)}
            <button type="button" class="glass-chip" title={t('discover.addHint')} onclick={() => discover.add(item, other.index)}>
              {other.variant.label}
            </button>
          {/each}
        {/if}
        {#if item.page}
          <button
            type="button"
            class="glass-chip ml-auto !px-1.5"
            aria-label={t('discover.openPage')}
            title={t('discover.openPage')}
            onclick={() => item.page && api.openExternal(item.page)}
          >
            <ExternalLink size={13} />
          </button>
        {/if}
      </div>
    {/if}
  </div>
  <div class="flex items-baseline gap-2 px-1">
    <span class="min-w-0 flex-1 truncate text-[13px] font-medium" title={item.title}>{item.title}</span>
    {#if item.author}
      <span class="max-w-[45%] shrink-0 truncate text-[11.5px] text-faint" title={item.author}>{item.author}</span>
    {:else}
      <span class="shrink-0 text-[11.5px] text-faint">{t(`kind.${item.kind}`)}</span>
    {/if}
  </div>
</div>

<style>
  .glass-chip {
    display: inline-flex;
    height: 26px;
    align-items: center;
    gap: 5px;
    border-radius: 7px;
    padding: 0 9px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    color: #fff;
    background: rgb(18 18 24 / 0.62);
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.16),
      0 4px 12px rgb(0 0 0 / 0.3);
    backdrop-filter: blur(14px) saturate(1.4);
    transition:
      background-color 150ms ease,
      transform 200ms var(--ease-spring);
  }
  .glass-chip:hover {
    background: rgb(40 40 52 / 0.78);
  }
  .glass-chip:active {
    transform: scale(0.95);
  }
  .glass-chip:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
</style>
