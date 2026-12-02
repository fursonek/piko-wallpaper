<!-- "Add wallpaper" split button: files (main action) or a wallpaper folder (menu). -->
<script lang="ts">
  import { ChevronDown, FilePlus, FolderPlus, Plus } from '@lucide/svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import { inTauri } from '../api';
  import { app } from '../app.svelte';
  import { t } from '../i18n.svelte';
  import { duration } from '../theme.svelte';
  import { fly } from 'svelte/transition';

  let { size = 'md' }: { size?: 'md' | 'lg' } = $props();

  const IMAGES = ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp'];
  const VIDEOS = ['mp4', 'webm', 'mkv', 'mov', 'm4v', 'avi', 'wmv'];
  const SHADERS = ['wgsl', 'glsl', 'frag'];
  const WEB = ['html', 'htm'];

  let menuOpen = $state(false);
  let root = $state<HTMLDivElement>();
  let browserInput = $state<HTMLInputElement>();

  async function addFiles() {
    menuOpen = false;
    if (!inTauri) {
      browserInput?.click();
      return;
    }
    const picked = await open({
      multiple: true,
      title: t('library.add'),
      filters: [
        { name: t('library.dialogAll'), extensions: [...IMAGES, ...VIDEOS, ...SHADERS, ...WEB] },
        { name: t('library.dialogImages'), extensions: IMAGES },
        { name: t('library.dialogVideos'), extensions: VIDEOS },
        { name: t('library.dialogShaders'), extensions: SHADERS },
        { name: t('library.dialogWeb'), extensions: WEB },
      ],
    });
    if (picked) await app.importPaths(picked);
  }

  async function addFolder() {
    menuOpen = false;
    if (!inTauri) {
      await app.importPaths(['C:\\Downloads\\neon-rain\\index.html']);
      return;
    }
    const picked = await open({ directory: true, multiple: true, title: t('library.addFolder') });
    if (picked) await app.importPaths(picked);
  }

  function onBrowserFiles(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const names = [...(input.files ?? [])].map((f) => `C:\\Users\\you\\Pictures\\${f.name}`);
    input.value = '';
    void app.importPaths(names);
  }

  function onWindowPointerDown(event: PointerEvent) {
    if (menuOpen && root && !root.contains(event.target as Node)) menuOpen = false;
  }

  function onMenuKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      menuOpen = false;
      root?.querySelector<HTMLButtonElement>('[data-menu-toggle]')?.focus();
    }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const items = [...(root?.querySelectorAll<HTMLButtonElement>('[role=menuitem]') ?? [])];
      const index = items.indexOf(document.activeElement as HTMLButtonElement);
      const next = (index + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
      items[next]?.focus();
    }
  }

  $effect(() => {
    if (menuOpen) root?.querySelector<HTMLButtonElement>('[role=menuitem]')?.focus();
  });
</script>

<svelte:window onpointerdown={onWindowPointerDown} />

<div class="relative inline-flex" bind:this={root}>
  <button
    type="button"
    class="btn btn-primary rounded-r-none {size === 'lg' ? 'h-9 px-4 text-[13px]' : ''}"
    disabled={app.connection !== 'connected'}
    onclick={addFiles}
  >
    <Plus size={15} strokeWidth={2.2} />
    {t('library.add')}
  </button>
  <button
    type="button"
    data-menu-toggle
    class="btn btn-primary btn-icon rounded-l-none border-l border-black/15 {size === 'lg' ? 'h-9 w-9' : 'w-7'}"
    aria-label={t('library.moreAdd')}
    aria-haspopup="menu"
    aria-expanded={menuOpen}
    disabled={app.connection !== 'connected'}
    onclick={() => (menuOpen = !menuOpen)}
  >
    <ChevronDown size={14} />
  </button>

  {#if menuOpen}
    <div
      role="menu"
      tabindex="-1"
      class="absolute top-full right-0 z-30 glass mt-1.5 w-60 rounded-xl p-1"
      transition:fly={{ y: -4, duration: duration(140) }}
      onkeydown={onMenuKeydown}
    >
      <button type="button" role="menuitem" class="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] hover:bg-surface-3 focus:bg-surface-3 focus:outline-none" onclick={addFiles}>
        <FilePlus size={15} class="text-muted" />
        {t('library.addFiles')}
      </button>
      <button type="button" role="menuitem" class="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] hover:bg-surface-3 focus:bg-surface-3 focus:outline-none" onclick={addFolder}>
        <FolderPlus size={15} class="text-muted" />
        {t('library.addFolder')}
      </button>
    </div>
  {/if}

  {#if !inTauri}
    <input bind:this={browserInput} type="file" multiple class="hidden" onchange={onBrowserFiles} />
  {/if}
</div>
