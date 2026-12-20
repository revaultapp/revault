<script module lang="ts">
  import type { VideoFile } from "./video.ts";

  // Shared with VideoFileStatus so both row cells agree on the warning state.
  export function isOutputLarger(file: VideoFile): boolean {
    if (!file.compressedSize || file.originalSize === 0) return false;
    return file.compressedSize >= file.originalSize;
  }
</script>

<script lang="ts">
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { videoPreviews } from "./video.ts";

  let { file }: { file: VideoFile } = $props();

  function savedPercent(file: VideoFile): string {
    if (!file.compressedSize || file.originalSize === 0) return "";
    const pct = Math.round(((file.originalSize - file.compressedSize) / file.originalSize) * 100);
    if (pct > 0) return t("video.pctSmaller", { pct: formatPercent(pct) });
    if (pct < 0) return t("video.pctLarger", { pct: formatPercent(-pct) });
    return t("video.sameSize");
  }
</script>

{#if file.status === "idle"}
  {@const preview = $videoPreviews.get(file.path)}
  {#if !preview || preview.status === "idle"}
    {t("video.readyLabel")}
  {:else if preview.status === "loading"}
    <span class="preview-loading">{t("video.calculatingEstimate")}</span>
  {:else if preview.status === "ready"}
    {#if preview.preview.estimatedSavingsPct < 3}
      <span class="preview-muted">{t("video.alreadyWellCompressed")}</span>
    {:else}
      <span class="preview-muted">
        {t("video.estimateSavings", {
          original: formatBytes(preview.preview.originalSizeBytes),
          estimated: formatBytes(preview.preview.estimatedSizeBytes),
          pct: formatPercent(Math.round(preview.preview.estimatedSavingsPct)),
        })}
      </span>
    {/if}
  {:else}
    {t("video.readyLabel")}
  {/if}
{:else if file.status === "compressing"}
  <span class="compressing-detail">
    {#if file.fps > 0}
      {file.fps.toFixed(0)} fps &middot; {file.speed.toFixed(1)}x
    {:else}
      {t("video.encodingLabel")}
    {/if}
  </span>
  <span class="progress-bar-track">
    <span class="progress-bar-fill" style="transform: scaleX({file.progress / 100})"></span>
  </span>
{:else if file.status === "done" && isOutputLarger(file)}
  <span class="warning-detail">
    {t("video.alreadyOptimized", { size: formatBytes(file.originalSize) })}
  </span>
{:else if file.status === "done"}
  {formatBytes(file.originalSize)} &rarr; {formatBytes(file.compressedSize ?? 0)} &middot; {savedPercent(
    file,
  )}
{:else if file.status === "error"}
  {file.error ?? t("video.compressionFailedFallback")}
{:else if file.status === "cancelled"}
  {t("video.cancelledLabel")}
{/if}

<style>
  .warning-detail {
    color: var(--warning-text, #b45309);
  }

  .compressing-detail {
    font-variant-numeric: tabular-nums;
  }

  .progress-bar-track {
    display: block;
    height: 3px;
    background: var(--navy-bg);
    border-radius: 2px;
    margin-top: 4px;
    overflow: hidden;
  }

  .progress-bar-fill {
    display: block;
    height: 100%;
    width: 100%;
    background: var(--accent);
    border-radius: 2px;
    transform-origin: left center;
    transform: scaleX(0);
    transition: transform 0.2s ease;
  }

  .preview-loading {
    font-style: italic;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .preview-muted {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
</style>
