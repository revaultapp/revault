<script lang="ts">
  import { getCurrentWebview, open } from "#lib/ipc/index.ts";
  import { onMount, tick } from "svelte";
  import ActionPanel from "#lib/ui/ActionPanel.svelte";
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import CloudFolders from "#lib/ui/CloudFolders.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import FileList from "#lib/ui/FileList.svelte";
  import Meter from "#lib/ui/Meter.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import ToolLayout from "#lib/ui/ToolLayout.svelte";
  import DuplicateGroupList from "./DuplicateGroupList.svelte";
  import {
    baseName,
    clearResults,
    copiesToTrash,
    deletedPaths,
    duplicateGroups,
    errorRead,
    freedBytes,
    isMovingToTrash,
    isScanning,
    moveToTrash,
    movingCount,
    notDownloaded,
    scanComplete,
    scanError,
    scanForDuplicates,
    scanMode,
    scanProgress,
    selectedFolders,
    setMode,
    skippedLibraries,
    totalFound,
    totalScanned,
    unreadable,
  } from "./dedupe.ts";
  import { IMAGE_EXTENSIONS } from "#lib/shared/types.ts";
  import { formatBytes, formatCount } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { onOpen } from "#lib/shared/nav.ts";

  // Anything that is not a photo is taken as a folder, so "Trip.2024" is not mistaken for a file.
  const NOT_A_PHOTO = new RegExp(`^(?!.*\\.(${IMAGE_EXTENSIONS.join("|")})$)`, "i");

  let confirming = $state(false);
  let showUnseen = $state(false);
  let mainButton = $state<HTMLButtonElement>();

  // A group stops being a duplicate group once only the photo that stays is left.
  let groups = $derived(
    $duplicateGroups.filter((g) => g.files.some((f, i) => i > 0 && !$deletedPaths.has(f.path))),
  );
  let copies = $derived(copiesToTrash(groups, $deletedPaths));
  let similar = $derived($scanMode === "similar");
  let folder = $derived($selectedFolders.map(baseName).join(", "));
  let unseen = $derived(
    [
      [t("analyze.unseenCloud"), $notDownloaded] as const,
      [t("analyze.unseenLibrary"), $skippedLibraries] as const,
      [t("analyze.unseenUnreadable"), $unreadable] as const,
    ].filter(([, count]) => count > 0),
  );
  let view = $derived.by(() => {
    if ($isScanning) return "scanning";
    if (groups.length > 0) return "results";
    if ($duplicateGroups.length > 0) return "done";
    if ($scanError || ($unreadable > 0 && $totalScanned === 0)) return "failed";
    return $scanComplete ? "none" : "start";
  });

  /** The words of the drop zone: nothing searched yet, nothing left, or nothing found. */
  let drop = $derived.by((): { title: string; sub: string; facts: [string, string][] } => {
    if (view !== "done" && view !== "none")
      return {
        title: t("analyze.dropTitle"),
        sub: t("analyze.dropSub"),
        facts: [
          [t("analyze.factSee"), t("analyze.factSeeSub")],
          [t("analyze.factTrash"), t("analyze.factTrashSub")],
        ],
      };
    const all =
      view === "done" && $selectedFolders.length === 1
        ? t("analyze.doneTitle", { name: folder })
        : t("analyze.noneTitle");
    const facts: [string, string][] = [];
    if (view === "done") {
      const gone = $deletedPaths.size;
      facts.push(
        [
          t("analyze.factStays"),
          t(similar ? "analyze.factStaysSimilar" : "analyze.factStaysExact"),
        ],
        [
          t(gone === 1 ? "analyze.trashedOne" : "analyze.trashedOther", {
            count: formatCount(gone),
          }),
          t("analyze.trashedSub"),
        ],
      );
    } else {
      if (unseen.length === 0) facts.push([t("analyze.factWhere"), t("analyze.factWhereSub")]);
      if (!similar) facts.push([t("analyze.factOnlyExact"), t("analyze.factOnlyExactSub")]);
    }
    return {
      title: unseen.length > 0 ? t("analyze.nonePartTitle") : all,
      sub: t("analyze.dropAnother"),
      facts,
    };
  });

  const size = (bytes: number) => {
    const [figure, unit] = formatBytes(bytes).split(" ");
    return { figure, unit };
  };

  type Panel = {
    title: string;
    figure?: string;
    unit?: string;
    headline?: string;
    detail?: string;
    note?: string;
    label: string;
    run: () => unknown;
  };

  /** The green panel: what happened or what to do now, and the one button for it. */
  let now = $derived.by((): Panel => {
    const again = { label: t("analyze.newSearch"), run: clearResults };
    switch (view) {
      case "scanning": {
        const { current, total } = $scanProgress ?? { current: 0, total: 0 };
        return {
          title: t("analyze.scanning"),
          ...(total > 0 && {
            figure: formatCount(current),
            unit: t("analyze.scanOf", { total: formatCount(total) }),
            detail: t("analyze.scanUnit"),
          }),
          label: t("analyze.cancel"),
          run: clearResults,
        };
      }
      case "results":
        // One copy on its way is not worth a new panel, unless it is the last one.
        if ($isMovingToTrash && $movingCount === copies.length)
          return {
            title: t("analyze.movingTitle"),
            figure: formatCount($movingCount),
            detail: t("analyze.movingTo"),
            label: t("analyze.movingButton"),
            run: () => {},
          };
        return {
          title: t(similar ? "analyze.similarTitle" : "analyze.resultExact"),
          ...size(copies.reduce((acc, { file }) => acc + file.size, 0)),
          detail: t(copies.length === 1 ? "analyze.inPhotosOne" : "analyze.inPhotosOther", {
            count: formatCount(copies.length),
          }),
          note: t("analyze.recoverable"),
          label: t("analyze.confirmMove"),
          run: () => (confirming = true),
        };
      case "done":
        return {
          // The drop zone names the folder, unless there are several or a part was not looked at.
          title: unseen.length > 0 || $selectedFolders.length > 1 ? folder : t("analyze.done"),
          ...size(freedBytes($duplicateGroups, $deletedPaths)),
          detail: t("analyze.doneFree"),
          ...again,
        };
      case "none":
        return {
          title: folder,
          headline: t(unseen.length > 0 ? "analyze.nonePartHeadline" : "analyze.noneHeadline"),
          note: t("analyze.noneNote"),
          ...again,
        };
      case "failed":
        return {
          title: folder,
          headline: t("analyze.failedTitle"),
          detail: $scanError ?? t("analyze.failedSub"),
          ...again,
        };
      default:
        return {
          title: t("analyze.findTitle"),
          headline: t("analyze.findHeadline"),
          note: t("analyze.findNote"),
          label: t("analyze.chooseFolder"),
          run: browseFolders,
        };
    }
  });

  /** What a screen reader hears when the search or the move ends. */
  let outcome = $derived(
    view === "start"
      ? ""
      : [
          view === "none" ? drop.title : now.title,
          view !== "scanning" && [now.figure, now.unit, now.detail].filter(Boolean).join(" "),
          now.headline,
        ]
          .filter(Boolean)
          .join(". "),
  );

  /** What was pressed may have gone with the old view: the focus goes to the panel's button. */
  async function keepFocus() {
    await tick();
    if (document.activeElement === document.body) mainButton?.focus();
  }
  let firstView = true;
  $effect(() => {
    // The results take it to their heading.
    if (view !== "results" && !firstView) void keepFocus();
    firstView = false;
  });
  let searched = false;
  $effect(() => {
    if ($isScanning) searched = true;
  });
  function focusResults(el: HTMLElement) {
    if (searched) el.focus();
  }

  onMount(() => {
    // The drop zone takes the folders, except over the results, where they join the search.
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type !== "drop" || view !== "results") return;
      addFolders(event.payload.paths.filter((path) => NOT_A_PHOTO.test(path)));
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  });
  onMount(() => onOpen("duplicates", ({ folders }) => addFolders(folders)));

  async function browseFolders() {
    const selected = await open({ directory: true, multiple: true });
    if (selected) addFolders(selected);
  }

  // One step: choosing a folder starts the search.
  function addFolders(folders: string[]) {
    // The backend runs one search at a time; a folder dropped mid-search waits for the result.
    if ($isScanning || $isMovingToTrash) return;
    const known = view === "results" ? $selectedFolders : [];
    const fresh = folders.filter((f) => !known.includes(f));
    if (fresh.length === 0) return;
    const all = [...known, ...fresh];
    clearResults();
    $selectedFolders = all;
    void startScan(all);
  }

  // The folders come as an argument: inside `onOpen`, itself a store callback, `$selectedFolders`
  // still reads as it was.
  async function startScan(folders: string[]) {
    confirming = false;
    showUnseen = false;
    await scanForDuplicates(folders);
    if ($totalFound > 0) activity.add({ type: "analyze", fileCount: $totalFound, savedBytes: 0 });
  }

  async function moveAll() {
    confirming = false;
    await moveToTrash(copies.map(({ file }) => file.path));
    await keepFocus();
  }
