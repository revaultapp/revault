<script lang="ts">
  import { errorMessage, open } from "#lib/ipc/index.ts";
  import { CircleCheck, CircleAlert, X, FolderOpen } from "@lucide/svelte";
  import ToolShell from "#lib/ui/ToolShell.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { recordResult } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import {
    files,
    isProcessing,
    summary,
    stripMetadata,
    compressStreams,
    compressImages,
    resolvedOutputDir,
    addFiles,
    removeFile,
    clearFiles,
    processPdfs,
    revealPdfOutput,
    PDF_SUPPORTED_EXTENSIONS,
    PDF_SUPPORTED_RE,
    type PdfFile,
  } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Owned by PdfPage so it survives switching to another PDF mode and back. */
    revealError: string;
    onprivacy: (count: number) => void;
  }
  let { revealError = $bindable(), onprivacy }: Props = $props();

  async function browseFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("pdf.filePickerName"), extensions: [...PDF_SUPPORTED_EXTENSIONS] }],
    });
    if (selected) handleAddFiles(Array.isArray(selected) ? selected : [selected]);
  }

  function handleAddFiles(paths: string[]) {
    const existing = new Set($files.map((f) => f.path));
    const newPaths = paths.filter((p) => !existing.has(p) && PDF_SUPPORTED_RE.test(p));
    addFiles(newPaths);
  }

  async function startProcess() {
    if ($files.length === 0) return;
    revealError = "";
    await processPdfs($resolvedOutputDir, $stripMetadata, $compressStreams, $compressImages);
    const doneCount = $summary.done;
    if (doneCount > 0) {
      let originalBytes = 0;
      let compressedBytes = 0;
      const savedBytes = $files.reduce((acc, f) => {
        if (f.status === "done" && f.originalSize && f.outputSize) {
          originalBytes += f.originalSize;
          compressedBytes += f.outputSize;
          return acc + Math.max(0, f.originalSize - f.outputSize);
        }
        return acc;
      }, 0);
      activity.add({ type: "compress", fileCount: doneCount, savedBytes });
      recordResult("pdf", doneCount, originalBytes, compressedBytes, savedBytes);
      if ($stripMetadata) onprivacy(doneCount);
    }
  }

  // reveal_pdf_output instead of the opener plugin's openPath, which the capability does not grant.
  async function openOutputFolder() {
    const output = $files.find((f) => f.outputPath)?.outputPath;
    if (!output) return;
    revealError = "";
    try {
      await revealPdfOutput(output);
    } catch (e) {
      revealError = errorMessage(e);
    }
  }

  let targetPct = $derived(
    $files.length === 0 ? 0 : (($summary.done + $summary.failed) / $files.length) * 100,
  );

  let headerText = $derived(
    $summary.done > 0 || $summary.failed > 0
      ? t("pdf.headerDone", { done: $summary.done, total: $files.length }) +
          ($summary.failed > 0 ? t("common.failedSuffix", { count: $summary.failed }) : "")
      : $files.length === 1
        ? t("pdf.pdfsSelectedOne", { count: $files.length })
        : t("pdf.pdfsSelectedOther", { count: $files.length }),
  );

  function sizeDelta(file: PdfFile): string {
    const orig = file.originalSize;
    const out = file.outputSize;
    if (!orig || !out) return "";
    const pct = Math.round(((orig - out) / orig) * 100);
    if (pct > 0)
      return t("pdf.sizeDeltaSmaller", { orig: formatBytes(orig), out: formatBytes(out), pct });
    if (pct < 0)
      return t("pdf.sizeDeltaLarger", {
        orig: formatBytes(orig),
        out: formatBytes(out),
        pct: Math.abs(pct),
      });
    return t("pdf.sizeDeltaNoChange", { orig: formatBytes(orig), out: formatBytes(out) });
  }
</script>

