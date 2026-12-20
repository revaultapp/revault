<script lang="ts">
  import { errorMessage, invoke } from "#lib/ipc/index.ts";
  import { tick } from "svelte";
  import { scale } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { Trash2, ImageIcon } from "@lucide/svelte";
  import Button from "#lib/ui/Button.svelte";
  import {
    type DuplicateGroup,
    deletedPaths,
    keeperFirst,
    scanError,
    scanMode,
    wastedBytes,
  } from "./dedupe.ts";
  import { formatBytes, runWithConcurrency } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let { groups }: { groups: DuplicateGroup[] } = $props();

  const rm = $derived(prefersReducedMotion.current);
  let thumbnails = $state<Record<string, string>>({});

  // Thumbnails load as tiles scroll into view, in bounded batches: a big folder can hold
  // thousands of copies, and decoding them all up front would stall the scan's result.
  let queued: string[] = [];
  function request(path: string) {
    if (thumbnails[path] !== undefined) return;
    thumbnails[path] = "";
    queued.push(path);
    if (queued.length > 1) return;
    setTimeout(() => {
      const batch = queued;
      queued = [];
      runWithConcurrency(batch, async (p) => {
        try {
          thumbnails[p] = await invoke<string>("generate_thumbnail", { path: p });
        } catch {
          thumbnails[p] = "error";
        }
      });
    });
  }

  function lazyThumb(path: string) {
    return (el: HTMLElement) => {
      if (typeof IntersectionObserver === "undefined") return request(path);
      const io = new IntersectionObserver(
        (entries) => {
          if (!entries.some((e) => e.isIntersecting)) return;
          io.disconnect();
          request(path);
        },
        { rootMargin: "200px" },
      );
      io.observe(el);
      return () => io.disconnect();
    };
  }

  // A near-duplicate is not a copy: in Similar mode the trash asks first, in place, like the bulk move.
  let confirmingPath = $state<string | null>(null);
  let opener: HTMLButtonElement | undefined;
  let confirmButton = $state<HTMLButtonElement>();

  async function askToDelete(filePath: string, e: MouseEvent) {
    if ($scanMode !== "similar") return deleteDuplicate(filePath);
    opener = e.currentTarget as HTMLButtonElement;
    confirmingPath = filePath;
    await tick();
    confirmButton?.focus();
  }

  function cancelDelete() {
    confirmingPath = null;
    opener?.focus();
  }

  async function deleteDuplicate(filePath: string) {
    confirmingPath = null;
    try {
      const [result] = await invoke<{ path: string; success: boolean; error?: string }[]>(
        "delete_files",
        { paths: [filePath] },
      );
      if (result.success) $deletedPaths = new Set([...$deletedPaths, filePath]);
      else scanError.set(result.error ?? t("analyze.failedToDeleteFile"));
    } catch (e) {
      scanError.set(errorMessage(e));
    }
  }

  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const folderName = (path: string) => path.split(/[\\/]/).slice(-2, -1)[0] ?? "";
</script>

<!-- No backdrop blur on these cards: they scroll. -->
<div class="groups">
  {#each groups as group (group.hash)}
    {@const files = keeperFirst(group)}
    {@const live = files.filter((f) => !$deletedPaths.has(f.path)).length}
    <section
      class="group"
      animate:flip={{ duration: rm ? 0 : 200, easing: cubicOut }}
      out:scale={{ duration: rm ? 0 : 160, start: 0.96, opacity: 0, easing: cubicOut }}
    >
      <header class="g-head">
        <span class="g-count">
          {t($scanMode === "similar" ? "analyze.groupSimilar" : "analyze.groupExact", {
            count: live,
          })}
        </span>
        <span class="g-extra">
          {t("analyze.groupExtra", { size: formatBytes(wastedBytes(group, $deletedPaths)) })}
        </span>
      </header>
      <div class="tiles">
        {#each files as file, fi (file.path)}
          {@const gone = $deletedPaths.has(file.path)}
          <div
            class="tile"
            class:keep={fi === 0}
            class:gone
            class:asking={confirmingPath === file.path}
          >
            <div class="thumb" {@attach lazyThumb(file.path)}>
              {#if thumbnails[file.path] && thumbnails[file.path] !== "error"}
                <img src={thumbnails[file.path]} alt="" draggable="false" />
              {:else}
                <span class="ph"><ImageIcon size={20} /></span>
              {/if}
              <span class="tag">{fi === 0 ? t("analyze.keep") : t("analyze.copy")}</span>
              {#if fi > 0 && !gone}
                <button
                  type="button"
                  class="trash"
                  onclick={(e) => askToDelete(file.path, e)}
                  aria-label={t("analyze.moveToTrashAriaLabel")}
                  title={t("analyze.moveToTrashTitle")}
                >
                  <Trash2 size={16} />
                </button>
              {/if}
            </div>
            <span class="name" title={file.path}>{fileName(file.path)}</span>
            <span class="meta">{folderName(file.path)} · {formatBytes(file.size)}</span>
          </div>
        {/each}
      </div>
      {#if confirmingPath && !$deletedPaths.has(confirmingPath) && files.some((f) => f.path === confirmingPath)}
        {@const path = confirmingPath}
        <div class="ask">
          <p id="ask-{group.hash}">{t("analyze.similarFileConfirm")}</p>
          <div class="ask-actions">
            <Button
              size="sm"
              aria-describedby="ask-{group.hash}"
              onclick={() => deleteDuplicate(path)}
              bind:el={confirmButton}
            >
              <Trash2 size={16} />
              {t("analyze.confirmMove")}
            </Button>
            <Button variant="ghost" size="sm" onclick={cancelDelete}>{t("analyze.cancel")}</Button>
          </div>
        </div>
      {/if}
    </section>
  {/each}
</div>

<style>
  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(360px, 1fr));
    align-content: start;
    gap: 12px;
    flex: 1;
    min-height: 0;
    padding-bottom: 4px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 16px 16px;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
  }

  .g-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .g-count {
    color: var(--text-primary);
    font-size: 14px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .g-extra {
    color: var(--warning-text);
    font-size: 13px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }

  .tile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    transition: opacity var(--duration-normal) var(--ease-out);
  }

  .thumb {
    position: relative;
    aspect-ratio: 1;
    margin-bottom: 4px;
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  /* The photo that stays: ringed and tagged, never colour alone. */
  .keep .thumb {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    color: var(--text-muted);
  }

  .tag {
    position: absolute;
    bottom: 4px;
    left: 4px;
    padding: 0 8px;
    border-radius: 999px;
    background: var(--bg-solid);
    color: var(--text-primary);
    font-size: 11px;
    font-weight: 700;
    line-height: 20px;
  }

  .keep .tag {
    background: var(--accent);
    color: var(--text-on-accent);
  }

  .trash {
    position: absolute;
    top: 4px;
    right: 4px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    background: var(--bg-solid);
    color: var(--text-primary);
    box-shadow: var(--shadow-sm);
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .trash:hover {
    transform: translateY(-1px);
  }

  .trash:active {
    transform: scale(0.96);
    transition-duration: var(--duration-fast);
  }

  .gone {
    opacity: 0.4;
  }

  .asking .thumb {
    box-shadow: 0 0 0 2px var(--warning-text);
  }

  .ask {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }

  .ask p {
    flex: 1 1 200px;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .ask-actions {
    display: flex;
    gap: 8px;
  }

  .name {
    overflow: hidden;
    color: var(--text-primary);
    font-size: 12px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
</style>
