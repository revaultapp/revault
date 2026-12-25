<script lang="ts" generics="T extends BaseFile">
  import type { Snippet } from "svelte";
  import { invoke } from "#lib/ipc/index.ts";
  import { fade, scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import DropZone from "./DropZone.svelte";
  import ProgressRing from "./ProgressRing.svelte";
  import Button from "./Button.svelte";
  import Deck from "./Deck.svelte";
  import ActionPanel from "./ActionPanel.svelte";
  import FileList from "./FileList.svelte";
  import FileRow from "./FileRow.svelte";
  import ToolLayout from "./ToolLayout.svelte";
  import type { BaseFile } from "#lib/shared/types.ts";
  import { runWithConcurrency } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let thumbnails = $state<Record<string, string>>({});
  const rm = $derived(prefersReducedMotion.current);

  interface Props {
    files: T[];
    isProcessing: boolean;
    targetPct: number;
    progressLabel: string;
    progressSublabel?: string;
    onfiles: (paths: string[]) => void;
    onrejectedfiles?: (paths: string[]) => void;
    onbrowse: () => void;
    onclear: () => void;
    /** No effect: there are no illustrations any more. Goes when Privacy and Video stop passing it. */
    dropZoneKind?: string;
    dropZoneTitle?: string;
    dropZoneSub?: string;
    dropZoneChooseLabel?: string;
    dropZoneExtra?: Snippet;
    dropZoneFormatTags?: string[];
    dropZoneAcceptedExtensions?: RegExp;
    dropZoneFilePickerName?: string;
    dropZoneFilePickerExtensions?: string[];
    showThumbnails?: boolean;
    /** No effect either: the tile is plain. */
    placeholderIcon?: "image" | "video";

    actionLabel: string;
    onaction: () => void;
    actionLoading?: boolean;
    actionDisabled?: boolean;
    /** Stops the running job; pass it only while one that can be cancelled runs. */
    oncancel?: () => void;
    cancelLabel?: string;
    headerText: string;
    headerSub?: Snippet;
    banner?: Snippet;
    estimateCard?: Snippet;
    /** The finished run's result (RunSummary), above the list. */
    runSummary?: Snippet;
    /** Every file finished: the result leads and the settings panel steps aside. */
    done?: boolean;
    children?: Snippet;
    /** Extra actions under the empty drop zone. */
    emptyFooter?: Snippet;
    fileDetail: Snippet<[T]>;
    fileStatus: Snippet<[T]>;
  }

  let {
    files,
    isProcessing,
    targetPct,
    progressLabel,
    progressSublabel,
    onfiles,
    onrejectedfiles,
    onbrowse,
    onclear,
    actionLabel,
    onaction,
    actionLoading = false,
    actionDisabled = false,
    oncancel,
    cancelLabel,
    headerText,
    headerSub,
    banner,
    estimateCard,
    runSummary,
    done = false,
    children,
    emptyFooter,
    fileDetail,
    fileStatus,
    dropZoneTitle,
    dropZoneSub,
    dropZoneChooseLabel,
    dropZoneExtra,
    dropZoneFormatTags,
    dropZoneAcceptedExtensions,
    dropZoneFilePickerName,
    dropZoneFilePickerExtensions,
    showThumbnails = true,
  }: Props = $props();

  // The action button unmounts while processing; move focus to the results heading when they appear.
  let focusHeadingOnMount = false;
  $effect(() => {
    if (isProcessing) focusHeadingOnMount = true;
  });
  function focusAfterRun(el: HTMLElement) {
    if (!focusHeadingOnMount) return;
    focusHeadingOnMount = false;
    el.focus();
  }

  // Not reactive: reading `thumbnails` in the effect would walk the whole list again for each result.
  const requested = new Set<string>();
  $effect(() => {
    if (!showThumbnails) return;
    const pending = files.map((f) => f.path).filter((path) => !requested.has(path));
    for (const path of pending) requested.add(path);
    if (pending.length === 0) return;
    // Shown in groups: each redraw visits every row, too slow once per photo with thousands.
    const ready = new Map<string, string>();
    const show = () => {
      for (const [path, thumbnail] of ready) thumbnails[path] = thumbnail;
      ready.clear();
    };
    const timer = setInterval(show, 100);
    // Bounded: a 500-file drop must not fire 500 decodes at once.
    runWithConcurrency(pending, async (path) => {
      try {
        ready.set(path, await invoke<string>("generate_thumbnail", { path }));
      } catch {
        ready.set(path, "error");
      }
    }).then(() => {
      clearInterval(timer);
      show();
    });
  });
</script>

<!-- Persistent so the result summary is announced when processing ends; progress milestones come from ProgressRing. -->
<p class="visually-hidden" role="status">{files.length > 0 && !isProcessing ? headerText : ""}</p>

{#if files.length === 0}
  <div class="empty-state" out:fade={{ duration: rm ? 0 : 150 }}>
    <div class="empty-drop">
      <DropZone
        {onfiles}
        {onrejectedfiles}
        dropTitle={dropZoneTitle}
        dropSub={dropZoneSub}
        chooseLabel={dropZoneChooseLabel}
        extra={dropZoneExtra}
        formatTags={dropZoneFormatTags}
        acceptedExtensions={dropZoneAcceptedExtensions}
        filePickerName={dropZoneFilePickerName}
        filePickerExtensions={dropZoneFilePickerExtensions}
      />
    </div>
    {#if emptyFooter}<div class="empty-footer">{@render emptyFooter()}</div>{/if}
  </div>
{:else if isProcessing}
  <div class="progress-wrap" in:scale={{ duration: rm ? 0 : 200, start: 0.96, easing: cubicOut }}>
    <ProgressRing {targetPct} label={progressLabel} sublabel={progressSublabel} />
    {#if oncancel}
      <Button variant="ghost" size="sm" onclick={oncancel}>{cancelLabel}</Button>
    {/if}
  </div>
{:else}
  {#snippet settings()}<Deck>{@render children?.()}</Deck>{/snippet}
  {#snippet panel()}
    {#snippet action()}
      <Button
        class="action-btn"
        loading={actionLoading}
        disabled={actionDisabled}
        onclick={onaction}
      >
        {actionLabel}
      </Button>
    {/snippet}
    <ActionPanel children={estimateCard} actions={actionLabel ? action : undefined} />
  {/snippet}
  <ToolLayout settings={done ? undefined : settings} panel={done ? undefined : panel}>
    {@render runSummary?.()}
    <FileList title={headerText} sub={headerSub} notice={banner} heading={focusAfterRun}>
      {#snippet actions()}
        <Button variant="quiet" onclick={onclear}>{t("toolShell.clear")}</Button>
        <Button variant="ghost" onclick={onbrowse}>{t("toolShell.addMore")}</Button>
      {/snippet}
      {#each files as file (file.path)}
        <FileRow
          name={file.name}
          thumbnail={thumbnails[file.path] === "error" ? undefined : thumbnails[file.path]}
          failed={file.status === "error"}
        >
          {#snippet detail()}{@render fileDetail(file)}{/snippet}
          {@render fileStatus(file)}
        </FileRow>
      {/each}
    </FileList>
  </ToolLayout>
{/if}

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    gap: 12px;
    height: 100%;
  }

  .empty-drop {
    flex: 1;
    min-height: 0;
  }

  .empty-footer {
    display: flex;
    justify-content: center;
  }

  .progress-wrap {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    height: 100%;
  }
</style>
