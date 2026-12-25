<script lang="ts">
  import { browseOutputDir, errorMessage, invoke, open } from "#lib/ipc/index.ts";
  import { FolderOpen, CheckCircle, AlertCircle, X, Eye, Info } from "@lucide/svelte";
  import ToolShell from "#lib/ui/ToolShell.svelte";
  import Button from "#lib/ui/Button.svelte";
  import RunSummary from "#lib/ui/RunSummary.svelte";
  import BeforeAfterSlider from "./BeforeAfterSlider.svelte";
  import HelperTooltip from "./HelperTooltip.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import {
    files,
    targetFormat,
    outputDir,
    resolvedOutputDir,
    isConverting,
    convertBatch,
    summary,
    selectedPlatforms,
    hasHeicFiles,
    heicBannerDismissed,
    addFiles,
    removeFile,
    clearFiles,
    type TargetFormat,
    type ConvertFile,
  } from "./convert.ts";
  import { qualityPreset, stripGps } from "./compress.ts";
  import { recordResult, savings } from "#lib/shared/savings.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { IMAGE_EXTENSIONS } from "#lib/shared/types.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let socialPlatforms = $derived([
    {
      id: "instagram-portrait",
      label: t("convert.platformInstagramPortrait"),
      width: 1080,
      height: 1350,
    },
    {
      id: "instagram-square",
      label: t("convert.platformInstagramSquare"),
      width: 1080,
      height: 1080,
    },
    { id: "youtube", label: t("convert.platformYoutube"), width: 1280, height: 720 },
    { id: "linkedin", label: t("convert.platformLinkedin"), width: 1200, height: 627 },
    { id: "tiktok", label: t("convert.platformTiktok"), width: 1080, height: 1920 },
  ]);

  const { progress, cancelling } = convertBatch;
  let targetPct = $derived(($progress.current / ($progress.total || 1)) * 100);

  let headerText = $derived(
    $summary.done > 0 || $summary.failed > 0
      ? t("convert.headerDone", { done: $summary.done, total: $files.length }) +
          ($summary.failed > 0 ? t("common.failedSuffix", { count: $summary.failed }) : "")
      : $files.length === 1
        ? t("common.imagesSelectedOne", { count: $files.length })
        : t("common.imagesSelectedOther", { count: $files.length }),
  );

  interface ConversionResult {
    input_path: string;
    output_path: string;
    original_size: number;
    compressed_size: number;
    error: string | null;
  }

  interface ResizeResult {
    input_path: string;
    output_path: string;
    original_width: number;
    original_height: number;
    new_width: number;
    new_height: number;
    original_size: number;
    resized_size: number;
    error: string | null;
  }

  let formats = $derived<{ value: TargetFormat; label: string }[]>([
    { value: "Jpeg", label: t("common.formatJpeg") },
    { value: "Png", label: t("common.formatPng") },
    { value: "Webp", label: t("common.formatWebp") },
    { value: "Avif", label: t("common.formatAvif") },
  ]);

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

  async function startConversion() {
    const currentFiles = $files;
    if (currentFiles.length === 0) return;
    isConverting.set(true);
    const fmt = $targetFormat;
    files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
    try {
      const allPaths = currentFiles.map((f) => f.path);
      const results = await convertBatch.run<ConversionResult>("convert_images", allPaths, {
        format: fmt,
        qualityPreset: $qualityPreset,
        outputDir: $resolvedOutputDir,
        stripGps: $stripGps,
      });
      files.update((all) =>
        all.map((f) => {
          const r = results.get(f.path);
          if (r === undefined) return f;
          if (r === null) return { ...f, status: "cancelled" as const };
          if (r.error) return { ...f, status: "error" as const, error: r.error };
          return {
            ...f,
            status: "done" as const,
            outputPath: r.output_path,
            outputSize: r.compressed_size,
            size: r.original_size,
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
    const doneFiles = $files.filter((f) => f.status === "done");
    if (doneFiles.length > 0) {
      const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
      const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
      const savedBytes = originalBytes - compressedBytes;
      recordResult("img", doneFiles.length, originalBytes, compressedBytes);
      const heicCount = doneFiles.filter((f) => /\.(heic|heif)$/i.test(f.path)).length;
      if (heicCount > 0) savings.incrementHeic(heicCount);
      activity.add({ type: "convert", fileCount: doneFiles.length, savedBytes });
    }
    isConverting.set(false);
  }

  async function startSocialExport() {
    const platforms = $selectedPlatforms;
    if (platforms.length === 0 || $files.length === 0) return;
    const filesToProcess = [...$files];
    isConverting.set(true);
    convertBatch.begin(filesToProcess.length);
    try {
      files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
      // Photo by photo, so a cancel leaves the finished ones with every platform they need.
      for (const [index, file] of filesToProcess.entries()) {
        for (const platformId of platforms) {
          const platform = socialPlatforms.find((p) => p.id === platformId);
          if (!platform) continue;
          if ($cancelling) {
            files.update((all) =>
              all.map((f) => (f.path === file.path ? { ...f, status: "cancelled" as const } : f)),
            );
            break;
          }
          files.update((all) =>
            all.map((f) => (f.path === file.path ? { ...f, status: "converting" as const } : f)),
          );
          try {
            const results = await invoke<ResizeResult[]>("resize_images", {
              tool: "Convert",
              paths: [file.path],
              width: platform.width,
              height: platform.height,
              mode: "Fit",
              qualityPreset: $qualityPreset,
              outputDir: $resolvedOutputDir,
              stripGps: $stripGps,
              suffix: `_${platform.id}`,
            });
            const result = results[0];
            files.update((all) =>
              all.map((f) => {
                if (f.path !== file.path) return f;
                if (!result && $cancelling) return { ...f, status: "cancelled" as const };
                if (!result)
                  return { ...f, status: "error" as const, error: t("convert.noResult") };
                if (result.error) return { ...f, status: "error" as const, error: result.error };
                return {
                  ...f,
                  status: "done" as const,
                  outputPath: result.output_path,
                  outputSize: result.resized_size,
                  size: result.original_size,
                };
              }),
            );
          } catch (err) {
            files.update((all) =>
              all.map((f) =>
                f.path === file.path
                  ? { ...f, status: "error" as const, error: errorMessage(err) }
                  : f,
              ),
            );
          }
        }
        progress.set({ current: index + 1, total: filesToProcess.length });
      }
      const doneFiles = $files.filter((f) => f.status === "done");
      if (doneFiles.length > 0) {
        const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
        const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
        const savedBytes = originalBytes - compressedBytes;
        recordResult("img", doneFiles.length, originalBytes, compressedBytes);
        activity.add({ type: "convert", fileCount: doneFiles.length, savedBytes });
      }
    } finally {
      isConverting.set(false);
    }
  }

  function handleTogglePlatform(id: string) {
    selectedPlatforms.update((current) =>
      current.includes(id) ? current.filter((p) => p !== id) : [...current, id],
    );
  }

  let compareFile = $state<ConvertFile | null>(null);

  function handleClear() {
    compareFile = null;
    clearFiles();
  }
</script>

<ToolShell
  files={$files}
  isProcessing={$isConverting}
  oncancel={convertBatch.cancel}
  cancelLabel={$cancelling ? t("common.stopping") : t("common.cancel")}
  {targetPct}
  progressLabel={t("common.progressLabel", {
    done: $progress.current,
    total: $progress.total,
  })}
  progressSublabel={$summary.savedBytes > 0
    ? t("common.savedTotal", { amount: formatBytes($summary.savedBytes) })
    : undefined}
  onfiles={(paths) => addFiles(paths)}
  onbrowse={browseFiles}
  onclear={handleClear}
  dropZoneKind="convert"
  dropZoneTitle={t("convert.dropTitle")}
  actionLabel={$files.length > 1 ? t("convert.actionButtonAll") : t("convert.actionButton")}
  onaction={startConversion}
  {headerText}
>
  {#snippet runSummary()}
    {#if $summary.savedBytes > 0}
      <RunSummary
        label={t("common.savedLabel")}
        amount={formatBytes($summary.savedBytes)}
        detail={t("common.originalsKept")}
      />
    {/if}
  {/snippet}

  {#snippet fileDetail(file)}
    {@const label = formats.find((f) => f.value === $targetFormat)?.label ?? ""}
    {#if file.status === "done"}
      {file.sourceFormat} → {label} · {formatBytes(file.outputSize ?? 0)}
    {:else if file.status === "error"}
      {file.error}
    {:else if file.status === "cancelled"}
      {t("common.cancelled")}
    {:else}
      {file.sourceFormat} → {label}
    {/if}
  {/snippet}

  {#snippet fileStatus(file)}
    {#if file.status === "done"}
      <button
        class="btn-icon compare-btn"
        onclick={() => (compareFile = file)}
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

  {#snippet banner()}
    {#if $hasHeicFiles && !$heicBannerDismissed}
      <div class="heic-banner">
        <Info size={14} />
        <span>{t("convert.heicBannerText")}</span>
        <button
          class="banner-dismiss"
          onclick={() => heicBannerDismissed.set(true)}
          aria-label={t("convert.dismissAriaLabel")}
        >
          <X size={13} />
        </button>
      </div>
    {/if}
  {/snippet}

  <div class="controls-row">
    <div class="control-group">
      <span class="label">
        {t("common.formatLabel")}
        <HelperTooltip tip={t("convert.formatTooltip")} />
      </span>
      <div class="pills">
        {#each formats as f}
          <button
            class="pill"
            class:active={$targetFormat === f.value}
            aria-pressed={$targetFormat === f.value}
            onclick={() => targetFormat.set(f.value)}
          >
            {f.label}
          </button>
        {/each}
      </div>
    </div>
    {#if $targetFormat !== "Png"}
      <div class="control-group">
        <span class="label">
          {t("common.qualityLabel")}
          <HelperTooltip tip={t("common.qualityTooltip")} />
        </span>
        <div class="pills">
          <button
            class="pill"
            class:active={$qualityPreset === "Smallest"}
            aria-pressed={$qualityPreset === "Smallest"}
            onclick={() => qualityPreset.set("Smallest")}
          >
            {t("common.qualitySmallest")}
          </button>
          <button
            class="pill"
            class:active={$qualityPreset === "Balanced"}
            aria-pressed={$qualityPreset === "Balanced"}
            onclick={() => qualityPreset.set("Balanced")}
          >
            {t("common.qualityBalanced")}
          </button>
          <button
            class="pill"
            class:active={$qualityPreset === "HighQuality"}
            aria-pressed={$qualityPreset === "HighQuality"}
            onclick={() => qualityPreset.set("HighQuality")}
          >
            {t("common.qualityHighQuality")}
          </button>
        </div>
      </div>
    {/if}
    <div class="control-group">
      <span class="label">
        {t("common.outputLabel")}
        <HelperTooltip tip={t("convert.outputTooltip")} />
      </span>
      <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
        <FolderOpen size={14} />
        {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
      </button>
    </div>
  </div>

  <div class="controls-divider"></div>

  <div class="controls-row">
    <div class="control-group">
      <div class="toggle-row">
        <div class="toggle-label">
          <span class="label">
            {t("convert.stripGpsLabel")}
            <HelperTooltip tip={t("convert.stripGpsTooltip")} />
          </span>
        </div>
        <ToggleSwitch bind:checked={$stripGps} label={t("convert.stripGpsLabel")} />
      </div>
    </div>
  </div>

  <div class="controls-divider"></div>

  <div class="controls-row">
    <div class="social-row">
      <div class="control-group">
        <span class="label">
          {t("convert.socialExportLabel")}
          <HelperTooltip tip={t("convert.socialExportTooltip")} />
        </span>
        <div class="pills social-platforms">
          {#each socialPlatforms as platform}
            <button
              class="pill platform-pill"
              class:active={$selectedPlatforms.includes(platform.id)}
              aria-pressed={$selectedPlatforms.includes(platform.id)}
              onclick={() => handleTogglePlatform(platform.id)}
            >
              {platform.label}
              <span class="platform-res">{platform.width}×{platform.height}</span>
            </button>
          {/each}
        </div>
      </div>
      {#if $selectedPlatforms.length > 0}
        <div class="social-action">
          <!-- Ghost, not lit: the panel's Convert stays the one primary action. -->
          <Button variant="ghost" size="sm" class="social-export-btn" onclick={startSocialExport}>
            {$selectedPlatforms.length === 1
              ? t("convert.exportToPlatformsOne", { count: $selectedPlatforms.length })
              : t("convert.exportToPlatformsOther", { count: $selectedPlatforms.length })}
          </Button>
        </div>
      {/if}
    </div>
  </div>
</ToolShell>

{#if compareFile?.outputPath}
  <BeforeAfterSlider
    beforePath={compareFile.path}
    afterPath={compareFile.outputPath}
    beforeSize={compareFile.size}
    afterSize={compareFile.outputSize ?? 0}
    onclose={() => (compareFile = null)}
  />
{/if}

<style>
  .heic-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: color-mix(in oklch, var(--accent) 12%, transparent);
    border: 1px solid color-mix(in oklch, var(--accent) 30%, transparent);
    font-size: 12px;
    color: var(--text-secondary);
  }

  .heic-banner :global(svg) {
    color: var(--accent);
    flex-shrink: 0;
  }

  .heic-banner span {
    flex: 1;
  }

  .banner-dismiss {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 2px;
    border-radius: 4px;
    color: var(--text-muted);
    flex-shrink: 0;
    transition: color var(--duration-normal) var(--ease-out);
  }

  .banner-dismiss:hover {
    color: var(--text-primary);
  }

  .pill.active {
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }

  .compare-btn {
    margin-right: 6px;
    color: var(--text-muted);
    transition: color var(--duration-normal) var(--ease-out);
  }
  .compare-btn:hover {
    color: var(--accent);
  }

  .platform-pill {
    gap: 4px;
  }

  .platform-res {
    /* Opacity-over-color-mix hack removed: 45%/65% opacity of the inherited
       .pill text landed at ~2.35:1 on --navy-bg (fails WCAG AA). Solid
       --text-secondary/--text-on-accent clear 6.35:1+ in both themes;
       hierarchy now comes from font-weight/size instead of opacity. */
    font-size: 11px;
    font-weight: 400;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .controls-row {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .controls-divider {
    height: 1px;
    background: var(--border);
  }

  .social-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
