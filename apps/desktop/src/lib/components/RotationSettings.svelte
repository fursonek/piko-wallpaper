<!--
  Changing the wallpaper automatically: a playlist on a timer, or a schedule by time of day.
-->
<script lang="ts">
  import { Check, ChevronDown, Plus, SkipForward, X } from '@lucide/svelte';
  import { slide } from 'svelte/transition';
  import { app } from '../app.svelte';
  import { t, tn } from '../i18n.svelte';
  import { duration } from '../theme.svelte';
  import type { Rotation, RotationMode, WallpaperEntry } from '../types';
  import Preview from './Preview.svelte';
  import Segmented from './Segmented.svelte';
  import Switch from './Switch.svelte';

  let { rotation }: { rotation: Rotation } = $props();

  const INTERVALS = [1, 5, 10, 15, 30, 60, 120, 180, 360, 720, 1440];

  const modeOptions = $derived(
    (['off', 'playlist', 'schedule'] as const).map((value) => ({ value, label: t(`rotation.mode.${value}`) })),
  );
  const intervals = $derived(
    INTERVALS.includes(rotation.interval_minutes) ? INTERVALS : [...INTERVALS, rotation.interval_minutes].sort((a, b) => a - b),
  );
  /** Wallpapers the engine can show; the others cannot take part. */
  const candidates = $derived(app.wallpapers.filter((w) => ['shader', 'image', 'video', 'web'].includes(w.manifest.type)));
  const chosen = $derived(new Set(rotation.wallpapers));

  function intervalLabel(minutes: number) {
    return minutes % 60 === 0 ? tn('rotation.hours', minutes / 60) : tn('rotation.minutes', minutes);
  }

  function setMode(mode: RotationMode) {
    app.updateRotation((r) => {
      r.mode = mode;
      // A schedule needs somewhere to start.
      if (mode === 'schedule' && r.schedule.length === 0 && candidates.length > 0) {
        r.schedule = [{ at: '08:00', wallpaper: current() }];
      }
    });
  }

  /** What is on the desktop now, or the first wallpaper of the library. */
  function current() {
    const shown = app.monitors.find((m) => m.wallpaper)?.wallpaper;
    return candidates.find((w) => w.manifest.id === shown)?.manifest.id ?? candidates[0]?.manifest.id ?? '';
  }

  function toggle(entry: WallpaperEntry) {
    const id = entry.manifest.id;
    app.updateRotation((r) => {
      r.wallpapers = r.wallpapers.includes(id) ? r.wallpapers.filter((w) => w !== id) : [...r.wallpapers, id];
    });
  }

  function addEntry() {
    app.updateRotation((r) => {
      // Two hours after the last entry, which is usually what comes next.
      const last = r.schedule.at(-1);
      const [hours, minutes] = (last?.at ?? '06:00').split(':').map(Number);
      const at = `${String((hours + 2) % 24).padStart(2, '0')}:${String(minutes).padStart(2, '0')}`;
      r.schedule = [...r.schedule, { at, wallpaper: current() }];
    });
  }
</script>

