<script lang="ts">
  import { open } from "#lib/ipc/index.ts";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { savings } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ReorderList from "./ReorderList.svelte";
  import ResultCard from "./ResultCard.svelte";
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
    PDF_SUPPORTED_EXTENSIONS,
    PDF_SUPPORTED_RE,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  async function browseMergeFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("pdf.filePickerName"), extensions: [...PDF_SUPPORTED_EXTENSIONS] }],
    });
    if (selected) handleMergeAdd(Array.isArray(selected) ? selected : [selected]);
  }

  function handleMergeAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) addMergeFiles(valid);
  }

  async function startMerge() {
    if ($mergeFiles.length < 2) return;
    const fileCount = $mergeFiles.length;
    await mergePdfs($resolvedOutputDir);
    if ($mergeResult) {
      activity.add({ type: "merge", fileCount, savedBytes: 0 });
      savings.incrementOps(fileCount);
    }
  }
</script>

{#if $mergeFiles.length === 0}
  <div class="mode-empty">
    <DropZone
      kind="pdf"
      chooseLabel={t("dropZone.chooseFiles")}
      onfiles={handleMergeAdd}
      dropTitle={t("pdf.dropTitleMerge")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $mergeResult}
  <ResultCard
    title={$mergeResult.outputPath.split(/[\\/]/).pop() ?? ""}
    meta="{formatBytes($mergeResult.outputSize)} · {$mergeResult.pageCount === 1
      ? t('pdf.pageCountOne', { count: $mergeResult.pageCount })
      : t('pdf.pageCountOther', { count: $mergeResult.pageCount })}"
    onreveal={() => revealPdfOutput($mergeResult!.outputPath)}
    againLabel={t("pdf.mergeMoreAction")}
    onagain={clearMerge}
  />
{:else}
  <PdfToolView
    title={$mergeFiles.length === 1
      ? t("pdf.pdfsToMergeOne", { count: $mergeFiles.length })
      : t("pdf.pdfsToMergeOther", { count: $mergeFiles.length })}
    sub={$mergeFiles.length === 1 ? t("pdf.addMoreToMergeHint") : t("pdf.reorderMergeHint")}
    onadd={browseMergeFiles}
    onclear={clearMerge}
    error={$mergeError}
  >
    <ReorderList files={$mergeFiles} onmove={moveMergeFile} onremove={removeMergeFile} />
    {#snippet controls()}
      <OutputFolderControl />
      <Button
        class="action-btn"
        loading={$isMerging}
        disabled={$mergeFiles.length < 2}
        onclick={startMerge}
      >
        {t("pdf.mergeAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }
</style>
