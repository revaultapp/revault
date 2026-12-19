<script lang="ts">
  // The logo's shield: "door" is the mark itself (the vault door ajar), "check" marks finished, clean work.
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
    d="M32 3C38.5 7 47 9 56 9.6c3.3.2 5 2.4 5 5.4V33c0 18-12.5 29.5-27.4 36a3.2 3.2 0 0 1-3.2 0C15.5 62.5 3 51 3 33V15c0-3 1.7-5.2 5-5.4C17 9 25.5 7 32 3Z"
  />
  {#if variant === "door"}
    <path
      class="door"
      d="M19.6 22.4 29 14.7c.9-.7 1.5-.4 1.5.7v41.3c0 1.1-.6 1.4-1.5.7l-9.4-7.4c-.4-.3-.6-.8-.6-1.3V23.7c0-.5.2-1 .6-1.3Z"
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
