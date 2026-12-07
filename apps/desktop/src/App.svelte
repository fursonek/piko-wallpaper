<script lang="ts">
  import { getCurrentWebview } from '@tauri-apps/api/webview';
  import { onMount } from 'svelte';
  import { inTauri } from './lib/api';
  import { app } from './lib/app.svelte';
  import DropOverlay from './lib/components/DropOverlay.svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import DiscoverView from './lib/components/DiscoverView.svelte';
  import LibraryView from './lib/components/LibraryView.svelte';
  import SettingsView from './lib/components/SettingsView.svelte';
  import Toasts from './lib/components/Toasts.svelte';
  import WindowControls from './lib/components/WindowControls.svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { duration } from './lib/theme.svelte';
  import { updates } from './lib/update.svelte';

  let dragging = $state(false);

  onMount(() => {
    void app.init();
    updates.init();
    if (!inTauri) return;
    // Native drag and drop gives real filesystem paths, files and folders alike.
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === 'enter') dragging = app.connection === 'connected' && payload.paths.length > 0;
      else if (payload.type === 'leave') dragging = false;
      else if (payload.type === 'drop') {
        dragging = false;
        if (app.connection === 'connected') void app.importPaths(payload.paths);
      }
    });
    return () => void unlisten.then((fn) => fn());
  });

  // Browser preview only: HTML5 drag and drop, with fake paths for the mock engine.
  let dragDepth = 0;
  function hasFiles(event: DragEvent) {
    return !inTauri && !!event.dataTransfer?.types.includes('Files');
  }
  function ondragenter(event: DragEvent) {
    if (!hasFiles(event)) return;
    dragDepth++;
    dragging = app.connection === 'connected';
  }
  function ondragleave(event: DragEvent) {
    if (!hasFiles(event)) return;
    if (--dragDepth <= 0) dragging = false;
  }
  function ondragover(event: DragEvent) {
    if (hasFiles(event)) event.preventDefault();
  }
  function ondrop(event: DragEvent) {
    if (!hasFiles(event)) return;
    event.preventDefault();
    dragDepth = 0;
    dragging = false;
    const names = [...(event.dataTransfer?.files ?? [])].map((f) => `C:\\Users\\you\\Downloads\\${f.name}`);
    void app.importPaths(names);
  }
</script>

<svelte:window {ondragenter} {ondragleave} {ondragover} {ondrop} />

<div class="flex h-full">
  <Sidebar />

  <div class="flex min-w-0 flex-1 flex-col">
    <!-- Title strip: drags the window, holds the window controls. -->
    <div class="flex h-9 shrink-0 items-stretch" data-tauri-drag-region>
      <div class="pointer-events-none flex-1"></div>
      {#if inTauri}
        <WindowControls />
      {/if}
    </div>

    <main class="relative min-h-0 flex-1 overflow-hidden rounded-tl-xl border-t border-l border-line bg-pane">
      {#key app.view}
        <div
          class="absolute inset-0 flex"
          in:fly={{ y: 10, duration: duration(320), easing: cubicOut }}
          out:fade={{ duration: duration(110) }}
        >
          {#if app.view === 'library'}
            <LibraryView />
          {:else if app.view === 'discover'}
            <DiscoverView />
          {:else}
            <SettingsView />
          {/if}
        </div>
      {/key}
    </main>
  </div>
</div>

{#if dragging}
  <DropOverlay />
{/if}
<Toasts />
