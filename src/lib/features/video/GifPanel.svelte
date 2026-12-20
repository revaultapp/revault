<script lang="ts">
  import { CircleAlert } from "@lucide/svelte";
  import { gifDownloadProgress, gifSettings, gifskiAvailable } from "./video.ts";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    // Owned by VideoPage so the install/error state survives closing the accordion.
    gateState: "idle" | "downloading" | "installing" | "error";
    ondownload: () => void;
  }
  let { gateState, ondownload }: Props = $props();

  let fpSegments = $derived([
    { id: "10", label: t("video.fpLow") },
    { id: "15", label: t("video.fpMedium") },
    { id: "24", label: t("video.fpHigh") },
  ] as const);

  let widthSegments = $derived([
    { id: "320", label: t("video.widthChat") },
    { id: "480", label: t("video.widthWhatsapp") },
    { id: "640", label: t("video.widthLarge") },
    { id: "720", label: t("video.widthHd") },
    { id: "1080", label: t("video.widthFullHd") },
  ] as const);
</script>

{#if $gifskiAvailable === false}
  {#if gateState === "idle"}
    <div class="gif-gate" role="status">
      <CircleAlert size={14} />
      <span>{t("video.gifGateIdleMessage")}</span>
      <button class="btn-ghost" onclick={ondownload}>
        {t("video.downloadAction")}
      </button>
    </div>
  {:else if gateState === "downloading"}
    <div class="gif-gate gif-gate--progress" role="status" aria-live="polite">
      <div class="gif-gate-progress-wrap">
        <div class="gif-progress-bar">
          <div
            class="gif-progress-fill"
            style="transform: scaleX({$gifDownloadProgress && $gifDownloadProgress.total > 0
              ? $gifDownloadProgress.done / $gifDownloadProgress.total
              : 0})"
          ></div>
        </div>
        <span class="gif-progress-text">
          {#if $gifDownloadProgress && $gifDownloadProgress.total > 0}
            {t("video.downloadingProgress", {
              done: formatBytes($gifDownloadProgress.done),
              total: formatBytes($gifDownloadProgress.total),
            })}
            <span class="gif-progress-pct">
              {formatPercent(
                Math.round(($gifDownloadProgress.done / $gifDownloadProgress.total) * 100),
              )}
            </span>
          {:else}
            {t("video.downloadingEllipsis")}
          {/if}
        </span>
      </div>
    </div>
  {:else if gateState === "installing"}
    <div class="gif-gate" role="status" aria-live="polite">
      <div class="gif-gate-spinner"></div>
      <span>{t("video.almostReady")}</span>
    </div>
  {:else if gateState === "error"}
    <div class="gif-gate gif-gate--error" role="alert">
      <CircleAlert size={14} />
      <div class="gif-gate-error-text">
        <span>{t("video.downloadIncompleteError")}</span>
        <small>{t("video.downloadRetryHint")}</small>
      </div>
      <button class="btn-ghost" onclick={ondownload}>
        {t("video.retryAction")}
      </button>
    </div>
  {/if}
{/if}

{#if $gifskiAvailable}
  <div class="control-group gif-range-group">
    <span class="label">
      {t("video.fragmentLabel")}
      <span class="sub-hint">{t("video.fragmentMaxHint")}</span>
    </span>
    <div class="range-inputs">
      <input
        type="number"
        class="num-input"
        min="0"
        step="0.5"
        aria-label={t("video.startSecondGifAriaLabel")}
        value={$gifSettings.startSec}
        oninput={(e) =>
          gifSettings.update((s) => ({
            ...s,
            startSec: Math.max(0, parseFloat((e.target as HTMLInputElement).value) || 0),
          }))}
      />
      <span class="range-sep">–</span>
      <input
        type="number"
        class="num-input"
        min="0"
        step="0.5"
        aria-label={t("video.endSecondGifAriaLabel")}
        value={$gifSettings.endSec}
        oninput={(e) =>
          gifSettings.update((s) => ({
            ...s,
            endSec: Math.max(
              s.startSec + 0.5,
              Math.min(
                s.startSec + 15,
                parseFloat((e.target as HTMLInputElement).value) || s.startSec + 3,
              ),
            ),
          }))}
      />
    </div>
  </div>
  <div class="control-group">
    <span class="label">{t("video.fluidityLabel")}</span>
    <div class="pills">
      {#each fpSegments as seg}
        <button
          class="pill"
          class:active={$gifSettings.fps === parseInt(seg.id)}
          aria-pressed={$gifSettings.fps === parseInt(seg.id)}
          onclick={() =>
            gifSettings.update((s) => ({
              ...s,
              fps: parseInt(seg.id) as 10 | 15 | 24,
            }))}
        >
          {seg.label}
        </button>
      {/each}
    </div>
  </div>
  <div class="control-group">
    <span class="label">{t("video.sizeLabel")}</span>
    <div class="pills">
      {#each widthSegments as seg}
        <button
          class="pill"
          class:active={$gifSettings.width === parseInt(seg.id)}
          aria-pressed={$gifSettings.width === parseInt(seg.id)}
          onclick={() =>
            gifSettings.update((s) => ({
              ...s,
              width: parseInt(seg.id) as 320 | 480 | 640 | 720 | 1080,
            }))}
        >
          {seg.label}
        </button>
      {/each}
    </div>
  </div>
  <div class="control-group">
    <span class="label">{t("video.qualityLabel")}</span>
    <input
      type="range"
      min="1"
      max="100"
      class="quality-slider"
      aria-label={t("video.qualityLabel")}
      value={$gifSettings.quality}
      oninput={(e) =>
        gifSettings.update((s) => ({
          ...s,
          quality: parseInt((e.target as HTMLInputElement).value),
        }))}
    />
    <span class="quality-val">{$gifSettings.quality}</span>
  </div>
{/if}

<style>
  /* Reinforces ToolShell's global accent-bg active state, same treatment as
     CompressPage/ConvertPage/ResizePage's preset/format/quality pills. */
  .pill.active {
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }

  .num-input {
    width: 72px;
    padding: 6px 10px;
    background: var(--navy-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .gif-range-group .range-inputs {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .range-sep {
    color: var(--text-muted);
    font-size: 13px;
  }

  .sub-hint {
    color: var(--text-muted);
    font-weight: 400;
    margin-left: 6px;
  }

  .quality-slider {
    flex: 1;
    accent-color: var(--accent);
  }

  .quality-val {
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    color: var(--text-muted);
    min-width: 28px;
    text-align: right;
  }

  .gif-gate {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--navy-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-secondary);
  }

  .gif-gate--error {
    border-color: var(--danger);
    background: var(--danger-bg);
    color: var(--danger);
  }

  .gif-gate--progress {
    flex-direction: column;
    align-items: stretch;
  }

  .gif-gate-progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 100%;
  }

  .gif-progress-bar {
    height: 4px;
    background: var(--border);
    border-radius: 2px;
    overflow: hidden;
  }

  .gif-progress-fill {
    height: 100%;
    width: 100%;
    background: var(--accent);
    border-radius: 2px;
    transform-origin: left;
    transition: transform 100ms ease;
  }

  .gif-progress-text {
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .gif-gate-spinner {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
    flex-shrink: 0;
  }

  .gif-gate-error-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
  }

  .gif-progress-pct {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
    font-variant-numeric: tabular-nums;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
