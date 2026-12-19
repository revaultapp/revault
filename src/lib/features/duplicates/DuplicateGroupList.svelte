<script lang="ts">
  import { errorMessage, invoke } from "#lib/ipc/index.ts";
  import { scale } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { Trash2, ImageIcon } from "@lucide/svelte";
  import { type DuplicateGroup, keeperFirst, scanError, scanMode, wastedBytes } from "./dedupe.ts";
  import { formatBytes, runWithConcurrency } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    groups: DuplicateGroup[];
    // Owned by DuplicatesPage: its totals, the bulk move and the done card read it.
    deletedPaths: Set<string>;
  }
  let { groups, deletedPaths = $bindable() }: Props = $props();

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

  async function deleteDuplicate(filePath: string) {
    if ($scanMode === "similar" && !window.confirm(t("analyze.similarFileConfirm"))) return;
    try {
      const [result] = await invoke<{ path: string; success: boolean; error?: string }[]>(
        "delete_files",
        { paths: [filePath] },
      );
      if (result.success) deletedPaths = new Set([...deletedPaths, filePath]);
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
    {@const live = files.filter((f) => !deletedPaths.has(f.path)).length}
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
          {t("analyze.groupExtra", { size: formatBytes(wastedBytes(group, deletedPaths)) })}
        </span>
      </header>
      <div class="tiles">
        {#each files as file, fi (file.path)}
          {@const gone = deletedPaths.has(file.path)}
          <div class="tile" class:keep={fi === 0} class:gone>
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
                  onclick={() => deleteDuplicate(file.path)}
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
