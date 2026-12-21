<script lang="ts">
  import { Check, ChevronDown, ExternalLink, LoaderCircle, Trash2, X } from '@lucide/svelte';
  import { backOut } from 'svelte/easing';
  import { fade, fly } from 'svelte/transition';
  import { duration } from '../theme.svelte';
  import { api, errorMessage } from '../api';
  import { app } from '../app.svelte';
  import { displayColor, displayNumber } from '../displays';
  import { t } from '../i18n.svelte';
  import { toast } from '../toasts.svelte';
  import type { WallpaperEntry } from '../types';
  import Preview from './Preview.svelte';
  import PropertyControls from './PropertyControls.svelte';

  let { entry }: { entry: WallpaperEntry } = $props();

  let hovering = $state(false);
  let busy = $state(false);
  let confirmRemove = $state(false);
  let confirmTimer: ReturnType<typeof setTimeout> | undefined;

  const m = $derived(entry.manifest);
  const activeOn = $derived(app.monitors.filter((mon) => mon.wallpaper === m.id));
  const alreadyOnTarget = $derived(
    app.targetMonitor === null
      ? app.monitors.length > 0 && activeOn.length === app.monitors.length
      : activeOn.some((mon) => mon.id === app.targetMonitor),
  );

  // Wallpapers added from Discover have the page they come from for a description.
  const page = $derived(m.description && /^https:\/\/\S+$/.test(m.description) ? URL.parse(m.description) : null);

  // Reset transient state when another wallpaper is selected.
  $effect(() => {
    void m.id;
    confirmRemove = false;
    clearTimeout(confirmTimer);
  });

  async function setWallpaper() {
    busy = true;
    await app.setWallpaper(entry);
    busy = false;
  }

  async function remove() {
    if (!confirmRemove) {
      confirmRemove = true;
      clearTimeout(confirmTimer);
      confirmTimer = setTimeout(() => (confirmRemove = false), 3000);
      return;
    }
    clearTimeout(confirmTimer);
    await app.remove(entry);
  }

  const meta = $derived(
    [
      { label: t('details.type'), value: t(`kind.${m.type}`) },
      { label: t('details.author'), value: m.author ?? t('details.unknown') },
      { label: t('details.license'), value: m.license ?? t('details.unknown') },
      { label: t('details.version'), value: m.version },
    ],
  );
</script>

<aside
  class="glass absolute top-4 right-4 bottom-4 z-20 flex w-[328px] flex-col overflow-hidden rounded-2xl"
  aria-label={m.name}
  in:fly={{ x: 36, duration: duration(420), easing: backOut }}
  out:fade={{ duration: duration(120) }}
>
  <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
    <div
      class="m-3 mb-0 aspect-video shrink-0 overflow-hidden rounded-xl bg-surface shadow-[0_0_0_1px_var(--border),var(--shadow-lift)]"
      role="presentation"
      onpointerenter={() => (hovering = true)}
      onpointerleave={() => (hovering = false)}
    >
      <Preview {entry} {hovering} iconSize={30} />
    </div>

    <div class="flex flex-col gap-5 p-4">
      <div>
        <div class="flex items-start gap-2">
          <h2 class="display min-w-0 flex-1 text-[19px] leading-tight break-words">{m.name}</h2>
          <button
            type="button"
            class="-mt-1 -mr-1.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-muted transition-colors hover:bg-surface-3 hover:text-fg"
            aria-label={t('details.close')}
            onclick={() => (app.selectedId = null)}
          >
            <X size={15} />
          </button>
        </div>
        {#if activeOn.length}
          <p class="mt-2 flex items-center gap-1.5 text-[12px] text-muted">
            <span class="flex gap-1">
              {#each activeOn as mon (mon.id)}
                {const number = $derived(displayNumber(mon, app.monitors))}
                <span class="display-chip" style:--chip={displayColor(number)}>{number}</span>
              {/each}
            </span>
            {t('details.active', { target: activeOn.length === app.monitors.length ? t('monitors.all') : activeOn.map((x) => x.name).join(', ') })}
          </p>
        {/if}
        {#if page}
          <button
            type="button"
            class="mt-3 inline-flex max-w-full items-center gap-1.5 text-[13px] text-accent-fg hover:underline"
            title={page.href}
            onclick={() => api.openExternal(page.href).catch((error) => toast('error', errorMessage(error)))}
          >
            <span class="truncate">{page.hostname.replace(/^www\./, '')}</span>
            <ExternalLink size={13} class="shrink-0" />
          </button>
        {:else}
          <p class="mt-3 text-[13px] leading-relaxed {m.description ? 'text-muted' : 'text-faint'}">
            {m.description ?? t('details.noDescription')}
          </p>
        {/if}
      </div>

      {#if (m.type === 'shader' || m.type === 'web') && app.config}
        <PropertyControls {entry} />
      {/if}

      <dl class="border-t border-line text-[12.5px]">
        {#each meta as item (item.label)}
          <div class="flex items-baseline gap-3 border-b border-line py-1.5">
            <dt class="w-20 shrink-0 text-faint">{item.label}</dt>
            <dd class="min-w-0 flex-1 truncate" title={item.value}>{item.value}</dd>
          </div>
        {/each}
        {#if m.tags?.length}
          <div class="flex items-baseline gap-3 border-b border-line py-1.5">
            <dt class="w-20 shrink-0 text-faint">{t('details.tags')}</dt>
            <dd class="min-w-0 flex-1">{m.tags.join(', ')}</dd>
          </div>
        {/if}
        {#if m.permissions?.length}
          <div class="flex items-baseline gap-3 border-b border-line py-1.5">
            <dt class="w-20 shrink-0 text-faint">{t('details.permissions')}</dt>
            <dd class="min-w-0 flex-1 text-warning">{m.permissions.map((p) => t(`permission.${p}`)).join(', ')}</dd>
          </div>
        {/if}
      </dl>

      <p class="truncate text-[11px] text-faint select-text" title={entry.dir}>{m.id}</p>
    </div>
  </div>

  <div class="flex flex-col gap-2 border-t border-line p-4">
    <label class="flex items-center gap-3">
      <span class="w-20 shrink-0 text-[12px] text-faint">{t('details.setOn')}</span>
      <div class="relative min-w-0 flex-1">
        <select
          class="input w-full appearance-none pr-7"
          value={app.targetMonitor ?? ''}
          onchange={(e) => (app.targetMonitor = e.currentTarget.value || null)}
        >
          <option value="">{t('monitors.all')}</option>
          {#each app.monitors as monitor (monitor.id)}
            <option value={monitor.id}>{monitor.name}{monitor.primary ? ` (${t('monitors.primary')})` : ''}</option>
          {/each}
        </select>
        <ChevronDown size={13} class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-faint" />
      </div>
    </label>

    <button
      type="button"
      class="btn btn-primary h-10 w-full text-[13.5px]"
      disabled={busy || app.connection !== 'connected'}
      onclick={setWallpaper}
    >
      {#if busy}
        <LoaderCircle size={14} class="animate-spin" />
      {:else if alreadyOnTarget}
        <Check size={14} />
      {/if}
      {t('details.set')}
    </button>

    <button
      type="button"
      class="btn btn-danger w-full {confirmRemove ? 'bg-danger-soft' : ''}"
      disabled={app.connection !== 'connected'}
      onclick={remove}
    >
      <Trash2 size={13} />
      {confirmRemove ? t('details.removeConfirm') : t('details.remove')}
    </button>
  </div>
</aside>
