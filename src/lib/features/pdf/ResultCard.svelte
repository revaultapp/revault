<script lang="ts">
  import type { Snippet } from "svelte";
  import { Check, FolderOpen } from "@lucide/svelte";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    title: string;
    meta?: string;
    onreveal?: () => void;
    againLabel: string;
    onagain: () => void;
    children?: Snippet;
  }
  let { title, meta, onreveal, againLabel, onagain, children }: Props = $props();
</script>

<div class="result-view">
  <div class="result-card" role="status" aria-live="polite">
    <span class="mark" aria-hidden="true"><Check size={24} strokeWidth={3} /></span>
    <span class="result-name">{title}</span>
    {#if meta}
      <span class="result-meta">{meta}</span>
    {/if}
    {@render children?.()}
    <div class="result-actions">
      {#if onreveal}
        <button class="btn-primary-sm" onclick={onreveal}>
          <FolderOpen size={14} />
          {t("pdf.revealAction")}
        </button>
      {/if}
      <button class="btn-ghost" onclick={onagain}>{againLabel}</button>
    </div>
  </div>
</div>

<style>
  .btn-ghost {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
    transition: background var(--duration-normal) var(--ease-out);
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
  }

  .result-view {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
  }

  .result-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 32px 40px;
    max-width: 420px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
    text-align: center;
  }

  /* A lit check in a recessed graphite slot, like the tools' run summary. */
  .mark {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 56px;
    height: 56px;
    margin-bottom: 4px;
    border-radius: var(--radius-md);
    background: var(--chrome-deep);
    box-shadow: var(--shadow-slot);
    color: var(--accent);
  }

  .result-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }

  .result-meta {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .result-actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }

  .btn-primary-sm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 18px;
    background: var(--accent);
    color: var(--text-on-accent);
    border: none;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 700;
    box-shadow: var(--shadow-key);
    cursor: pointer;
    transition:
      opacity var(--duration-normal) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .btn-primary-sm:hover {
    opacity: 0.9;
    transform: translateY(-1px);
  }

  .btn-primary-sm:active {
    transform: translateY(0) scale(0.98);
  }

  @media (prefers-reduced-motion: reduce) {
    .btn-ghost,
    .btn-primary-sm {
      transition: none;
    }
  }
</style>
