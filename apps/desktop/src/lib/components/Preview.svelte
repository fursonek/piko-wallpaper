<!--
  Thumbnail of a wallpaper: its preview image, the first frame of a video (played on hover
  when `hoverPlay`), or a generated gradient with the type icon.
-->
<script lang="ts">
  import { placeholderBackground, previewSource } from '../media';
  import type { WallpaperEntry } from '../types';
  import KindIcon from './KindIcon.svelte';

  let {
    entry,
    hovering = false,
    hoverPlay = true,
    iconSize = 28,
    class: className = '',
  }: {
    entry: WallpaperEntry;
    hovering?: boolean;
    hoverPlay?: boolean;
    iconSize?: number;
    class?: string;
  } = $props();

  const source = $derived(previewSource(entry));
  let failed = $state(false);
  let video = $state<HTMLVideoElement>();

  // A new source gets a fresh chance to load.
  $effect(() => {
    void source?.url;
    failed = false;
  });

  $effect(() => {
    if (!video || !hoverPlay) return;
    if (hovering) {
      video.play().catch(() => {});
    } else {
      video.pause();
    }
  });
</script>

<div class="relative h-full w-full overflow-hidden {className}">
  {#if source && !failed}
    {#if source.kind === 'image'}
      <img
        src={source.url}
        alt=""
        draggable="false"
        loading="lazy"
        decoding="async"
        class="h-full w-full object-cover"
        onerror={() => (failed = true)}
      />
    {:else}
      <video
        bind:this={video}
        src={source.url}
        muted
        loop
        playsinline
        preload="metadata"
        class="h-full w-full object-cover"
        onerror={() => (failed = true)}
      ></video>
    {/if}
  {:else}
    <div class="flex h-full w-full items-center justify-center" style:background={placeholderBackground(entry.manifest.id)}>
      <span class="text-white/80"><KindIcon kind={entry.manifest.type} size={iconSize} /></span>
    </div>
  {/if}
</div>
