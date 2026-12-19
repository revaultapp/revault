<script lang="ts">
  import { Check } from "@lucide/svelte";
  import Odometer from "./Odometer.svelte";

  let {
    label,
    amount,
    detail,
    actionLabel,
    onaction,
  }: {
    /** What the run did, e.g. "Saved" (or the whole result when there is no amount). */
    label: string;
    /** The figure, already formatted, e.g. "19.8 MB": shown in odometer cells. */
    amount?: string;
    detail?: string;
    actionLabel?: string;
    onaction?: () => void;
  } = $props();
</script>

<!-- The run's readout, first in the control deck. -->
<div class="run-summary">
  <span class="mark" aria-hidden="true"><Check size={16} strokeWidth={3} /></span>
  <div class="text">
    {#if amount}
      <span class="label">{label}</span>
      <Odometer value={amount} large />
    {:else}
      <strong>{label}</strong>
    {/if}
  </div>
  {#if detail}<p class="detail">{detail}</p>{/if}
  {#if actionLabel && onaction}
    <button type="button" class="action" onclick={onaction}>{actionLabel}</button>
  {/if}
</div>

<style>
  .run-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 16px;
    row-gap: 8px;
    width: 100%;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--chrome-edge);
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.04);
  }

  /* A lit check in a recessed slot. */
  .mark {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    background: var(--chrome-deep);
    box-shadow: var(--shadow-slot);
    color: var(--accent);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .label {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .text strong {
    font-size: 18px;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--text-primary);
  }

  .detail {
    flex: 1;
    min-width: 160px;
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .action {
    flex-shrink: 0;
    min-height: 36px;
    margin-left: auto;
    padding: 0 16px;
    border-radius: var(--radius-sm);
    background: var(--chrome-raised);
    box-shadow: var(--shadow-raised);
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .action:hover {
    background: color-mix(in oklch, var(--chrome-raised) 88%, var(--chrome-text-primary));
  }

  .action:active {
    transform: scale(0.98);
  }
</style>
