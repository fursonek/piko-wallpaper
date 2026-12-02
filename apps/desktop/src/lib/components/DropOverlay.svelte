<script lang="ts">
  import { Upload } from '@lucide/svelte';
  import { fade, scale } from 'svelte/transition';
  import { t } from '../i18n.svelte';
  import { duration } from '../theme.svelte';
</script>

<div
  class="pointer-events-none fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-4 backdrop-blur-md"
  transition:fade={{ duration: duration(140) }}
>
  <div
    class="flex h-full w-full flex-col items-center justify-center rounded-2xl border-2 border-dashed border-accent bg-accent-soft text-center"
    transition:scale={{ start: 0.98, duration: duration(180) }}
  >
    <div class="mb-3 text-fg">
      <Upload size={24} />
    </div>
    <p class="display text-[20px]">{t('drop.title')}</p>
    <p class="mt-1.5 text-muted">{t('drop.body')}</p>
  </div>
</div>
