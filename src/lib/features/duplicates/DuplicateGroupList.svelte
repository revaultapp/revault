<script lang="ts">
  import { errorMessage, invoke } from "#lib/ipc/index.ts";
  import { slide, scale } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { Trash2, ChevronDown, ChevronRight, ImageIcon } from "@lucide/svelte";
  import { type DuplicateGroup, scanError, scanMode, wastedBytes } from "./dedupe.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    groups: DuplicateGroup[];
    // Owned by DuplicatesPage: its header totals and folder actions read/reset them.
    deletedPaths: Set<string>;
    expandedGroups: Set<string>;
    thumbnails: Record<string, string>;
  }
  let {
    groups,
    deletedPaths = $bindable(),
    expandedGroups = $bindable(),
    thumbnails,
  }: Props = $props();

  const rm = $derived(prefersReducedMotion.current);

  function toggleGroup(hash: string) {
    if (expandedGroups.has(hash)) {
      expandedGroups.delete(hash);
    } else {
      expandedGroups.add(hash);
    }
    expandedGroups = new Set(expandedGroups);
  }

  async function deleteDuplicate(filePath: string) {
    if ($scanMode === "similar") {
      const ok = window.confirm(t("analyze.similarFileConfirm"));
      if (!ok) return;
    }
    try {
      const results = await invoke<{ path: string; success: boolean; error?: string }[]>(
        "delete_files",
        { paths: [filePath] },
      );
      const result = results[0];
      if (result.success) {
        deletedPaths = new Set([...deletedPaths, filePath]);
      } else {
        scanError.set(result.error ?? t("analyze.failedToDeleteFile"));
      }
    } catch (e) {
      scanError.set(errorMessage(e));
    }
  }
</script>

<div class="groups-list">
  {#each groups as group (group.hash)}
    {@const sortedFiles = [...group.files].sort((a, b) => b.size - a.size)}
    {@const wasted = wastedBytes(group, deletedPaths)}
    {@const isExpanded = expandedGroups.has(group.hash)}
    <div
      class="group-card"
      animate:flip={{ duration: rm ? 0 : 200, easing: cubicOut }}
      out:scale={{ duration: rm ? 0 : 160, start: 0.96, opacity: 0, easing: cubicOut }}
    >
      <button
        class="group-header"
        onclick={() => toggleGroup(group.hash)}
        aria-expanded={isExpanded}
      >
        <div class="group-info">
          {#if isExpanded}
            <ChevronDown size={16} />
          {:else}
            <ChevronRight size={16} />
          {/if}
          {#if $scanMode === "similar"}
            <span class="similarity-badge">
              {t("analyze.similarityMatch", {
                pct: Math.round((1 - group.max_distance / 256) * 100),
              })}
            </span>
          {:else}
            <span class="similarity-badge" title={t("analyze.byteIdenticalTitle")}>
              {t("analyze.exactBadgeLabel")}
            </span>
          {/if}
          <span class="group-count">
            {t("analyze.filesCountLabel", { count: group.files.length })}
          </span>
        </div>
        <div class="group-meta">
          <span class="wasted-badge">
            {$scanMode === "similar"
              ? t("analyze.wastedRedundant", { size: formatBytes(wasted) })
              : t("analyze.wastedDuplicate", { size: formatBytes(wasted) })}
          </span>
        </div>
      </button>

      {#if isExpanded}
        <div class="group-files" transition:slide={{ duration: rm ? 0 : 200, easing: cubicOut }}>
          {#each sortedFiles as file, fi (file.path)}
            {@const isDeleted = deletedPaths.has(file.path)}
            <div class="dup-file" class:original={fi === 0} class:deleted={isDeleted}>
              {#if thumbnails[file.path] && thumbnails[file.path] !== "error"}
                <img class="dup-thumb" src={thumbnails[file.path]} alt="" draggable="false" />
              {:else}
                <div class="dup-thumb placeholder">
                  <ImageIcon size={16} />
                </div>
              {/if}
              <div class="dup-info">
                <span class="dup-path" title={file.path}>{file.path.split(/[\\/]/).pop()}</span>
                <span class="dup-folder">
                  {file.path.split(/[\\/]/).slice(-2, -1)[0] ?? ""}
                </span>
              </div>
              <div class="dup-meta">
                <span class="dup-size">{formatBytes(file.size)}</span>
                {#if fi === 0}
                  {#if $scanMode === "similar"}
                    <span class="largest-tag">{t("analyze.largestTag")}</span>
                  {:else}
                    <span class="original-tag">{t("analyze.originalTag")}</span>
                  {/if}
                {:else if !isDeleted}
                  <button
                    class="btn-icon delete-btn"
                    onclick={() => deleteDuplicate(file.path)}
                    title={t("analyze.moveToTrashTitle")}
                    aria-label={t("analyze.moveToTrashAriaLabel")}
                  >
                    <Trash2 size={14} />
                  </button>
                {:else}
                  <span class="deleted-tag">{t("analyze.markedDeletedTag")}</span>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .groups-list {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }

  .group-card {
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-xs);
    overflow: hidden;
  }

  .group-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 16px;
    width: 100%;
    background: none;
    border: none;
    cursor: pointer;
    text-align: left;
  }

  .group-header:hover {
    background: var(--navy-bg);
  }

  .group-info {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
  }

  /* Badges are stamped labels: mono figures, no colour fills except the kept file. */
  .similarity-badge {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--navy-bg);
    padding: 2px 8px;
    border-radius: 4px;
    font-variant-numeric: tabular-nums;
  }

  .group-count {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .wasted-badge {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
    background: var(--accent-subtle);
    padding: 2px 8px;
    border-radius: 4px;
    font-variant-numeric: tabular-nums;
  }

  .group-files {
    border-top: 1px solid var(--border);
  }

  .dup-file {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 16px;
    border-bottom: 1px solid var(--border);
    gap: 12px;
    transition: opacity var(--duration-normal) var(--ease-out);
  }

  .dup-file:last-child {
    border-bottom: none;
  }

  .dup-file.original {
    background: color-mix(in oklch, var(--accent) 4%, transparent);
  }

  .dup-file.deleted {
    opacity: 0.4;
    text-decoration: line-through;
  }

  .dup-thumb {
    width: 40px;
    height: 40px;
    border-radius: 6px;
    object-fit: cover;
    flex-shrink: 0;
    border: 1px solid var(--border);
  }

  .dup-thumb.placeholder {
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--navy-bg);
    color: var(--text-muted);
  }

  .dup-file.original .dup-thumb {
    border-color: var(--accent);
  }

  .dup-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .dup-path {
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dup-folder {
    font-size: 11px;
    color: var(--text-muted);
  }

  .dup-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .dup-size {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  /* The kept file: its tag carries a lit LED. */
  .original-tag {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--accent-text);
    background: var(--accent-subtle);
    padding: 2px 8px;
    border-radius: 4px;
  }

  .original-tag::before {
    content: "";
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: var(--led-glow);
  }

  .largest-tag {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--navy-bg);
    padding: 2px 8px;
    border-radius: 4px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .deleted-tag {
    font-size: 11px;
    color: var(--text-muted);
  }

  .delete-btn {
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color var(--duration-normal) var(--ease-out);
  }

  .delete-btn:hover {
    color: var(--danger);
  }

  .delete-btn:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  .delete-btn:disabled:hover {
    color: var(--text-muted);
  }
</style>
