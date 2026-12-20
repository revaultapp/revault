<script lang="ts">
  import { formatBytes } from "#lib/shared/utils.ts";
  import Meter from "#lib/ui/Meter.svelte";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";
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

  // The locale's own spacing and sign order ("68%", "68 %"), with the sign kept small.
  let pctParts = $derived(
    new Intl.NumberFormat(getLocale(), { style: "percent" }).formatToParts(Math.round(pct) / 100),
  );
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
          {#each pctParts as part, i (i)}
            {#if part.type === "percentSign"}
              <small>{part.value}</small>
            {:else}
              {part.value}
            {/if}
          {/each}
        </span>
        <span class="estimate-hero-word">{t("video.smaller")}</span>
      </div>
      <Meter value={pct / 100} />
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
  /* The estimate at the foot of the panel (same as Compress). */
  .estimate-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    border-radius: var(--radius-lg);
    background: var(--accent-subtle);
  }

  .estimate-label {
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
  }

  .estimate-hero {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .estimate-hero-num {
    color: var(--accent-text);
    font-size: 28px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }

  .estimate-hero-num small {
    font-size: 15px;
    font-weight: 700;
  }

  .estimate-hero-word {
    color: var(--text-secondary);
    font-size: 14px;
    font-weight: 500;
  }

  .estimate-range {
    color: var(--text-secondary);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .estimate-scanning {
    color: var(--text-muted);
    font-size: 13px;
  }
</style>
