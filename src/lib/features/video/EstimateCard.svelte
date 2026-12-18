<script lang="ts">
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { videoMode, videoFiles, gifskiAvailable, gifSizeEstimate } from "./video.ts";

  interface Props {
    estimate:
      | { kind: "hidden" | "loading" | "no-gain" }
      | { kind: "ready"; filesTotal: number; totalOriginal: number };
    // Tweened in VideoPage: ToolShell unmounts this card during every run, and
    // the numbers must keep their value instead of re-counting from 0.
    pct: number;
    bytes: number;
    gifBytes: number;
  }
  let { estimate, pct, bytes, gifBytes }: Props = $props();
</script>

{#if $videoMode === "compress" && $videoFiles.length > 0}
  {#if estimate.kind === "loading"}
    <div class="estimate-card">
      <span class="estimate-label">{t("video.estimatedLabel")}</span>
      <span class="estimate-scanning">{t("video.calculatingSavings")}</span>
    </div>
  {:else if estimate.kind === "ready"}
    <div class="estimate-card">
      <span class="estimate-label">{t("video.estimatedLabel")}</span>
      <div class="estimate-hero">
        <span class="estimate-hero-num">
          {Math.round(pct)}<small>%</small>
        </span>
        <span class="estimate-hero-word">{t("video.smaller")}</span>
      </div>
      <div class="estimate-bar-track">
        <div
          class="estimate-bar-fill"
          style="transform: scaleX({Math.min(Math.max(pct, 0), 100) / 100})"
        ></div>
      </div>
      <span class="estimate-range">
        {estimate.filesTotal === 1
          ? t("video.estimateSummaryOne", {
              count: estimate.filesTotal,
              original: formatBytes(estimate.totalOriginal),
              estimated: formatBytes(bytes),
            })
          : t("video.estimateSummaryOther", {
              count: estimate.filesTotal,
              original: formatBytes(estimate.totalOriginal),
              estimated: formatBytes(bytes),
            })}
      </span>
    </div>
  {:else if estimate.kind === "no-gain"}
    <div class="estimate-card">
      <span class="estimate-scanning">{t("video.videosAlreadyOptimized")}</span>
    </div>
  {/if}
{:else if $videoMode === "gif" && $gifskiAvailable && $videoFiles.length > 0 && $gifSizeEstimate !== null}
  <div class="estimate-card">
    <div class="estimate-hero">
      <span class="estimate-hero-num">≈ {formatBytes(gifBytes)}</span>
    </div>
  </div>
{/if}

<style>
  .estimate-card {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px 20px;
    background: var(--accent-subtle);
    border: 1px solid var(--accent-glow);
    border-radius: var(--radius-sm);
  }

  .estimate-label {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
  }

  .estimate-hero {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .estimate-hero-num {
    font-size: 38px;
    font-weight: 700;
    line-height: 1;
    letter-spacing: -0.02em;
    color: var(--accent-text);
    font-variant-numeric: tabular-nums;
  }

  .estimate-hero-num small {
    font-size: 18px;
    font-weight: 500;
  }

  .estimate-hero-word {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .estimate-bar-track {
    width: 100%;
    height: 6px;
    border-radius: 999px;
    background: var(--navy-bg);
    overflow: hidden;
  }

  .estimate-bar-fill {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transform-origin: left center;
  }

  .estimate-range {
    font-size: 13px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .estimate-scanning {
    font-size: 13px;
    color: var(--text-muted);
    font-style: italic;
  }
</style>
