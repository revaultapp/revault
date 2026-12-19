<script lang="ts">
  import { getCurrentWebview, invoke, open } from "#lib/ipc/index.ts";
  import { onMount } from "svelte";
  import {
    Trash2,
    FolderOpen,
    Search,
    ChevronRight,
    CircleX,
    Layers,
    HardDrive,
    Lock,
  } from "@lucide/svelte";
  import ProgressRing from "#lib/ui/ProgressRing.svelte";
  import VaultDial from "#lib/ui/VaultDial.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import CloudFolders, { skipNote } from "#lib/ui/CloudFolders.svelte";
  import DuplicateGroupList from "./DuplicateGroupList.svelte";
  import {
    type DuplicateGroup,
    duplicateGroups,
    isScanning,
    totalFound,
    scanError,
    scanComplete,
    notDownloaded,
    skippedLibraries,
    scanForDuplicates,
    cancelScan,
    clearResults,
    scanProgress,
    scanMode,
    setMode,
    wastedBytes,
  } from "./dedupe.ts";
  import { formatBytes, runWithConcurrency } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { onOpen } from "#lib/shared/nav.ts";

  let modeSegments = $derived([
    { id: "exact", label: t("analyze.modeExact") },
    { id: "similar", label: t("analyze.modeSimilar") },
  ] as const);

  let modeSelection = $state<string>($scanMode);

  $effect(() => {
    modeSelection = $scanMode;
  });

  // Both mode blurbs stay mounted and cross-fade in place (see .mode-copy-stack).
  // Keeping both lets the grid reserve the taller copy's height, so switching
  // Exact/Similar never reflows the card or nudges the CTA.
  let exactDescription = $derived(t("analyze.modeDescExact"));
  let exactDescriptionDetail = $derived(t("analyze.modeDescExactDetail"));
  let similarDescription = $derived(t("analyze.modeDescSimilar"));
  let similarDescriptionDetail = $derived(t("analyze.modeDescSimilarDetail"));

  let selectedFolders = $state<string[]>([]);
  let expandedGroups = $state<Set<string>>(new Set());
  let deletedPaths = $state<Set<string>>(new Set());
  let isDragging = $state(false);
  let thumbnails = $state<Record<string, string>>({});

  onMount(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "over") {
        isDragging = true;
      } else if (event.payload.type === "drop") {
        isDragging = false;
        const paths = event.payload.paths;
        // Filter to only paths that don't look like image files (Analyze expects folders)
        const folders = paths.filter((p: string) => {
          const ext = p.split(".").pop()?.toLowerCase();
          const imageExts = [
            "jpg",
            "jpeg",
            "png",
            "webp",
            "heic",
            "heif",
            "tiff",
            "tif",
            "bmp",
            "gif",
            "avif",
            "jxl",
          ];
          return !ext || !imageExts.includes(ext);
        });
        addFolders(folders);
      } else {
        isDragging = false;
      }
    });
    return () => {
      unlisten.then((fn: () => void) => fn());
    };
  });

  function remaining(g: DuplicateGroup) {
    return g.files.filter((f) => !deletedPaths.has(f.path)).length;
  }

  // A group stops being a duplicate group once only its original is left.
  let visibleGroups = $derived($duplicateGroups.filter((g) => remaining(g) > 1));

  let totalWastedSpace = $derived(
    visibleGroups.reduce((acc, g) => acc + wastedBytes(g, deletedPaths), 0),
  );

  let groupsTitle = $derived.by(() => {
    const count = visibleGroups.length;
    if ($scanMode === "similar") {
      return count === 1
        ? t("analyze.groupsFoundSimilarOne", { count })
        : t("analyze.groupsFoundSimilarOther", { count });
    }
    return count === 1
      ? t("analyze.groupsFoundDuplicateOne", { count })
      : t("analyze.groupsFoundDuplicateOther", { count });
  });

  let visibleFileCount = $derived(visibleGroups.reduce((acc, g) => acc + remaining(g), 0));

  // Lazily fetch thumbnails only for files inside expanded groups (collapsed
  // groups don't need one yet), bounded like ToolShell.
  $effect(() => {
    const pending = visibleGroups
      .filter((group) => expandedGroups.has(group.hash))
      .flatMap((group) => group.files.map((f) => f.path))
      .filter((path) => thumbnails[path] === undefined);
    for (const path of pending) thumbnails[path] = ""; // mark as loading
    runWithConcurrency(pending, async (path) => {
      try {
        thumbnails[path] = await invoke<string>("generate_thumbnail", { path });
      } catch {
        thumbnails[path] = "error";
      }
    });
  });

  // Scan/Cancel buttons unmount while scanning; move focus to the outcome heading when it appears.
  let focusHeadingOnMount = false;
  $effect(() => {
    if ($isScanning) focusHeadingOnMount = true;
  });
  function focusAfterScan(el: HTMLElement) {
    if (!focusHeadingOnMount) return;
    focusHeadingOnMount = false;
    el.focus();
  }

  let progressPct = $derived(
    $scanProgress && $scanProgress.total > 0
      ? Math.round(($scanProgress.current / $scanProgress.total) * 100)
      : 0,
  );

  let ringPct = $derived($scanProgress?.phase === "grouping" ? 100 : progressPct);

  async function browseFolders() {
    const selected = await open({
      directory: true,
      multiple: true,
    });
    if (selected) addFolders(Array.isArray(selected) ? selected : [selected]);
  }

  function addFolders(folders: string[]) {
    const newFolders = folders.filter((f) => !selectedFolders.includes(f));
    if (newFolders.length === 0) return;
    selectedFolders = [...selectedFolders, ...newFolders];
    clearResults();
    deletedPaths = new Set();
    expandedGroups = new Set();
  }

  onMount(() => onOpen("duplicates", ({ folders }) => addFolders(folders)));

  function removeFolder(path: string) {
    selectedFolders = selectedFolders.filter((f) => f !== path);
    clearResults();
    deletedPaths = new Set();
    expandedGroups = new Set();
  }

  async function startScan() {
    if (selectedFolders.length === 0) return;
    deletedPaths = new Set();
    expandedGroups = new Set();
    await scanForDuplicates(selectedFolders);
    if ($totalFound > 0) {
      activity.add({ type: "analyze", fileCount: $totalFound, savedBytes: 0 });
    }
  }

  function scanCloudFolder(path: string) {
    selectedFolders = [path];
    return startScan();
  }

  function handleModeSelect(mode: string) {
    setMode(mode as "exact" | "similar");
  }

  async function stopScan() {
    await cancelScan();
  }

  function clearAll() {
    selectedFolders = [];
    clearResults();
    deletedPaths = new Set();
    expandedGroups = new Set();
  }

  function folderName(path: string): string {
    return path.split(/[\\/]/).pop() ?? path;
  }
