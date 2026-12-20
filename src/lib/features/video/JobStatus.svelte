<script lang="ts">
  import { CircleCheck, CircleAlert, FolderOpen } from "@lucide/svelte";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import {
    videoMode,
    revealVideoOutput,
    gifState,
    gifOutputPath,
    gifError,
    gifResult,
    gifProgress,
    gifPhase,
    trimState,
    trimResult,
    trimOutputPath,
    trimError,
    audioState,
    audioResult,
    audioError,
    audioProgress,
  } from "./video.ts";
</script>

<!-- GIF encoding progress -->
{#if $videoMode === "gif" && $gifState === "generating"}
  <div class="gif-progress-block">
    <div class="gif-progress-header">
      <span class="gif-progress-label">
        {$gifPhase === "complete" ? t("video.finalizingLabel") : t("video.encodingGifLabel")}
      </span>
      <span class="gif-progress-pct">{formatPercent($gifProgress)}</span>
    </div>
    <div
      class="gif-enc-track"
      role="progressbar"
      aria-label={t("video.exportingGifAriaLabel")}
      aria-valuenow={$gifProgress}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div class="gif-enc-fill" style="transform: scaleX({$gifProgress / 100})"></div>
    </div>
  </div>
{/if}

<!-- GIF done state -->
{#if $videoMode === "gif" && $gifState === "done" && $gifOutputPath}
  <div class="gif-done">
    <CircleCheck size={28} color="var(--accent)" />
    <span class="gif-done-name">{$gifOutputPath.split(/[\\/]/).pop()}</span>
    {#if $gifResult}
      <span class="gif-done-meta">
        {$gifResult.duration_sec.toFixed(1)}s &middot; {$gifResult.width}×{$gifResult.height}
        &middot; {$gifResult.fps}fps &middot; {formatBytes($gifResult.size_bytes)}
      </span>
    {/if}
    <div class="gif-done-actions">
      <button class="btn-primary-sm" onclick={() => revealVideoOutput($gifOutputPath!)}>
        <FolderOpen size={14} />
        {t("video.openFolderAction")}
      </button>
      <button
        class="btn-ghost"
        onclick={() => {
          gifState.set("idle");
          gifOutputPath.set(null);
          gifResult.set(null);
        }}
      >
        {t("video.createAnotherGif")}
      </button>
    </div>
  </div>
{:else if $videoMode === "gif" && $gifState === "error" && $gifError}
  <div class="gif-error-card" role="alert">
    <CircleAlert size={14} />
    <span>{$gifError}</span>
  </div>
{/if}

<!-- Trim done state -->
{#if $videoMode === "trim" && $trimState === "done" && $trimOutputPath}
  <div class="gif-done">
    <CircleCheck size={28} color="var(--accent)" />
    <span class="gif-done-name">{$trimOutputPath.split(/[\\/]/).pop()}</span>
    <div class="gif-done-actions">
      <button class="btn-primary-sm" onclick={() => revealVideoOutput($trimOutputPath!)}>
        <FolderOpen size={14} />
        {t("video.showInFolderAction")}
      </button>
      <button
        class="btn-ghost"
        onclick={() => {
          trimState.set("idle");
          trimOutputPath.set(null);
          trimResult.set(null);
        }}
      >
        {t("video.trimAnotherClip")}
      </button>
    </div>
  </div>
{:else if $videoMode === "trim" && $trimState === "error" && $trimError}
  <div class="gif-error-card" role="alert">
    <CircleAlert size={14} />
    <span>{$trimError}</span>
  </div>
{/if}

<!-- Audio extraction progress -->
{#if $videoMode === "audio" && $audioState === "extracting"}
  <div class="gif-progress-block">
    <div class="gif-progress-header">
      <span class="gif-progress-label">{t("video.extractingAudioLabel")}</span>
      <span class="gif-progress-pct">{formatPercent($audioProgress)}</span>
    </div>
    <div
      class="gif-enc-track"
      role="progressbar"
      aria-label={t("video.extractingAudioAriaLabel")}
      aria-valuenow={$audioProgress}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div class="gif-enc-fill" style="transform: scaleX({$audioProgress / 100})"></div>
    </div>
  </div>
{/if}

<!-- Audio done state -->
{#if $videoMode === "audio" && $audioState === "done" && $audioResult}
  <div class="gif-done">
    <CircleCheck size={28} color="var(--accent)" />
    <span class="gif-done-name">{$audioResult.output_path.split(/[\\/]/).pop()}</span>
    <span class="gif-done-meta">
      {formatBytes($audioResult.output_size)}
      {#if $audioResult.was_lossless_copy}
        <span class="lossless-badge">
          <CircleCheck size={11} />{t("video.losslessBadge")}
        </span>
      {/if}
    </span>
    <div class="gif-done-actions">
      <button class="btn-primary-sm" onclick={() => revealVideoOutput($audioResult!.output_path)}>
        <FolderOpen size={14} />
        {t("video.showInFolderAction")}
      </button>
      <button
        class="btn-ghost"
        onclick={() => {
          audioState.set("idle");
          audioResult.set(null);
          audioProgress.set(0);
        }}
      >
        {t("video.extractAnotherAudio")}
      </button>
    </div>
  </div>
{:else if $videoMode === "audio" && $audioState === "error" && $audioError}
  <div class="gif-error-card" role="alert">
    <CircleAlert size={14} />
    <span>{$audioError}</span>
  </div>
{/if}

<style>
  .lossless-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-secondary);
    background: color-mix(in oklch, var(--accent) 14%, transparent);
    border: 1px solid color-mix(in oklch, var(--accent) 32%, transparent);
    vertical-align: middle;
  }

  .lossless-badge :global(svg) {
    /* --accent-text, not --accent: the raw green is 1.71:1 against this
       badge's tinted light-mode background (WCAG 1.4.11 needs 3:1). */
    color: var(--accent-text);
    flex-shrink: 0;
  }

  /* ── GIF done state ── */
  .gif-done {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 24px 16px;
    text-align: center;
  }

  .gif-done-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
    font-variant-numeric: tabular-nums;
  }

  .gif-done-meta {
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .gif-done-actions {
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
    font-weight: 600;
    cursor: pointer;
    transition:
      opacity 0.15s ease,
      transform 0.1s ease;
  }

  .btn-primary-sm:hover {
    opacity: 0.9;
    transform: translateY(-1px);
  }
  .btn-primary-sm:active {
    transform: translateY(0) scale(0.98);
  }

  .gif-error-card {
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

  /* ── GIF encoding progress block ── */
  .gif-progress-block {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .gif-progress-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .gif-progress-label {
    font-size: 13px;
    color: var(--text-secondary);
  }

  .gif-progress-pct {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
    font-variant-numeric: tabular-nums;
  }

  .gif-enc-track {
    height: 4px;
    background: var(--navy-bg);
    border-radius: 2px;
    overflow: hidden;
  }

  .gif-enc-fill {
    height: 100%;
    width: 100%;
    background: var(--accent);
    border-radius: 2px;
    transform-origin: left center;
    transform: scaleX(0);
    transition: transform 0.2s ease;
  }

  @media (prefers-reduced-motion: reduce) {
    .gif-enc-fill {
      transition: none;
    }
  }
</style>