</script>

<p class="visually-hidden" role="status">{outcome}</p>

<ToolLayout>
  {#if view === "scanning"}
    <FileList title={folder}>
      {#snippet sub()}{t("analyze.scanGoesOn")}{/snippet}
      {#each { length: 6 }}
        <li class="ghost" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></li>
      {/each}
    </FileList>
  {:else if view === "results"}
    <FileList title={folder} heading={focusResults}>
      {#snippet sub()}{t(similar ? "analyze.moveOneHint" : "analyze.exactTitle")}{/snippet}
      {#snippet actions()}
        <Button variant="ghost" disabled={$isMovingToTrash} onclick={clearResults}>
          {t("analyze.newSearch")}
        </Button>
      {/snippet}
      {#snippet notice()}
        {#if $scanError && !$errorRead}
          <Notice error>
            {$scanError}
            {#snippet action()}
              <Button
                variant="ghost"
                onclick={() => {
                  $errorRead = true;
                  void keepFocus();
                }}
              >
                {t("analyze.gotIt")}
              </Button>
            {/snippet}
          </Notice>
        {/if}
      {/snippet}
      <DuplicateGroupList {groups} />
    </FileList>
  {:else}
    <DropZone
      onfiles={addFolders}
      acceptedExtensions={NOT_A_PHOTO}
      dropTitle={drop.title}
      dropSub={drop.sub}
      rejectedText={t("analyze.dropPhoto")}
      facts={drop.facts}
      button={false}
    />
    <section class="glass synced"><CloudFolders onpick={(path) => addFolders([path])} /></section>
  {/if}

  {#snippet settings()}
    {#if view === "scanning"}
      <Card title={t("analyze.lookFor")} grow>
        <p class="told">
          {t("analyze.scanWhere", {
            mode: t(similar ? "analyze.similarTitle" : "analyze.exactTitle"),
          })}
        </p>
      </Card>
    {:else if view !== "results"}
      <Card grow>
        <ChoiceGroup
          label={t("analyze.lookFor")}
          options={[
            { value: "exact", label: t("analyze.exactTitle"), hint: t("analyze.exactDesc") },
            { value: "similar", label: t("analyze.similarTitle"), hint: t("analyze.similarDesc") },
          ]}
          value={$scanMode}
          onchange={setMode}
        />
      </Card>
    {/if}
    {#if unseen.length > 0}
      <Card title={t("analyze.unseenTitle")} grow={view === "results"}>
        {#if showUnseen}
          <dl tabindex="-1" {@attach (el) => el.focus()}>
            {#each unseen as [name, count] (name)}
              <div>
                <dt>{name}</dt>
                <dd>{formatCount(count)}</dd>
              </div>
            {/each}
          </dl>
        {:else}
          <p class="told">{t("analyze.unseenSub")}</p>
          <Button
            variant="ghost"
            alignSelf="flex-start"
            style="margin-top: auto"
            onclick={() => (showUnseen = true)}
          >
            {t("analyze.unseenShow")}
          </Button>
        {/if}
      </Card>
    {/if}
    {@const keeps = t(similar ? "analyze.keepsSimilar" : "analyze.keepsExact")}
    {#if view === "scanning" || view === "results"}
      <Card title={t("analyze.keepsTitle")} grow><p class="told">{keeps}</p></Card>
    {:else if unseen.length === 0}
      <Card title={t("analyze.keepsTitle")} hint={keeps} />
    {/if}
  {/snippet}

  {#snippet panel()}
    <ActionPanel
      title={now.title}
      figure={now.figure}
      unit={now.unit}
      headline={now.headline}
      detail={now.detail}
      note={now.note}
    >
      {#if view === "scanning"}
        <Meter
          value={$scanProgress && $scanProgress.total > 0 && $scanProgress.phase !== "grouping"
            ? $scanProgress.current / $scanProgress.total
            : null}
        />
      {/if}
      {#snippet actions()}
        <Button
          class="action-btn"
          disabled={$isMovingToTrash}
          onclick={now.run}
          bind:el={mainButton}
        >
          {now.label}
        </Button>
      {/snippet}
    </ActionPanel>
  {/snippet}
</ToolLayout>

{#if confirming}
  {@const one = copies.length === 1}
  <Dialog
    title={t(
      similar
        ? one
          ? "analyze.askSimilarOne"
          : "analyze.askSimilarOther"
        : one
          ? "analyze.askExactOne"
          : "analyze.askExactOther",
      { count: formatCount(copies.length) },
    )}
    onclose={() => (confirming = false)}
  >
    <p>{t(similar ? "analyze.confirmSimilar" : "analyze.confirmExact")}</p>
    {#snippet actions()}
      <Button variant="ghost" onclick={() => (confirming = false)}>{t("analyze.cancel")}</Button>
      <Button class="confirm-move" onclick={moveAll}>{t("analyze.confirmMove")}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .told {
    color: var(--text-secondary);
    font-size: var(--text-xl);
    line-height: 1.3;
    letter-spacing: -0.015em;
    text-wrap: pretty;
  }

  dl {
    display: grid;
    gap: 10px;
  }

  dl div {
    display: flex;
    justify-content: space-between;
    gap: 16px;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    font-variant-numeric: tabular-nums;
  }

  .synced {
    flex-shrink: 0;
    padding: 20px 24px 24px;
  }

  /* No cloud app on this computer. */
  .synced:not(:has(:global(.cloud-folders))) {
    display: none;
  }

  .ghost {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 9px 12px;
    padding: 12px 14px 14px;
    opacity: 0.6;
  }

  .ghost + .ghost {
    border-top: 1px solid var(--border);
  }

  .ghost i {
    height: 76px;
    border-radius: var(--radius-md);
    background: var(--surface-2);
  }

  /* The place of the name. */
  .ghost i:first-child {
    grid-column: 1 / -1;
    width: 110px;
    height: 14px;
    border-radius: 7px;
  }
</style>
