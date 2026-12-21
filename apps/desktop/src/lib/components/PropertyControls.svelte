<!--
  The settings a wallpaper offers (its `properties`). Every change goes to the engine right
  away, so the wallpaper on the desktop follows the controls.
-->
<script lang="ts">
  import { ChevronDown, RotateCcw } from '@lucide/svelte';
  import { app } from '../app.svelte';
  import { t } from '../i18n.svelte';
  import { currentValue, formatSlider, MAX_TEXT, sliderStep } from '../properties';
  import type { TomlValue, WallpaperEntry } from '../types';
  import Switch from './Switch.svelte';

  let { entry }: { entry: WallpaperEntry } = $props();

  const id = $derived(entry.manifest.id);
  // Text never reaches a shader, so there is nothing to show for it there.
  const properties = $derived(
    Object.entries(entry.manifest.properties ?? {}).filter(([, p]) => p.type !== 'text' || entry.manifest.type === 'web'),
  );
  const stored = $derived(app.config?.properties[id]);
  const changed = $derived(properties.some(([name]) => stored?.[name] !== undefined));

  function set(name: string, value: TomlValue) {
    app.setProperty(id, name, value);
  }
</script>

{#if properties.length}
  <section class="flex flex-col gap-3.5" aria-labelledby="props-title">
    <div class="flex h-5 items-center justify-between">
      <h3 id="props-title" class="text-[11.5px] font-semibold tracking-wide text-faint uppercase">{t('details.customize')}</h3>
      {#if changed}
        <button
          type="button"
          class="-mr-1 flex h-6 items-center gap-1.5 rounded-md px-1.5 text-[11.5px] text-muted transition-colors hover:bg-surface-3 hover:text-fg"
          onclick={() => app.resetProperties(id)}
        >
          <RotateCcw size={11} />
          {t('details.resetProperties')}
        </button>
      {/if}
    </div>

    {#each properties as [name, property] (name)}
      {const value = $derived(currentValue(property, stored?.[name]))}
      {#if property.type === 'slider' && typeof value === 'number'}
        {const step = $derived(sliderStep(property))}
        <div class="flex flex-col gap-2">
          <div class="flex items-baseline justify-between gap-3 text-[13px]">
            <span id="prop-{name}" class="min-w-0 truncate font-medium">{property.label}</span>
            <span class="shrink-0 text-[12px] text-muted tabular-nums">{formatSlider(value, step)}</span>
          </div>
          <input
            type="range"
            min={property.min}
            max={property.max}
            {step}
            class="range w-full"
            style:--fill="{((value - property.min) / (property.max - property.min)) * 100}%"
            aria-labelledby="prop-{name}"
            {value}
            oninput={(e) => set(name, Number(e.currentTarget.value))}
          />
        </div>
      {:else if property.type === 'bool' && typeof value === 'boolean'}
        <div class="flex min-h-7 items-center justify-between gap-3">
          <span class="min-w-0 truncate text-[13px] font-medium">{property.label}</span>
          <Switch label={property.label} checked={value} onchange={(on) => set(name, on)} />
        </div>
      {:else if property.type === 'color' && typeof value === 'string'}
        <div class="flex min-h-7 items-center justify-between gap-3">
          <span class="min-w-0 truncate text-[13px] font-medium">{property.label}</span>
          <label
            class="relative flex h-7 shrink-0 cursor-pointer items-center gap-2 rounded-md border border-line bg-surface pr-2 pl-1 transition-colors hover:bg-surface-2 focus-within:border-accent"
          >
            <span class="h-[18px] w-[18px] rounded-[5px] shadow-[inset_0_0_0_1px_rgb(255_255_255/0.18)]" style:background={value}></span>
            <span class="text-[12px] text-muted tabular-nums">{value}</span>
            <input
              type="color"
              class="absolute inset-0 h-full w-full cursor-pointer opacity-0"
              aria-label={property.label}
              {value}
              oninput={(e) => set(name, e.currentTarget.value)}
            />
          </label>
        </div>
      {:else if property.type === 'select' && typeof value === 'string'}
        <label class="flex min-h-7 items-center justify-between gap-3">
          <span class="min-w-0 truncate text-[13px] font-medium">{property.label}</span>
          <div class="relative w-[150px] shrink-0">
            <select class="input h-7 w-full appearance-none pr-7 text-[12.5px]" {value} onchange={(e) => set(name, e.currentTarget.value)}>
              {#each property.options as option (option)}
                <option value={option}>{option}</option>
              {/each}
            </select>
            <ChevronDown size={13} class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-faint" />
          </div>
        </label>
      {:else if property.type === 'text' && typeof value === 'string'}
        <label class="flex flex-col gap-2">
          <span class="min-w-0 truncate text-[13px] font-medium">{property.label}</span>
          <input
            type="text"
            class="input h-7 w-full text-[12.5px]"
            maxlength={MAX_TEXT}
            spellcheck="false"
            {value}
            oninput={(e) => set(name, e.currentTarget.value)}
          />
        </label>
      {/if}
    {/each}
  </section>
{/if}
