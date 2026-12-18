<script lang="ts">
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import OutputList from "./OutputList.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import type { ThumbCache } from "./thumbs.svelte.ts";
  import {
    resolvedOutputDir,
    p2iFile,
    isRasterizing,
    p2iResults,
    p2iError,
    p2iProgress,
    p2iFormat,
    p2iDpi,
    setP2iFile,
    clearP2i,
    pdfToImages,
    cancelPdfToImages,
    PDF_SUPPORTED_EXTENSIONS,
    PDF_SUPPORTED_RE,
    type PdfPagesMode,
    type PdfRasterDpi,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Owned by PdfPage so the choices survive switching to another PDF mode and back. */
    opts: { pages: PdfPagesMode; start: number; end: number };
    thumbs: ThumbCache;
  }
  let { opts = $bindable(), thumbs }: Props = $props();

  let p2iPageModes = $derived([
    { id: "all", label: t("pdf.p2iPagesAll") },
    { id: "range", label: t("pdf.p2iPagesRange") },
  ] as const);

  let p2iFormatModes = $derived([
    { id: "jpg", label: "JPG" },
    { id: "png", label: "PNG" },
  ] as const);

  const p2iDpiOptions = [150, 300] as const;

  let canRasterize = $derived(
    opts.pages === "all" ||
      (Number.isInteger(opts.start) &&
        Number.isInteger(opts.end) &&
        opts.start >= 1 &&
        opts.end >= opts.start),
  );

  function handleP2iAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setP2iFile(valid[0]);
  }

  async function startRasterize() {
    if (!$p2iFile || !canRasterize) return;
    // Reset the thumbnail cache so a fresh run never shows stale thumbnails
    // and the cache doesn't grow across "convert another" cycles.
    thumbs.reset();
    const start = opts.pages === "range" ? opts.start : undefined;
    const end = opts.pages === "range" ? opts.end : undefined;
    await pdfToImages(opts.pages, start, end, $resolvedOutputDir);
  }
</script>

{#if !$p2iFile}
  <div class="mode-empty">
    <DropZone
      onfiles={handleP2iAdd}
      dropTitle={t("pdf.dropTitlePdfToImages")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $p2iResults.length > 0}
  <ResultCard
    title={$p2iResults.length === 1
      ? t("pdf.imagesCreatedOne", { count: $p2iResults.length })
      : t("pdf.imagesCreatedOther", { count: $p2iResults.length })}
    againLabel={t("pdf.p2iAnotherAction")}
    onagain={clearP2i}
  >
    <OutputList paths={$p2iResults} thumbs={thumbs.uris} />
  </ResultCard>
{:else}
  <PdfToolView title={$p2iFile.name} sub={t("pdf.p2iHint")} onclear={clearP2i} error={$p2iError}>
    {#if $isRasterizing && $p2iProgress}
      <div class="p2i-progress">
        <div class="p2i-progress-header">
          <span>
            {t("pdf.p2iProgressLabel", {
              current: $p2iProgress.current,
              total: $p2iProgress.total,
            })}
          </span>
          <span class="p2i-progress-pct">
            {Math.round(($p2iProgress.current / Math.max(1, $p2iProgress.total)) * 100)}%
          </span>
        </div>
        <div
          class="p2i-progress-track"
          role="progressbar"
          aria-label={t("pdf.p2iProgressLabel", {
            current: $p2iProgress.current,
            total: $p2iProgress.total,
          })}
          aria-valuenow={$p2iProgress.current}
          aria-valuemin={0}
          aria-valuemax={$p2iProgress.total}
        >
          <div
            class="p2i-progress-fill"
            style="transform: scaleX({$p2iProgress.current / Math.max(1, $p2iProgress.total)})"
          ></div>
        </div>
      </div>
    {/if}

    {#snippet controls()}
      <div class="control-group">
        <span class="label">{t("pdf.p2iPagesLabel")}</span>
        <SegmentedControl
          segments={p2iPageModes}
          bind:selected={opts.pages}
          label={t("pdf.p2iPagesAriaLabel")}
        />
      </div>

      {#if opts.pages === "range"}
        <div class="control-group">
          <span class="label">{t("pdf.fromPageLabel")}</span>
          <input
            type="number"
            min="1"
            step="1"
            class="page-input"
            bind:value={opts.start}
            aria-label={t("pdf.fromPageLabel")}
          />
        </div>
        <div class="control-group">
          <span class="label">{t("pdf.toPageLabel")}</span>
          <input
            type="number"
            min="1"
            step="1"
            class="page-input"
            bind:value={opts.end}
            aria-label={t("pdf.toPageLabel")}
          />
        </div>
        {#if !canRasterize}
          <span class="hint">{t("pdf.endPageError")}</span>
        {/if}
      {/if}

      <div class="control-group">
        <span class="label">{t("pdf.p2iFormatLabel")}</span>
        <SegmentedControl
          segments={p2iFormatModes}
          bind:selected={$p2iFormat}
          label={t("pdf.p2iFormatLabel")}
        />
      </div>

      <div class="control-group">
        <span class="label">{t("pdf.p2iDpiLabel")}</span>
        <div class="pill-row">
          {#each p2iDpiOptions as dpi}
            <button
              class="pill"
              class:active={$p2iDpi === dpi}
              aria-pressed={$p2iDpi === dpi}
              onclick={() => p2iDpi.set(dpi as PdfRasterDpi)}
            >
              {dpi}
            </button>
          {/each}
        </div>
      </div>

      <OutputFolderControl />

      {#if $isRasterizing}
        <Button class="action-btn" onclick={cancelPdfToImages}>
          {t("pdf.p2iCancel")}
        </Button>
      {:else}
        <Button class="action-btn" disabled={!canRasterize} onclick={startRasterize}>
          {t("pdf.p2iAction")}
        </Button>
      {/if}
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }

  .pill-row {
    display: flex;
    gap: 4px;
  }

  /* Shared .pill contract (values must match ToolShell.svelte's documented
     pill classes) — PdfPage's non-optimize modes render outside ToolShell so
     the classes are re-declared locally rather than reinvented visually. */
  .pill {
    padding: 4px 11px;
    border-radius: 6px;
    border: none;
    background: var(--navy-bg);
    color: var(--text-secondary);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      background var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .pill:hover {
    background: var(--border);
  }

  .pill.active {
    background: var(--accent);
    color: var(--text-on-accent);
  }

  .p2i-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 16px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 12px;
  }

  .p2i-progress-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 13px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .p2i-progress-pct {
    font-weight: 600;
    color: var(--accent-text);
  }

  .p2i-progress-track {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-main);
    overflow: hidden;
  }

  .p2i-progress-fill {
    height: 100%;
    background: var(--accent);
    border-radius: 3px;
    transform-origin: left;
    transition: transform var(--duration-normal) var(--ease-out);
  }

  @media (prefers-reduced-motion: reduce) {
    .pill,
    .p2i-progress-fill {
      transition: none;
    }
  }

  .control-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .label {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .page-input {
    width: 72px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--bg-main);
    color: var(--text-primary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .page-input:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 1px;
  }

  .hint {
    font-size: 11px;
    color: var(--danger);
    align-self: center;
  }
</style>
