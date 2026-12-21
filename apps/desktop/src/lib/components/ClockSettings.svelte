<!--
  Settings of the clock drawn over the wallpaper, with a miniature monitor that shows the
  result to scale. Every change goes to the engine right away, so the desktop follows along.
-->
<script lang="ts">
  import { ChevronDown, Italic, Link2, Pipette, RotateCcw } from '@lucide/svelte';
  import { slide } from 'svelte/transition';
  import { app } from '../app.svelte';
  import { DEFAULT_CLOCK, formatDate, formatTime, typeface } from '../clock';
  import { t } from '../i18n.svelte';
  import { duration } from '../theme.svelte';
  import { CLOCK_POSITIONS, type Clock } from '../types';
  import FontPicker from './FontPicker.svelte';
  import Segmented from './Segmented.svelte';
  import Switch from './Switch.svelte';

  let { clock }: { clock: Clock } = $props();

  const COLORS = ['#ffffff', '#f3e7d3', '#ffd28a', '#ff8fb8', '#a9b8ff', '#7fe3c4', '#16171c'];
  const WEIGHTS = [100, 200, 300, 400, 500, 600, 700, 800, 900] as const;

  const hoursOptions = $derived((['system', '24', '12'] as const).map((value) => ({ value, label: t(`clock.hours.${value}`) })));
  const monitorOptions = $derived((['primary', 'all'] as const).map((value) => ({ value, label: t(`clock.monitors.${value}`) })));
  const dateOptions = $derived(
    (['long', 'short', 'numeric', 'custom'] as const).map((value) => ({ value, label: t(`clock.dateFormat.${value}`) })),
  );

  // The preview ticks only while the clock is on.
  let now = $state(new Date());
  $effect(() => {
    if (!clock.enabled) return;
    now = new Date();
    const timer = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(timer);
  });

  const face = $derived(typeface(clock));
  const time = $derived(formatTime(clock, now));
  const date = $derived(formatDate(clock, now));
  const percent = (value: number) => `${Math.round(value * 100)}%`;
  const signed = (value: number, unit = '') => `${value > 0 ? '+' : ''}${Math.round(value)}${unit}`;

  function set<K extends keyof Clock>(key: K, value: Clock[K]) {
    app.updateClock((c) => {
      c[key] = value;
    });
  }

  function reset() {
    app.updateClock((c) => Object.assign(c, DEFAULT_CLOCK, { enabled: true, monitors: c.monitors }));
  }
</script>

