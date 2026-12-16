<script lang="ts">
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { savings } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import OutputList from "./OutputList.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import {
    resolvedOutputDir,
    splitFile,
    isSplitting,
    splitResults,
    splitError,
    setSplitFile,
    clearSplit,
    splitPdf,
    PDF_SUPPORTED_EXTENSIONS,
    PDF_SUPPORTED_RE,
    type SplitKind,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Owned by PdfPage so the choice survives switching to another PDF mode and back. */
    opts: { kind: SplitKind; start: number; end: number };
  }
  let { opts = $bindable() }: Props = $props();

  let splitModes = $derived([
    { id: "range", label: t("pdf.splitModeRange") },
    { id: "each", label: t("pdf.splitModeEach") },
  ] as const);

  let canSplit = $derived(
    opts.kind === "each" ||
      (Number.isInteger(opts.start) &&
        Number.isInteger(opts.end) &&
        opts.start >= 1 &&
        opts.end >= opts.start),
  );

  function handleSplitAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setSplitFile(valid[0]);
  }

  async function startSplit() {
    if (!$splitFile || !canSplit) return;
    const start = opts.kind === "range" ? opts.start : undefined;
    const end = opts.kind === "range" ? opts.end : undefined;
    await splitPdf(opts.kind, start, end, $resolvedOutputDir);
    if ($splitResults.length > 0) {
      activity.add({ type: "split", fileCount: $splitResults.length, savedBytes: 0 });
      savings.incrementOps(1);
    }
  }
</script>

{#if !$splitFile}
  <div class="mode-empty">
    <DropZone
      onfiles={handleSplitAdd}
      dropTitle={t("pdf.dropTitleSplit")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $splitResults.length > 0}
  <ResultCard
    title={$splitResults.length === 1
      ? t("pdf.filesCreatedOne", { count: $splitResults.length })
      : t("pdf.filesCreatedOther", { count: $splitResults.length })}
    againLabel={t("pdf.splitAnotherAction")}
    onagain={clearSplit}
  >
    <OutputList paths={$splitResults} />
  </ResultCard>
{:else}
  <PdfToolView
    title={$splitFile.name}
    sub={t("pdf.chooseSplitHint")}
    onclear={clearSplit}
    error={$splitError}
  >
    {#snippet controls()}
      <div class="control-group">
        <span class="label">{t("pdf.modeLabel")}</span>
        <SegmentedControl
          segments={splitModes}
          bind:selected={opts.kind}
          label={t("pdf.splitModeAriaLabel")}
        />
      </div>

      {#if opts.kind === "range"}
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
        {#if !canSplit}
          <span class="hint">{t("pdf.endPageError")}</span>
        {/if}
      {/if}

      <OutputFolderControl />

      <Button class="action-btn" loading={$isSplitting} disabled={!canSplit} onclick={startSplit}>
        {t("pdf.splitAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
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
