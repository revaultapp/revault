<script lang="ts">
  import { onMount } from "svelte";
  import { slide } from "svelte/transition";
  import {
    FolderOpen,
    ChevronDown,
    Minimize2,
    ImagePlay,
    Scissors,
    AudioLines,
    Film,
  } from "@lucide/svelte";
  import PrivacyToast from "#lib/ui/PrivacyToast.svelte";
  import { open } from "#lib/ipc/index.ts";
  import ToolShell from "#lib/ui/ToolShell.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import DownloadGate from "#lib/ui/DownloadGate.svelte";
  import VideoFileDetail from "./VideoFileDetail.svelte";
  import VideoFileStatus from "./VideoFileStatus.svelte";
  import EstimateCard from "./EstimateCard.svelte";
  import JobStatus from "./JobStatus.svelte";
  import CompressPanel, { presetOptions } from "./CompressPanel.svelte";
  import TrimPanel from "./TrimPanel.svelte";
  import AudioPanel from "./AudioPanel.svelte";
  import GifPanel from "./GifPanel.svelte";
  import { privacyOptions } from "./PrivacyModeControl.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { animatedNumber } from "#lib/ui/motion.ts";
  import { VIDEO_EXTENSIONS, VIDEO_EXTENSIONS_RE } from "#lib/shared/types.ts";
  import { onOpen } from "#lib/shared/nav.ts";
  import {
    videoFiles,
    videoPreset,
    videoOutputDir,
    resolvedVideoOutputDir,
    isCompressing,
    videoSummary,
    ffmpegStatus,
    ffmpegDownloadProgress,
    downloadFfmpeg,
    videoPrivacyMode,
    videoPreviewSummary,
    computeVideoPreview,
    addVideoFiles,
    clearVideoFiles,
    resetVideoFilesToIdle,
    compressVideoFile,
    cancelCompression,
    checkFfmpeg,
    videoMode,
    gifSettings,
    gifState,
    gifskiAvailable,
    gifDownloadProgress,
    gifSizeEstimate,
    checkGifski,
    downloadGifski,
    exportGif,
    cancelGifExport,
    refreshGifSizeEstimate,
    trimSettings,
    trimState,
    trimVideoFile,
    audioSettings,
    audioState,
    extractAudioFile,
    cancelAudioExtract,
    type PrivacyMode,
  } from "./video.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  // Icon rule: same concept → same glyph across the app. Minimize2 mirrors
  // PdfPage's Optimize mode and Scissors mirrors its Split mode.
  let modeSegments = $derived([
    { id: "compress", label: t("video.modeCompress"), icon: Minimize2 },
    { id: "gif", label: t("video.modeGif"), icon: ImagePlay },
    { id: "trim", label: t("video.modeTrim"), icon: Scissors },
    { id: "audio", label: t("video.modeAudio"), icon: AudioLines },
  ] as const);

  let privacyChipText = $derived<Record<Exclude<PrivacyMode, "off">, (n: number) => string>>({
    smart: (n) =>
      n === 1
        ? t("video.privacyChipSmartOne", { count: n })
        : t("video.privacyChipSmartOther", { count: n }),
    gps_only: (n) =>
      n === 1
        ? t("video.privacyChipGpsOnlyOne", { count: n })
        : t("video.privacyChipGpsOnlyOther", { count: n }),
    full: (n) =>
      n === 1
        ? t("video.privacyChipFullOne", { count: n })
        : t("video.privacyChipFullOther", { count: n }),
  });

  // ── Accordion state ─────────────────────────────────────────────────────────
  let settingsOpen = $state(false);

  let accordionHeader = $derived.by(() => {
    const preset = $videoPreset;
    const presetLabel = presetOptions().find((p) => p.value === preset)?.label ?? preset;
    const mode = $videoPrivacyMode;
    const privacyLabel = privacyOptions().find((s) => s.id === mode)?.label ?? mode;
    if ($videoMode === "compress") {
      return t("video.accordionHeaderCompress", { preset: presetLabel, privacy: privacyLabel });
    }
    if ($videoMode === "trim") {
      const len = Math.max(0, $trimSettings.endSec - $trimSettings.startSec);
      return t("video.accordionHeaderTrim", { length: len.toFixed(1) });
    }
    if ($videoMode === "audio") {
      return $audioSettings.format === "auto"
        ? t("video.accordionHeaderAudioAuto")
        : t("video.accordionHeaderAudioMp3", { bitrate: $audioSettings.bitrateKbps });
    }
    const fps = $gifSettings.fps;
    const width = $gifSettings.width;
    return t("video.accordionHeaderGif", { fps, width });
  });

  // ── Trim validity ───────────────────────────────────────────────────────────
  let trimValid = $derived($trimSettings.endSec >= $trimSettings.startSec + 0.1);

  // ── Progress & header ───────────────────────────────────────────────────────
  let targetPct = $derived(
    $videoFiles.length === 0
      ? 0
      : (($videoSummary.done + $videoSummary.failed) / $videoFiles.length) * 100,
  );

  let headerText = $derived(
    $videoSummary.done > 0 || $videoSummary.failed > 0
      ? t("video.headerDone", { done: $videoSummary.done, total: $videoFiles.length }) +
          ($videoSummary.failed > 0
            ? t("common.failedSuffix", { count: $videoSummary.failed })
            : "")
      : $videoFiles.length === 1
        ? t("video.videosSelectedOne", { count: $videoFiles.length })
        : t("video.videosSelectedOther", { count: $videoFiles.length }),
  );

  let gifDownloadError = $state<string | null>(null);
  let isGifInstalling = $state(false);

  let gifGateState = $derived.by<"idle" | "downloading" | "installing" | "error">(() => {
    if ($gifskiAvailable) return "idle";
    if (gifDownloadError) return "error";
    if (isGifInstalling) return "installing";
    if ($gifDownloadProgress !== null) return "downloading";
    return "idle";
  });

  onMount(() => {
    checkFfmpeg();
    checkGifski();
  });

  $effect(() => {
    const settings = $gifSettings;
    if ($videoMode === "gif" && $videoFiles.length > 0 && settings) {
      // Debounced like the compression-preview trigger below: the range/quality
      // sliders call gifSettings.update() on every drag tick, and each estimate
      // is a Tauri invoke — without the delay we'd spam IPC mid-drag.
      const timer = setTimeout(() => refreshGifSizeEstimate(), 300);
      return () => clearTimeout(timer);
    }
  });

  async function handleGifDownload() {
    gifDownloadError = null;
    isGifInstalling = false;
    try {
      await downloadGifski();
      isGifInstalling = true;
    } catch {
      gifDownloadError = t("video.gifDownloadErrorMessage");
    } finally {
      isGifInstalling = false;
    }
  }

  async function startGifExport() {
    const file = $videoFiles[0];
    if (!file) return;
    await exportGif(file);
  }

  async function startTrim() {
    const file = $videoFiles[0];
    if (!file || !trimValid) return;
    await trimVideoFile(file);
  }

  async function startAudioExtract() {
    const file = $videoFiles[0];
    if (!file) return;
    await extractAudioFile(file);
  }

  async function startCompression() {
    const pending = $videoFiles.filter((f) => f.status === "idle");
    isCompressing.set(true);
    try {
      for (const file of pending) {
        await compressVideoFile(file, $videoPreset, $resolvedVideoOutputDir);
        const updated = $videoFiles.find((f) => f.path === file.path);
        if (updated?.status === "cancelled") break;
      }
    } finally {
      isCompressing.set(false);
    }
  }

  async function compressMore() {
    resetVideoFilesToIdle();
    await startCompression();
  }

  async function browseOutputDir() {
    const selected = await open({ directory: true, multiple: false });
    if (selected && typeof selected === "string") {
      videoOutputDir.set(selected);
    }
  }

  async function browseFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("video.filePickerName"), extensions: [...VIDEO_EXTENSIONS] }],
    });
    if (selected) handleFiles(selected);
  }

  function handleFiles(paths: string[]) {
    const videoPaths = paths.filter((p) => VIDEO_EXTENSIONS_RE.test(p));
    if (videoPaths.length > 0) addVideoFiles(videoPaths);
  }

  onMount(() => onOpen("video", ({ files }) => handleFiles(files)));

  // ── Debounced preview trigger ───────────────────────────────────────────────
  $effect(() => {
    const filesSnapshot = $videoFiles;
    const presetSnapshot = $videoPreset;
    const privacySnapshot = $videoPrivacyMode;
    const compressing = $isCompressing;

    if (compressing) return;

    void presetSnapshot;
    void privacySnapshot;

    const idlePaths = filesSnapshot.filter((f) => f.status === "idle").map((f) => f.path);

    if (idlePaths.length === 0) return;

    const timer = setTimeout(() => {
      for (const path of idlePaths) {
        computeVideoPreview(path);
      }
    }, 300);
    return () => clearTimeout(timer);
  });

  // ── Post-success privacy chip ───────────────────────────────────────────────
  let showPrivacyChip = $state(false);
  let privacyChipCount = $state(0);
  let privacyChipMode = $state<Exclude<PrivacyMode, "off">>("smart");
  let privacyChipTimer: ReturnType<typeof setTimeout> | null = null;
  let lastAllDoneSignature = "";

  $effect(() => {
    const files = $videoFiles;
    const privacyActive = $videoPrivacyMode !== "off";
    const signature = files.length > 0 ? files.map((f) => `${f.path}:${f.status}`).join("|") : "";

    if (signature === lastAllDoneSignature) return;

    if (files.length > 0 && files.every((f) => f.status === "done") && privacyActive) {
      lastAllDoneSignature = signature;
      privacyChipCount = files.length;
      privacyChipMode = $videoPrivacyMode as Exclude<PrivacyMode, "off">;
      showPrivacyChip = true;

      if (privacyChipTimer !== null) clearTimeout(privacyChipTimer);
      privacyChipTimer = setTimeout(() => {
        showPrivacyChip = false;
      }, 4000);
    } else if (files.length === 0) {
      lastAllDoneSignature = "";
      showPrivacyChip = false;
      if (privacyChipTimer !== null) {
        clearTimeout(privacyChipTimer);
        privacyChipTimer = null;
      }
    }
  });

  // ── Estimate state ──────────────────────────────────────────────────────────
  let estimateState = $derived.by(() => {
    const summary = $videoPreviewSummary;
    if (!summary || summary.filesTotal === 0) return { kind: "hidden" as const };
    if (summary.filesReady < summary.filesTotal) return { kind: "loading" as const };
    if (summary.totalSaved > 0) {
      return {
        kind: "ready" as const,
        totalOriginal: summary.totalOriginal,
        totalEstimated: summary.totalEstimated,
        totalSaved: summary.totalSaved,
        savingsPct: summary.savingsPct,
        filesTotal: summary.filesTotal,
      };
    }
    return { kind: "no-gain" as const };
  });

  // Estimate hero number + % count up toward the target instead of snapping,
  // per animatedNumber's own reduced-motion guard (mirrors CompressPage).
  const estimatedPctTween = animatedNumber(0);
  const estimatedBytesTween = animatedNumber(0);
  const gifSizeTween = animatedNumber(0);

  $effect(() => {
    if (estimateState.kind === "ready") {
      estimatedPctTween.set(estimateState.savingsPct);
      estimatedBytesTween.set(estimateState.totalEstimated);
    }
  });

  $effect(() => {
    if ($gifSizeEstimate !== null) {
      gifSizeTween.set($gifSizeEstimate);
    }
  });
