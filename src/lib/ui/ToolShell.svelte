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

    <div class="controls">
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
    </div>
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
    gap: 4px;
    min-height: 124px;
    overflow-y: auto;
  }

  .file-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    transition: background var(--duration-normal) var(--ease-out);
  }

  .file-row.failed {
    background: rgba(239, 68, 68, 0.06);
  }

  .file-thumb {
    width: 40px;
    height: 40px;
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

  .file-info {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .file-name {
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-detail {
    font-size: 12px;
    color: var(--text-muted);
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

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 20px;
    row-gap: 10px;
    padding: 12px 16px;
    background: var(--bg-card);
    border-radius: 12px;
    border: 1px solid var(--border);
  }

  .controls :global(.action-btn) {
    margin-left: auto;
    padding: 8px 24px;
    font-size: 13px;
  }

  /*
   * Shared slot styles — these :global() rules style content passed via
   * Svelte snippets from CompressPage, ConvertPage, ResizePage.
   * Child components MUST use these class names: .control-group, .pill,
   * .quality-value, .btn-ghost, .output-btn, .btn-icon
   * This is an intentional design contract, not an accident.
   */
  .controls :global(.control-group) {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .controls :global(.control-group label),
  .controls :global(.control-group .label) {
    font-size: 11px;
    font-weight: 500;
    text-transform: none;
    letter-spacing: 0;
    color: var(--text-muted);
  }

  .controls :global(.pills) {
    display: flex;
    gap: 4px;
  }

  .controls :global(.pill) {
    padding: 4px 11px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    background: var(--navy-bg);
    transition:
      background var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .controls :global(.pill:hover:not(.active)) {
    background: color-mix(in oklch, var(--navy-bg) 70%, var(--text-muted) 30%);
  }

  .controls :global(.pill:active) {
    transform: scale(0.97);
  }

  .controls :global(.pill.active) {
    background: var(--accent);
    color: var(--text-on-accent);
  }

  .controls :global(.quality-value) {
    color: var(--accent-text);
    text-transform: none;
    letter-spacing: 0;
  }

  .controls :global(input[type="range"]) {
    width: 160px;
    accent-color: var(--accent);
  }

  .controls :global(.btn-ghost) {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    transition:
      background var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .controls :global(.btn-ghost:hover) {
    background: var(--navy-bg);
    border-color: var(--text-muted);
  }

  .controls :global(.output-btn) {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .controls :global(.controls-row) {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
    align-items: flex-start;
  }

  .controls :global(.controls-divider) {
    width: 100%;
    height: 0;
    border-top: 1px solid var(--border);
    opacity: 0.6;
    margin: 2px 0;
  }

  .controls :global(.toggle-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-width: 240px;
  }

  .controls :global(.toggle-row .label) {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    letter-spacing: 0;
    text-transform: none;
  }

  .controls :global(.toggle-label) {
    flex: 1;
    min-width: 0;
  }

  .controls :global(.control-hint) {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 1px;
  }
</style>
