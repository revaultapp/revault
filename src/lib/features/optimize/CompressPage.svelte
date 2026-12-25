<script lang="ts">
  import { onMount } from "svelte";
  import { browseOutputDir, errorMessage, open, revealItemInDir } from "#lib/ipc/index.ts";
  import { FolderOpen, CheckCircle, AlertCircle, X, Eye, ChevronDown } from "@lucide/svelte";
  import ToolShell from "#lib/ui/ToolShell.svelte";
  import RunSummary from "#lib/ui/RunSummary.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import Meter from "#lib/ui/Meter.svelte";
  import BeforeAfterSlider from "./BeforeAfterSlider.svelte";
  import PrivacyToast from "#lib/ui/PrivacyToast.svelte";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { animatedNumber } from "#lib/ui/motion.ts";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import {
    files,
    qualityPreset,
    format,
    outputDir,
    resolvedOutputDir,
    isCompressing,
    compressBatch,
    isEstimating,
    summary as totals,
    stripGps,
    estimateSavings,
    addFiles,
    removeFile,
    clearFiles,
    type QualityPreset,
    type OutputFormat,
    type CompressFile,
    type SavingsEstimate,
  } from "./compress.ts";
  import { recordResult } from "#lib/shared/savings.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { IMAGE_EXTENSIONS, IMAGE_FORMATS } from "#lib/shared/types.ts";
  import { onOpen } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  const { progress, cancelling } = compressBatch;
  let targetPct = $derived(($progress.current / ($progress.total || 1)) * 100);

  const photos = (count: number) =>
    t(count === 1 ? "common.photosOne" : "common.photosOther", { count });

  let headerText = $derived(
    $totals.done > 0 || $totals.failed > 0
      ? t("compress.headerDone", { done: $totals.done, total: $files.length }) +
          ($totals.failed > 0 ? t("common.failedSuffix", { count: $totals.failed }) : "")
      : photos($files.length),
  );
  const totalBytes = $derived($files.reduce((acc, f) => acc + (f.size || 0), 0));
  // The result leads only when every file has finished (files added after a run still need it).
  const allDone = $derived(
    $totals.done > 0 && $files.every((f) => f.status === "done" || f.status === "error"),
  );

  let qualities = $derived<{ value: QualityPreset; label: string; hint: string }[]>([
    {
      value: "HighQuality",
      label: t("common.qualityHighQuality"),
      hint: t("compress.qualityHigh"),
    },
    { value: "Balanced", label: t("common.qualityBalanced"), hint: t("compress.qualityBalanced") },
    { value: "Smallest", label: t("common.qualitySmallest"), hint: t("compress.qualitySmallest") },
  ]);

  interface CompressionResult {
    input_path: string;
    output_path: string;
    original_size: number;
    compressed_size: number;
    already_optimal: boolean;
    error: string | null;
  }

  let formats = $derived<{ value: OutputFormat | null; label: string }[]>([
    { value: null, label: t("compress.formatAuto") },
    { value: "Jpeg", label: t("common.formatJpeg") },
    { value: "Png", label: t("common.formatPng") },
    { value: "Webp", label: t("common.formatWebp") },
    { value: "Avif", label: t("common.formatAvif") },
  ]);

  onMount(() => onOpen("optimize", ({ files }) => addFiles(files)));

  async function browseFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("dropZone.filePickerName"), extensions: [...IMAGE_EXTENSIONS] }],
    });
    if (selected) addFiles(selected);
  }

  async function handleBrowseOutputDir() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }

  async function startCompression() {
    const currentFiles = $files;
    if (currentFiles.length === 0) return;
    revealError = "";
    isCompressing.set(true);
    const fmt = $format;
    const gps = $stripGps;
    files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
    try {
      const allPaths = currentFiles.map((f) => f.path);
      const results = await compressBatch.run<CompressionResult>("compress_images", allPaths, {
        qualityPreset: $qualityPreset,
        format: fmt,
        outputDir: $resolvedOutputDir,
        stripGps: gps,
      });
      files.update((all) =>
        all.map((f) => {
          const r = results.get(f.path);
          if (r === undefined) return f;
          if (r === null) return { ...f, status: "cancelled" as const };
          if (r.error)
            return { ...f, status: "error" as const, error: r.error, size: r.original_size };
          return {
            ...f,
            status: "done" as const,
            compressedSize: r.compressed_size,
            outputPath: r.output_path,
            size: r.original_size,
            alreadyOptimal: r.already_optimal,
          };
        }),
      );
    } catch (err) {
      files.update((all) =>
        all.map((f) =>
          f.status === "pending" ? { ...f, status: "error" as const, error: errorMessage(err) } : f,
        ),
      );
    }
    if ($totals.done > 0) {
      const doneFiles = $files.filter((f) => f.status === "done");
      const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
      const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.compressedSize ?? f.size), 0);
      const paths = doneFiles.map((f) => f.path);
      recordResult("img", $totals.done, originalBytes, compressedBytes, $totals.savedBytes, paths);
      activity.add({ type: "compress", fileCount: $totals.done, savedBytes: $totals.savedBytes });
      if (gps) {
        const n = $totals.done;
        toastMessage =
          n === 1
            ? t("compress.gpsRemovedOne", { count: n })
            : t("compress.gpsRemovedOther", { count: n });
        showToast = true;
        clearTimeout(toastTimer);
        toastTimer = setTimeout(() => {
          showToast = false;
        }, 3000);
      }
    }
    if (!$cancelling && ($totals.done > 0 || $totals.failed > 0)) {
      compressSuccess = true;
      clearTimeout(successTimer);
      successTimer = setTimeout(() => {
        compressSuccess = false;
      }, 1500);
    }
    isCompressing.set(false);
  }

  // Share of the finished files' original size that the run saved.
  let savedPct = $derived.by(() => {
    const original = $files.filter((f) => f.status === "done").reduce((acc, f) => acc + f.size, 0);
    return original > 0 ? Math.round(($totals.savedBytes / original) * 100) : 0;
  });

  function savedPercent(file: CompressFile): string {
    if (!file.compressedSize || file.size === 0) return "";
    if (file.alreadyOptimal) return t("compress.alreadyOptimal");
    const pct = Math.round(((file.size - file.compressedSize) / file.size) * 100);
    if (pct > 0) return t("compress.pctSmaller", { pct: formatPercent(pct) });
    if (pct < 0) return t("compress.pctLarger", { pct: formatPercent(-pct) });
    return t("compress.sameSize");
  }

  let revealError = $state("");

  // revealItemInDir is granted by opener:default; openPath is not, and was silently denied.
  async function openOutputFolder() {
    const output = $files.find((f) => f.outputPath)?.outputPath;
    if (!output) return;
    revealError = "";
    try {
      await revealItemInDir(output);
    } catch (e) {
      revealError = errorMessage(e);
    }
  }

  let compressSuccess = $state(false);
  let successTimer: ReturnType<typeof setTimeout>;

  let showToast = $state(false);
  let toastMessage = $state("");
  let toastTimer: ReturnType<typeof setTimeout>;

  // Real savings estimate from preview compression
  let savingsEstimate = $state<SavingsEstimate | null>(null);
  let currentEstimateId = 0;

  // Re-estimate when files, quality, or format changes
  $effect(() => {
    if ($files.length === 0 || $isCompressing || $totals.done > 0) {
      savingsEstimate = null;
      return;
    }
    // Copy values to avoid tracking issues with async
    const currentFiles = $files;
    const currentPreset = $qualityPreset;
    const currentFormat = $format;
    const estimateId = ++currentEstimateId;

    // Debounced: each estimate runs real sample compressions in Rust, and files/preset change in bursts.
    const timer = setTimeout(() => {
      estimateSavings(currentFiles, currentPreset, currentFormat).then((result) => {
        // Only use result if this is still the latest estimate
        if (estimateId !== currentEstimateId) return;
        if (currentFiles.length > 0) {
          savingsEstimate = result;
        }
      });
    }, 300);
    return () => clearTimeout(timer);
  });

  // Derived banner from real estimate
  let estimatedBanner = $derived.by(() => {
    if ($files.length === 0 || $isCompressing || $totals.done > 0) return null;
    if (!savingsEstimate) return null;
    const { sampleRatio, filesMayIncrease, totalOriginalBytes } = savingsEstimate;
    const totalOriginal = totalOriginalBytes;
    const estimated = Math.round(totalOriginal * sampleRatio);
    const pct = Math.round((1 - sampleRatio) * 100);
    const wouldGrow = pct < 0;
    return {
      count: $files.length,
      totalOriginal,
      estimated,
      pct,
      displayPct: Math.abs(pct),
      wouldGrow,
      filesMayIncrease,
    };
  });

  // Estimate hero number + % count up toward the target instead of snapping,
  // per animatedNumber's own reduced-motion guard.
  const estimatedBytesTween = animatedNumber(0);
  const estimatedPctTween = animatedNumber(0);

  $effect(() => {
    if (estimatedBanner) {
      estimatedBytesTween.set(estimatedBanner.estimated);
      estimatedPctTween.set(estimatedBanner.displayPct);
    }
  });

  let compareFile = $state<CompressFile | null>(null);

  function handleClear() {
    compareFile = null;
    clearFiles();
  }
