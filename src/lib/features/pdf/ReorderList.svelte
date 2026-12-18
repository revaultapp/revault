<script lang="ts">
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { ArrowDown, ArrowUp, FileText, Image as ImageIcon, X } from "@lucide/svelte";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    files: { path: string; name: string }[];
    onmove: (path: string, direction: -1 | 1) => void;
    onremove: (path: string) => void;
    /** Image inputs show a thumbnail; PDF inputs a file icon. */
    thumbs?: Record<string, string>;
  }
  let { files, onmove, onremove, thumbs }: Props = $props();

  const rm = $derived(prefersReducedMotion.current);
</script>

<div class="merge-list">
  {#each files as file, i (file.path)}
    <div
      class="merge-row"
      in:fly={{
        y: 8,
        opacity: 0,
        duration: rm ? 0 : 220,
        delay: rm ? 0 : Math.min(i, 9) * 40,
        easing: cubicOut,
      }}
    >
      <span class="merge-index">{i + 1}</span>
      {#if !thumbs}
        <FileText size={16} class="merge-file-icon" />
      {:else if thumbs[file.path]}
        <img class="page-thumb" src={thumbs[file.path]} alt="" />
      {:else}
        <div class="page-thumb page-thumb-placeholder"><ImageIcon size={16} /></div>
      {/if}
      <span class="merge-name">{file.name}</span>
      <div class="merge-actions">
        <button
          class="btn-icon"
          disabled={i === 0}
          onclick={() => onmove(file.path, -1)}
          aria-label={t("pdf.moveUpAriaLabel", { name: file.name })}
        >
          <ArrowUp size={14} />
        </button>
        <button
          class="btn-icon"
          disabled={i === files.length - 1}
          onclick={() => onmove(file.path, 1)}
          aria-label={t("pdf.moveDownAriaLabel", { name: file.name })}
        >
          <ArrowDown size={14} />
        </button>
        <button
          class="btn-icon"
          onclick={() => onremove(file.path)}
          aria-label={t("pdf.removeFileAriaLabel", { name: file.name })}
        >
          <X size={14} />
        </button>
      </div>
    </div>
  {/each}
</div>

<style>
  .merge-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-y: auto;
    min-height: 0;
  }

  .merge-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border);
  }

  .merge-index {
    flex-shrink: 0;
    width: 20px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .merge-row :global(.merge-file-icon) {
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .merge-name {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .merge-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .merge-actions .btn-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color var(--duration-normal) var(--ease-out);
  }

  .merge-actions .btn-icon:hover:not(:disabled) {
    color: var(--accent);
  }

  .merge-actions .btn-icon:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  .page-thumb {
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    object-fit: cover;
    border-radius: 6px;
    background: var(--bg-main);
  }

  .page-thumb-placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    border: 1px solid var(--border);
  }

  @media (prefers-reduced-motion: reduce) {
    .merge-actions .btn-icon {
      transition: none;
    }
  }
</style>