<section class="flex flex-col gap-2">
  <div class="px-1">
    <h2 class="label-caps">{t('rotation.title')}</h2>
    <p class="mt-1 text-[12px] text-faint">{t('rotation.hint')}</p>
  </div>
  <div class="card divide-y divide-line">
    <div class="flex items-center gap-6 px-4 py-3.5">
      <div class="min-w-0 flex-1">
        <div class="text-[13px] font-medium">{t('rotation.mode')}</div>
        <div class="mt-0.5 text-[12px] text-faint">{t(`rotation.modeHint.${rotation.mode}`)}</div>
      </div>
      <Segmented label={t('rotation.mode')} options={modeOptions} value={rotation.mode} onchange={setMode} size="sm" />
    </div>

    {#if rotation.mode === 'playlist'}
      <div class="divide-y divide-line" transition:slide={{ duration: duration(180) }}>
        <div class="flex items-center gap-6 px-4 py-3.5">
          <div class="min-w-0 flex-1 text-[13px] font-medium" id="rotation-interval">{t('rotation.interval')}</div>
          <div class="relative">
            <select
              class="input w-44 appearance-none pr-8 tabular-nums"
              aria-labelledby="rotation-interval"
              value={rotation.interval_minutes}
              onchange={(e) => {
                const minutes = Number(e.currentTarget.value);
                app.updateRotation((r) => (r.interval_minutes = minutes));
              }}
            >
              {#each intervals as minutes (minutes)}
                <option value={minutes}>{intervalLabel(minutes)}</option>
              {/each}
            </select>
            <ChevronDown size={14} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-faint" />
          </div>
        </div>

        <div class="flex items-center gap-6 px-4 py-3.5">
          <div class="min-w-0 flex-1">
            <div class="text-[13px] font-medium">{t('rotation.shuffle')}</div>
            <div class="mt-0.5 text-[12px] text-faint">{t('rotation.shuffleHint')}</div>
          </div>
          <Switch label={t('rotation.shuffle')} checked={rotation.shuffle} onchange={(v) => app.updateRotation((r) => (r.shuffle = v))} />
        </div>

        <div class="px-4 py-3.5">
          <div class="flex items-center gap-6">
            <div class="min-w-0 flex-1">
              <div class="text-[13px] font-medium">{t('rotation.wallpapers')}</div>
              <div class="mt-0.5 text-[12px] text-faint">
                {rotation.wallpapers.length === 0 ? t('rotation.wallpapersAll') : tn('rotation.wallpapersChosen', rotation.wallpapers.length)}
              </div>
            </div>
            {#if rotation.wallpapers.length > 0}
              <button type="button" class="btn btn-ghost" onclick={() => app.updateRotation((r) => (r.wallpapers = []))}>
                {t('rotation.wallpapersClear')}
              </button>
            {/if}
            <button type="button" class="btn btn-secondary" onclick={() => void app.nextWallpaper()}>
              <SkipForward size={14} />
              {t('rotation.next')}
            </button>
          </div>
          {#if candidates.length > 0}
            <div class="mt-3 grid max-h-[232px] grid-cols-[repeat(auto-fill,minmax(104px,1fr))] gap-2 overflow-y-auto pr-1">
              {#each candidates as entry (entry.manifest.id)}
                {const on = $derived(chosen.has(entry.manifest.id))}
                <button
                  type="button"
                  class="group relative overflow-hidden rounded-md border text-left transition-colors
                    {on ? 'border-accent' : 'border-line hover:border-line-strong'}"
                  aria-pressed={on}
                  title={entry.manifest.name}
                  onclick={() => toggle(entry)}
                >
                  <div class="aspect-video w-full {on ? '' : 'opacity-70 group-hover:opacity-100'}">
                    <Preview {entry} hoverPlay={false} iconSize={18} />
                  </div>
                  <div class="truncate px-1.5 py-1 text-[11.5px] {on ? 'text-fg' : 'text-muted'}">{entry.manifest.name}</div>
                  {#if on}
                    <span class="absolute top-1 right-1 flex h-4 w-4 items-center justify-center rounded-full bg-accent text-white">
                      <Check size={11} strokeWidth={3} />
                    </span>
                  {/if}
                </button>
              {/each}
            </div>
          {:else}
            <div class="mt-3 text-[12px] text-faint">{t('rotation.empty')}</div>
          {/if}
        </div>
      </div>
    {:else if rotation.mode === 'schedule'}
      <div class="px-4 py-3.5" transition:slide={{ duration: duration(180) }}>
        <div class="text-[13px] font-medium">{t('rotation.schedule')}</div>
        <div class="mt-0.5 text-[12px] text-faint">{t('rotation.scheduleHint')}</div>
        <div class="mt-3 flex flex-col gap-2">
          {#each rotation.schedule as entry, index (index)}
            <div class="flex items-center gap-2">
              <input
                type="time"
                class="input w-28 tabular-nums"
                aria-label={t('rotation.scheduleTime')}
                value={entry.at}
                onchange={(e) => {
                  const at = e.currentTarget.value;
                  if (at) app.updateRotation((r) => (r.schedule[index].at = at));
                }}
              />
              <div class="relative min-w-0 flex-1">
                <select
                  class="input w-full appearance-none pr-8"
                  aria-label={t('rotation.scheduleWallpaper')}
                  value={entry.wallpaper}
                  onchange={(e) => {
                    const wallpaper = e.currentTarget.value;
                    app.updateRotation((r) => (r.schedule[index].wallpaper = wallpaper));
                  }}
                >
                  {#each candidates as candidate (candidate.manifest.id)}
                    <option value={candidate.manifest.id}>{candidate.manifest.name}</option>
                  {/each}
                </select>
                <ChevronDown size={14} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-faint" />
              </div>
              <button
                type="button"
                class="rounded p-1.5 text-faint hover:bg-surface-3 hover:text-fg"
                aria-label={t('rotation.scheduleRemove')}
                onclick={() => app.updateRotation((r) => (r.schedule = r.schedule.filter((_, i) => i !== index)))}
              >
                <X size={14} />
              </button>
            </div>
          {:else}
            <div class="text-[12px] text-faint">{t('rotation.scheduleEmpty')}</div>
          {/each}
        </div>
        <button type="button" class="btn btn-secondary mt-3" disabled={candidates.length === 0} onclick={addEntry}>
          <Plus size={14} />
          {t('rotation.scheduleAdd')}
        </button>
      </div>
    {/if}
  </div>
</section>
