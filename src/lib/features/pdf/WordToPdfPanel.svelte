<script lang="ts">
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { savings } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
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
    WORD_SUPPORTED_EXTENSIONS,
    WORD_SUPPORTED_RE,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  function handleWordAdd(paths: string[]) {
    const valid = paths.filter((p) => WORD_SUPPORTED_RE.test(p));
    if (valid.length > 0) setWordFile(valid[0]);
  }

  async function startWordToPdf() {
    await wordToPdf($resolvedOutputDir);
    if ($wordResult) {
      // Additive conversion (the .docx is kept): record the operation only,
      // like Images → PDF.
      savings.incrementOps(1);
      activity.add({ type: "convert", fileCount: 1, savedBytes: 0 });
    }
  }
</script>

{#if !$wordFile}
  <div class="mode-empty">
    <DropZone
      kind="pdf"
      chooseLabel={t("dropZone.chooseFiles")}
      onfiles={handleWordAdd}
      dropTitle={t("pdf.dropTitleWordToPdf")}
      formatTags={["DOCX"]}
      acceptedExtensions={WORD_SUPPORTED_RE}
      filePickerName={t("pdf.wordFilePickerName")}
      filePickerExtensions={[...WORD_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $wordResult}
  <ResultCard
    title={$wordResult.outputPath.split(/[\\/]/).pop() ?? ""}
    meta="{formatBytes($wordResult.outputSize)} · {$wordResult.pageCount === 1
      ? t('pdf.pageCountOne', { count: $wordResult.pageCount })
      : t('pdf.pageCountOther', { count: $wordResult.pageCount })}"
    onreveal={() => revealPdfOutput($wordResult!.outputPath)}
    againLabel={t("pdf.wordToPdfAnotherAction")}
    onagain={clearWord}
  />
{:else}
  <PdfToolView
    title={$wordFile.name}
    sub={t("pdf.wordToPdfHint")}
    onclear={clearWord}
    error={$wordError}
  >
    {#snippet controls()}
      <OutputFolderControl />
      <Button class="action-btn" loading={$isConvertingWord} onclick={startWordToPdf}>
        {t("pdf.wordToPdfAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }
</style>
