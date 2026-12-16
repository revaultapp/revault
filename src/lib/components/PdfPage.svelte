<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { invoke } from "@tauri-apps/api/core";
  import {
    CircleCheck,
    CircleAlert,
    X,
    FolderOpen,
    Trash2,
    Minimize2,
    Combine,
    Scissors,
    ArrowUp,
    ArrowDown,
    FileText,
    Images,
    Image as ImageIcon,
    FileImage,
  } from "@lucide/svelte";
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import ToolShell from "./ToolShell.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";
  import SegmentedControl from "./SegmentedControl.svelte";
  import DropZone from "./DropZone.svelte";
  import Button from "./Button.svelte";
  import PrivacyToast from "./PrivacyToast.svelte";
  import { browseOutputDir, formatBytes, runWithConcurrency } from "#lib/utils.ts";
  import { activity } from "#lib/stores/activity.ts";
  import { history } from "#lib/stores/history.ts";
  import { savings } from "#lib/stores/savings.ts";
  import { IMAGE_EXTENSIONS, IMAGE_EXTENSIONS_RE } from "#lib/types.ts";
  import {
    files,
    isProcessing,
    summary,
    outputDir,
    stripMetadata,
    compressStreams,
    compressImages,
    resolvedOutputDir,
    addFiles,
    removeFile,
    clearFiles,
    processPdfs,
    revealPdfOutput,
    type PdfFile,
    mergeFiles,
    isMerging,
    mergeResult,
    mergeError,
    addMergeFiles,
    removeMergeFile,
    moveMergeFile,
    clearMerge,
    mergePdfs,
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
    splitFile,
    isSplitting,
    splitResults,
    splitError,
    setSplitFile,
    clearSplit,
    splitPdf,
    type SplitKind,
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
    type PdfPagesMode,
    type PdfRasterFormat,
    type PdfRasterDpi,
  } from "#lib/stores/pdf.ts";
  import { t } from "#lib/stores/locale.svelte.ts";

  let showToast = $state(false);
  let toastMessage = $state("");
  let toastTimer: ReturnType<typeof setTimeout>;

  const PDF_SUPPORTED_EXTENSIONS = ["pdf"] as const;
  const PDF_SUPPORTED_RE = /\.pdf$/i;

  let modes = $derived([
    { id: "optimize", label: t("pdf.modeOptimize"), icon: Minimize2 },
    { id: "merge", label: t("pdf.modeMerge"), icon: Combine },
    { id: "split", label: t("pdf.modeSplit"), icon: Scissors },
    { id: "imagesToPdf", label: t("pdf.modeImagesToPdf"), icon: Images },
    { id: "pdfToImages", label: t("pdf.modePdfToImages"), icon: FileImage },
  ] as const);

  let mode = $state<"optimize" | "merge" | "split" | "imagesToPdf" | "pdfToImages">("optimize");

  const rm = $derived(prefersReducedMotion.current);

  async function handleBrowseOutputDir() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }

  // --- Optimize (unchanged) ---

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

  function showPrivacyToast(count: number) {
    toastMessage =
      count === 1
        ? t("pdf.metadataRemovedOne", { count })
        : t("pdf.metadataRemovedOther", { count });
    showToast = true;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      showToast = false;
    }, 3000);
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
      history.recordSavings("pdf", originalBytes, compressedBytes);
      // PDF Optimize is a real compression flow — it must feed the same
      // all-time savings store the Dashboard headline KPIs and the Sidebar
      // badge read from (history above only covers the monthly charts).
      savings.incrementOps(doneCount);
      savings.addOriginalBytes(originalBytes);
      savings.addCompressedBytes(compressedBytes);
      if (savedBytes > 0) savings.add(savedBytes);
      if ($stripMetadata) showPrivacyToast(doneCount);
    }
  }

  let revealError = $state("");

  // reveal_pdf_output instead of the opener plugin's openPath, which the capability does not grant.
  async function openOutputFolder() {
    const output = $files.find((f) => f.outputPath)?.outputPath;
    if (!output) return;
    revealError = "";
    try {
      await revealPdfOutput(output);
    } catch (e) {
      revealError = String(e);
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

  // --- Merge ---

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

  // --- Images → PDF ---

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

  let imageThumbs = $state<Record<string, string>>({});
  const requestedThumbs = new Set<string>();
  $effect(() => {
    const pending = $imageFiles.map((f) => f.path).filter((path) => !requestedThumbs.has(path));
    for (const path of pending) requestedThumbs.add(path);
    runWithConcurrency(pending, (path) =>
      invoke<string>("generate_thumbnail", { path }).then(
        (uri) => {
          imageThumbs[path] = uri;
        },
        () => {},
      ),
    );
  });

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

  // --- Split ---

  let splitModes = $derived([
    { id: "range", label: t("pdf.splitModeRange") },
    { id: "each", label: t("pdf.splitModeEach") },
  ] as const);

  let splitModeChoice = $state<SplitKind>("range");
  let rangeStart = $state(1);
  let rangeEnd = $state(1);

  let canSplit = $derived(
    splitModeChoice === "each" ||
      (Number.isInteger(rangeStart) &&
        Number.isInteger(rangeEnd) &&
        rangeStart >= 1 &&
        rangeEnd >= rangeStart),
  );

  function handleSplitAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setSplitFile(valid[0]);
  }

  async function startSplit() {
    if (!$splitFile || !canSplit) return;
    const start = splitModeChoice === "range" ? rangeStart : undefined;
    const end = splitModeChoice === "range" ? rangeEnd : undefined;
    await splitPdf(splitModeChoice, start, end, $resolvedOutputDir);
    if ($splitResults.length > 0) {
      activity.add({ type: "split", fileCount: $splitResults.length, savedBytes: 0 });
      savings.incrementOps(1);
    }
  }

  // --- PDF → Images ---

  let p2iPageModes = $derived([
    { id: "all", label: t("pdf.p2iPagesAll") },
    { id: "range", label: t("pdf.p2iPagesRange") },
  ] as const);

  let p2iFormatModes = $derived([
    { id: "jpg", label: "JPG" },
    { id: "png", label: "PNG" },
  ] as const);

  const p2iDpiOptions = [150, 300] as const;

  let p2iPagesChoice = $state<PdfPagesMode>("all");
  let p2iRangeStart = $state(1);
  let p2iRangeEnd = $state(1);

  let canRasterize = $derived(
    p2iPagesChoice === "all" ||
      (Number.isInteger(p2iRangeStart) &&
        Number.isInteger(p2iRangeEnd) &&
        p2iRangeStart >= 1 &&
        p2iRangeEnd >= p2iRangeStart),
  );

  // Lazily fetch a thumbnail for each rasterized output image.
  let p2iThumbs = $state<Record<string, string>>({});
  const requestedP2iThumbs = new Set<string>();
  $effect(() => {
    const pending = $p2iResults.filter((path) => !requestedP2iThumbs.has(path));
    for (const path of pending) requestedP2iThumbs.add(path);
    runWithConcurrency(pending, (path) =>
      invoke<string>("generate_thumbnail", { path }).then(
        (uri) => {
          p2iThumbs[path] = uri;
        },
        () => {},
      ),
    );
  });

  function handleP2iAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setP2iFile(valid[0]);
  }

  async function startRasterize() {
    if (!$p2iFile || !canRasterize) return;
    // Reset the per-mount thumbnail cache so a fresh run never shows stale
    // thumbnails and the cache doesn't grow across "convert another" cycles.
    p2iThumbs = {};
    requestedP2iThumbs.clear();
    const start = p2iPagesChoice === "range" ? p2iRangeStart : undefined;
    const end = p2iPagesChoice === "range" ? p2iRangeEnd : undefined;
    await pdfToImages(p2iPagesChoice, start, end, $resolvedOutputDir);
  }
