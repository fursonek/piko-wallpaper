<!-- Minimize / maximize / close for the frameless window. Rendered only inside Tauri. -->
<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { Minus, Square, X } from '@lucide/svelte';
  import { t } from '../i18n.svelte';

  const appWindow = getCurrentWindow();
  const button = 'flex h-full w-[46px] items-center justify-center text-muted transition-colors duration-150 hover:bg-surface-2 hover:text-fg';
</script>

<div class="flex h-full items-stretch">
  <button type="button" class={button} aria-label={t('window.minimize')} onclick={() => appWindow.minimize()}>
    <Minus size={15} strokeWidth={1.5} />
  </button>
  <button type="button" class={button} aria-label={t('window.maximize')} onclick={() => appWindow.toggleMaximize()}>
    <Square size={11.5} strokeWidth={1.5} />
  </button>
  <button
    type="button"
    class="{button} hover:!bg-[#c42b1c] hover:!text-white"
    aria-label={t('window.close')}
    onclick={() => appWindow.close()}
  >
    <X size={16} strokeWidth={1.5} />
  </button>
</div>
