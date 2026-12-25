<script lang="ts">
  // null: something is going on and there is no figure for it yet.
  let { value }: { value: number | null } = $props();

  const SQUARES = 27;
  // Never empty once there is something, however little.
  const strong = $derived(value ? Math.min(Math.max(Math.round(value * SQUARES), 1), SQUARES) : 0);
  const line = (from: number, to: number) => (to > from ? `M${from * 10} 4H${to * 10 - 2}` : "");
</script>

<!-- A strip of small squares. Decoration: the figure it shows is always in text next to it. -->
<svg
  class="meter"
  class:waiting={value === null}
  viewBox="0 0 {SQUARES * 10 - 2} 8"
  aria-hidden="true"
>
  <path class="rest" d={line(strong, SQUARES)} />
  <path class="strong" d={line(0, strong)} />
</svg>

<style>
  .meter {
    display: block;
    width: 100%;
    fill: none;
    stroke: currentColor;
    stroke-width: 8;
    stroke-dasharray: 8 2;
  }

  .rest {
    stroke-opacity: 0.34;
  }

  .waiting {
    animation: breathe 1.6s ease-in-out infinite alternate;
  }
</style>
