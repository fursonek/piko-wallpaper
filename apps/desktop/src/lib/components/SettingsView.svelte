<script lang="ts">
  import { Check, ChevronDown, CircleAlert, Clock, Download, Gauge, Info, ListVideo, LoaderCircle, Monitor, Moon, Plus, RefreshCw, SlidersHorizontal, Sun, X } from '@lucide/svelte';
  import { app, type SettingsTab } from '../app.svelte';
  import { LANGUAGES, t } from '../i18n.svelte';
  import { APP_VERSION, api, inTauri } from '../api';
  import { updates } from '../update.svelte';
  import { setBackdrop, setTheme, theme, type Backdrop, type ThemePreference } from '../theme.svelte';
  import type { Playback, RuleAction } from '../types';
  import ClockSettings from './ClockSettings.svelte';
  import RotationSettings from './RotationSettings.svelte';
  import EngineOffline from './EngineOffline.svelte';
  import Segmented from './Segmented.svelte';
  import Switch from './Switch.svelte';

  type RuleKey = 'on_fullscreen' | 'on_maximized' | 'on_battery' | 'on_battery_saver' | 'on_remote_session';

  const rules: { key: RuleKey; label: Parameters<typeof t>[0] }[] = [
    { key: 'on_fullscreen', label: 'settings.onFullscreen' },
    { key: 'on_maximized', label: 'settings.onMaximized' },
    { key: 'on_battery', label: 'settings.onBattery' },
    { key: 'on_battery_saver', label: 'settings.onBatterySaver' },
    { key: 'on_remote_session', label: 'settings.onRemoteSession' },
  ];

  const ruleOptions = $derived<{ value: RuleAction; label: string }[]>([
    { value: 'run', label: t('settings.ruleRun') },
    { value: 'throttle', label: t('settings.ruleThrottle') },
    { value: 'pause', label: t('settings.rulePause') },
  ]);

  const themeOptions = $derived<{ value: ThemePreference; label: string; icon: typeof Sun }[]>([
    { value: 'system', label: t('settings.themeSystem'), icon: Monitor },
    { value: 'dark', label: t('settings.themeDark'), icon: Moon },
    { value: 'light', label: t('settings.themeLight'), icon: Sun },
  ]);

  const backdropOptions = $derived<{ value: Backdrop; label: string }[]>([
    { value: 'acrylic', label: t('settings.backdropAcrylic') },
    { value: 'mica', label: t('settings.backdropMica') },
    { value: 'solid', label: t('settings.backdropSolid') },
  ]);

  const tabs = $derived<{ value: SettingsTab; label: string; icon: typeof Sun }[]>([
    { value: 'general', label: t('settings.general'), icon: SlidersHorizontal },
    { value: 'rotation', label: t('settings.tabRotation'), icon: ListVideo },
    { value: 'clock', label: t('clock.title'), icon: Clock },
    { value: 'performance', label: t('settings.performance'), icon: Gauge },
    { value: 'about', label: t('settings.about'), icon: Info },
  ]);
  const tab = $derived(app.settingsTab);
  /** Pages that show what the engine holds, and so need it running. */
  const needsEngine = $derived(tab === 'rotation' || tab === 'clock' || tab === 'performance');

  const FPS_PRESETS = [0, 30, 60, 90, 120, 144, 165, 240];

  const config = $derived(app.config);
  const fpsOptions = $derived.by(() => {
    const current = config?.playback.fps_limit;
    const values = current !== undefined && !FPS_PRESETS.includes(current) ? [...FPS_PRESETS, current].sort((a, b) => a - b) : FPS_PRESETS;
    return values;
  });

  let newApp = $state('');

  function playback<K extends keyof Playback>(key: K, value: Playback[K]) {
    app.updateConfig((c) => {
      c.playback[key] = value;
    });
  }

  function addApp(event: SubmitEvent) {
    event.preventDefault();
    const name = newApp.trim();
    if (!name || !config) return;
    if (!config.playback.pause_for_apps.some((a) => a.toLowerCase() === name.toLowerCase())) {
      app.updateConfig((c) => c.playback.pause_for_apps.push(name));
    }
    newApp = '';
  }

  function removeApp(name: string) {
    app.updateConfig((c) => {
      c.playback.pause_for_apps = c.playback.pause_for_apps.filter((a) => a !== name);
    });
  }
</script>

