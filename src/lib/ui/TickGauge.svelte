<script lang="ts">
  let { value, warn = false }: { value: number; warn?: boolean } = $props();

  // Lit ticks are clipped to the value, not scaled, so they never squash.
  let unlit = $derived(100 - Math.min(Math.max(value, 0), 1) * 100);
</script>

<!-- Decoration: the figure it shows is always in text next to it. -->
<div class="tick-gauge" class:warn aria-hidden="true">
  <div class="lit" style="clip-path: inset(0 {unlit}% 0 0)"></div>
</div>

<style>
  .tick-gauge {
    width: 100%;
    height: 12px;
    background: repeating-linear-gradient(90deg, var(--led-off) 0 2px, transparent 2px 6px);
  }

  .lit {
    height: 100%;
    background: repeating-linear-gradient(90deg, var(--accent) 0 2px, transparent 2px 6px);
  }

  .warn .lit {
    background: repeating-linear-gradient(90deg, var(--warning) 0 2px, transparent 2px 6px);
  }
</style>
