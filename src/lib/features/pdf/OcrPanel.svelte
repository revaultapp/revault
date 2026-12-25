<script lang="ts">
  import { onMount } from "svelte";
  import { ScanText } from "@lucide/svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import DownloadGate from "#lib/ui/DownloadGate.svelte";
  import { errorMessage } from "#lib/ipc/index.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import { resolvedOutputDir, revealPdfOutput } from "./pdf.ts";
  import {
    OCR_EXTENSIONS,
    OCR_RE,
    ocrModelStatus,
    ocrDownloadProgress,
    checkOcrModels,
    downloadOcrModels,
    ocrFile,
    isRecognizing,
    ocrProgress,
    ocrResult,
    ocrError,
    setOcrFile,
    clearOcr,
    recognize,
    cancelOcr,
    saveOcrText,
  } from "./ocr.ts";
  import { isLinux } from "#lib/shared/platform.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  // Feedback for the text actions; reset whenever the text changes.
  let copied = $state(false);
  let savedPath = $state<string | null>(null);
  let saveError = $state<string | null>(null);

  // Only the first visit checks: re-checking mid-download would offer the
  // download again while it is still running.
  onMount(() => {
    if ($ocrModelStatus === "checking") checkOcrModels();
  });

  function handleAdd(paths: string[]) {
    const valid = paths.filter((p) => OCR_RE.test(p));
    if (valid.length > 0) setOcrFile(valid[0]);
  }

  async function run() {
    copied = false;
    savedPath = null;
    saveError = null;
    await recognize($ocrFile?.isPdf ? $resolvedOutputDir : null);
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch (e) {
      saveError = errorMessage(e);
    }
  }

  async function save(text: string) {
    saveError = null;
    try {
      savedPath = await saveOcrText(text, $resolvedOutputDir);
    } catch (e) {
      saveError = errorMessage(e);
    }
  }
</script>

{#if $ocrModelStatus !== "ready"}
  <DownloadGate
    status={$ocrModelStatus}
    progress={$ocrDownloadProgress}
    icon={ScanText}
    ondownload={downloadOcrModels}
    oncancel={cancelOcr}
    cancelLabel={t("pdf.ocrCancel")}
    text={{
      ariaLabel: t("pdf.ocrSetupAriaLabel"),
      title: t("pdf.ocrSetupTitle"),
      line1: t("pdf.ocrSetupLine1"),
      line2: t("pdf.ocrSetupLine2"),
      trust: [t("pdf.ocrTrustPrivate"), t("pdf.ocrTrustOffline"), t("pdf.ocrTrustLanguages")],
      error: t("video.downloadErrorMessage"),
      button: t("pdf.ocrDownloadButton"),
      finePrint: t("pdf.ocrDownloadFinePrint"),
      downloadingAriaLabel: t("pdf.ocrDownloadingAriaLabel"),
      preparingTitle: t("pdf.ocrPreparingTitle"),
      preparingSubtitle: t("video.preparingSubtitle"),
    }}
  />
{:else if !$ocrFile}
  <div class="mode-empty">
    <DropZone
      kind="pdf"
      chooseLabel={t("dropZone.chooseFiles")}
      onfiles={handleAdd}
      dropTitle={t("pdf.dropTitleOcr")}
      formatTags={["PDF", "JPG", "PNG", ...(isLinux ? [] : ["HEIC"]), "WebP", "TIFF"]}
      acceptedExtensions={OCR_RE}
      filePickerName={t("pdf.ocrFilePickerName")}
      filePickerExtensions={[...OCR_EXTENSIONS]}
    />
  </div>
{:else if $ocrResult?.kind === "pdf"}
  {@const r = $ocrResult}
  <ResultCard
    title={r.outputPath.split(/[\\/]/).pop() ?? ""}
    meta="{formatBytes(r.outputSize)} · {t('pdf.ocrPagesDone', {
      done: r.ocrPages,
      total: r.pageCount,
    })}"
    onreveal={() => revealPdfOutput(r.outputPath)}
    againLabel={t("pdf.ocrAnotherAction")}
    onagain={clearOcr}
  />
{:else}
  <PdfToolView
    title={$ocrFile.name}
    sub={$ocrFile.isPdf ? t("pdf.ocrPdfHint") : t("pdf.ocrImageHint")}
    onclear={clearOcr}
    error={$ocrError ?? saveError}
  >
    {#if $isRecognizing}
      <div class="ocr-progress" role="status" aria-live="polite">
        <span>
          {$ocrProgress
            ? t("pdf.p2iProgressLabel", {
                current: $ocrProgress.current,
                total: $ocrProgress.total,
              })
            : t("pdf.ocrWorking")}
        </span>
        {#if $ocrProgress}
          <div class="ocr-progress-track">
            <div
              class="ocr-progress-fill"
              style="transform: scaleX({$ocrProgress.current / Math.max(1, $ocrProgress.total)})"
            ></div>
          </div>
        {/if}
      </div>
    {/if}

    {#if $ocrResult?.kind === "text"}
      <textarea
        class="ocr-text"
        readonly
        aria-label={t("pdf.ocrTextAriaLabel")}
        value={$ocrResult.text}></textarea>
      {#if savedPath}
        <button class="saved-link" onclick={() => revealPdfOutput(savedPath!)}>
          {t("pdf.ocrSavedTo", { name: savedPath.split(/[\\/]/).pop() ?? "" })}
        </button>
      {/if}
    {/if}

    {#snippet controls()}
      <OutputFolderControl />
      {#if $isRecognizing}
        <Button class="action-btn" onclick={cancelOcr}>{t("pdf.ocrCancel")}</Button>
      {:else if $ocrResult?.kind === "text"}
        {@const text = $ocrResult.text}
        <Button variant="ghost" onclick={() => save(text)}>{t("pdf.ocrSaveTxt")}</Button>
        <Button class="action-btn" onclick={() => copy(text)}>
          {copied ? t("pdf.ocrCopied") : t("pdf.ocrCopy")}
        </Button>
      {:else}
        <Button class="action-btn" onclick={run}>
          {$ocrFile.isPdf ? t("pdf.ocrPdfAction") : t("pdf.ocrImageAction")}
        </Button>
      {/if}
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }

  .ocr-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 16px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 12px;
    font-size: 13px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .ocr-progress-track {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-main);
    overflow: hidden;
  }

  .ocr-progress-fill {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .ocr-text {
    flex: 1;
    min-height: 160px;
    resize: none;
    padding: 14px 16px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-card);
    color: var(--text-primary);
    font: inherit;
    font-size: 14px;
    line-height: 1.6;
  }

  .ocr-text:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 1px;
  }

  .saved-link {
    align-self: flex-start;
    padding: 0;
    border: none;
    background: none;
    font-size: 12px;
    color: var(--accent-text);
    cursor: pointer;
    text-decoration: underline;
  }

  @media (prefers-reduced-motion: reduce) {
    .ocr-progress-fill {
      transition: none;
    }
  }
</style>
