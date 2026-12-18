<script lang="ts">
  import { FileText, FolderOpen, Image as ImageIcon } from "@lucide/svelte";
  import { revealPdfOutput } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    paths: string[];
    /** Image outputs show a thumbnail; PDF outputs a file icon. */
    thumbs?: Record<string, string>;
  }
  let { paths, thumbs }: Props = $props();
</script>

<div class="split-output-list">
  {#each paths as path (path)}
    <div class="split-output-row">
      {#if !thumbs}
        <FileText size={14} />
      {:else if thumbs[path]}
        <img class="page-thumb" src={thumbs[path]} alt="" />
      {:else}
        <div class="page-thumb page-thumb-placeholder"><ImageIcon size={16} /></div>
      {/if}
      <span class="split-output-name">{path.split(/[\\/]/).pop()}</span>
      <button
        class="btn-icon reveal-btn"
        aria-label={t("pdf.revealNamedAriaLabel", {
          name: path.split(/[\\/]/).pop() ?? "",
        })}
        onclick={() => revealPdfOutput(path)}
      >
        <FolderOpen size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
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

  .split-output-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    max-height: 220px;
    overflow-y: auto;
    margin-top: 4px;
  }

  .split-output-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border);
    color: var(--text-muted);
  }

  .split-output-name {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }

  .split-output-row .reveal-btn {
    display: flex;
    align-items: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color var(--duration-normal) var(--ease-out);
  }

  .split-output-row .reveal-btn:hover {
    color: var(--accent);
  }

  @media (prefers-reduced-motion: reduce) {
    .split-output-row .reveal-btn {
      transition: none;
    }
  }
</style>