</script>

<p class="visually-hidden" role="status">
  {$scanComplete
    ? $duplicateGroups.length > 0
      ? groupsTitle
      : t("analyze.noDuplicatesTitle")
    : ""}
</p>

{#snippet notDownloadedNote()}
  {@const note = skipNote($notDownloaded, $skippedLibraries)}
  {#if note}
    <p class="not-downloaded">{note}</p>
  {/if}
{/snippet}

{#snippet errorBanner()}
  {#if $scanError}
    <div class="error-banner" role="alert">
      <span class="error-text">{$scanError}</span>
      <button
        class="error-dismiss"
        onclick={() => scanError.set(null)}
        aria-label={t("analyze.dismissErrorAriaLabel")}
      >
        ×
      </button>
    </div>
  {/if}
{/snippet}

{#if selectedFolders.length === 0}
  <div class="empty-view">
    <div class="folder-drop-zone" class:dragging={isDragging}>
      <div class="door"><VaultDial door active={isDragging} /></div>
      <h2 class="drop-title">{t("analyze.dropTitle")}</h2>
      <p class="drop-subtitle">{t("analyze.dropSubtitle")}</p>

      <!-- Decorative — the same flow is already spelled out in the title,
           subtitle, and action button below, so it's redundant for AT users. -->
      <div class="flow-diagram" aria-hidden="true">
        <span class="flow-step">
          <Search size={14} class="flow-icon" />
          {t("analyze.flowStepScan")}
        </span>
        <ChevronRight size={12} class="flow-arrow" />
        <span class="flow-step">
          <Layers size={14} class="flow-icon" />
          {t("analyze.flowStepGroup")}
        </span>
        <ChevronRight size={12} class="flow-arrow" />
        <span class="flow-step">
          <HardDrive size={14} class="flow-icon" />
          {t("analyze.flowStepReclaim")}
        </span>
      </div>

      <SegmentedControl
        segments={modeSegments}
        bind:selected={modeSelection}
        onselect={handleModeSelect}
        label={t("analyze.matchModeAriaLabel")}
      />
      <div class="mode-copy-stack">
        <div
          class="mode-copy"
          class:is-active={modeSelection === "exact"}
          aria-hidden={modeSelection !== "exact"}
        >
          <p class="mode-description">{exactDescription}</p>
          <p class="mode-detail">{exactDescriptionDetail}</p>
        </div>
        <div
          class="mode-copy"
          class:is-active={modeSelection === "similar"}
          aria-hidden={modeSelection !== "similar"}
        >
          <p class="mode-description">{similarDescription}</p>
          <p class="mode-detail">{similarDescriptionDetail}</p>
        </div>
      </div>
      <Button onclick={browseFolders} aria-label={t("analyze.chooseFoldersAriaLabel")}>
        <FolderOpen size={16} />
        {t("analyze.chooseFolders")}
      </Button>
      <CloudFolders onpick={scanCloudFolder} />
      <p class="local-note"><Lock size={12} />{t("dropZone.localNote")}</p>
    </div>
  </div>
{:else if $isScanning}
  <div class="scanning-view">
    <ProgressRing
      targetPct={ringPct}
      label={$scanProgress?.phase === "grouping"
        ? t("analyze.groupingLabel")
        : t("analyze.scanningFilesLabel")}
      sublabel={$scanProgress
        ? t("analyze.scanProgressSublabel", {
            current: $scanProgress.current,
            total: $scanProgress.total,
          })
        : selectedFolders.length === 1
          ? t("analyze.folderCountOne", { count: selectedFolders.length })
          : t("analyze.folderCountOther", { count: selectedFolders.length })}
    />
    <div class="scanning-actions">
      <Button
        variant="ghost"
        danger
        onclick={stopScan}
        aria-label={t("analyze.cancelScanAriaLabel")}
      >
        <CircleX size={14} />
        {t("analyze.cancel")}
      </Button>
    </div>
  </div>
{:else if $duplicateGroups.length === 0}
  <div class="empty-view">
    <div class="no-dupes">
      {@render errorBanner()}
      <Search size={40} strokeWidth={1.5} />
      {#if $scanComplete}
        <p class="no-dupes-title" tabindex="-1" {@attach focusAfterScan}>
          {t("analyze.noDuplicatesTitle")}
        </p>
        <p class="no-dupes-sub">{t("analyze.noDuplicatesSub")}</p>
        {@render notDownloadedNote()}
      {:else}
        <p class="no-dupes-title" tabindex="-1" {@attach focusAfterScan}>
          {t("analyze.readyToScanTitle")}
        </p>
      {/if}
      <div class="folders-added">
        {#each selectedFolders as folder (folder)}
          <span class="folder-chip">
            <FolderOpen size={12} />
            {folderName(folder)}
            <button
              class="chip-remove"
              onclick={() => removeFolder(folder)}
              aria-label={t("analyze.removeFolderAriaLabel", { name: folderName(folder) })}
            >
              ×
            </button>
          </span>
        {/each}
      </div>
      <Button onclick={startScan}>
        <Search size={14} />
        {$scanComplete ? t("analyze.rescan") : t("analyze.scan")}
      </Button>
    </div>
  </div>
{:else}
  <div class="results-view">
    {@render errorBanner()}
    <div class="header">
      <div class="header-left">
        <div class="title-row">
          <h2 tabindex="-1" {@attach focusAfterScan}>{groupsTitle}</h2>
          <span class="mode-tag">
            {$scanMode === "similar" ? t("analyze.modeTagSimilar") : t("analyze.modeTagExact")}
          </span>
        </div>
        <span class="sub">
          {t("analyze.filesWastedSummary", {
            count: visibleFileCount,
            size: formatBytes(totalWastedSpace),
          })}
        </span>
        {@render notDownloadedNote()}
      </div>
      <div class="header-actions">
        <Button
          variant="ghost"
          onclick={browseFolders}
          aria-label={t("analyze.addMoreFoldersAriaLabel")}
        >
          <FolderOpen size={14} />
          {t("analyze.addFolders")}
        </Button>
        <Button variant="ghost" onclick={clearAll} aria-label={t("analyze.clearAllAriaLabel")}>
          <Trash2 size={14} />
          {t("analyze.clear")}
        </Button>
      </div>
    </div>

    <div class="folders-bar">
      <SegmentedControl
        segments={modeSegments}
        bind:selected={modeSelection}
        onselect={handleModeSelect}
        label={t("analyze.matchModeAriaLabel")}
      />
      {#each selectedFolders as folder (folder)}
        <span class="folder-chip">
          <FolderOpen size={12} />
          {folderName(folder)}
          <button
            class="chip-remove"
            onclick={() => removeFolder(folder)}
            aria-label={t("analyze.removeFolderAriaLabel", { name: folderName(folder) })}
          >
            ×
          </button>
        </span>
      {/each}
      {#if selectedFolders.length > 0}
        <Button onclick={startScan} disabled={$isScanning}>
          <Search size={14} />
          {t("analyze.scan")}
        </Button>
      {/if}
    </div>

    <DuplicateGroupList groups={visibleGroups} bind:deletedPaths bind:expandedGroups {thumbnails} />
  </div>
{/if}

<style>
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  /* min-height, not height: a card taller than the window (900×600) grows the
     page and scrolls, instead of being cut off above and below the centre. */
  .empty-view {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 100%;
  }

  /* The vault door panel, like DropZone.svelte. */
  .folder-drop-zone {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    width: min(600px, 100%);
    padding: 36px 48px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
    text-align: center;
    transition:
      transform var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  /* Drag-over feedback — same language as DropZone.svelte's .dragging state. */
  .folder-drop-zone.dragging {
    border-color: var(--accent);
    box-shadow:
      var(--shadow-xs),
      0 0 0 4px var(--accent-glow);
    transform: scale(1.02);
  }

  .door {
    width: 112px;
    margin-bottom: 4px;
  }

  @media (max-height: 720px) {
    .door {
      width: 80px;
    }
  }

  .drop-title {
    font-size: 18px;
    font-weight: 800;
    color: var(--text-primary);
    letter-spacing: -0.02em;
  }

  .not-downloaded {
    font-size: 12px;
    color: var(--text-muted);
  }

  .drop-subtitle {
    font-size: 13px;
    color: var(--text-muted);
    margin-top: -8px;
  }

  .flow-diagram {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  .flow-step {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.02em;
    color: var(--text-muted);
  }

  .flow-step :global(.flow-icon) {
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .local-note {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .flow-diagram :global(.flow-arrow) {
    color: var(--text-muted);
    opacity: 0.5;
    flex-shrink: 0;
  }

  .mode-description {
    max-width: 280px;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-muted);
  }

  /* Both mode blurbs share a single grid cell, so the block is always as tall
     as the taller copy and the CTA below never shifts when the mode changes.
     The swap is then a pure in-place cross-fade instead of a reflow. */
  .mode-copy-stack {
    display: grid;
    justify-items: center;
  }

  /* The method detail is visible text: an (i) icon with a native title
     shows no tooltip in WKWebView (macOS), so it was never seen. */
  .mode-copy {
    grid-area: 1 / 1;
    align-self: start;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    opacity: 0;
    pointer-events: none;
    /* Leaving copy fades out fast; the entering copy (below) waits a beat and
       fades in slower — exit-faster-than-enter keeps the two texts from
       muddying each other mid-swap. Reduced-motion is zeroed globally. */
    transition: opacity var(--duration-fast) var(--ease-out);
  }

  .mode-copy.is-active {
    opacity: 1;
    pointer-events: auto;
    transition: opacity var(--duration-normal) var(--ease-out) 80ms;
  }

  .mode-detail {
    max-width: 340px;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--text-muted);
    opacity: 0.8;
    text-wrap: balance;
  }

  .scanning-view {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 18px;
    height: 100%;
  }

  .scanning-actions {
    display: flex;
    justify-content: center;
  }

  .results-view {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 28px;
    height: 100%;
    overflow: hidden;
  }

  .error-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    background: var(--danger-bg);
    border: 1px solid var(--danger);
    border-radius: var(--radius-sm);
    color: var(--danger);
    font-size: 13px;
  }

  .error-text {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error-dismiss {
    background: none;
    border: none;
    color: var(--danger);
    cursor: pointer;
    font-size: 18px;
    line-height: 1;
    padding: 0;
    flex-shrink: 0;
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
  }

  .header-left {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .header h2 {
    font-size: 18px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .mode-tag {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-secondary);
    background: var(--navy-bg);
    padding: 2px 8px;
    border-radius: 4px;
  }

  .sub {
    font-size: 13px;
    color: var(--text-muted);
  }

  .header-actions {
    display: flex;
    gap: 8px;
  }

  .folders-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    padding: 12px 16px;
    background: var(--bg-card);
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-xs);
  }

  .folder-chip {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    background: var(--navy-bg);
    border-radius: 6px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .chip-remove {
    background: none;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 14px;
    line-height: 1;
    padding: 0 0 0 2px;
  }

  .chip-remove:hover {
    color: var(--danger);
  }

  .no-dupes {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    color: var(--text-muted);
    padding: 64px;
  }

  .no-dupes-title {
    font-size: 18px;
    font-weight: 600;
    color: var(--text-primary);
    margin-top: 8px;
  }

  .no-dupes-sub {
    font-size: 13px;
    color: var(--text-muted);
  }

  .folders-added {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: center;
    margin: 8px 0;
  }
</style>
