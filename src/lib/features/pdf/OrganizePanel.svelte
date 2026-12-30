<script lang="ts">
  import { tick } from "svelte";
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import FileCard from "./FileCard.svelte";
  import NewPdf from "./NewPdf.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PageGrid from "./PageGrid.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, plural, whereIs } from "./modes.ts";
  import { resolvedOutputDir, revealPdfOutput } from "./pdf.ts";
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

  // The buttons are once on the screen, for the page chosen in the grid.
  let picked = $state(1);
  let index = $derived(
    Math.max(
      0,
      $organizePages.findIndex((p) => p.page === picked),
    ),
  );
  let chosen = $derived($organizePages[index]?.page);
  let actions = $state<HTMLElement>();

  let changes = $derived.by(() => {
    const turned = $organizePages.filter((p) => p.rotate).length;
    const gone = $organizeThumbs.length - $organizePages.length;
    const moved = $organizePages.some((p, i, all) => i > 0 && p.page < all[i - 1].page);
    return [
      turned > 0 && plural("rotated", turned),
      gone > 0 && plural("deleted", gone),
      moved && t("pdf.reordered"),
    ].filter((change) => change !== false);
  });

  function take([path]: string[]) {
    if (!path) return;
    picked = 1;
    void setOrganizeFile(path);
  }

  // A button with nowhere to go stops working and drops the focus: it goes to its other half, or
  // to the first one that works.
  async function keepFocus(button: HTMLButtonElement, direction = 0) {
    await tick();
    if (!button.disabled) return;
    const half = direction < 0 ? button.nextElementSibling : button.previousElementSibling;
    const next = half?.matches("button:enabled") ? half : actions?.querySelector("button:enabled");
    (next as HTMLElement | null)?.focus();
  }

  function move(e: MouseEvent, direction: -1 | 1) {
    movePage(index, direction);
    void keepFocus(e.currentTarget as HTMLButtonElement, direction);
  }

  function remove(e: MouseEvent) {
    const at = index;
    deletePage(at);
    // The next one takes its place, or the last one if it was at the end.
    picked = $organizePages[Math.min(at, $organizePages.length - 1)].page;
    void keepFocus(e.currentTarget as HTMLButtonElement);
  }

  async function save() {
    await organizePdf($resolvedOutputDir);
    if ($organizeResult) savings.incrementOps(1);
  }

  let go = $derived.by<Go | undefined>(() => {
    if (!$organizeFile) return undefined;
    const count = $organizePages.length;
    const output = $organizeResult;
    if (output)
      return {
        title: t("pdf.pdfSaved"),
        figure: String(count),
        detail: plural("pages", count),
        note: t("pdf.originalIntact"),
        stage: "done",
        again: { label: t("pdf.organizeAnother"), onclick: clearOrganize },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(output) },
      };
    const words = count > 0 && {
      figure: String(count),
      unit: t("pdf.ofTotal", { total: $organizeThumbs.length }),
      detail: plural("pagesInNew", count),
    };
    if ($isOrganizing)
      return {
        title: t("pdf.savingPdf"),
        ...words,
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeOrganize"),
      ...(words || { headline: t("pdf.hintOrganize") }),
      note: t("pdf.originalKept"),
      main: {
        label: t("pdf.organizeAction"),
        onclick: save,
        disabled: changes.length === 0 || $isLoadingPages,
      },
    };
  });
</script>

<PdfTool mode="organize" onfiles={take} {go} error={$organizeError}>
  {#if $organizeFile && $organizeResult}
    <NewPdf title={$organizeFile.name} path={$organizeResult} count={$organizePages.length} />
  {:else if $organizeFile}
    <FileCard title={$organizeFile.name} sub={t("pdf.organizeHint")}>
      {#snippet actions()}
        {#if !$isOrganizing}
          <Button variant="ghost" onclick={async () => take(await browse("organize"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <PageGrid
        pages={$organizePages}
        thumbs={$organizeThumbs}
        loading={$isLoadingPages}
        {chosen}
        onchoose={(page) => (picked = page)}
      />
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $organizeFile && $organizeResult}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($organizeResult, $organizeFile.path)}
        path={baseName($organizeResult)}
      />
      <Tell title={t("pdf.whatChanged")} text={changes.join(", ")} />
    {:else if chosen}
      {@const n = chosen}
      <Card title={t("pdf.organizePageLabel", { n })} grow>
        <div class="actions" bind:this={actions} inert={$isOrganizing}>
          <p>{t("pdf.rotate")}</p>
          <Button
            variant="ghost"
            aria-label={t("pdf.rotateLeftAriaLabel", { n })}
            onclick={() => rotatePage(index, -90)}
          >
            {t("pdf.rotateLeft")}
          </Button>
          <Button
            variant="ghost"
            aria-label={t("pdf.rotateRightAriaLabel", { n })}
            onclick={() => rotatePage(index, 90)}
          >
            {t("pdf.rotateRight")}
          </Button>
          <p>{t("pdf.move")}</p>
          <Button
            variant="ghost"
            aria-label={t("pdf.movePageEarlierAriaLabel", { n })}
            disabled={index === 0}
            onclick={(e) => move(e, -1)}
          >
            {t("pdf.moveEarlier")}
          </Button>
          <Button
            variant="ghost"
            aria-label={t("pdf.movePageLaterAriaLabel", { n })}
            disabled={index === $organizePages.length - 1}
            onclick={(e) => move(e, 1)}
          >
            {t("pdf.moveLater")}
          </Button>
          <Button
            variant="ghost"
            class="wide"
            aria-label={t("pdf.deletePageAriaLabel", { n })}
            disabled={$organizePages.length === 1}
            onclick={remove}
          >
            {t("pdf.deletePage")}
          </Button>
        </div>
      </Card>
      <Card title={t("pdf.changes")} hint={changes.join(", ") || t("pdf.noChangesYet")}>
        {#snippet control()}
          <Button
            variant="ghost"
            disabled={changes.length === 0 || $isOrganizing}
            onclick={resetPages}
          >
            {t("pdf.resetPagesAction")}
          </Button>
        {/snippet}
      </Card>
    {:else}
      <Tell title={t("pdf.apartTitle")} text={t("pdf.apartText")} />
    {/if}
  {/snippet}
</PdfTool>

<style>
  .actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  p {
    grid-column: 1 / -1;
    margin-top: 4px;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .actions :global(.wide) {
    grid-column: 1 / -1;
    margin-top: 8px;
  }
</style>
