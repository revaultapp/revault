<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    value = 0,
    door = false,
    active = false,
    children,
  }: {
    /** Share of the ticks lit, 0–1 (a ratio or progress). */
    value?: number;
    /** The vault door: spokes and the logo's bar in the hub instead of a readout. */
    door?: boolean;
    /** Something is over the door (drag, hover, focus): every tick lights, the wheel turns. */
    active?: boolean;
    /** Readout in the middle of a gauge. */
    children?: Snippet;
  } = $props();

  const TICKS = 60;
  const ticks = Array.from({ length: TICKS }, (_, i) => {
    const angle = (i / TICKS) * 2 * Math.PI - Math.PI / 2;
    const inner = i % 5 === 0 ? 76 : 81;
    const at = (r: number) => [100 + r * Math.cos(angle), 100 + r * Math.sin(angle)];
    const [x1, y1] = at(inner);
    const [x2, y2] = at(89);
    return { x1, y1, x2, y2, major: i % 5 === 0 };
  });
  // The door's three-spoke wheel, one spoke pointing down at 90°.
  const spokes = [90, 210, 330].map((deg) => {
    const a = (deg * Math.PI) / 180;
    return { x: 100 + 46 * Math.cos(a), y: 100 + 46 * Math.sin(a) };
  });

  let lit = $derived(Math.round(Math.min(Math.max(value, 0), 1) * TICKS));
</script>

<div class="vault-dial" class:door class:active>
  <svg viewBox="0 0 200 200" aria-hidden="true">
    <circle class="bezel" cx="100" cy="100" r="99" />
    <circle class="track" cx="100" cy="100" r="94" />
    {#each ticks as tk, i (i)}
      <line
        class="tick"
        class:major={tk.major}
        class:on={i < lit}
        style="--i: {i}"
        x1={tk.x1}
        y1={tk.y1}
        x2={tk.x2}
        y2={tk.y2}
      />
    {/each}
    <path class="pointer" d="M100 3 l5 8 h-10 z" />
    <circle class="face" cx="100" cy="100" r="68" />
    {#if door}
      <g class="wheel">
        {#each spokes as sp (sp.x)}
          <line class="spoke" x1="100" y1="100" x2={sp.x} y2={sp.y} />
          <circle class="knob" cx={sp.x} cy={sp.y} r="7" />
        {/each}
        <circle class="hub" cx="100" cy="100" r="19" />
        <rect class="bar" x="96.5" y="89" width="7" height="22" rx="3.5" />
      </g>
    {/if}
  </svg>
  {#if children}<div class="readout">{@render children()}</div>{/if}
</div>

<style>
  .vault-dial {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
  }

  svg {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .bezel {
    fill: var(--chrome-deep);
    stroke: var(--chrome-edge);
    stroke-width: 1;
  }

  /* The machined lip: a faint highlight just inside the bezel. */
  .track {
    fill: none;
    stroke: rgba(255, 255, 255, 0.06);
    stroke-width: 1;
  }

  .tick {
    stroke: var(--led-off);
    stroke-width: 1.6;
    stroke-linecap: round;
    transition: stroke var(--duration-fast) var(--ease-out);
  }

  .tick.major {
    stroke-width: 2.4;
  }

  .tick.on {
    stroke: var(--accent);
  }

  /* A door wakes up in a quick sweep (60 × 3ms, under 200ms). */
  .active .tick {
    stroke: var(--accent);
    transition-delay: calc(var(--i) * 3ms);
  }

  .pointer {
    fill: var(--accent);
  }

  .face {
    fill: var(--chrome-bg);
    stroke: var(--chrome-edge);
    stroke-width: 1.5;
  }

  .wheel {
    transform-origin: 100px 100px;
    transition: transform var(--duration-slow) var(--ease-spring);
  }

  .active .wheel {
    transform: rotate(30deg);
  }

  .spoke {
    stroke: var(--chrome-raised);
    stroke-width: 7;
    stroke-linecap: round;
  }

  .knob,
  .hub {
    fill: var(--chrome-raised);
    stroke: var(--chrome-edge);
    stroke-width: 1.5;
  }

  .bar {
    fill: var(--accent);
  }

  @media (prefers-reduced-motion: reduce) {
    .active .tick {
      transition-delay: 0s;
    }

    .wheel {
      transition: none;
    }
  }

  .readout {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }
</style>
