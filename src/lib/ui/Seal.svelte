<script lang="ts">
  // The logo's shield: "door" is the mark itself (the vault door ajar), "check" marks finished, clean work.
  // Same drawing as the app icon (design/icon-2026-12): smooth corners, the slit's straight edge on the axis.
  let {
    size = 32,
    variant = "door",
    glow = false,
  }: { size?: number; variant?: "door" | "check"; glow?: boolean } = $props();
</script>

<svg
  class="seal"
  class:glow
  data-variant={variant}
  width={size}
  height={size * 1.125}
  viewBox="0 0 64 72"
  aria-hidden="true"
>
  <path
    class="seal-body"
    d="M19.94 5.41C32 1.29 32 1.29 44.06 5.41l7.04 2.4c9.87 3.37 9.87 3.37 9.87 14.96v14.69c0 16.22 0 16.22-18.01 27.85l-.74.47c-10.22 6.6-10.22 6.6-20.44 0l-.74-.47C3.03 53.68 3.03 53.68 3.03 37.46V22.77c0-11.59 0-11.59 9.87-14.96Z"
  />
  {#if variant === "door"}
    <path
      class="door"
      d="M32 13.08v44.54l-4.09-3.65c-5.87-5.25-5.87-5.25-5.87-15.1v-7.03c0-9.85 0-9.85 5.87-15.1Z"
    />
  {:else}
    <path class="check" d="m20.5 37.5 8 8 15.5-17" />
  {/if}
</svg>

<style>
  .seal {
    flex-shrink: 0;
    overflow: visible;
  }

  .seal.glow {
    filter: var(--glow);
  }

  .seal-body {
    fill: var(--accent);
  }

  .door {
    fill: var(--seal-door);
  }

  .check {
    fill: none;
    stroke: var(--text-on-accent);
    stroke-width: 6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
