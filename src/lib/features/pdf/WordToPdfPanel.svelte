<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import FileCard from "./FileCard.svelte";
  import NewPdf from "./NewPdf.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, newPdfFigures, whereIs } from "./modes.ts";
  import {
    resolvedOutputDir,
    revealPdfOutput,
    wordFile,
    isConvertingWord,
    wordResult,
    wordError,
    setWordFile,
    clearWord,
    wordToPdf,
  } from "./pdf.ts";

  function take([path]: string[]) {
    if (path) setWordFile(path);
  }

  async function start() {
    await wordToPdf($resolvedOutputDir);
    if ($wordResult) {
      // Additive conversion (the .docx is kept): record the operation only,
      // like Images → PDF.
      savings.incrementOps(1);
      activity.add({ type: "convert", fileCount: 1, savedBytes: 0 });
    }
  }

  let go = $derived.by<Go | undefined>(() => {
    const result = $wordResult;
    if (!$wordFile) return undefined;
    if (result)
      return {
        title: t("pdf.pdfReady"),
        ...newPdfFigures(result),
        note: t("pdf.wordKept"),
        stage: "done",
        again: { label: t("pdf.wordToPdfAnother"), onclick: clearWord },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(result.outputPath) },
      };
    if ($isConvertingWord)
      return {
        title: t("pdf.creatingPdf"),
        headline: t("pdf.wordLead"),
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeWordToPdf"),
      headline: t("pdf.wordLead"),
      note: t("pdf.wordKept"),
      main: { label: t("pdf.wordToPdfAction"), onclick: start },
    };
  });
</script>

<PdfTool mode="wordToPdf" onfiles={take} {go} error={$wordError}>
  {#if $wordFile && $wordResult}
    <NewPdf title={$wordFile.name} path={$wordResult.outputPath} count={$wordResult.pageCount} />
  {:else if $wordFile}
    <FileCard title={$wordFile.name} sub={t("pdf.wordSub")}>
      {#snippet actions()}
        {#if !$isConvertingWord}
          <Button variant="ghost" onclick={async () => take(await browse("wordToPdf"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <div class="well solo"><span class="blank"></span></div>
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $wordFile && $wordResult}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($wordResult.outputPath, $wordFile.path)}
        path={baseName($wordResult.outputPath)}
      />
    {:else}
      <Tell title={t("pdf.wordVaryTitle")} text={t("pdf.wordVaryText")} />
      {#if $wordFile}
        <Tell
          title={t("pdf.nameTitle")}
          text={t("pdf.wordNameText")}
          path={$wordFile.name.replace(/\.docx$/i, ".pdf")}
        />
      {/if}
    {/if}
  {/snippet}
</PdfTool>

<style>
  .solo {
    display: flex;
    flex: 1;
    justify-content: center;
    min-height: 0;
    padding: 14px;
  }

  .blank {
    aspect-ratio: 210 / 297;
    height: 100%;
    border-radius: 7px;
    background: linear-gradient(160deg, #fff, #eef4f1);
    box-shadow:
      0 0 0 0.5px rgba(11, 21, 18, 0.24),
      0 6px 12px -8px rgba(11, 21, 18, 0.4);
  }

  :global([data-theme="dark"]) .blank {
    background: linear-gradient(160deg, #c3cec8, #aab8b1);
  }
</style>
