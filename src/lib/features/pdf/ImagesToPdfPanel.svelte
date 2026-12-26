<script lang="ts">
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { IMAGE_FORMATS } from "#lib/shared/types.ts";
  import NewPdf from "./NewPdf.svelte";
  import OrderedList from "./OrderedList.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, newPdfFigures, plural, whereIs } from "./modes.ts";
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

  interface Props {
    /** Owned by PdfPage so thumbnails survive switching to another PDF mode and back. */
    thumbs: ThumbCache;
  }
  let { thumbs }: Props = $props();

  let sizes = $derived([
    { value: "a4" as const, label: "A4", hint: t("pdf.pageSizeA4Hint") },
    { value: "letter" as const, label: t("pdf.pageSizeLetter"), hint: t("pdf.pageSizeLetterHint") },
    { value: "fit" as const, label: t("pdf.pageSizeFit"), hint: t("pdf.pageSizeFitHint") },
  ]);
  let margins = $derived([
    { id: "none", label: t("pdf.marginNone") },
    { id: "small", label: t("pdf.marginSmall") },
    { id: "big", label: t("pdf.marginBig") },
  ] as const);

  async function start() {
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

  let go = $derived.by<Go | undefined>(() => {
    const result = $imagesResult;
    if ($imageFiles.length === 0) return undefined;
    if (result)
      return {
        title: t("pdf.pdfReady"),
        ...newPdfFigures(result),
        note: t("pdf.imagesKept"),
        stage: "done",
        again: { label: t("pdf.imagesToPdfAnother"), onclick: clearImages },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(result.outputPath) },
      };
    if ($isBuildingPdf)
      return {
        title: t("pdf.creatingPdf"),
        headline: t("pdf.imagesLead"),
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.imagesTitle"),
      headline: t("pdf.imagesLead"),
      note: t("pdf.imagesKept"),
      main: { label: t("pdf.imagesToPdfAction"), onclick: start },
    };
  });
</script>

<PdfTool
  mode="imagesToPdf"
  onfiles={addImageFiles}
  {go}
  error={$imagesError}
  facts={[[t("pdf.worksWith"), IMAGE_FORMATS.join(", ")]]}
>
  {#if $imagesResult}
    <NewPdf
      title={baseName($imagesResult.outputPath)}
      path={$imagesResult.outputPath}
      count={$imagesResult.pageCount}
    />
  {:else}
    <OrderedList
      title={plural("images", $imageFiles.length)}
      files={$imageFiles}
      busy={$isBuildingPdf}
      thumbs={thumbs.uris}
      onadd={async () => addImageFiles(await browse("imagesToPdf"))}
      onclear={clearImages}
      onmove={moveImageFile}
      onremove={removeImageFile}
    />
  {/if}

  {#snippet settings()}
    {#if $imagesResult}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($imagesResult.outputPath, $imageFiles[0].path)}
      />
    {:else}
      <Card grow>
        <ChoiceGroup
          label={t("pdf.pageSizeLabel")}
          options={sizes}
          value={$pageSize}
          onchange={(size) => ($pageSize = size)}
        />
      </Card>
      {#if $pageSize !== "fit"}
        <Card title={t("pdf.marginLabel")}>
          <SegmentedControl
            segments={margins}
            bind:selected={$pageMargin}
            label={t("pdf.marginLabel")}
          />
        </Card>
      {/if}
    {/if}
  {/snippet}
</PdfTool>
