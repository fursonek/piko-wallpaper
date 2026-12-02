<script lang="ts">
  import { CircleAlert, CircleCheck, Info, LoaderCircle, X } from '@lucide/svelte';
  import { flip } from 'svelte/animate';
  import { fly } from 'svelte/transition';
  import { t } from '../i18n.svelte';
  import { duration } from '../theme.svelte';
  import { dismiss, toasts } from '../toasts.svelte';
</script>

<div class="pointer-events-none fixed right-4 bottom-4 z-50 flex w-[22rem] flex-col items-end gap-2" aria-live="polite" role="status">
  {#each toasts as item (item.id)}
    <div
      class="pointer-events-auto flex w-full items-start gap-2.5 glass rounded-xl px-3.5 py-3"
      animate:flip={{ duration: duration(200) }}
      in:fly={{ y: 10, duration: duration(220) }}
      out:fly={{ x: 16, duration: duration(160) }}
    >
      <span class="mt-px shrink-0">
        {#if item.kind === 'success'}
          <CircleCheck size={16} class="text-success" />
        {:else if item.kind === 'error'}
          <CircleAlert size={16} class="text-danger" />
        {:else if item.kind === 'progress'}
          <LoaderCircle size={16} class="animate-spin text-accent" />
        {:else}
          <Info size={16} class="text-muted" />
        {/if}
      </span>
      <p class="min-w-0 flex-1 text-[12.5px] leading-snug break-words select-text">{item.message}</p>
      <button type="button" class="-m-1 shrink-0 rounded p-1 text-faint hover:text-fg" aria-label={t('toast.dismiss')} onclick={() => dismiss(item.id)}>
        <X size={13} />
      </button>
    </div>
  {/each}
</div>