{#snippet slider(id: string, label: string, value: number, min: number, max: number, step: number, text: string, change: (value: number) => void)}
  <div class="flex min-h-8 items-center gap-3">
    <span class="w-[104px] shrink-0 text-[13px] font-medium" id="clock-{id}">{label}</span>
    <input
      type="range"
      {min}
      {max}
      {step}
      class="range min-w-0 flex-1"
      style:--fill="{((value - min) / (max - min)) * 100}%"
      aria-labelledby="clock-{id}"
      {value}
      oninput={(e) => change(Number(e.currentTarget.value))}
    />
    <span class="w-10 shrink-0 text-right text-[12px] text-muted tabular-nums">{text}</span>
  </div>
{/snippet}

{#snippet toggle(label: string, checked: boolean, change: (value: boolean) => void)}
  <div class="flex min-h-8 items-center justify-between gap-3">
    <span class="text-[13px] font-medium">{label}</span>
    <Switch {label} {checked} onchange={change} />
  </div>
{/snippet}

{#snippet swatches(label: string, value: string, change: (value: string) => void, same: boolean)}
  {const preset = $derived(COLORS.includes(value.toLowerCase()))}
  <!-- One more swatch has to fit into the same width. -->
  <div class="flex items-center {same ? 'gap-1' : 'gap-1.5'}" role="radiogroup" aria-label={label}>
    {#if same}
      <button
        type="button"
        role="radio"
        aria-checked={value === ''}
        aria-label={t('clock.colorSame')}
        title={t('clock.colorSame')}
        class="swatch flex items-center justify-center bg-surface-2 text-muted"
        onclick={() => change('')}
      >
        <Link2 size={12} />
      </button>
    {/if}
    {#each COLORS as color (color)}
      <button
        type="button"
        role="radio"
        aria-checked={value.toLowerCase() === color}
        aria-label={color}
        title={color}
        class="swatch"
        style:background={color}
        onclick={() => change(color)}
      ></button>
    {/each}
    <label
      class="swatch relative flex cursor-pointer items-center justify-center"
      data-checked={value !== '' && !preset}
      title={t('clock.colorCustom')}
      style:background={value && !preset ? value : 'conic-gradient(from 90deg, #ff6b6b, #ffd166, #7fe3c4, #6ea8ff, #c58bff, #ff6b6b)'}
    >
      <input
        type="color"
        class="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        aria-label={t('clock.colorCustom')}
        value={value || clock.color}
        oninput={(e) => change(e.currentTarget.value)}
      />
      {#if value && !preset}<Pipette size={11} class="pointer-events-none text-white mix-blend-difference" />{/if}
    </label>
  </div>
{/snippet}

{#snippet caption(text: string)}
  <h3 class="mb-2.5 text-[11.5px] font-semibold tracking-wide text-faint uppercase">{text}</h3>
{/snippet}

<section class="flex flex-col gap-2">
  <div class="px-1">
    <h2 class="label-caps">{t('clock.title')}</h2>
    <p class="mt-1 text-[12px] text-faint">{t('clock.hint')}</p>
  </div>
  <div class="card divide-y divide-line">
    <div class="flex items-center gap-6 px-4 py-3.5">
      <div class="min-w-0 flex-1 text-[13px] font-medium">{t('clock.enabled')}</div>
      <Switch label={t('clock.enabled')} checked={clock.enabled} onchange={(v) => set('enabled', v)} />
    </div>

    {#if clock.enabled}
      <div class="flex items-start gap-6 px-4 py-4" transition:slide={{ duration: duration(260) }}>
        <!-- A miniature monitor: click one of nine spots to move the clock there. -->
        <div
          role="radiogroup"
          aria-label={t('clock.position')}
          class="clock-stage relative grid aspect-video w-[320px] shrink-0 grid-cols-3 grid-rows-3 overflow-hidden rounded-lg"
        >
          {#each CLOCK_POSITIONS as position (position)}
            {const active = $derived(clock.position === position)}
            <button
              type="button"
              role="radio"
              aria-checked={active}
              aria-label={t(`clock.position.${position}`)}
              title={t(`clock.position.${position}`)}
              class="group relative flex outline-none"
              onclick={() => set('position', position)}
            >
              <span
                class="absolute inset-1 rounded-md border border-dashed transition-colors duration-150
                  {active ? 'border-transparent' : 'border-white/0 group-hover:border-white/35 group-hover:bg-white/8 group-focus-visible:border-white/70'}"
              ></span>
            </button>
          {/each}
          <div
            class="clock-face pointer-events-none absolute flex {clock.date_above ? 'flex-col-reverse' : 'flex-col'}"
            data-position={clock.position}
            style:font-family={face.family}
            style:font-style={clock.italic ? 'italic' : 'normal'}
            style:font-size="{11 * clock.size}cqh"
            style:color={clock.color}
            style:opacity={clock.opacity}
            style:--ox="{clock.offset_x}cqw"
            style:--oy="{clock.offset_y}cqh"
            style:text-shadow={clock.backdrop > 0 ? 'none' : `0 0.02em 0.09em rgb(0 0 0 / ${clock.shadow})`}
            style:background={clock.backdrop > 0 ? `rgb(10 10 15 / ${clock.backdrop})` : 'transparent'}
            style:padding={clock.backdrop > 0 ? '0.12em 0.24em' : '0'}
          >
            <span class="tabular-nums lining-nums" style:font-weight={face.weight} style:letter-spacing="{clock.spacing}em">{time}</span>
            {#if clock.date}
              <span
                style:font-size="{0.2 * clock.date_size}em"
                style:font-weight={face.dateWeight}
                style:color={clock.date_color || clock.color}
                style:letter-spacing={clock.date_uppercase ? '0.12em' : 'normal'}
                style:margin-top={clock.date_above ? '0' : `${-0.1 / (0.2 * clock.date_size)}em`}
              >
                {date}
              </span>
            {/if}
          </div>
        </div>

        <div class="flex min-w-0 flex-1 flex-col gap-2.5">
          <div class="flex items-center gap-3">
            <span class="w-[68px] shrink-0 text-[13px] font-medium">{t('clock.font')}</span>
            <div class="min-w-0 flex-1">
              <FontPicker
                font={clock.font}
                style={clock.style}
                onpick={(choice) =>
                  app.updateClock((c) => {
                    if ('style' in choice) Object.assign(c, { style: choice.style, font: '', weight: 0 });
                    else c.font = choice.font;
                  })}
              />
            </div>
          </div>
          <div class="flex items-center gap-3">
            <span class="w-[68px] shrink-0 text-[13px] font-medium" id="clock-weight">{t('clock.weight')}</span>
            <div class="relative min-w-0 flex-1">
              <select
                class="input w-full appearance-none pr-8"
                aria-labelledby="clock-weight"
                value={clock.weight}
                onchange={(e) => set('weight', Number(e.currentTarget.value))}
              >
                <option value={0}>{t('clock.weight.auto')}</option>
                {#each WEIGHTS as weight (weight)}
                  <option value={weight}>{weight} · {t(`clock.weight.${weight}`)}</option>
                {/each}
              </select>
              <ChevronDown size={14} class="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-faint" />
            </div>
            <button
              type="button"
              class="btn btn-icon shrink-0 {clock.italic ? 'bg-accent-soft text-accent-fg' : 'btn-secondary'}"
              aria-pressed={clock.italic}
              aria-label={t('clock.italic')}
              title={t('clock.italic')}
              onclick={() => set('italic', !clock.italic)}
            >
              <Italic size={14} />
            </button>
          </div>
          <div class="flex min-h-8 items-center gap-3">
            <span class="w-[68px] shrink-0 text-[13px] font-medium">{t('clock.color')}</span>
            {@render swatches(t('clock.color'), clock.color, (v) => set('color', v), false)}
          </div>
          <div class="[&>div>span:first-child]:w-[68px]">
            {@render slider('size', t('clock.size'), Math.round(clock.size * 100), 30, 300, 5, percent(clock.size), (v) => set('size', v / 100))}
          </div>
        </div>
      </div>

      <div transition:slide={{ duration: duration(260) }} class="divide-y divide-line">
        <div class="px-4 py-4">
          {@render caption(t('clock.group.look'))}
          <div class="grid grid-cols-2 gap-x-8 gap-y-1.5">
            {@render slider('spacing', t('clock.spacing'), Math.round(clock.spacing * 100), -5, 40, 1, signed(clock.spacing * 100), (v) => set('spacing', v / 100))}
            {@render slider('shadow', t('clock.shadow'), Math.round(clock.shadow * 100), 0, 100, 5, percent(clock.shadow), (v) => set('shadow', v / 100))}
            {@render slider('backdrop', t('clock.backdrop'), Math.round(clock.backdrop * 100), 0, 90, 5, percent(clock.backdrop), (v) => set('backdrop', v / 100))}
            {@render slider('opacity', t('clock.opacity'), Math.round(clock.opacity * 100), 20, 100, 5, percent(clock.opacity), (v) => set('opacity', v / 100))}
          </div>
        </div>

        <div class="px-4 py-4">
          {@render caption(t('clock.group.time'))}
          <div class="grid grid-cols-2 gap-x-8 gap-y-1.5">
            <div class="flex min-h-8 items-center justify-between gap-3">
              <span class="text-[13px] font-medium">{t('clock.hours')}</span>
              <Segmented label={t('clock.hours')} size="sm" options={hoursOptions} value={clock.hours} onchange={(v) => set('hours', v)} />
            </div>
            {@render toggle(t('clock.seconds'), clock.seconds, (v) => set('seconds', v))}
          </div>
        </div>

        <div class="px-4 py-4">
          {@render caption(t('clock.group.date'))}
          <div class="grid grid-cols-2 gap-x-8 gap-y-1.5">
            {@render toggle(t('clock.date'), clock.date, (v) => set('date', v))}
          </div>
          {#if clock.date}
            <div class="mt-1.5 flex flex-col gap-1.5" transition:slide={{ duration: duration(220) }}>
              <div class="flex min-h-8 items-center justify-between gap-3">
                <span class="text-[13px] font-medium">{t('clock.dateFormat')}</span>
                <div class="flex min-w-0 items-center gap-2">
                  {#if clock.date_format === 'custom'}
                    <input
                      class="input w-52 min-w-0 font-mono"
                      placeholder="dddd, d MMMM yyyy"
                      aria-label={t('clock.datePattern')}
                      title={t('clock.datePatternHint')}
                      spellcheck="false"
                      autocomplete="off"
                      maxlength="80"
                      value={clock.date_pattern}
                      oninput={(e) => set('date_pattern', e.currentTarget.value)}
                    />
                  {/if}
                  <Segmented label={t('clock.dateFormat')} size="sm" options={dateOptions} value={clock.date_format} onchange={(v) => set('date_format', v)} />
                </div>
              </div>
              {#if clock.date_format === 'custom'}
                <p class="text-right font-mono text-[11.5px] text-faint">{t('clock.datePatternHint')}</p>
              {/if}
              <div class="grid grid-cols-2 gap-x-8 gap-y-1.5">
                {@render slider('date-size', t('clock.dateSize'), Math.round(clock.date_size * 100), 50, 300, 5, percent(clock.date_size), (v) => set('date_size', v / 100))}
                <div class="flex min-h-8 items-center justify-between gap-3">
                  <span class="shrink-0 text-[13px] font-medium">{t('clock.dateColor')}</span>
                  {@render swatches(t('clock.dateColor'), clock.date_color, (v) => set('date_color', v), true)}
                </div>
                {@render toggle(t('clock.dateAbove'), clock.date_above, (v) => set('date_above', v))}
                {@render toggle(t('clock.dateUppercase'), clock.date_uppercase, (v) => set('date_uppercase', v))}
              </div>
            </div>
          {/if}
        </div>

        <div class="px-4 py-4">
          {@render caption(t('clock.group.place'))}
          <div class="grid grid-cols-2 gap-x-8 gap-y-1.5">
            {@render slider('offset-x', t('clock.offsetX'), clock.offset_x, -50, 50, 1, signed(clock.offset_x, '%'), (v) => set('offset_x', v))}
            {@render slider('offset-y', t('clock.offsetY'), clock.offset_y, -50, 50, 1, signed(clock.offset_y, '%'), (v) => set('offset_y', v))}
          </div>
          <div class="mt-2.5 flex items-center justify-between gap-3">
            {#if app.monitors.length > 1}
              <div class="flex items-center gap-3">
                <span class="text-[13px] font-medium">{t('clock.monitors')}</span>
                <Segmented label={t('clock.monitors')} size="sm" options={monitorOptions} value={clock.monitors} onchange={(v) => set('monitors', v)} />
              </div>
            {:else}
              <span></span>
            {/if}
            <button type="button" class="btn btn-ghost text-[12px]" onclick={reset}>
              <RotateCcw size={13} />
              {t('clock.reset')}
            </button>
          </div>
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .clock-stage {
    container-type: size;
    background:
      radial-gradient(120% 90% at 70% 60%, rgb(255 170 130 / 0.55), transparent 60%),
      linear-gradient(180deg, #232a5c 0%, #5a3a6e 55%, #2a2140 100%);
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.12),
      0 6px 18px -8px rgb(0 0 0 / 0.5);
  }
  .clock-face {
    border-radius: 0.18em;
    line-height: normal;
    white-space: nowrap;
    transition:
      left 380ms var(--ease-spring),
      top 380ms var(--ease-spring),
      transform 380ms var(--ease-spring),
      translate 380ms var(--ease-spring),
      font-size 200ms var(--ease-out-soft);
    /* The engine keeps 6% of the monitor's height from every edge. */
    --m: 6cqh;
  }
  .clock-face[data-position$='left'] {
    left: calc(var(--m) + var(--ox));
    align-items: flex-start;
  }
  .clock-face[data-position$='right'] {
    left: calc(100% - var(--m) + var(--ox));
    transform: translateX(-100%);
    align-items: flex-end;
  }
  .clock-face[data-position='top'],
  .clock-face[data-position='center'],
  .clock-face[data-position='bottom'] {
    left: calc(50% + var(--ox));
    transform: translateX(-50%);
    align-items: center;
  }
  .clock-face[data-position^='top'] {
    top: calc(var(--m) + var(--oy));
  }
  .clock-face[data-position^='bottom'] {
    top: calc(100% - var(--m) + var(--oy));
    translate: 0 -100%;
  }
  .clock-face[data-position='left'],
  .clock-face[data-position='center'],
  .clock-face[data-position='right'] {
    top: calc(50% + var(--oy));
    translate: 0 -50%;
  }
  .swatch {
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    border-radius: 999px;
    box-shadow: inset 0 0 0 1px rgb(128 128 140 / 0.45);
    transition:
      transform 160ms var(--ease-spring),
      box-shadow 160ms ease;
  }
  .swatch:hover {
    transform: scale(1.12);
  }
  .swatch[aria-checked='true'],
  .swatch[data-checked='true'] {
    box-shadow:
      inset 0 0 0 1px rgb(128 128 140 / 0.45),
      0 0 0 2px var(--bg),
      0 0 0 4px var(--accent);
  }
  .swatch:focus-visible,
  .swatch:focus-within {
    outline: 2px solid var(--ring);
    outline-offset: 3px;
  }
</style>
