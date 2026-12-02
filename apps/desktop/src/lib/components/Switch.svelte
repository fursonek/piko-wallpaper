<script lang="ts">
  let { checked, onchange, label }: { checked: boolean; onchange: (value: boolean) => void; label: string } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  class="group relative inline-flex h-5 w-10 shrink-0 items-center rounded-full border transition-colors duration-200
    {checked ? 'border-transparent bg-accent' : 'border-line-strong bg-surface'}"
  onclick={() => onchange(!checked)}
>
  <span
    class="inline-block h-3 w-3 rounded-full transition-[transform,width] duration-300 ease-spring group-hover:w-3.5 group-active:w-4
      {checked ? 'translate-x-[23px] bg-white group-hover:translate-x-[21px] group-active:translate-x-[19px]' : 'translate-x-[3px] bg-muted'}"
  ></span>
</button>