</script>

<div class="pdf-page">
  <div class="mode-header">
    <SegmentedControl segments={modes} bind:selected={mode} label={t("pdf.modeAriaLabel")} />
  </div>

  <div class="mode-content">
    {#if mode === "optimize"}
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
        <div class="control-group">
          <span class="label">{t("common.outputLabel")}</span>
          <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
            <FolderOpen size={14} />
            {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
          </button>
        </div>
      </ToolShell>
    {:else if mode === "merge"}
      {#if $mergeFiles.length === 0}
        <div class="mode-empty">
          <DropZone
            onfiles={handleMergeAdd}
            dropTitle={t("pdf.dropTitleMerge")}
            formatTags={["PDF"]}
            acceptedExtensions={PDF_SUPPORTED_RE}
            filePickerName={t("pdf.filePickerName")}
            filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
          />
        </div>
      {:else if $mergeResult}
        <div class="result-view">
          <div class="result-card" role="status" aria-live="polite">
            <CircleCheck size={28} color="var(--accent)" />
            <span class="result-name">{$mergeResult.outputPath.split(/[\\/]/).pop()}</span>
            <span class="result-meta">
              {formatBytes($mergeResult.outputSize)} · {$mergeResult.pageCount === 1
                ? t("pdf.pageCountOne", { count: $mergeResult.pageCount })
                : t("pdf.pageCountOther", { count: $mergeResult.pageCount })}
            </span>
            <div class="result-actions">
              <button
                class="btn-primary-sm"
                onclick={() => revealPdfOutput($mergeResult!.outputPath)}
              >
                <FolderOpen size={14} />
                {t("pdf.revealAction")}
              </button>
              <button class="btn-ghost" onclick={clearMerge}>{t("pdf.mergeMoreAction")}</button>
            </div>
          </div>
        </div>
      {:else}
        <div class="tool-view">
          <div class="header">
            <div class="header-left">
              <h2>
                {$mergeFiles.length === 1
                  ? t("pdf.pdfsToMergeOne", { count: $mergeFiles.length })
                  : t("pdf.pdfsToMergeOther", { count: $mergeFiles.length })}
              </h2>
              <span class="sub">
                {$mergeFiles.length === 1 ? t("pdf.addMoreToMergeHint") : t("pdf.reorderMergeHint")}
              </span>
            </div>
            <div class="header-actions">
              <button class="btn-ghost" onclick={browseMergeFiles}>{t("pdf.addMoreAction")}</button>
              <button class="btn-ghost danger" onclick={clearMerge}>
                <Trash2 size={14} />
                {t("pdf.clearAction")}
              </button>
            </div>
          </div>

          {#if $mergeError}
            <div class="error-card" role="alert">
              <CircleAlert size={14} />
              <span>{$mergeError}</span>
            </div>
          {/if}

          <div class="merge-list">
            {#each $mergeFiles as file, i (file.path)}
              <div
                class="merge-row"
                in:fly={{
                  y: 8,
                  opacity: 0,
                  duration: rm ? 0 : 220,
                  delay: rm ? 0 : Math.min(i, 9) * 40,
                  easing: cubicOut,
                }}
              >
                <span class="merge-index">{i + 1}</span>
                <FileText size={16} class="merge-file-icon" />
                <span class="merge-name">{file.name}</span>
                <div class="merge-actions">
                  <button
                    class="btn-icon"
                    disabled={i === 0}
                    onclick={() => moveMergeFile(file.path, -1)}
                    aria-label={t("pdf.moveUpAriaLabel", { name: file.name })}
                  >
                    <ArrowUp size={14} />
                  </button>
                  <button
                    class="btn-icon"
                    disabled={i === $mergeFiles.length - 1}
                    onclick={() => moveMergeFile(file.path, 1)}
                    aria-label={t("pdf.moveDownAriaLabel", { name: file.name })}
                  >
                    <ArrowDown size={14} />
                  </button>
                  <button
                    class="btn-icon"
                    onclick={() => removeMergeFile(file.path)}
                    aria-label={t("pdf.removeFileAriaLabel", { name: file.name })}
                  >
                    <X size={14} />
                  </button>
                </div>
              </div>
            {/each}
          </div>

          <div class="controls">
            <div class="control-group">
              <span class="label">{t("common.outputLabel")}</span>
              <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
                <FolderOpen size={14} />
                {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
              </button>
            </div>
            <Button
              class="action-btn"
              loading={$isMerging}
              disabled={$mergeFiles.length < 2}
              onclick={startMerge}
            >
              {t("pdf.mergeAction")}
            </Button>
          </div>
        </div>
      {/if}
    {:else if mode === "imagesToPdf"}
      {#if $imageFiles.length === 0}
        <div class="mode-empty">
          <DropZone onfiles={handleImagesAdd} dropTitle={t("pdf.dropTitleImagesToPdf")} />
        </div>
      {:else if $imagesResult}
        <div class="result-view">
          <div class="result-card" role="status" aria-live="polite">
            <CircleCheck size={28} color="var(--accent)" />
            <span class="result-name">{$imagesResult.outputPath.split(/[\\/]/).pop()}</span>
            <span class="result-meta">
              {formatBytes($imagesResult.outputSize)} · {$imagesResult.pageCount === 1
                ? t("pdf.pageCountOne", { count: $imagesResult.pageCount })
                : t("pdf.pageCountOther", { count: $imagesResult.pageCount })}
            </span>
            <div class="result-actions">
              <button
                class="btn-primary-sm"
                onclick={() => revealPdfOutput($imagesResult!.outputPath)}
              >
                <FolderOpen size={14} />
                {t("pdf.revealAction")}
              </button>
              <button class="btn-ghost" onclick={clearImages}>
                {t("pdf.imagesToPdfAnotherAction")}
              </button>
            </div>
          </div>
        </div>
      {:else}
        <div class="tool-view">
          <div class="header">
            <div class="header-left">
              <h2>
                {$imageFiles.length === 1
                  ? t("pdf.imagesSelectedOne", { count: $imageFiles.length })
                  : t("pdf.imagesSelectedOther", { count: $imageFiles.length })}
              </h2>
              <span class="sub">{t("pdf.reorderImagesHint")}</span>
            </div>
            <div class="header-actions">
              <button class="btn-ghost" onclick={browseImageFiles}>{t("pdf.addMoreAction")}</button>
              <button class="btn-ghost danger" onclick={clearImages}>
                <Trash2 size={14} />
                {t("pdf.clearAction")}
              </button>
            </div>
          </div>

          {#if $imagesError}
            <div class="error-card" role="alert">
              <CircleAlert size={14} />
              <span>{$imagesError}</span>
            </div>
          {/if}

          <div class="merge-list">
            {#each $imageFiles as file, i (file.path)}
              <div
                class="merge-row"
                in:fly={{
                  y: 8,
                  opacity: 0,
                  duration: rm ? 0 : 220,
                  delay: rm ? 0 : Math.min(i, 9) * 40,
                  easing: cubicOut,
                }}
              >
                <span class="merge-index">{i + 1}</span>
                {#if imageThumbs[file.path]}
                  <img class="page-thumb" src={imageThumbs[file.path]} alt="" />
                {:else}
                  <div class="page-thumb page-thumb-placeholder"><ImageIcon size={16} /></div>
                {/if}
                <span class="merge-name">{file.name}</span>
                <div class="merge-actions">
                  <button
                    class="btn-icon"
                    disabled={i === 0}
                    onclick={() => moveImageFile(file.path, -1)}
                    aria-label={t("pdf.moveUpAriaLabel", { name: file.name })}
                  >
                    <ArrowUp size={14} />
                  </button>
                  <button
                    class="btn-icon"
                    disabled={i === $imageFiles.length - 1}
                    onclick={() => moveImageFile(file.path, 1)}
                    aria-label={t("pdf.moveDownAriaLabel", { name: file.name })}
                  >
                    <ArrowDown size={14} />
                  </button>
                  <button
                    class="btn-icon"
                    onclick={() => removeImageFile(file.path)}
                    aria-label={t("pdf.removeFileAriaLabel", { name: file.name })}
                  >
                    <X size={14} />
                  </button>
                </div>
              </div>
            {/each}
          </div>

          <div class="controls">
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
            <div class="control-group">
              <span class="label">{t("common.outputLabel")}</span>
              <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
                <FolderOpen size={14} />
                {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
              </button>
            </div>
            <Button
              class="action-btn"
              loading={$isBuildingPdf}
              disabled={$imageFiles.length < 1}
              onclick={startImagesToPdf}
            >
              {t("pdf.imagesToPdfAction")}
            </Button>
          </div>
        </div>
      {/if}
    {:else if mode === "split"}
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
        <div class="result-view">
          <div class="result-card" role="status" aria-live="polite">
            <CircleCheck size={28} color="var(--accent)" />
            <span class="result-name">
              {$splitResults.length === 1
                ? t("pdf.filesCreatedOne", { count: $splitResults.length })
                : t("pdf.filesCreatedOther", { count: $splitResults.length })}
            </span>
            <div class="split-output-list">
              {#each $splitResults as path (path)}
                <div class="split-output-row">
                  <FileText size={14} />
                  <span class="split-output-name">{path.split(/[\\/]/).pop()}</span>
                  <button
                    class="btn-icon reveal-btn"
                    aria-label={t("pdf.revealNamedAriaLabel", {
                      name: path.split(/[\\/]/).pop() ?? "",
                    })}
                    onclick={() => revealPdfOutput(path)}
                  >
                    <FolderOpen size={14} />
                  </button>
                </div>
              {/each}
            </div>
            <div class="result-actions">
              <button class="btn-ghost" onclick={clearSplit}>{t("pdf.splitAnotherAction")}</button>
            </div>
          </div>
        </div>
      {:else}
        <div class="tool-view">
          <div class="header">
            <div class="header-left">
              <h2>{$splitFile.name}</h2>
              <span class="sub">{t("pdf.chooseSplitHint")}</span>
            </div>
            <div class="header-actions">
              <button class="btn-ghost danger" onclick={clearSplit}>
                <Trash2 size={14} />
                {t("pdf.clearAction")}
              </button>
            </div>
          </div>

          {#if $splitError}
            <div class="error-card" role="alert">
              <CircleAlert size={14} />
              <span>{$splitError}</span>
            </div>
          {/if}

          <div class="controls">
            <div class="control-group">
              <span class="label">{t("pdf.modeLabel")}</span>
              <SegmentedControl
                segments={splitModes}
                bind:selected={splitModeChoice}
                label={t("pdf.splitModeAriaLabel")}
              />
            </div>

            {#if splitModeChoice === "range"}
              <div class="control-group">
                <span class="label">{t("pdf.fromPageLabel")}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  class="page-input"
                  bind:value={rangeStart}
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
                  bind:value={rangeEnd}
                  aria-label={t("pdf.toPageLabel")}
                />
              </div>
              {#if !canSplit}
                <span class="hint">{t("pdf.endPageError")}</span>
              {/if}
            {/if}

            <div class="control-group">
              <span class="label">{t("common.outputLabel")}</span>
              <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
                <FolderOpen size={14} />
                {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
              </button>
            </div>

            <Button
              class="action-btn"
              loading={$isSplitting}
              disabled={!canSplit}
              onclick={startSplit}
            >
              {t("pdf.splitAction")}
            </Button>
          </div>
        </div>
      {/if}
    {:else if mode === "pdfToImages"}
      {#if !$p2iFile}
        <div class="mode-empty">
          <DropZone
            onfiles={handleP2iAdd}
            dropTitle={t("pdf.dropTitlePdfToImages")}
            formatTags={["PDF"]}
            acceptedExtensions={PDF_SUPPORTED_RE}
            filePickerName={t("pdf.filePickerName")}
            filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
          />
        </div>
      {:else if $p2iResults.length > 0}
        <div class="result-view">
          <div class="result-card" role="status" aria-live="polite">
            <CircleCheck size={28} color="var(--accent)" />
            <span class="result-name">
              {$p2iResults.length === 1
                ? t("pdf.imagesCreatedOne", { count: $p2iResults.length })
                : t("pdf.imagesCreatedOther", { count: $p2iResults.length })}
            </span>
            <div class="split-output-list">
              {#each $p2iResults as path (path)}
                <div class="split-output-row">
                  {#if p2iThumbs[path]}
                    <img class="page-thumb" src={p2iThumbs[path]} alt="" />
                  {:else}
                    <div class="page-thumb page-thumb-placeholder"><ImageIcon size={16} /></div>
                  {/if}
                  <span class="split-output-name">{path.split(/[\\/]/).pop()}</span>
                  <button
                    class="btn-icon reveal-btn"
                    aria-label={t("pdf.revealNamedAriaLabel", {
                      name: path.split(/[\\/]/).pop() ?? "",
                    })}
                    onclick={() => revealPdfOutput(path)}
                  >
                    <FolderOpen size={14} />
                  </button>
                </div>
              {/each}
            </div>
            <div class="result-actions">
              <button class="btn-ghost" onclick={clearP2i}>{t("pdf.p2iAnotherAction")}</button>
            </div>
          </div>
        </div>
      {:else}
        <div class="tool-view">
          <div class="header">
            <div class="header-left">
              <h2>{$p2iFile.name}</h2>
              <span class="sub">{t("pdf.p2iHint")}</span>
            </div>
            <div class="header-actions">
              <button class="btn-ghost danger" onclick={clearP2i}>
                <Trash2 size={14} />
                {t("pdf.clearAction")}
              </button>
            </div>
          </div>

          {#if $p2iError}
            <div class="error-card" role="alert">
              <CircleAlert size={14} />
              <span>{$p2iError}</span>
            </div>
          {/if}

          {#if $isRasterizing && $p2iProgress}
            <div class="p2i-progress">
              <div class="p2i-progress-header">
                <span>
                  {t("pdf.p2iProgressLabel", {
                    current: $p2iProgress.current,
                    total: $p2iProgress.total,
                  })}
                </span>
                <span class="p2i-progress-pct">
                  {Math.round(($p2iProgress.current / Math.max(1, $p2iProgress.total)) * 100)}%
                </span>
              </div>
              <div
                class="p2i-progress-track"
                role="progressbar"
                aria-label={t("pdf.p2iProgressLabel", {
                  current: $p2iProgress.current,
                  total: $p2iProgress.total,
                })}
                aria-valuenow={$p2iProgress.current}
                aria-valuemin={0}
                aria-valuemax={$p2iProgress.total}
              >
                <div
                  class="p2i-progress-fill"
                  style="transform: scaleX({$p2iProgress.current /
                    Math.max(1, $p2iProgress.total)})"
                ></div>
              </div>
            </div>
          {/if}

          <div class="controls">
            <div class="control-group">
              <span class="label">{t("pdf.p2iPagesLabel")}</span>
              <SegmentedControl
                segments={p2iPageModes}
                bind:selected={p2iPagesChoice}
                label={t("pdf.p2iPagesAriaLabel")}
              />
            </div>

            {#if p2iPagesChoice === "range"}
              <div class="control-group">
                <span class="label">{t("pdf.fromPageLabel")}</span>
                <input
                  type="number"
                  min="1"
                  step="1"
                  class="page-input"
                  bind:value={p2iRangeStart}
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
                  bind:value={p2iRangeEnd}
                  aria-label={t("pdf.toPageLabel")}
                />
              </div>
              {#if !canRasterize}
                <span class="hint">{t("pdf.endPageError")}</span>
              {/if}
            {/if}

            <div class="control-group">
              <span class="label">{t("pdf.p2iFormatLabel")}</span>
              <SegmentedControl
                segments={p2iFormatModes}
                bind:selected={$p2iFormat}
                label={t("pdf.p2iFormatLabel")}
              />
            </div>

            <div class="control-group">
              <span class="label">{t("pdf.p2iDpiLabel")}</span>
              <div class="pill-row">
                {#each p2iDpiOptions as dpi}
                  <button
                    class="pill"
                    class:active={$p2iDpi === dpi}
                    aria-pressed={$p2iDpi === dpi}
                    onclick={() => p2iDpi.set(dpi as PdfRasterDpi)}
                  >
                    {dpi}
                  </button>
                {/each}
              </div>
            </div>

            <div class="control-group">
              <span class="label">{t("common.outputLabel")}</span>
              <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
                <FolderOpen size={14} />
                {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
              </button>
            </div>

            {#if $isRasterizing}
              <Button class="action-btn" onclick={cancelPdfToImages}>
                {t("pdf.p2iCancel")}
              </Button>
            {:else}
              <Button class="action-btn" disabled={!canRasterize} onclick={startRasterize}>
                {t("pdf.p2iAction")}
              </Button>
            {/if}
          </div>
        </div>
      {/if}
    {/if}
  </div>
</div>

<PrivacyToast visible={showToast} message={toastMessage} />

<style>
  .pdf-page {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .mode-header {
    display: flex;
    justify-content: center;
    padding-bottom: 20px;
  }

  .mode-content {
    flex: 1;
    min-height: 0;
  }

  .mode-empty {
    height: 100%;
  }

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
    transition: color 0.15s;
  }

  .done-actions .reveal-btn:hover {
    color: var(--accent);
  }

  /* --- Shared: tool-view (Merge / Split configuring state) --- */

  .tool-view {
    display: flex;
    flex-direction: column;
    height: 100%;
    gap: 16px;
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .header-left {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .header h2 {
    font-size: 18px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .sub {
    font-size: 13px;
    color: var(--text-muted);
  }

  .header-actions {
    display: flex;
    gap: 8px;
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
    transition: background 0.15s;
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
  }
  .btn-ghost.danger:hover {
    color: var(--danger);
    border-color: var(--danger);
  }

  .error-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: var(--danger-bg);
    border: 1px solid var(--danger);
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--danger);
  }

  /* --- Merge list --- */

  .merge-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    overflow-y: auto;
    min-height: 0;
  }

  .merge-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border);
  }

  .merge-index {
    flex-shrink: 0;
    width: 20px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .merge-row :global(.merge-file-icon) {
    flex-shrink: 0;
    color: var(--text-muted);
  }

  .merge-name {
    flex: 1;
    min-width: 0;
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .merge-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .merge-actions .btn-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color 0.15s;
  }

  .merge-actions .btn-icon:hover:not(:disabled) {
    color: var(--accent);
  }
  .merge-actions .btn-icon:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  /* --- Images → PDF list thumbnails --- */

  .page-thumb {
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    object-fit: cover;
    border-radius: 6px;
    background: var(--bg-main);
  }

  .page-thumb-placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    border: 1px solid var(--border);
  }

  /* --- PDF → Images: DPI pills + rasterize progress --- */

  .pill-row {
    display: flex;
    gap: 4px;
  }

  /* Shared .pill contract (values must match ToolShell.svelte's documented
     pill classes) — PdfPage's non-optimize modes render outside ToolShell so
     the classes are re-declared locally rather than reinvented visually. */
  .pill {
    padding: 4px 11px;
    border-radius: 6px;
    border: none;
    background: var(--navy-bg);
    color: var(--text-secondary);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition:
      background 0.15s,
      color 0.15s;
  }

  .pill:hover {
    background: var(--border);
  }

  .pill.active {
    background: var(--accent);
    color: var(--text-on-accent);
  }

  .p2i-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 16px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: 12px;
  }

  .p2i-progress-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 13px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .p2i-progress-pct {
    font-weight: 600;
    color: var(--accent-text);
  }

  .p2i-progress-track {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-main);
    overflow: hidden;
  }

  .p2i-progress-fill {
    height: 100%;
    background: var(--accent);
    border-radius: 3px;
    transform-origin: left;
    transition: transform var(--duration-normal) var(--ease-out);
  }

  @media (prefers-reduced-motion: reduce) {
    .pill,
    .p2i-progress-fill {
      transition: none;
    }
  }

  /* --- Controls row (Merge / Split) --- */

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    column-gap: 20px;
    row-gap: 10px;
    padding: 12px 16px;
    background: var(--bg-card);
    border-radius: 12px;
    border: 1px solid var(--border);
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

  .output-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 5px 12px;
    font-size: 12px;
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

  .controls :global(.action-btn) {
    margin-left: auto;
    padding: 8px 24px;
    font-size: 13px;
  }

  /* --- Results (Merge / Split) --- */

  .result-view {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
  }

  .result-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 32px 40px;
    max-width: 420px;
    text-align: center;
  }

  .result-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }

  .result-meta {
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .result-actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }

  .btn-primary-sm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 18px;
    background: var(--accent);
    color: var(--text-on-accent);
    border: none;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    transition:
      opacity 0.15s,
      transform 0.1s;
  }

  .btn-primary-sm:hover {
    opacity: 0.9;
    transform: translateY(-1px);
  }
  .btn-primary-sm:active {
    transform: translateY(0) scale(0.98);
  }

  .split-output-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
    max-height: 220px;
    overflow-y: auto;
    margin-top: 4px;
  }

  .split-output-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    border: 1px solid var(--border);
    color: var(--text-muted);
  }

  .split-output-name {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }

  .split-output-row .reveal-btn {
    display: flex;
    align-items: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color 0.15s;
  }

  .split-output-row .reveal-btn:hover {
    color: var(--accent);
  }

  @media (prefers-reduced-motion: reduce) {
    .btn-ghost,
    .btn-primary-sm,
    .merge-actions .btn-icon,
    .split-output-row .reveal-btn {
      transition: none;
    }
  }
</style>
