<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { FolderOpen, CheckCircle, AlertCircle, X, Eye, Info } from "@lucide/svelte";
  import ToolShell from "./ToolShell.svelte";
  import BeforeAfterSlider from "./BeforeAfterSlider.svelte";
  import HelperTooltip from "./HelperTooltip.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";
  import { formatBytes, browseOutputDir } from "#lib/utils.ts";
  import {
    files,
    targetFormat,
    outputDir,
    resolvedOutputDir,
    isConverting,
    summary,
    selectedPlatforms,
    hasHeicFiles,
    heicBannerDismissed,
    addFiles,
    removeFile,
    clearFiles,
    type TargetFormat,
    type ConvertFile,
  } from "#lib/stores/convert.ts";
  import { qualityPreset, stripGps } from "#lib/stores/compress.ts";
  import { savings } from "#lib/stores/savings.ts";
  import { activity } from "#lib/stores/activity.ts";
  import { history } from "#lib/stores/history.ts";
  import { IMAGE_EXTENSIONS } from "#lib/types.ts";
  import { t } from "#lib/stores/locale.svelte.ts";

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

  let targetPct = $derived(
    $files.length === 0 ? 0 : (($summary.done + $summary.failed) / $files.length) * 100,
  );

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
      const results = await invoke<ConversionResult[]>("convert_images", {
        paths: allPaths,
        format: fmt,
        qualityPreset: $qualityPreset,
        outputDir: $resolvedOutputDir,
        stripGps: $stripGps,
      });
      const resultMap = new Map(results.map((r) => [r.input_path, r]));
      files.update((all) =>
        all.map((f) => {
          const r = resultMap.get(f.path);
          if (!r) return f;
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
          f.status === "pending" ? { ...f, status: "error" as const, error: String(err) } : f,
        ),
      );
    }
    const doneFiles = $files.filter((f) => f.status === "done");
    if (doneFiles.length > 0) {
      const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
      const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
      const savedBytes = originalBytes - compressedBytes;
      savings.incrementOps(doneFiles.length);
      savings.addOriginalBytes(originalBytes);
      savings.addCompressedBytes(compressedBytes);
      if (savedBytes > 0) savings.add(savedBytes);
      const heicCount = doneFiles.filter((f) => /\.(heic|heif)$/i.test(f.path)).length;
      if (heicCount > 0) savings.incrementHeic(heicCount);
      history.recordSavings("img", originalBytes, compressedBytes);
      activity.add({ type: "convert", fileCount: doneFiles.length, savedBytes });
    }
    isConverting.set(false);
  }

  async function startSocialExport() {
    const platforms = $selectedPlatforms;
    if (platforms.length === 0 || $files.length === 0) return;
    const filesToProcess = [...$files];
    isConverting.set(true);
    try {
      files.update((all) => all.map((f) => ({ ...f, status: "pending" as const })));
      for (const platformId of platforms) {
        const platform = socialPlatforms.find((p) => p.id === platformId);
        if (!platform) continue;
        for (const file of filesToProcess) {
          files.update((all) =>
            all.map((f) => (f.path === file.path ? { ...f, status: "converting" as const } : f)),
          );
          try {
            const results = await invoke<ResizeResult[]>("resize_images", {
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
                f.path === file.path ? { ...f, status: "error" as const, error: String(err) } : f,
              ),
            );
          }
        }
      }
      const doneFiles = $files.filter((f) => f.status === "done");
      if (doneFiles.length > 0) {
        const originalBytes = doneFiles.reduce((acc, f) => acc + f.size, 0);
        const compressedBytes = doneFiles.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
        const savedBytes = originalBytes - compressedBytes;
        savings.incrementOps(doneFiles.length);
        savings.addOriginalBytes(originalBytes);
        savings.addCompressedBytes(compressedBytes);
        if (savedBytes > 0) savings.add(savedBytes);
        history.recordSavings("img", originalBytes, compressedBytes);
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
  {targetPct}
  progressLabel={t("common.progressLabel", {
    done: $summary.done + $summary.failed,
    total: $files.length,
  })}
  progressSublabel={$summary.savedBytes > 0
    ? t("common.savedTotal", { amount: formatBytes($summary.savedBytes) })
    : undefined}
  onfiles={(paths) => addFiles(paths)}
  onbrowse={browseFiles}
  onclear={handleClear}
  actionLabel={$files.length > 1 ? t("convert.actionButtonAll") : t("convert.actionButton")}
  onaction={startConversion}
  {headerText}
>
  {#snippet headerSub()}
    {#if $summary.savedBytes > 0}
      <span class="saved-total">
        {t("common.savedTotal", { amount: formatBytes($summary.savedBytes) })}
      </span>
    {/if}
  {/snippet}

  {#snippet fileDetail(file)}
    {@const label = formats.find((f) => f.value === $targetFormat)?.label ?? ""}
    {#if file.status === "done"}
      {file.sourceFormat} → {label} · {formatBytes(file.outputSize ?? 0)}
    {:else if file.status === "error"}
      {file.error}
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
        <div class="social-platforms">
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
          <button class="social-export-btn" onclick={startSocialExport}>
            {$selectedPlatforms.length === 1
              ? t("convert.exportToPlatformsOne", { count: $selectedPlatforms.length })
              : t("convert.exportToPlatformsOther", { count: $selectedPlatforms.length })}
          </button>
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
    transition: color 0.15s;
  }

  .banner-dismiss:hover {
    color: var(--text-primary);
  }

  .saved-total {
    font-size: 13px;
    color: var(--accent-text);
    font-weight: 500;
  }

  .pill.active {
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }

  .compare-btn {
    margin-right: 6px;
    color: var(--text-muted);
    transition: color 0.15s;
  }
  .compare-btn:hover {
    color: var(--accent);
  }

  .social-platforms {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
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

  .platform-pill.active .platform-res {
    color: var(--text-on-accent);
  }

  .social-export-btn {
    margin-top: 4px;
    padding: 5px 14px;
    font-size: 12px;
    font-weight: 500;
    border-radius: 8px;
    color: var(--accent-text);
    border: 1px solid color-mix(in oklch, var(--accent) 40%, transparent);
    background: var(--accent-subtle);
    width: fit-content;
    transition:
      background 0.15s,
      border-color 0.15s;
  }

  .social-export-btn:hover {
    background: color-mix(in oklch, var(--accent) 18%, transparent);
    border-color: var(--accent);
  }

  .social-export-btn:active {
    transform: scale(0.98);
  }

  .social-row {
    display: flex;
    align-items: flex-start;
    gap: 20px;
    width: 100%;
  }

  .social-action {
    margin-left: auto;
    flex-shrink: 0;
    align-self: center;
  }
</style>
