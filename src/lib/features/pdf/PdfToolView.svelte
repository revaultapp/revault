<script lang="ts">
  import type { Snippet } from "svelte";
  import { CircleAlert, Trash2 } from "@lucide/svelte";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    title: string;
    sub: string;
    onadd?: () => void;
    onclear: () => void;
    error: string | null;
    children?: Snippet;
    controls: Snippet;
  }
  let { title, sub, onadd, onclear, error, children, controls }: Props = $props();
</script>

<div class="tool-view">
  <div class="header">
    <div class="header-left">
      <h2>{title}</h2>
      <span class="sub">{sub}</span>
    </div>
    <div class="header-actions">
      {#if onadd}
        <button class="btn-ghost" onclick={onadd}>{t("pdf.addMoreAction")}</button>
      {/if}
      <button class="btn-ghost danger" onclick={onclear}>
        <Trash2 size={14} />
        {t("pdf.clearAction")}
      </button>
    </div>
  </div>

  {#if error}
    <div class="error-card" role="alert">
      <CircleAlert size={14} />
      <span>{error}</span>
    </div>
  {/if}

  {@render children?.()}

  <div class="controls">
    {@render controls()}
  </div>
</div>

<style>
  .tool-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    gap: 16px;
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .header-left {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .header h2 {
    font-size: 18px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .sub {
    font-size: 13px;
    color: var(--text-muted);
  }

  .header-actions {
    display: flex;
    gap: 8px;
  }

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

  .btn-ghost.danger:hover {
    color: var(--danger);
    border-color: var(--danger);
  }

  .error-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--danger-bg);
    border: 1px solid var(--danger);
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--danger);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    column-gap: 20px;
    row-gap: 10px;
    padding: 12px 16px;
    background: var(--bg-card);
    border-radius: 12px;
    border: 1px solid var(--border);
  }

  .controls :global(.action-btn) {
    margin-left: auto;
    padding: 8px 24px;
    font-size: 13px;
  }

  @media (prefers-reduced-motion: reduce) {
    .btn-ghost {
      transition: none;
    }
  }
</style>
