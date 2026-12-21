<!-- Segmented control (radio group) with arrow-key navigation. -->
<script lang="ts" generics="T extends string | number">
  import type { Component } from 'svelte';

  type Option = { value: T; label: string; icon?: Component<{ size?: number }> };

  let {
    options,
    value,
    onchange,
    label,
    size = 'md',
  }: {
    options: Option[];
    value: T;
    onchange: (value: T) => void;
    label: string;
    size?: 'sm' | 'md';
  } = $props();

  let buttons: HTMLButtonElement[] = $state([]);

  function onkeydown(event: KeyboardEvent, index: number) {
    const step = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const next = (index + step + options.length) % options.length;
    onchange(options[next].value);
    buttons[next]?.focus();
  }
</script>

<div role="radiogroup" aria-label={label} class="inline-flex rounded-lg border border-line bg-surface p-0.5">
  {#each options as option, index (option.value)}
    {const active = $derived(option.value === value)}
    <button
      bind:this={buttons[index]}
      type="button"
      role="radio"
      aria-checked={active}
      tabindex={active ? 0 : -1}
      class="inline-flex items-center gap-1.5 rounded-md font-medium whitespace-nowrap transition-[background-color,color,box-shadow] duration-150
        {size === 'sm' ? 'h-6 px-2.5 text-[12px]' : 'h-7 px-3 text-[12.5px]'}
        {active ? 'bg-surface-3 text-fg shadow-[var(--glass-edge)]' : 'text-muted hover:text-fg'}"
      onclick={() => onchange(option.value)}
      onkeydown={(e) => onkeydown(e, index)}
    >
      {#if option.icon}
        <option.icon size={13} />
      {/if}
      {option.label}
    </button>
  {/each}
</div>
