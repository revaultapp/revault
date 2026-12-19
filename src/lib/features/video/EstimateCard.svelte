<script lang="ts">
  import { formatBytes } from "#lib/shared/utils.ts";
  import TickGauge from "#lib/ui/TickGauge.svelte";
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
      <TickGauge value={pct / 100} />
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
  /* The estimate readout at the top of the graphite deck (same as Compress). */
  .estimate-card {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 16px;
    border-bottom: 1px solid var(--chrome-edge);
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.04);
  }

  .estimate-label {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.1em;
    color: var(--text-muted);
  }

  .estimate-hero {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .estimate-hero-num {
    font-size: 38px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.04em;
    color: var(--accent-text);
    font-variant-numeric: tabular-nums;
  }

  .estimate-hero-num small {
    font-size: 18px;
    font-weight: 600;
  }

  .estimate-hero-word {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .estimate-range {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .estimate-scanning {
    font-size: 13px;
    color: var(--text-muted);
    font-style: italic;
  }
</style>