</script>

<ToolShell
  files={$files}
  isProcessing={$isCompressing}
  oncancel={compressBatch.cancel}
  cancelLabel={$cancelling ? t("common.stopping") : t("common.cancel")}
  {targetPct}
  progressLabel={t("compress.working")}
  progressSublabel={t("common.progressLabel", {
    done: $progress.current,
    total: $progress.total,
  })}
  onfiles={(paths) => addFiles(paths)}
  onbrowse={browseFiles}
  onclear={handleClear}
  dropZoneKind="compress"
  dropZoneTitle={t("compress.dropTitle")}
  dropZoneFormatTags={IMAGE_FORMATS}
  actionLabel={t($files.length === 1 ? "compress.actionOne" : "compress.actionOther", {
    count: $files.length,
  })}
  onaction={startCompression}
  actionLoading={$isCompressing}
  actionSuccess={compressSuccess}
  done={allDone}
  {headerText}
>
  {#snippet headerSub()}
    {#if $totals.done === 0}
      <span class="head-sub">{t("common.totalSize", { size: formatBytes(totalBytes) })}</span>
    {/if}
  {/snippet}

  {#snippet runSummary()}
    {#if $totals.done > 0}
      <RunSummary
        title={$totals.savedBytes > 0
          ? t("compress.doneTitle", { size: formatBytes($totals.savedBytes) })
          : t("compress.alreadyOptimal")}
        detail={t($totals.done === 1 ? "compress.doneDetailOne" : "compress.doneDetailOther", {
          count: $totals.done,
          pct: formatPercent(savedPct),
        })}
        actionLabel={t("common.showFiles")}
        onaction={openOutputFolder}
        secondaryLabel={t("compress.again")}
        onsecondary={handleClear}
      />
      {#if revealError}<span class="reveal-error" role="alert">{revealError}</span>{/if}
    {/if}
  {/snippet}

  {#snippet estimateCard()}
    {#if estimatedBanner}
      <div class="estimate">
        <div class="estimate-top">
          <span class="estimate-label">{t("compress.estimateTitle")}</span>
          <span class="estimate-pct" class:grow={estimatedBanner.wouldGrow}>
            {estimatedBanner.wouldGrow ? "+" : "−"}{formatPercent(
              Math.round(estimatedPctTween.current),
            )}
          </span>
        </div>
        <Meter
          value={estimatedBanner.wouldGrow ? 1 : 1 - estimatedPctTween.current / 100}
          warn={estimatedBanner.wouldGrow}
        />
        <span class="estimate-line">
          {formatBytes(estimatedBanner.totalOriginal)} → {formatBytes(estimatedBytesTween.current)}
        </span>
        {#if estimatedBanner.filesMayIncrease > 0}
          <span class="estimate-warn">
            <AlertCircle size={12} />
            {estimatedBanner.filesMayIncrease === 1
              ? t("compress.mayGrowOne", { count: estimatedBanner.filesMayIncrease })
              : t("compress.mayGrowOther", { count: estimatedBanner.filesMayIncrease })}
          </span>
        {/if}
      </div>
    {:else if $isEstimating}
      <div class="estimate">
        <span class="estimate-label">{t("compress.estimateTitle")}</span>
        <span class="estimate-line">{t("compress.scanningSampleFiles")}</span>
      </div>
    {/if}
  {/snippet}

  {#snippet fileDetail(file)}
    {#if file.status === "done"}
      {formatBytes(file.size)} → <b class="after">{formatBytes(file.compressedSize ?? 0)}</b>
      <span class="saved-pct">{savedPercent(file)}</span>
    {:else if file.status === "error"}
      {file.error}
    {:else if file.status === "cancelled"}
      {t("common.cancelled")}
    {:else}
      {file.size > 0 ? formatBytes(file.size) : t("compress.ready")}
    {/if}
  {/snippet}

  {#snippet fileStatus(file)}
    {#if file.status === "done"}
      <button
        class="btn-icon"
        onclick={() => (compareFile = file)}
        title={t("compress.compareTitle")}
        aria-label={t("common.compareAriaLabel")}
      >
        <Eye size={16} />
      </button>
      <CheckCircle size={18} />
    {:else if file.status === "error"}
      <AlertCircle size={18} />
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

  <ChoiceGroup
    label={t("common.qualityLabel")}
    options={qualities}
    value={$qualityPreset}
    onchange={(v) => qualityPreset.set(v)}
  />
  {#if $format === "Png"}
    <span class="control-hint">{t("compress.pngLosslessHint")}</span>
  {/if}

  <details class="more">
    <summary>{t("common.moreOptions")} <ChevronDown size={16} /></summary>
    <div class="more-body">
      <div class="control-group">
        <span class="label">{t("common.formatLabel")}</span>
        <div class="pills">
          {#each formats as f (f.label)}
            <button
              class="pill"
              class:active={$format === f.value}
              aria-pressed={$format === f.value}
              onclick={() => format.set(f.value)}
            >
              {f.label}
            </button>
          {/each}
        </div>
      </div>
      <div class="control-group">
        <span class="label">{t("common.outputLabel")}</span>
        <button class="output-btn" onclick={handleBrowseOutputDir}>
          <FolderOpen size={16} />
          {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameFolderAsPhotos")}
        </button>
      </div>
      <div class="toggle-row">
        <div class="toggle-label">
          <span class="label">{t("compress.stripLocationLabel")}</span>
          <span class="control-hint">{t("compress.stripLocationHint")}</span>
        </div>
        <ToggleSwitch bind:checked={$stripGps} label={t("compress.stripLocationLabel")} />
      </div>
    </div>
  </details>
</ToolShell>

{#if compareFile?.outputPath}
  <BeforeAfterSlider
    beforePath={compareFile.path}
    afterPath={compareFile.outputPath}
    beforeSize={compareFile.size}
    afterSize={compareFile.compressedSize ?? 0}
    onclose={() => (compareFile = null)}
  />
{/if}

<PrivacyToast visible={showToast} message={toastMessage} />

<style>
  .head-sub {
    color: var(--text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .estimate {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    border-radius: var(--radius-lg);
    background: var(--accent-subtle);
  }

  .estimate-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .estimate-label {
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
  }

  .estimate-pct {
    flex-shrink: 0;
    color: var(--accent-text);
    font-size: 28px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.03em;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .estimate-pct.grow {
    color: var(--warning-text);
  }

  .estimate-line {
    color: var(--text-secondary);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .estimate-warn {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--warning-text);
    font-size: 12px;
  }

  .after {
    color: var(--text-primary);
    font-weight: 650;
  }

  .saved-pct {
    margin-left: 8px;
    color: var(--accent-text);
    font-weight: 650;
  }

  .reveal-error {
    color: var(--danger-text);
    font-size: 12px;
  }
</style>
