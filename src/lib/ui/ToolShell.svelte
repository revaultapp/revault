<script lang="ts" generics="T extends BaseFile">
  import type { Snippet } from "svelte";
  import { invoke } from "#lib/ipc/index.ts";
  import { Trash2, ImageIcon, Film } from "@lucide/svelte";
  import { fly, fade, scale } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import DropZone from "./DropZone.svelte";
  import ProgressRing from "./ProgressRing.svelte";
  import Button from "./Button.svelte";
  import Deck from "./Deck.svelte";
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
    dropZoneTitle?: string;
    dropZoneFormatTags?: string[];
    dropZoneAcceptedExtensions?: RegExp;
    dropZoneFilePickerName?: string;
    dropZoneFilePickerExtensions?: string[];
    showThumbnails?: boolean;
    placeholderIcon?: "image" | "video";

    actionLabel: string;
    onaction: () => void;
    actionLoading?: boolean;
    actionDisabled?: boolean;
    actionSuccess?: boolean;
    headerText: string;
    headerSub?: Snippet;
    banner?: Snippet;
    estimateCard?: Snippet;
    /** The finished run's result (RunSummary), shown first in the controls. */
    runSummary?: Snippet;
    children?: Snippet;
    /** Extra actions under the empty drop zone (outside it: the zone is itself a button). */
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
    actionSuccess = false,
    headerText,
    headerSub,
    banner,
    estimateCard,
    runSummary,
    children,
    emptyFooter,
    fileDetail,
    fileStatus,
    dropZoneTitle,
    dropZoneFormatTags,
    dropZoneAcceptedExtensions,
    dropZoneFilePickerName,
    dropZoneFilePickerExtensions,
    showThumbnails = true,
    placeholderIcon = "image",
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

  $effect(() => {
    if (!showThumbnails) return;
    const pending = files.map((f) => f.path).filter((path) => thumbnails[path] === undefined);
    for (const path of pending) thumbnails[path] = ""; // mark as loading
    // Bounded: a 500-file drop must not fire 500 decodes at once.
    runWithConcurrency(pending, async (path) => {
      try {
        thumbnails[path] = await invoke<string>("generate_thumbnail", { path });
      } catch {
        thumbnails[path] = "error";
      }
    });
  });
</script>

<!-- Persistent so the result summary is announced when processing ends; progress milestones come from ProgressRing. -->
<p class="visually-hidden" role="status">{files.length > 0 && !isProcessing ? headerText : ""}</p>

