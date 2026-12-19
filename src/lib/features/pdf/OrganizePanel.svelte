<script lang="ts">
  import { tick } from "svelte";
  import { flip } from "svelte/animate";
  import { prefersReducedMotion } from "svelte/motion";
  import { ArrowLeft, ArrowRight, RotateCcw, RotateCw, Trash2 } from "@lucide/svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import { savings } from "#lib/shared/savings.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import OutputList from "./OutputList.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import { resolvedOutputDir, PDF_SUPPORTED_EXTENSIONS, PDF_SUPPORTED_RE } from "./pdf.ts";
  import {
    organizeFile,
    organizeThumbs,
    organizePages,
    isLoadingPages,
    isOrganizing,
    organizeResult,
    organizeError,
    setOrganizeFile,
    resetPages,
    movePage,
    rotatePage,
    deletePage,
    clearOrganize,
    organizePdf,
  } from "./organize.ts";

  let grid = $state<HTMLElement>();
  const rm = $derived(prefersReducedMotion.current);
  let changed = $derived(
    $organizePages.length !== $organizeThumbs.length ||
      $organizePages.some((p, i) => p.page !== i + 1 || p.rotate !== 0),
  );

  function handleAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setOrganizeFile(valid[0]);
  }

  // Moving or deleting re-renders tiles, which can drop focus: put it on the
  // first of `actions` that is still enabled on that page's tile.
  async function focusTile(page: number, ...actions: string[]) {
    await tick();
    for (const action of actions) {
      const btn = grid?.querySelector<HTMLButtonElement>(
        `[data-page="${page}"] [data-action="${action}"]`,
      );
      if (btn && !btn.disabled) return btn.focus();
    }
  }

  function move(index: number, page: number, direction: -1 | 1) {
    movePage(index, direction);
    const [same, other] = direction < 0 ? ["earlier", "later"] : ["later", "earlier"];
    focusTile(page, same, other);
  }

  function remove(index: number) {
    deletePage(index);
    const pages = $organizePages;
    focusTile(pages[Math.min(index, pages.length - 1)].page, "delete", "left");
  }

  async function save() {
    await organizePdf($resolvedOutputDir);
    if ($organizeResult) savings.incrementOps(1);
  }
</script>

{#if !$organizeFile}
  <div class="mode-empty">
    <DropZone
      kind="pdf"
      chooseLabel={t("dropZone.chooseFiles")}
      onfiles={handleAdd}
      dropTitle={t("pdf.dropTitleOrganize")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $organizeResult}
  <ResultCard
    title={t("pdf.filesCreatedOne", { count: 1 })}
    againLabel={t("pdf.organizeAnotherAction")}
    onagain={clearOrganize}
  >
    <OutputList paths={[$organizeResult]} />
  </ResultCard>
{:else}
  <PdfToolView
    title={$organizeFile.name}
    sub={t("pdf.organizeHint")}
    onclear={clearOrganize}
    error={$organizeError}
  >
    {#if $isLoadingPages}
      <p class="loading" role="status">{t("pdf.organizeLoading")}</p>
    {:else}
      <ol class="page-grid" bind:this={grid} aria-label={t("pdf.organizeGridAriaLabel")}>
        {#each $organizePages as p, i (p.page)}
          <li class="page-tile" data-page={p.page} animate:flip={{ duration: rm ? 0 : 200 }}>
            <div class="thumb-frame">
              <img
                src={$organizeThumbs[p.page - 1]}
                alt=""
                style:transform="rotate({p.rotate}deg)"
              />
            </div>
            <span class="page-label">
              {t("pdf.organizePageLabel", { n: p.page })}
              {#if p.rotate}<span class="rotation">{p.rotate}°</span>{/if}
            </span>
            <div class="tile-actions">
              <button
                class="btn-icon"
                data-action="left"
                onclick={() => rotatePage(i, -90)}
                aria-label={t("pdf.rotateLeftAriaLabel", { n: p.page })}
              >
                <RotateCcw size={14} />
              </button>
              <button
                class="btn-icon"
                data-action="right"
                onclick={() => rotatePage(i, 90)}
                aria-label={t("pdf.rotateRightAriaLabel", { n: p.page })}
              >
                <RotateCw size={14} />
              </button>
              <button
                class="btn-icon"
                data-action="earlier"
                disabled={i === 0}
                onclick={() => move(i, p.page, -1)}
                aria-label={t("pdf.movePageEarlierAriaLabel", { n: p.page })}
              >
                <ArrowLeft size={14} />
              </button>
              <button
                class="btn-icon"
                data-action="later"
                disabled={i === $organizePages.length - 1}
                onclick={() => move(i, p.page, 1)}
                aria-label={t("pdf.movePageLaterAriaLabel", { n: p.page })}
              >
                <ArrowRight size={14} />
              </button>
              <button
                class="btn-icon danger"
                data-action="delete"
                disabled={$organizePages.length === 1}
                onclick={() => remove(i)}
                aria-label={t("pdf.deletePageAriaLabel", { n: p.page })}
              >
                <Trash2 size={14} />
              </button>
            </div>
          </li>
        {/each}
      </ol>
    {/if}

    {#snippet controls()}
      <Button variant="ghost" disabled={!changed || $isOrganizing} onclick={resetPages}>
        {t("pdf.resetPagesAction")}
      </Button>

      <OutputFolderControl />

      <Button
        class="action-btn"
        loading={$isOrganizing}
        disabled={!changed || $isLoadingPages}
        onclick={save}
      >
        {t("pdf.organizeAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }

  .loading {
    font-size: 13px;
    color: var(--text-muted);
  }

  .page-grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(148px, 1fr));
    align-content: start;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .page-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 10px;
    border-radius: var(--radius-md);
    background: var(--bg-card);
    border: 1px solid var(--border);
  }

  .thumb-frame {
    width: 100%;
    aspect-ratio: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--radius-sm);
    background: var(--bg-main);
    overflow: hidden;
  }

  .thumb-frame img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .page-label {
    display: flex;
    gap: 6px;
    font-size: 12px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .rotation {
    color: var(--text-muted);
  }

  .tile-actions {
    display: flex;
    gap: 2px;
  }

  .btn-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 4px;
    color: var(--text-muted);
    background: none;
    border: none;
    cursor: pointer;
    transition: color var(--duration-normal) var(--ease-out);
  }

  .btn-icon:hover:not(:disabled) {
    color: var(--accent);
  }

  .btn-icon.danger:hover:not(:disabled) {
    color: var(--danger);
  }

  .btn-icon:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 1px;
  }

  .btn-icon:disabled {
    opacity: 0.3;
    cursor: not-allowed;
  }

  @media (prefers-reduced-motion: reduce) {
    .thumb-frame img,
    .btn-icon {
      transition: none;
    }
  }
</style>