{#snippet row(label: string, hint: string | null, control: import('svelte').Snippet, id?: string)}
  <div class="flex items-center gap-6 px-4 py-3.5">
    <div class="min-w-0 flex-1">
      <div class="text-[13px] font-medium" {id}>{label}</div>
      {#if hint}<div class="mt-0.5 text-[12px] text-faint">{hint}</div>{/if}
    </div>
    <div class="shrink-0">{@render control()}</div>
  </div>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col overflow-y-auto" style:scrollbar-gutter="stable">
  <div class="mx-auto flex w-full max-w-[760px] flex-col gap-7 px-8 pt-2 pb-10">
    <div class="flex items-end justify-between">
      <h1 class="display text-[26px]">{t('settings.title')}</h1>
      <span class="flex h-6 items-center gap-1.5 text-[12px] text-faint" aria-live="polite">
        {#if app.saveState === 'saving'}
          <LoaderCircle size={13} class="animate-spin" /> {t('settings.saving')}
        {:else if app.saveState === 'saved'}
          <Check size={13} class="text-success" /> {t('settings.saved')}
        {:else if app.saveState === 'error'}
          <CircleAlert size={13} class="text-danger" />
        {/if}
      </span>
    </div>

    <div>
      <Segmented label={t('settings.title')} options={tabs} value={tab} onchange={(v) => (app.settingsTab = v)} />
    </div>

    <!-- Appearance is local and works even when the engine is stopped. -->
    {#if tab === 'general'}
    <section class="flex flex-col gap-2">
      <h2 class="label-caps px-1">{t('settings.general')}</h2>
      <div class="card divide-y divide-line">
        {#snippet themeControl()}
          <Segmented label={t('settings.theme')} options={themeOptions} value={theme.preference} onchange={setTheme} size="sm" />
        {/snippet}
        {@render row(t('settings.theme'), t('settings.themeHint'), themeControl)}

        {#if inTauri}
          {#snippet backdropControl()}
            <Segmented label={t('settings.backdrop')} options={backdropOptions} value={theme.backdrop} onchange={setBackdrop} size="sm" />
          {/snippet}
          {@render row(t('settings.backdrop'), t('settings.backdropHint'), backdropControl)}
        {/if}

        {#if config}
          {#snippet languageControl()}
            <div class="relative">
              <select
                class="input w-44 appearance-none pr-8"
                aria-labelledby="setting-language"
                value={config.general.language in LANGUAGES ? config.general.language : 'system'}
                onchange={(e) => {
                  const value = e.currentTarget.value;
                  app.updateConfig((c) => (c.general.language = value));
                }}
              >
                <option value="system">{t('settings.languageSystem')}</option>
                {#each Object.entries(LANGUAGES) as [code, name] (code)}
                  <option value={code}>{name}</option>
                {/each}
              </select>
              <ChevronDown size={14} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-faint" />
            </div>
          {/snippet}
          {@render row(t('settings.language'), null, languageControl, 'setting-language')}

          {#snippet autostartControl()}
            <Switch
              label={t('settings.autostart')}
              checked={config.general.autostart}
              onchange={(v) => app.updateConfig((c) => (c.general.autostart = v))}
            />
          {/snippet}
          {@render row(t('settings.autostart'), t('settings.autostartHint'), autostartControl)}
        {/if}
      </div>
    </section>
    {/if}

    {#if needsEngine && !config}
      <div class="card">
        {#if app.connection === 'connected'}
          <div class="flex items-center justify-center gap-2 py-10 text-muted"><LoaderCircle size={15} class="animate-spin" /></div>
        {:else}
          <EngineOffline />
        {/if}
      </div>
    {:else if config && tab === 'rotation'}
      <RotationSettings rotation={config.rotation} />
    {:else if config && tab === 'clock'}
      <ClockSettings clock={config.clock} />
    {:else if config && tab === 'performance'}
      <section class="flex flex-col gap-2">
        <h2 class="label-caps px-1">{t('settings.performance')}</h2>
        <div class="card divide-y divide-line">
          {#snippet fpsControl()}
            <div class="relative">
              <select
                class="input w-44 appearance-none pr-8 tabular-nums"
                aria-labelledby="setting-fps"
                value={config.playback.fps_limit}
                onchange={(e) => playback('fps_limit', Number(e.currentTarget.value))}
              >
                {#each fpsOptions as fps (fps)}
                  <option value={fps}>{fps === 0 ? t('settings.fpsDisplay') : t('settings.fpsValue', { n: fps })}</option>
                {/each}
              </select>
              <ChevronDown size={14} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-faint" />
            </div>
          {/snippet}
          {@render row(t('settings.fpsLimit'), t('settings.fpsLimitHint'), fpsControl, 'setting-fps')}

          {#snippet throttledControl()}
            <div class="flex w-56 items-center gap-3">
              <input
                type="range"
                min="1"
                max="60"
                step="1"
                class="range flex-1"
                style:--fill="{((config.playback.throttled_fps - 1) / 59) * 100}%"
                aria-labelledby="setting-throttled"
                value={config.playback.throttled_fps}
                oninput={(e) => playback('throttled_fps', Number(e.currentTarget.value))}
              />
              <span class="w-14 text-right text-[12px] text-muted tabular-nums">{t('settings.fpsValue', { n: config.playback.throttled_fps })}</span>
            </div>
          {/snippet}
          {@render row(t('settings.throttledFps'), t('settings.throttledFpsHint'), throttledControl, 'setting-throttled')}

          {#snippet volumeControl()}
            <div class="flex w-56 items-center gap-3">
              <input
                type="range"
                min="0"
                max="100"
                step="1"
                class="range flex-1"
                style:--fill="{config.playback.volume * 100}%"
                aria-labelledby="setting-volume"
                value={Math.round(config.playback.volume * 100)}
                oninput={(e) => playback('volume', Number(e.currentTarget.value) / 100)}
              />
              <span class="w-14 text-right text-[12px] text-muted tabular-nums">{Math.round(config.playback.volume * 100)}%</span>
            </div>
          {/snippet}
          {@render row(t('settings.volume'), t('settings.volumeHint'), volumeControl, 'setting-volume')}
        </div>
      </section>

      <section class="flex flex-col gap-2">
        <div class="px-1">
          <h2 class="label-caps">{t('settings.rules')}</h2>
          <p class="mt-1 text-[12px] text-faint">{t('settings.rulesHint')}</p>
        </div>
        <div class="card divide-y divide-line">
          {#each rules as rule (rule.key)}
            {#snippet ruleControl()}
              <Segmented
                label={t(rule.label)}
                size="sm"
                options={ruleOptions}
                value={config.playback[rule.key]}
                onchange={(v) => playback(rule.key, v)}
              />
            {/snippet}
            {@render row(t(rule.label), null, ruleControl)}
          {/each}

          <div class="px-4 py-3.5">
            <div class="text-[13px] font-medium">{t('settings.apps')}</div>
            <div class="mt-0.5 text-[12px] text-faint">{t('settings.appsHint')}</div>
            <div class="mt-3 flex flex-wrap items-center gap-1.5">
              {#each config.playback.pause_for_apps as name (name)}
                <span class="inline-flex h-7 items-center gap-1 rounded-md border border-line bg-surface-2 pr-1 pl-2.5 font-mono text-[12px]">
                  {name}
                  <button type="button" class="rounded p-1 text-faint hover:bg-surface-3 hover:text-fg" aria-label={t('settings.appsRemove', { name })} onclick={() => removeApp(name)}>
                    <X size={12} />
                  </button>
                </span>
              {:else}
                <span class="text-[12px] text-faint">{t('settings.appsEmpty')}</span>
              {/each}
            </div>
            <form class="mt-3 flex gap-2" onsubmit={addApp}>
              <input
                class="input w-56 font-mono"
                placeholder={t('settings.appsPlaceholder')}
                aria-label={t('settings.apps')}
                spellcheck="false"
                autocomplete="off"
                bind:value={newApp}
              />
              <button type="submit" class="btn btn-secondary" disabled={!newApp.trim()}>
                <Plus size={14} />
                {t('settings.appsAdd')}
              </button>
            </form>
          </div>
        </div>
      </section>
    {/if}

    {#if tab === 'about'}
    <section class="flex flex-col gap-2">
      <h2 class="label-caps px-1">{t('settings.about')}</h2>
      <div class="card divide-y divide-line">
        <div class="flex items-center gap-3 px-4 py-3.5">
          <img src="/icon.png" alt="" class="h-9 w-9 rounded-lg" draggable="false" />
          <div class="min-w-0 flex-1 text-[12.5px]">
            <div class="font-medium">{t('app.name')} {APP_VERSION}</div>
            <div class="text-faint">
              {#if app.status}{t('settings.engineVersion', { version: app.status.version, protocol: app.status.protocol })}{' · '}{/if}{t('settings.license')}
            </div>
          </div>
        </div>

        <div class="flex items-center gap-6 px-4 py-3.5">
          <div class="min-w-0 flex-1" aria-live="polite">
            <div class="text-[13px] font-medium">
              {#if updates.state === 'available' || updates.state === 'installing'}
                {t('update.available', { version: updates.version ?? '' })}
              {:else if updates.state === 'current'}
                {t('update.current')}
              {:else if updates.state === 'error'}
                {t('update.checkFailed')}
              {:else}
                {t('update.title')}
              {/if}
            </div>
            <div class="mt-0.5 text-[12px] text-faint">
              {#if updates.state === 'available'}
                <button type="button" class="underline decoration-line-strong underline-offset-2 hover:text-fg" onclick={() => void api.openExternal(`https://github.com/fursonek/piko-wallpaper/releases/tag/v${updates.version}`)}>
                  {t('update.whatsNew')}
                </button>
              {:else if updates.state === 'installing'}
                {t('update.installing')}
              {:else if updates.state === 'error'}
                {updates.error}
              {:else}
                {t('update.hint')}
              {/if}
            </div>
          </div>
          {#if updates.state === 'available' || updates.state === 'installing'}
            <button type="button" class="btn btn-primary" disabled={updates.state === 'installing'} onclick={() => void updates.install()}>
              {#if updates.state === 'installing'}<LoaderCircle size={14} class="animate-spin" />{:else}<Download size={14} />{/if}
              {t('update.install')}
            </button>
          {:else}
            <button type="button" class="btn btn-secondary" disabled={updates.state === 'checking'} onclick={() => void updates.check()}>
              <RefreshCw size={14} class={updates.state === 'checking' ? 'animate-spin' : ''} />
              {t('update.check')}
            </button>
          {/if}
        </div>

        {#snippet autoUpdateControl()}
          <Switch label={t('update.auto')} checked={updates.auto} onchange={(v) => updates.setAuto(v)} />
        {/snippet}
        {@render row(t('update.auto'), t('update.autoHint'), autoUpdateControl)}
      </div>
    </section>
    {/if}
  </div>
</div>

