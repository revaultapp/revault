<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import FileCard from "./FileCard.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PageGrid from "./PageGrid.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import RangeFields, { readRange } from "./RangeFields.svelte";
  import Tell from "./Tell.svelte";
  import WrittenFiles from "./WrittenFiles.svelte";
  import { browse, plural, whereIs } from "./modes.ts";
  import { p2iOpts as opts } from "./opts.svelte.ts";
  import { PdfPages } from "./pages.svelte.ts";
  import type { ThumbCache } from "./thumbs.svelte.ts";
  import {
    resolvedOutputDir,
    revealPdfOutput,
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
  } from "./pdf.ts";

  interface Props {
    thumbs: ThumbCache;
  }
  let { thumbs }: Props = $props();

  const pages = new PdfPages(
    () => $p2iFile?.path,
    () => $isRasterizing,
  );
  let range = $derived(readRange(opts, pages.count));

  // Back here during a job, the engine does not say how many pages there are until it ends. The
  // sheets go by the job's own count: what was typed may be any number.
  let underWay = $derived.by(() => {
    if (!$isRasterizing) return 0;
    const from = opts.pages === "range" ? (opts.start ?? 1) : 1;
    return Array.from({ length: $p2iProgress?.total ?? 0 }, (_, i) => ({
      page: from + i,
      rotate: 0,
    }));
  });

  let which = $derived([
    { id: "all", label: t("pdf.p2iPagesAll") },
    { id: "range", label: t("pdf.splitModeRange") },
  ] as const);
  const formats = [
    { id: "jpg", label: "JPG" },
    { id: "png", label: "PNG" },
  ];
  let resolutions = $derived([
    { value: "150", label: t("pdf.dpiNormal"), hint: t("pdf.dpiNormalHint") },
    { value: "300", label: t("pdf.dpiPrint"), hint: t("pdf.dpiPrintHint") },
  ]);

  function take([path]: string[]) {
    if (!path) return;
    setP2iFile(path);
    opts.start = 1;
    opts.end = null;
  }

  async function start() {
    // Reset the thumbnail cache so a fresh run never shows stale thumbnails
    // and the cache doesn't grow across "convert another" cycles.
    thumbs.reset();
    const [from, to] = (opts.pages === "range" && range) || [];
    await pdfToImages(opts.pages, from, to, $resolvedOutputDir);
  }

  let go = $derived.by<Go | undefined>(() => {
    if (!$p2iFile) return undefined;
    if ($p2iResults.length > 0)
      return {
        title: t("pdf.done"),
        headline: t("pdf.p2iDone"),
        note: t("pdf.originalIntact"),
        stage: "done",
        again: { label: t("pdf.otherPdf"), onclick: clearP2i },
        main: { label: t("common.showFiles"), onclick: () => revealPdfOutput($p2iResults[0]) },
      };
    if ($isRasterizing)
      return {
        title: t("pdf.p2iWorking"),
        ...($p2iProgress
          ? {
              figure: String($p2iProgress.current),
              unit: t("pdf.ofTotal", { total: $p2iProgress.total }),
              detail: t("pdf.pagesReady"),
              part: $p2iProgress.current / Math.max(1, $p2iProgress.total),
            }
          : { headline: t("pdf.p2iLead"), part: null }),
        note: t("pdf.cancelNote"),
        stage: "working",
        main: { label: t("common.cancel"), onclick: cancelPdfToImages },
      };
    return {
      title: t("pdf.modePdfToImages"),
      headline: t("pdf.p2iLead"),
      note: t("pdf.originalKept"),
      main: {
        label: t("pdf.p2iAction"),
        onclick: start,
        disabled: opts.pages === "range" && !range,
      },
    };
  });
</script>

<PdfTool mode="pdfToImages" onfiles={take} {go} error={$p2iError ?? pages.error}>
  {#if $p2iResults.length > 0}
    <WrittenFiles
      title={plural("imagesCreated", $p2iResults.length)}
      from={$p2iFile!.name}
      paths={$p2iResults}
      thumbs={thumbs.uris}
    />
  {:else if $p2iFile}
    <FileCard title={$p2iFile.name} sub={t("pdf.p2iHint")}>
      {#snippet actions()}
        {#if !$isRasterizing}
          <Button variant="ghost" onclick={async () => take(await browse("pdfToImages"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <PageGrid
        pages={pages.count || underWay}
        thumbs={pages.thumbs}
        loading={!pages.count && !pages.error && !$isRasterizing}
        within={(opts.pages === "range" && range) || undefined}
      />
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $p2iResults.length > 0}
      <Tell
        title={plural("where", $p2iResults.length)}
        text={whereIs($p2iResults[0], $p2iFile!.path)}
      />
    {:else}
      <div class="cards" inert={$isRasterizing}>
        <Card title={t("pdf.p2iPagesLabel")}>
          <SegmentedControl
            segments={which}
            bind:selected={opts.pages}
            label={t("pdf.p2iPagesLabel")}
          />
          {#if $p2iFile && opts.pages === "range"}
            <RangeFields range={opts} count={pages.count} />
          {/if}
        </Card>
        <Card title={t("pdf.p2iFormatLabel")}>
          <SegmentedControl
            segments={formats}
            bind:selected={$p2iFormat}
            label={t("pdf.p2iFormatLabel")}
          />
        </Card>
        <Card grow>
          <ChoiceGroup
            label={t("pdf.p2iDpiLabel")}
            options={resolutions}
            value={String($p2iDpi)}
            onchange={(dpi) => ($p2iDpi = dpi === "300" ? 300 : 150)}
          />
        </Card>
      </div>
    {/if}
  {/snippet}
</PdfTool>

<style>
  /* Only to stop them all at once: the column lays them out. */
  .cards {
    display: contents;
  }
</style>
