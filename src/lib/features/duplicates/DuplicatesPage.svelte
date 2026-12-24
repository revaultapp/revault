<script lang="ts">
  import { errorMessage, getCurrentWebview, invoke, open } from "#lib/ipc/index.ts";
  import { onMount, tick } from "svelte";
  import { Trash2, FolderOpen } from "@lucide/svelte";
  import ProgressRing from "#lib/ui/ProgressRing.svelte";
  import RunSummary from "#lib/ui/RunSummary.svelte";
  import Button from "#lib/ui/Button.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import Art from "#lib/ui/Art.svelte";
  import Seal from "#lib/ui/Seal.svelte";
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
    unreadable,
    scanForDuplicates,
    cancelScan,
    clearResults,
    scanProgress,
    scanMode,
    setMode,
    wastedBytes,
    copiesToTrash,
    freedBytes,
    selectedFolders,
    deletedPaths,
    isMovingToTrash,
  } from "./dedupe.ts";
  import { IMAGE_EXTENSIONS_RE } from "#lib/shared/types.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";
  import { onOpen } from "#lib/shared/nav.ts";

  let isDragging = $state(false);
  // The bulk move asks once, in place, before anything goes to the Trash.
  let confirming = $state(false);
  let confirmButton = $state<HTMLButtonElement>();

  const count = (n: number) => new Intl.NumberFormat(getLocale()).format(n);

  function remaining(g: DuplicateGroup) {
    return g.files.filter((f) => !$deletedPaths.has(f.path)).length;
  }

  // A group stops being a duplicate group once only the photo that stays is left.
  let visibleGroups = $derived($duplicateGroups.filter((g) => remaining(g) > 1));
  let copies = $derived(visibleGroups.reduce((acc, g) => acc + remaining(g) - 1, 0));
  let wasted = $derived(visibleGroups.reduce((acc, g) => acc + wastedBytes(g, $deletedPaths), 0));
  let allCleared = $derived(
    $scanComplete && $duplicateGroups.length > 0 && visibleGroups.length === 0,
  );
  let freed = $derived(freedBytes($duplicateGroups, $deletedPaths));
  let note = $derived(
    [
      $unreadable > 0 &&
        t($unreadable === 1 ? "analyze.unreadableOne" : "analyze.unreadableOther", {
          count: count($unreadable),
        }),
      skipNote($notDownloaded, $skippedLibraries),
    ]
      .filter(Boolean)
      .join(" · "),
  );
  let noneTitle = $derived(t($unreadable > 0 ? "analyze.noneReadTitle" : "analyze.noneTitle"));
  let modes = $derived([
    { value: "exact" as const, label: t("analyze.exactTitle"), hint: t("analyze.exactDesc") },
    { value: "similar" as const, label: t("analyze.similarTitle"), hint: t("analyze.similarDesc") },
  ]);

  let ringPct = $derived(
    $scanProgress?.phase === "grouping"
      ? 100
      : $scanProgress && $scanProgress.total > 0
        ? Math.round(($scanProgress.current / $scanProgress.total) * 100)
        : 0,
  );

  // The scan's controls unmount while it runs; move focus to the outcome heading when it appears.
  let focusHeadingOnMount = false;
  $effect(() => {
    if ($isScanning) focusHeadingOnMount = true;
  });
  function focusAfterScan(el: HTMLElement) {
    if (!focusHeadingOnMount) return;
    focusHeadingOnMount = false;
    el.focus();
  }

  onMount(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "over") {
        isDragging = true;
      } else if (event.payload.type === "drop") {
        isDragging = false;
        // Anything that is not a photo is taken as a folder, so "Trip.2024" is not mistaken for a file.
        addFolders(event.payload.paths.filter((p: string) => !IMAGE_EXTENSIONS_RE.test(p)));
      } else {
        isDragging = false;
      }
    });
    return () => {
      unlisten.then((fn: () => void) => fn());
    };
  });
  onMount(() => onOpen("duplicates", ({ folders }) => addFolders(folders)));

  async function browseFolders() {
    const selected = await open({ directory: true, multiple: true });
    if (selected) addFolders(Array.isArray(selected) ? selected : [selected]);
  }

  // One step: choosing a folder starts the search.
  function addFolders(folders: string[]) {
    // The backend runs one search at a time; a folder dropped mid-search waits for the result.
    if ($isScanning) return;
    const fresh = folders.filter((f) => !$selectedFolders.includes(f));
    if (fresh.length === 0) return;
    $selectedFolders = [...$selectedFolders, ...fresh];
    void startScan();
  }

  async function startScan() {
    $deletedPaths = new Set();
    confirming = false;
    await scanForDuplicates($selectedFolders);
    if ($totalFound > 0) activity.add({ type: "analyze", fileCount: $totalFound, savedBytes: 0 });
  }

  function scanCloudFolder(path: string) {
    $selectedFolders = [];
    addFolders([path]);
  }

  function newSearch() {
    confirming = false;
    clearResults();
  }

  async function stopScan() {
    await cancelScan();
    newSearch();
  }

  async function askToMove() {
    confirming = true;
    await tick();
    confirmButton?.focus();
  }

  // Every copy at once; the photo that stays in each group is never sent. The backend
  // still refuses files inside a photo library another app manages (#128).
  async function moveCopies() {
    const targets = copiesToTrash(visibleGroups, $deletedPaths);
    if (targets.length === 0) return;
    $isMovingToTrash = true;
    try {
      const results = await invoke<{ path: string; success: boolean; error?: string }[]>(
        "delete_files",
        { paths: targets.map((f) => f.path) },
      );
      const moved = results.filter((r) => r.success).map((r) => r.path);
      $deletedPaths = new Set([...$deletedPaths, ...moved]);
      const failed = results.find((r) => !r.success);
      if (failed) scanError.set(failed.error ?? t("analyze.failedToDeleteFile"));
    } catch (e) {
      scanError.set(errorMessage(e));
    } finally {
      $isMovingToTrash = false;
      confirming = false;
    }
  }
