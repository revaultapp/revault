<script lang="ts">
  let { value, warn = false }: { value: number; warn?: boolean } = $props();
  const fill = $derived(Math.min(Math.max(value, 0), 1));
</script>

<!-- Decoration: the figure it shows is always in text next to it. -->
<div class="meter" class:warn aria-hidden="true">
  <span class="fill" style="--fill: {fill}"></span>
</div>

<style>
  .meter {
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: color-mix(in oklch, var(--accent) 18%, transparent);
  }

  /* Scaled, not resized: the bar moves on the compositor. */
  .fill {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transform: scaleX(var(--fill));
    transform-origin: left;
    transition: transform var(--duration-slow) var(--ease-out);
  }

  .warn {
    background: var(--warning-bg);
  }

  .warn .fill {
    background: var(--warning);
  }
</style>
