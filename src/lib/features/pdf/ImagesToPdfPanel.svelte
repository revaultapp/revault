<script lang="ts">
  import { open } from "#lib/ipc/index.ts";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { IMAGE_EXTENSIONS, IMAGE_EXTENSIONS_RE } from "#lib/shared/types.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ReorderList from "./ReorderList.svelte";
  import ResultCard from "./ResultCard.svelte";
  import type { ThumbCache } from "./thumbs.svelte.ts";
  import {
    resolvedOutputDir,
    revealPdfOutput,
    imageFiles,
    isBuildingPdf,
    imagesResult,
    imagesError,
    pageSize,
    pageMargin,
    addImageFiles,
    removeImageFile,
    moveImageFile,
    clearImages,
    imagesToPdf,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Owned by PdfPage so thumbnails survive switching to another PDF mode and back. */
    thumbs: ThumbCache;
  }
  let { thumbs }: Props = $props();

  let pageSizes = $derived([
    { id: "a4", label: "A4" },
    { id: "letter", label: t("pdf.pageSizeLetter") },
    { id: "fit", label: t("pdf.pageSizeFit") },
  ] as const);

  let marginChoices = $derived([
    { id: "none", label: t("pdf.marginNone") },
    { id: "small", label: t("pdf.marginSmall") },
    { id: "big", label: t("pdf.marginBig") },
  ] as const);

  async function browseImageFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("dropZone.filePickerName"), extensions: [...IMAGE_EXTENSIONS] }],
    });
    if (selected) handleImagesAdd(Array.isArray(selected) ? selected : [selected]);
  }

  function handleImagesAdd(paths: string[]) {
    const valid = paths.filter((p) => IMAGE_EXTENSIONS_RE.test(p));
    if (valid.length > 0) addImageFiles(valid);
  }

  async function startImagesToPdf() {
    if ($imageFiles.length < 1) return;
    const fileCount = $imageFiles.length;
    await imagesToPdf($resolvedOutputDir);
    if ($imagesResult) {
      // Conversion policy: images→PDF is additive (the source images are
      // kept), so byte-level "savings" would be fake — record the operation
      // only, matching audio extraction and PDF→Images. Savings bytes are
      // reserved for genuine compression flows.
      savings.incrementOps(fileCount);
      activity.add({ type: "convert", fileCount, savedBytes: 0 });
    }
  }
</script>

{#if $imageFiles.length === 0}
  <div class="mode-empty">
    <DropZone onfiles={handleImagesAdd} dropTitle={t("pdf.dropTitleImagesToPdf")} />
  </div>
{:else if $imagesResult}
  <ResultCard
    title={$imagesResult.outputPath.split(/[\\/]/).pop() ?? ""}
    meta="{formatBytes($imagesResult.outputSize)} · {$imagesResult.pageCount === 1
      ? t('pdf.pageCountOne', { count: $imagesResult.pageCount })
      : t('pdf.pageCountOther', { count: $imagesResult.pageCount })}"
    onreveal={() => revealPdfOutput($imagesResult!.outputPath)}
    againLabel={t("pdf.imagesToPdfAnotherAction")}
    onagain={clearImages}
  />
{:else}
  <PdfToolView
    title={$imageFiles.length === 1
      ? t("pdf.imagesSelectedOne", { count: $imageFiles.length })
      : t("pdf.imagesSelectedOther", { count: $imageFiles.length })}
    sub={t("pdf.reorderImagesHint")}
    onadd={browseImageFiles}
    onclear={clearImages}
    error={$imagesError}
  >
    <ReorderList
      files={$imageFiles}
      onmove={moveImageFile}
      onremove={removeImageFile}
      thumbs={thumbs.uris}
    />
    {#snippet controls()}
      <div class="control-group">
        <span class="label">{t("pdf.pageSizeLabel")}</span>
        <SegmentedControl
          segments={pageSizes}
          bind:selected={$pageSize}
          label={t("pdf.pageSizeAriaLabel")}
        />
      </div>
      {#if $pageSize !== "fit"}
        <div class="control-group">
          <span class="label">{t("pdf.marginLabel")}</span>
          <SegmentedControl
            segments={marginChoices}
            bind:selected={$pageMargin}
            label={t("pdf.marginAriaLabel")}
          />
        </div>
      {/if}
      <OutputFolderControl />
      <Button
        class="action-btn"
        loading={$isBuildingPdf}
        disabled={$imageFiles.length < 1}
        onclick={startImagesToPdf}
      >
        {t("pdf.imagesToPdfAction")}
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
</style>
