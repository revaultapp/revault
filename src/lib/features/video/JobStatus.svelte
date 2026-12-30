<script lang="ts">
  import { CircleCheck, CircleAlert, FolderOpen } from "@lucide/svelte";
  import { formatBytes, inPlainWords } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import {
    videoMode,
    revealVideoOutput,
    gifState,
    gifError,
    gifResult,
    trimState,
    trimOutputPath,
    trimError,
    audioState,
    audioResult,
    audioError,
    audioProgress,
  } from "./video.ts";

  // The result comes after every setting, so it starts below the fold. Its scroll margin clears the
  // action button that stays over the panel's foot.
  const reveal = (el: HTMLElement) => el.scrollIntoView({ block: "end" });
</script>

<!-- GIF done state -->
{#if $videoMode === "gif" && $gifState === "done" && $gifResult}
  <div class="gif-done" {@attach reveal}>
    <CircleCheck size={28} color="var(--accent)" />
    <span class="gif-done-name">{$gifResult.output_path.split(/[\\/]/).pop()}</span>
    <span class="gif-done-meta">
      {$gifResult.duration_sec.toFixed(1)}s &middot; {$gifResult.width}×{$gifResult.height}
      &middot; {$gifResult.fps}fps &middot; {formatBytes($gifResult.size_bytes)}
    </span>
    <div class="gif-done-actions">
      <button class="btn-primary-sm" onclick={() => revealVideoOutput($gifResult!.output_path)}>
        <FolderOpen size={14} />
        {t("video.openFolderAction")}
      </button>
      <button
        class="btn-ghost"
        onclick={() => {
          gifState.set("idle");
          gifResult.set(null);
        }}
      >
        {t("video.createAnotherGif")}
      </button>
    </div>
  </div>
{:else if $videoMode === "gif" && $gifState === "error" && $gifError}
  <div class="gif-error-card" role="alert" {@attach reveal}>
    <CircleAlert size={14} />
    <span>{inPlainWords($gifError)}</span>
  </div>
{/if}

<!-- Trim done state -->
{#if $videoMode === "trim" && $trimState === "done" && $trimOutputPath}
  <div class="gif-done" {@attach reveal}>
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
        }}
      >
        {t("video.trimAnotherClip")}
      </button>
    </div>
  </div>
{:else if $videoMode === "trim" && $trimState === "error" && $trimError}
  <div class="gif-error-card" role="alert" {@attach reveal}>
    <CircleAlert size={14} />
    <span>{inPlainWords($trimError)}</span>
  </div>
{/if}

<!-- Audio done state -->
{#if $videoMode === "audio" && $audioState === "done" && $audioResult}
  <div class="gif-done" {@attach reveal}>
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
  <div class="gif-error-card" role="alert" {@attach reveal}>
    <CircleAlert size={14} />
    <span>{inPlainWords($audioError)}</span>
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
    padding: 24px 0;
    text-align: center;
  }

  .gif-done,
  .gif-error-card {
    scroll-margin-bottom: 200px;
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
    flex-direction: column;
    gap: 8px;
    width: 100%;
    margin-top: 4px;
  }

  .gif-done-actions .btn-ghost {
    justify-content: center;
  }

  .btn-primary-sm {
    display: inline-flex;
    align-items: center;
    justify-content: center;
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
</style>
