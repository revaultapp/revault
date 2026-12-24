<script lang="ts">
  import { untrack } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import Art from "./Art.svelte";
  import { formatPercent } from "#lib/shared/utils.ts";

  interface Props {
    targetPct: number;
    label: string;
    sublabel?: string;
  }
  let { targetPct, label, sublabel }: Props = $props();

  // No per-file progress yet (one batch call): say what is happening instead of a frozen 0 %.
  const indeterminate = $derived(targetPct <= 0);
  let displayPct = $state(0);

  $effect(() => {
    const target = targetPct;
    if (target === 0 || prefersReducedMotion.current) {
      displayPct = target;
      return;
    }
    let raf = 0;
    function tick() {
      displayPct += (target - displayPct) * 0.08;
      if (Math.abs(target - displayPct) < 0.3) {
        displayPct = target;
        return;
      }
      raf = requestAnimationFrame(tick);
    }
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });

  // Announce 25 % milestones only; the label alone while the run has no figure.
  let milestone = $derived(Math.min(100, Math.floor(targetPct / 25) * 25));
  let announcement = $derived.by(() => {
    const pct = milestone;
    return untrack(() => (indeterminate ? label : `${label} · ${formatPercent(pct)}`));
  });
</script>

<div class="progress-screen">
  <div
    class="dial"
    role="progressbar"
    aria-label={label}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={indeterminate ? undefined : Math.round(targetPct)}
  >
    <Art kind="progress" pct={indeterminate ? 28 : displayPct} spin={indeterminate} />
  </div>
  <div class="text">
    {#if !indeterminate}<p class="pct">{formatPercent(Math.round(displayPct))}</p>{/if}
    <p class="label">{label}</p>
    {#if sublabel}<p class="sub">{sublabel}</p>{/if}
  </div>
  <span class="visually-hidden" role="status">{announcement}</span>
</div>

<style>
  .progress-screen {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 20px;
  }

  .dial {
    width: 152px;
    height: 152px;
  }

  .text {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    text-align: center;
  }

  .pct {
    color: var(--text-primary);
    font-size: 38px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.04em;
    font-variant-numeric: tabular-nums;
  }

  .label {
    color: var(--text-primary);
    font-size: 15px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .sub {
    color: var(--text-secondary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
</style>
