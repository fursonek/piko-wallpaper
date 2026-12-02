<!-- The small frame that follows the pointer while a wallpaper is dragged to a display. -->
<script lang="ts">
  import { drag } from '../drag.svelte';
  import Preview from './Preview.svelte';
</script>

{#if drag.entry}
  <div
    class="pointer-events-none fixed top-0 left-0 z-50 aspect-video w-40 overflow-hidden rounded-lg shadow-[0_0_0_2px_var(--accent),var(--shadow-float)] rotate-2"
    style:transform="translate({drag.x + 12}px, {drag.y + 12}px)"
  >
    <Preview entry={drag.entry} hoverPlay={false} iconSize={16} />
  </div>
{/if}
