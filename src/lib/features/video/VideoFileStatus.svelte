<script lang="ts">
  import { CircleCheck, CircleAlert, TriangleAlert, FolderOpen, X } from "@lucide/svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { formatPercent } from "#lib/shared/utils.ts";
  import { isOutputLarger } from "./VideoFileDetail.svelte";
  import { removeVideoFile, revealVideoOutput, type VideoFile } from "./video.ts";

  let { file }: { file: VideoFile } = $props();
</script>

{#if file.status === "compressing"}
  <span class="status-pct">{formatPercent(Math.round(file.progress))}</span>
{:else if file.status === "done" && isOutputLarger(file)}
  <div class="done-actions">
    {#if file.outputPath}
      <button
        class="btn-icon"
        aria-label={t("video.revealAriaLabel")}
        onclick={() => revealVideoOutput(file.outputPath!)}
      >
        <FolderOpen size={16} />
      </button>
    {/if}
    <TriangleAlert size={18} color="var(--warning)" />
  </div>
{:else if file.status === "done"}
  <div class="done-actions">
    {#if file.outputPath}
      <button
        class="btn-icon"
        aria-label={t("video.revealAriaLabel")}
        onclick={() => revealVideoOutput(file.outputPath!)}
      >
        <FolderOpen size={16} />
      </button>
    {/if}
    <CircleCheck size={18} />
  </div>
{:else if file.status === "error" || file.status === "cancelled"}
  <CircleAlert size={18} />
{:else}
  <button
    class="btn-icon"
    aria-label={t("video.removeFileAriaLabel")}
    onclick={() => removeVideoFile(file.path)}
  >
    <X size={16} />
  </button>
{/if}

<style>
  .done-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .done-actions .btn-icon {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    transition: color 0.15s ease;
  }

  .done-actions .btn-icon:hover {
    color: var(--accent);
  }

  .status-pct {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
    font-variant-numeric: tabular-nums;
  }
</style>
