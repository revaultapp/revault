<script lang="ts">
  import { scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { CheckCircle } from "@lucide/svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { untrack } from "svelte";
  import VaultDial from "./VaultDial.svelte";

  interface Props {
    targetPct: number;
    label: string;
    sublabel?: string;
  }
  let { targetPct, label, sublabel }: Props = $props();

  let displayPct = $state(0);

  $effect(() => {
    const target = targetPct;

    if (target === 0) {
      displayPct = 0;
      return;
    }

    let currentRafId = 0;

    function tick() {
      displayPct += (target - displayPct) * 0.06;
      if (target >= 100 && displayPct > 99.5) {
        displayPct = 100;
        return;
      }
      currentRafId = requestAnimationFrame(tick);
    }

    // Start on the next frame: running tick() here would make the effect read and write displayPct, re-triggering itself.
    currentRafId = requestAnimationFrame(tick);

    return () => cancelAnimationFrame(currentRafId);
  });

  let isComplete = $derived(displayPct >= 99.9);
  // Announce at 25% steps only; the label is read at the step, not tracked, so per-file label changes stay silent.
  let milestone = $derived(Math.min(100, Math.floor(targetPct / 25) * 25));
  let announcement = $derived.by(() => {
    const pct = milestone;
    return untrack(() => `${label} · ${pct}%`);
  });
</script>

<div class="progress-screen">
  <div
    class="circle-wrap"
    class:complete={isComplete}
    role="progressbar"
    aria-label={label}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(targetPct)}
  >
    <VaultDial value={displayPct / 100}>
      <span class="pct">
        {#if isComplete}
          <span
            class="check-icon"
            in:scale={{
              duration: prefersReducedMotion.current ? 0 : 300,
              start: 0.6,
              easing: cubicOut,
            }}
          >
            <CheckCircle size={42} strokeWidth={1.5} color="var(--accent)" />
          </span>
        {:else}
          {Math.round(displayPct)}<small>%</small>
        {/if}
      </span>
    </VaultDial>
  </div>
  <p class="progress-label">{label}</p>
  {#if sublabel}
    <p class="progress-saved">{sublabel}</p>
  {/if}
  <p class="visually-hidden" role="status">{announcement}</p>
</div>

<style>
  .progress-screen {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 100%;
    gap: 20px;
  }

  /* The vault dial: one tick lights per ~1.7% of the job. */
  .circle-wrap {
    position: relative;
    width: 180px;
  }

  .circle-wrap.complete {
    animation: completion-settle 500ms var(--ease-spring);
  }

  @keyframes completion-settle {
    0% {
      transform: scale(1);
    }
    40% {
      transform: scale(1.04);
    }
    100% {
      transform: scale(1);
    }
  }

  .check-icon {
    display: flex;
    align-items: center;
    justify-content: center;
  }

  /* The readout sits on the dial's graphite face, in either theme. */
  .pct {
    font-size: 38px;
    font-weight: 800;
    line-height: 1;
    color: var(--chrome-text-primary);
    letter-spacing: -0.04em;
    font-variant-numeric: tabular-nums;
  }

  .pct small {
    font-size: 18px;
    font-weight: 600;
    color: var(--chrome-text-muted);
  }

  @media (prefers-reduced-motion: reduce) {
    .circle-wrap.complete {
      animation: none;
    }
  }

  .progress-label {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .progress-saved {
    font-size: 13px;
    font-weight: 500;
    color: var(--accent-text);
  }
</style>