{#if files.length === 0}
  <div class="empty-state" out:fade={{ duration: rm ? 0 : 150 }}>
    <div class="empty-drop" class:fill={!emptyFooter}>
      <DropZone
        {onfiles}
        {onrejectedfiles}
        dropTitle={dropZoneTitle}
        formatTags={dropZoneFormatTags}
        acceptedExtensions={dropZoneAcceptedExtensions}
        filePickerName={dropZoneFilePickerName}
        filePickerExtensions={dropZoneFilePickerExtensions}
      />
    </div>
    {#if emptyFooter}{@render emptyFooter()}{/if}
  </div>
{:else if isProcessing}
  <div
    in:scale={{ duration: rm ? 0 : 200, start: 0.95, easing: cubicOut }}
    out:scale={{ duration: rm ? 0 : 250, start: 1, opacity: 0, easing: cubicOut }}
  >
    <ProgressRing {targetPct} label={progressLabel} sublabel={progressSublabel} />
  </div>
{:else}
  <div class="tool-view" in:fly={{ y: 12, duration: rm ? 0 : 280, easing: cubicOut }}>
    <div class="header">
      <div class="header-left">
        <h2 tabindex="-1" {@attach focusAfterRun}>{headerText}</h2>
        {#if headerSub}{@render headerSub()}{/if}
      </div>
      <div class="header-actions">
        <button class="btn-ghost" onclick={onbrowse}>{t("toolShell.addMore")}</button>
        <button class="btn-ghost danger" onclick={onclear}>
          <Trash2 size={14} />
          {t("toolShell.clear")}
        </button>
      </div>
    </div>

    <div class="file-list">
      {#each files as file, i (file.path)}
        <div
          class="file-row"
          class:failed={file.status === "error"}
          in:fly={{
            y: 8,
            opacity: 0,
            duration: rm ? 0 : 220,
            delay: rm ? 0 : Math.min(i, 9) * 40,
            easing: cubicOut,
          }}
          out:scale={{ duration: rm ? 0 : 140, start: 0.96, opacity: 0, easing: cubicOut }}
          animate:flip={{ duration: rm ? 0 : 200, easing: cubicOut }}
        >
          {#if showThumbnails && thumbnails[file.path] && thumbnails[file.path] !== "error"}
            <img class="file-thumb" src={thumbnails[file.path]} alt="" draggable="false" />
          {:else}
            <div class="file-thumb placeholder">
              {#if placeholderIcon === "video"}
                <Film size={18} />
              {:else}
                <ImageIcon size={18} />
              {/if}
            </div>
          {/if}
          <div class="file-info">
            <span class="file-name">{file.name}</span>
            <span class="file-detail">{@render fileDetail(file)}</span>
          </div>
          <div class="file-status">{@render fileStatus(file)}</div>
        </div>
      {/each}
    </div>

    {#if banner}{@render banner()}{/if}

    <Deck>
      {#if runSummary}{@render runSummary()}{/if}
      {#if estimateCard}{@render estimateCard()}{/if}
      {#if children}{@render children()}{/if}
      {#if actionLabel}
        <Button
          class="action-btn"
          loading={actionLoading}
          disabled={actionDisabled}
          success={actionSuccess}
          onclick={onaction}
        >
          {actionLabel}
        </Button>
      {/if}
    </Deck>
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

  /* With a footer, the drop zone and footer centre together instead of the
     zone filling the page and pushing the footer to the bottom edge. */
  .empty-state {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 16px;
    height: 100%;
  }

  .empty-drop.fill {
    flex: 1;
    min-height: 0;
  }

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
    transition: background var(--duration-normal) var(--ease-out);
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
  }
  .btn-ghost.danger:hover {
    color: var(--danger);
    border-color: var(--danger);
  }

  /* Takes the space between the header and the controls and never collapses:
     at the 900×600 minimum window it still shows two rows above the controls. */
  .file-list {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 124px;
    padding: 4px 0;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
  }

  /* A manifest: one panel, rows separated by engraved rules. */
  .file-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 16px;
    box-shadow: inset 0 -1px 0 var(--border);
    transition: background var(--duration-normal) var(--ease-out);
  }

  .file-row:last-child {
    box-shadow: none;
  }

  .file-row.failed {
    background: var(--danger-bg);
  }

  .file-thumb {
    width: 32px;
    height: 32px;
    border-radius: 6px;
    object-fit: cover;
    flex-shrink: 0;
    border: 1px solid var(--border);
  }

  .file-thumb.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--navy-bg);
    color: var(--text-muted);
  }

  /* Name on the left, the figures right-aligned in mono like a manifest; when
     both don't fit (Privacy's badges at 900px), the figures wrap under the name. */
  .file-info {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    column-gap: 16px;
    row-gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .file-name {
    flex: 1 1 160px;
    min-width: 0;
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-detail {
    flex-shrink: 0;
    max-width: 100%;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .file-row.failed .file-detail {
    color: var(--danger);
  }

  .file-status {
    flex-shrink: 0;
    display: flex;
    align-items: center;
  }

  /* Status marks only (done, failed): icons inside buttons, such as remove,
     keep their button's neutral colour. */
  .file-status :global(svg:not(button svg)) {
    color: var(--accent);
  }
  .file-row.failed .file-status :global(svg:not(button svg)) {
    color: var(--danger);
  }

  .file-status :global(.btn-icon) {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    transition: color var(--duration-normal) var(--ease-out);
  }

  .file-status :global(.btn-icon:hover) {
    color: var(--danger);
  }
</style>
