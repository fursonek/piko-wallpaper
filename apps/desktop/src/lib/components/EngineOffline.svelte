<script lang="ts">
  import { LoaderCircle, Power } from '@lucide/svelte';
  import { app } from '../app.svelte';
  import { t } from '../i18n.svelte';
</script>

<div class="flex flex-1 flex-col items-center justify-center px-8 py-16 text-center">
  <div class="mb-4 text-muted">
    <Power size={24} />
  </div>
  <h2 class="display text-[19px]">{t('engine.notRunningTitle')}</h2>
  <p class="mt-2 max-w-md text-muted">{t('engine.notRunningBody')}</p>
  <button
    type="button"
    class="btn btn-primary mt-6 h-9 px-4"
    disabled={app.connection === 'starting'}
    onclick={() => app.startEngine()}
  >
    {#if app.connection === 'starting'}
      <LoaderCircle size={15} class="animate-spin" />
      {t('engine.starting')}
    {:else}
      <Power size={15} />
      {t('engine.start')}
    {/if}
  </button>
  {#if app.startError ?? app.lastError}
    <p class="mt-4 max-w-md font-mono text-[11px] break-words text-faint select-text">{app.startError ?? app.lastError}</p>
  {/if}
</div>
