<script lang="ts">
  import Card from "#lib/ui/Card.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import NewPdf from "./NewPdf.svelte";
  import OrderedList from "./OrderedList.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, newPdfFigures, plural, whereIs } from "./modes.ts";
  import {
    resolvedOutputDir,
    revealPdfOutput,
    mergeFiles,
    isMerging,
    mergeResult,
    mergeError,
    addMergeFiles,
    removeMergeFile,
    moveMergeFile,
    clearMerge,
    mergePdfs,
  } from "./pdf.ts";

  async function start() {
    const fileCount = $mergeFiles.length;
    await mergePdfs($resolvedOutputDir);
    if ($mergeResult) {
      activity.add({ type: "merge", fileCount, savedBytes: 0 });
      savings.incrementOps(fileCount);
    }
  }

  let go = $derived.by<Go | undefined>(() => {
    const count = $mergeFiles.length;
    const result = $mergeResult;
    if (count === 0) return undefined;
    if (result)
      return {
        title: t("pdf.pdfReady"),
        ...newPdfFigures(result),
        note: t("pdf.originalsIntact"),
        stage: "done",
        again: { label: t("pdf.mergeAgain"), onclick: clearMerge },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(result.outputPath) },
      };
    const lead = plural("mergeLead", count);
    if ($isMerging)
      return {
        title: t("pdf.merging"),
        headline: lead,
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeMerge"),
      headline: lead,
      note: t("pdf.originalsKept"),
      main: { label: plural("mergeAction", count), onclick: start, disabled: count < 2 },
    };
  });
</script>

{#snippet alone()}
  <Notice>
    {t("pdf.addMoreToMergeHint")}
  </Notice>
{/snippet}

<PdfTool mode="merge" onfiles={addMergeFiles} {go} error={$mergeError}>
  {#if $mergeResult}
    <NewPdf
      title={baseName($mergeResult.outputPath)}
      path={$mergeResult.outputPath}
      count={$mergeResult.pageCount}
    />
  {:else}
    <OrderedList
      title={plural("pdfs", $mergeFiles.length)}
      files={$mergeFiles}
      busy={$isMerging}
      onadd={async () => addMergeFiles(await browse("merge"))}
      onclear={clearMerge}
      onmove={moveMergeFile}
      onremove={removeMergeFile}
      notice={$mergeFiles.length === 1 ? alone : undefined}
    />
  {/if}

  {#snippet settings()}
    {#if $mergeResult}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($mergeResult.outputPath, $mergeFiles[0].path)}
      />
    {:else if $mergeFiles.length > 0}
      <Tell
        title={t("pdf.nameTitle")}
        text="{t('pdf.nameText')} {t('pdf.ifTaken')}"
        path={$mergeFiles[0].name.replace(/\.pdf$/i, "_merged.pdf")}
      />
      <Card title={t("pdf.orderTitle")} hint={t("pdf.orderText")} />
    {:else}
      <Tell title={t("pdf.apartTitle")} text={t("pdf.apartText")} />
    {/if}
  {/snippet}
</PdfTool>