</script>

{#if $ffmpegStatus !== "ready"}
  <DownloadGate
    status={$ffmpegStatus}
    progress={$ffmpegDownloadProgress}
    icon={Film}
    ondownload={downloadFfmpeg}
    text={{
      ariaLabel: t("video.ffmpegSetupAriaLabel"),
      title: t("video.unlockHeroTitle"),
      line1: t("video.ffmpegNeedLine1"),
      line2: t("video.ffmpegNeedLine2"),
      trust: [t("video.trustPrivate"), t("video.trustOffline"), t("video.trustIndustry")],
      error: t("video.downloadErrorMessage"),
      button: t("video.downloadButton"),
      finePrint: t("video.downloadFinePrint"),
      downloadingAriaLabel: t("video.downloadingAriaLabel"),
      preparingTitle: t("video.preparingTitle"),
      preparingSubtitle: t("video.preparingSubtitle"),
    }}
  />
{:else}
  <!-- Full-height column: the mode bar on top and ToolShell filling the REAL
       remaining space. Without it, ToolShell's empty wrapper (height:100%)
       adds to the bar's height, so the DropZone sits off-center and a phantom
       scrollbar appears. -->
  <div class="video-flow">
    <!-- Mode toggle: centered, above DropZone / file list -->
    <div class="mode-bar">
      <SegmentedControl
        segments={modeSegments}
        bind:selected={$videoMode}
        label={t("video.modeAriaLabel")}
      />
    </div>

    <div class="tool-area">
      <ToolShell
        files={$videoFiles}
        isProcessing={$isCompressing || $gifState === "generating" || $audioState === "extracting"}
        {targetPct}
        progressLabel={t("common.progressLabel", {
          done: $videoSummary.done + $videoSummary.failed,
          total: $videoFiles.length,
        })}
        progressSublabel={$videoSummary.savedBytes > 0
          ? t("common.savedTotal", { amount: formatBytes($videoSummary.savedBytes) })
          : undefined}
        onfiles={handleFiles}
        onbrowse={browseFiles}
        onclear={clearVideoFiles}
        actionLabel={$videoMode === "gif"
          ? !$gifskiAvailable
            ? ""
            : $gifState === "generating"
              ? t("video.gifExportCancel")
              : t("video.gifExportAction")
          : $videoMode === "trim"
            ? trimValid
              ? t("video.trimAction")
              : ""
            : $videoMode === "audio"
              ? $audioState === "extracting"
                ? t("video.audioExtractCancel")
                : t("video.audioExtractAction")
              : $isCompressing
                ? t("video.compressCancel")
                : $videoSummary.pending === 0 && $videoFiles.length > 0
                  ? t("video.compressMoreAction")
                  : t("video.compressAction")}
        onaction={$videoMode === "gif"
          ? $gifState === "generating"
            ? cancelGifExport
            : startGifExport
          : $videoMode === "trim"
            ? startTrim
            : $videoMode === "audio"
              ? $audioState === "extracting"
                ? cancelAudioExtract
                : startAudioExtract
              : $isCompressing
                ? cancelCompression
                : $videoSummary.pending === 0 && $videoFiles.length > 0
                  ? compressMore
                  : startCompression}
        actionLoading={$videoMode === "trim" && $trimState === "trimming"}
        {headerText}
        dropZoneTitle={t("video.dropZoneTitle")}
        dropZoneFormatTags={["MP4", "MOV", "AVI", "MKV", "WebM", "M4V"]}
        dropZoneAcceptedExtensions={VIDEO_EXTENSIONS_RE}
        dropZoneFilePickerName={t("video.filePickerName")}
        dropZoneFilePickerExtensions={[...VIDEO_EXTENSIONS]}
        showThumbnails={false}
        placeholderIcon="video"
      >
        {#snippet headerSub()}
          {#if $videoSummary.savedBytes > 0}
            <span class="saved-total">
              {t("common.savedTotal", { amount: formatBytes($videoSummary.savedBytes) })}
            </span>
          {/if}
        {/snippet}

        {#snippet fileDetail(file)}<VideoFileDetail {file} />{/snippet}
        {#snippet fileStatus(file)}<VideoFileStatus {file} />{/snippet}
        {#snippet estimateCard()}
          <EstimateCard
            estimate={estimateState}
            pct={estimatedPctTween.current}
            bytes={estimatedBytesTween.current}
            gifBytes={gifSizeTween.current}
          />
        {/snippet}

        <!-- Ajustes accordion -->
        <div class="control-group accordion">
          <button
            class="accordion-header"
            onclick={() => (settingsOpen = !settingsOpen)}
            type="button"
            aria-expanded={settingsOpen}
            aria-controls="video-settings-body"
          >
            <span class="label">{accordionHeader}</span>
            <span class="accordion-chevron" class:open={settingsOpen}>
              <ChevronDown size={14} />
            </span>
          </button>

          {#if settingsOpen}
            <div
              id="video-settings-body"
              class="accordion-body"
              transition:slide={{ duration: 180 }}
            >
              {#if $videoMode === "compress"}
                <CompressPanel />
              {:else if $videoMode === "trim"}
                <TrimPanel />
              {:else if $videoMode === "audio"}
                <AudioPanel />
              {:else}
                <GifPanel gateState={gifGateState} ondownload={handleGifDownload} />
              {/if}

              <!-- Carpeta output — visible in both modes -->
              {#if $videoMode === "compress" || $videoMode === "trim" || $videoMode === "audio" || $gifskiAvailable}
                <div class="control-group">
                  <span class="label">{t("video.folderLabel")}</span>
                  <button class="btn-ghost output-btn" onclick={browseOutputDir}>
                    <FolderOpen size={14} />
                    {$resolvedVideoOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
                  </button>
                </div>
              {/if}
            </div>
          {/if}
        </div>

        <JobStatus />
      </ToolShell>
    </div>
  </div>

  <PrivacyToast
    visible={showPrivacyChip}
    message={privacyChipText[privacyChipMode](privacyChipCount)}
  />
{/if}

<style>
  /* ── Mode bar (above DropZone/ToolShell) ── */
  .video-flow {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  /* ToolShell's empty state (height:100%) resolves against this flex area,
     so the DropZone centers in the real space under the bar. In the results
     state, tall content overflows visibly and still scrolls through
     .content-area, as before. */
  .tool-area {
    flex: 1;
    min-height: 0;
  }

  .mode-bar {
    display: flex;
    justify-content: center;
    padding: 0 0 20px;
    flex-shrink: 0;
  }

  .saved-total {
    font-size: 13px;
    color: var(--accent-text);
    font-weight: 500;
  }

  /* ── Accordion ── */
  .accordion {
    width: 100%;
  }

  .accordion-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 0;
    background: none;
    border: none;
    cursor: pointer;
    text-align: left;
  }

  .accordion-chevron {
    color: var(--text-muted);
    transition: transform 0.2s ease;
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }

  .accordion-chevron.open {
    transform: rotate(180deg);
  }

  .accordion-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 12px;
  }

  @media (prefers-reduced-motion: reduce) {
    .accordion-chevron {
      transition: none;
    }
  }
</style>