<ToolShell
  files={$files}
  isProcessing={$isProcessing}
  {targetPct}
  progressLabel="{$summary.done + $summary.failed} of {$files.length} files"
  onfiles={handleAddFiles}
  onbrowse={browseFiles}
  onclear={clearFiles}
  dropZoneAcceptedExtensions={PDF_SUPPORTED_RE}
  dropZoneFilePickerName={t("pdf.filePickerName")}
  dropZoneFilePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
  dropZoneTitle={t("pdf.dropZoneTitleOptimize")}
  dropZoneFormatTags={["PDF"]}
  placeholderIcon="image"
  actionLabel={t("pdf.processAction")}
  onaction={startProcess}
  {headerText}
>
  {#snippet headerSub()}
    {#if $summary.savedBytes > 0}
      <span class="saved-total">
        {t("common.savedTotal", { amount: formatBytes($summary.savedBytes) })}
      </span>
    {/if}
    {#if $summary.done > 0}
      <button class="btn-ghost open-folder-btn" onclick={openOutputFolder}>
        {t("pdf.openOutputFolder")}
      </button>
      {#if revealError}<span class="reveal-error" role="alert">{revealError}</span>{/if}
    {/if}
  {/snippet}

  {#snippet fileDetail(file)}
    {#if file.status === "processing"}
      {t("pdf.processingLabel")}
    {:else if file.status === "error"}
      {file.error}
    {:else if file.status === "done"}
      <span class="size-delta">{sizeDelta(file)}</span>
    {:else}
      {t("pdf.readyLabel")}
    {/if}
  {/snippet}

  {#snippet fileStatus(file)}
    {#if file.status === "done"}
      <div class="done-actions">
        {#if file.outputPath}
          <button
            class="btn-icon reveal-btn"
            aria-label={t("pdf.revealAction")}
            onclick={() => revealPdfOutput(file.outputPath!)}
          >
            <FolderOpen size={16} />
          </button>
        {/if}
        <CircleCheck size={18} />
      </div>
    {:else if file.status === "error"}
      <CircleAlert size={18} />
    {:else}
      <button
        class="btn-icon"
        onclick={() => removeFile(file.path)}
        aria-label={t("common.removeFileAriaLabel", { name: file.name })}
      >
        <X size={16} />
      </button>
    {/if}
  {/snippet}

  <div class="control-group">
    <span class="label">{t("pdf.optionsLabel")}</span>
    <div class="pdf-options">
      <label>
        <ToggleSwitch bind:checked={$stripMetadata} label={t("pdf.stripMetadataLabel")} />
        {t("pdf.stripMetadataLabel")}
      </label>
      <label>
        <ToggleSwitch bind:checked={$compressStreams} label={t("pdf.compressStreamsLabel")} />
        {t("pdf.compressStreamsLabel")}
      </label>
      <label>
        <ToggleSwitch bind:checked={$compressImages} label={t("pdf.compressImagesLabel")} />
        {t("pdf.compressImagesLabel")} <span class="toggle-hint">{t("pdf.lossyHint")}</span>
      </label>
    </div>
  </div>
  <OutputFolderControl />
</ToolShell>

<style>
  .pdf-options {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pdf-options label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .size-delta {
    font-variant-numeric: tabular-nums;
  }

  .saved-total {
    font-size: 13px;
    font-weight: 500;
    color: var(--accent-text);
  }

  .open-folder-btn {
    margin-left: 8px;
    font-size: 12px;
  }

  .reveal-error {
    margin-left: 8px;
    font-size: 12px;
    color: var(--danger-text);
  }

  .toggle-hint {
    font-size: 11px;
    color: var(--text-muted);
    margin-left: 4px;
  }

  .done-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .done-actions .reveal-btn {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    transition: color var(--duration-normal) var(--ease-out);
  }

  .done-actions .reveal-btn:hover {
    color: var(--accent);
  }

  .btn-ghost {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
    transition: background var(--duration-normal) var(--ease-out);
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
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

  @media (prefers-reduced-motion: reduce) {
    .btn-ghost {
      transition: none;
    }
  }
</style>
