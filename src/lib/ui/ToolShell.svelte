<script lang="ts" generics="T extends BaseFile">
  import type { Snippet } from "svelte";
  import { invoke } from "#lib/ipc/index.ts";
  import { ImageIcon, Film, Plus } from "@lucide/svelte";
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
    /** The empty state's illustration (see Art.svelte). */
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
    placeholderIcon?: "image" | "video";

    actionLabel: string;
    onaction: () => void;
    actionLoading?: boolean;
    actionDisabled?: boolean;
    actionSuccess?: boolean;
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
    actionSuccess = false,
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
    dropZoneKind,
    dropZoneTitle,
    dropZoneSub,
    dropZoneChooseLabel,
    dropZoneExtra,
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
        kind={dropZoneKind}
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
  <div class="tool-wrap">
    <div class="tool-view" class:done in:fly={{ y: 10, duration: rm ? 0 : 260, easing: cubicOut }}>
      <div class="list-col">
        {#if runSummary}{@render runSummary()}{/if}
        <div class="list-head">
          <div class="head-text">
            <h2 tabindex="-1" {@attach focusAfterRun}>{headerText}</h2>
            {#if headerSub}{@render headerSub()}{/if}
          </div>
          <div class="head-actions">
            <button type="button" class="quiet" onclick={onbrowse}>
              <Plus size={16} />{t("toolShell.addMore")}
            </button>
            <button type="button" class="quiet" onclick={onclear}>{t("toolShell.clear")}</button>
          </div>
        </div>
        {#if banner}{@render banner()}{/if}
        <!-- No backdrop blur here: a blurred layer under a scrolling list repaints every frame. -->
        <div class="file-list">
          {#each files as file, i (file.path)}
            <div
              class="file-row"
              class:failed={file.status === "error"}
              in:fly={{
                y: 6,
                duration: rm ? 0 : 200,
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
                  {#if placeholderIcon === "video"}<Film size={18} />{:else}<ImageIcon
                      size={18}
                    />{/if}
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
      </div>

      {#if !done}
        <Deck>
          {#if children}{@render children()}{/if}
          <div class="panel-foot">
            {#if estimateCard}{@render estimateCard()}{/if}
            {#if actionLabel}
              <Button
                size="lg"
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
        </Deck>
      {/if}
    </div>
  </div>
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

  .tool-wrap {
    container: tool / inline-size;
    height: 100%;
  }

  .tool-view {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(260px, 32%, 320px);
    gap: 16px;
    height: 100%;
    min-height: 0;
  }

  .tool-view.done {
    grid-template-columns: minmax(0, 1fr);
  }

  .list-col {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
  }

  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .head-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .list-head h2 {
    color: var(--text-primary);
    font-size: 18px;
    font-weight: 750;
    line-height: 1.3;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }

  .head-actions {
    display: flex;
    flex-shrink: 0;
    gap: 4px;
  }

  .quiet {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .quiet:hover {
    background: var(--state-hover);
    color: var(--text-primary);
  }

  .file-list {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-height: 136px;
    padding: 4px;
    overflow-y: auto;
    overscroll-behavior: contain;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
  }

  /* flex-shrink: 0, or a row's min-height lets it shrink below its wrapped chips. */
  .file-row {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    min-height: 52px;
    padding: 4px 12px;
    border-radius: var(--radius-lg);
    transition: background-color var(--duration-normal) var(--ease-out);
  }

  .file-row:hover {
    background: var(--state-hover);
  }

  .file-row.failed {
    background: var(--danger-bg);
  }

  .file-thumb {
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-sm);
    object-fit: cover;
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .file-thumb.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-2);
    color: var(--text-muted);
  }

  .file-info {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .file-name {
    overflow: hidden;
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-detail {
    color: var(--text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .file-row.failed .file-detail {
    color: var(--danger-text);
  }

  .file-status {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
  }

  /* Status marks only (done, failed): icons inside buttons keep their button's colour. */
  .file-status :global(svg:not(button svg)) {
    color: var(--accent-text);
  }

  .file-row.failed .file-status :global(svg:not(button svg)) {
    color: var(--danger-text);
  }

  .file-status :global(.btn-icon) {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    color: var(--text-muted);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .file-status :global(.btn-icon:hover) {
    background: var(--state-hover);
    color: var(--text-primary);
  }

  /* The estimate and the action stay in view when the panel scrolls (900×600). */
  .panel-foot {
    position: sticky;
    /* Above the raised segments of a SegmentedControl scrolling under it. */
    z-index: 2;
    bottom: -20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: auto 0 -20px;
    padding: 12px 0 20px;
    background: var(--panel-foot-bg);
    /* Paints over the panel's side padding. Negative side margins would do the same, but WebKit 18
       (Linux) counts them as overflow and shows a horizontal scrollbar. */
    box-shadow:
      -20px 0 var(--panel-foot-bg),
      20px 0 var(--panel-foot-bg);
  }

  .panel-foot :global(.action-btn) {
    width: 100%;
  }

  @container tool (max-width: 560px) {
    .tool-view {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