</script>

<p class="visually-hidden" role="status">
  {$scanComplete
    ? copies > 0
      ? t(copies === 1 ? "analyze.resultTitleOne" : "analyze.resultTitleOther", {
          count: count(copies),
          size: formatBytes(wasted),
        })
      : noneTitle
    : ""}
</p>

{#snippet errorLine()}
  {#if $scanError}
    <p class="error" role="alert">{$scanError}</p>
  {/if}
{/snippet}

{#if $selectedFolders.length === 0}
  <div class="center">
    <section class="intro" class:dragging={isDragging}>
      <div class="intro-art"><Art kind="duplicates" /></div>
      <h2 class="intro-title">{t("analyze.title")}</h2>
      <p class="intro-sub">{t("analyze.sub")}</p>
      <div class="modes">
        <ChoiceGroup
          label={t("analyze.lookFor")}
          options={modes}
          value={$scanMode}
          onchange={setMode}
          row
        />
      </div>
      <div class="pick">
        <Button size="lg" onclick={browseFolders}>
          <FolderOpen size={16} />
          {t("analyze.chooseFolder")}
        </Button>
      </div>
      <CloudFolders onpick={scanCloudFolder} />
      <p class="local"><Seal size={14} />{t("dropZone.localNote")}</p>
    </section>
  </div>
{:else if $isScanning}
  <div class="scanning">
    <ProgressRing
      targetPct={ringPct}
      label={t("analyze.scanning")}
      sublabel={$scanProgress && $scanProgress.total > 0
        ? t("analyze.progress", {
            current: count($scanProgress.current),
            total: count($scanProgress.total),
          })
        : undefined}
    />
    <Button variant="ghost" onclick={stopScan} aria-label={t("analyze.cancelScanAriaLabel")}>
      {t("analyze.cancel")}
    </Button>
  </div>
{:else if allCleared}
  <div class="done">
    <RunSummary
      title={t("analyze.doneTitle", { size: formatBytes(freed) })}
      detail={t($deletedPaths.size === 1 ? "analyze.doneDetailOne" : "analyze.doneDetailOther", {
        count: count($deletedPaths.size),
      })}
      actionLabel={t("analyze.newSearch")}
      onaction={newSearch}
    />
    {@render errorLine()}
  </div>
{:else if visibleGroups.length === 0}
  <div class="center">
    <section class="intro">
      <div class="intro-art"><Art kind="nodup" /></div>
      <h2 class="intro-title" tabindex="-1" {@attach focusAfterScan}>
        {$scanError ? t("home.scanFailed") : noneTitle}
      </h2>
      {#if $scanError || $unreadable === 0}
        <p class="intro-sub">{$scanError ?? t("analyze.noneSub")}</p>
      {/if}
      {#if note}<p class="intro-sub">{note}</p>{/if}
      <div class="pick">
        <Button onclick={newSearch}>{t("analyze.newSearch")}</Button>
      </div>
    </section>
  </div>
{:else}
  <div class="results">
    <section class="summary">
      <div class="sum-text">
        <span class="sum-tag">
          {$scanMode === "similar" ? t("analyze.similarTitle") : t("analyze.exactTitle")} ·
          {$selectedFolders.map((f) => f.split(/[\\/]/).pop()).join(", ")}
        </span>
        <h2 class="sum-title" tabindex="-1" {@attach focusAfterScan}>
          {t(copies === 1 ? "analyze.resultTitleOne" : "analyze.resultTitleOther", {
            count: count(copies),
            size: formatBytes(wasted),
          })}
        </h2>
        <p class="sum-sub">
          {confirming
            ? t($scanMode === "similar" ? "analyze.confirmSimilar" : "analyze.confirmExact")
            : t("analyze.resultSub")}
        </p>
        {#if note}<p class="sum-sub">{note}</p>{/if}
      </div>
      <div class="sum-actions">
        {#if confirming}
          <Button
            size="lg"
            class="confirm-move"
            loading={$isMovingToTrash}
            onclick={moveCopies}
            bind:el={confirmButton}
          >
            <Trash2 size={16} />
            {t("analyze.confirmMove")}
          </Button>
          <Button variant="ghost" onclick={() => (confirming = false)}>
            {t("analyze.cancel")}
          </Button>
        {:else}
          <Button size="lg" class="move-all" onclick={askToMove}>
            <Trash2 size={16} />
            {t(copies === 1 ? "analyze.trashAllOne" : "analyze.trashAllOther", {
              count: count(copies),
            })}
          </Button>
          <Button variant="ghost" onclick={newSearch}>{t("analyze.newSearch")}</Button>
        {/if}
      </div>
    </section>
    {@render errorLine()}
    <DuplicateGroupList groups={visibleGroups} />
  </div>
{/if}

<style>
  .center {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 100%;
  }

  .intro {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: min(640px, 100%);
    padding: 32px 40px;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--glass-shadow);
    backdrop-filter: var(--glass-blur);
    text-align: center;
    transition:
      border-color var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out);
  }

  .intro.dragging {
    border-color: var(--accent);
    box-shadow:
      var(--glass-shadow),
      0 0 0 4px var(--accent-subtle);
  }

  .intro-art {
    width: 240px;
    height: 150px;
    margin-bottom: 8px;
  }

  .intro-title {
    color: var(--text-primary);
    font-size: 24px;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }

  .intro-title:focus {
    outline: none;
  }

  .intro-sub {
    max-width: 440px;
    color: var(--text-secondary);
    font-size: 15px;
    text-wrap: pretty;
  }

  .modes {
    width: 100%;
    margin: 12px 0 4px;
    text-align: left;
  }

  .pick {
    margin: 8px 0 4px;
  }

  .local {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 500;
  }

  .scanning {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    height: 100%;
  }

  .done {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
    min-height: 0;
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 16px 24px;
    padding: 20px 24px;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--glass-shadow);
    backdrop-filter: var(--glass-blur);
  }

  .sum-text {
    display: flex;
    flex: 1 1 320px;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .sum-tag {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
  }

  .sum-title {
    color: var(--text-primary);
    font-size: 24px;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }

  .sum-title:focus {
    outline: none;
  }

  .sum-sub {
    max-width: 560px;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .sum-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .error {
    color: var(--danger-text);
    font-size: 13px;
    font-weight: 600;
  }

  @media (max-height: 700px) {
    .intro {
      padding: 20px 32px;
    }

    .intro-art {
      width: 180px;
      height: 112px;
      margin-bottom: 0;
    }

    .intro-title {
      font-size: 20px;
    }
  }
</style>
