<script lang="ts">
  import { Check } from "@lucide/svelte";

  let {
    value,
    detail,
    actionLabel,
    onaction,
  }: {
    /** The run's headline result, e.g. "Saved 19.8 MB". */
    value: string;
    detail?: string;
    actionLabel?: string;
    onaction?: () => void;
  } = $props();
</script>

<div class="run-summary">
  <span class="mark" aria-hidden="true"><Check size={16} strokeWidth={3} /></span>
  <p class="text">
    <strong>{value}</strong>
    {#if detail}<span>{detail}</span>{/if}
  </p>
  {#if actionLabel && onaction}
    <button type="button" class="action" onclick={onaction}>{actionLabel}</button>
  {/if}
</div>

<style>
  .run-summary {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--border);
  }

  .mark {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--text-on-accent);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .text strong {
    font-size: 18px;
    font-weight: 700;
    line-height: 1.3;
    letter-spacing: -0.02em;
    color: var(--text-primary);
    font-variant-numeric: tabular-nums;
  }

  .text span {
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .action {
    flex-shrink: 0;
    min-height: 36px;
    padding: 0 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .action:hover {
    background: var(--navy-bg);
  }

  .action:active {
    transform: scale(0.98);
  }
</style>
