<script lang="ts">
  import { Clapperboard, Globe, Image, Layers, Sparkles } from '@lucide/svelte';
  import type { WallpaperKind } from '../types';

  let { kind, size = 14, class: className = '' }: { kind: WallpaperKind; size?: number; class?: string } = $props();

  const icons = { image: Image, video: Clapperboard, shader: Sparkles, web: Globe, scene: Layers };
  const Icon = $derived(icons[kind] ?? Layers);
</script>

<Icon {size} class={className} strokeWidth={1.9} aria-hidden="true" />
