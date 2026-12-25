<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import FileCard from "./FileCard.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PageGrid from "./PageGrid.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import RangeFields, { readRange, type PageRange } from "./RangeFields.svelte";
  import Tell from "./Tell.svelte";
  import WrittenFiles from "./WrittenFiles.svelte";
  import { browse, plural, whereIs } from "./modes.ts";
  import { PdfPages } from "./pages.svelte.ts";
  import {
    resolvedOutputDir,
    revealPdfOutput,
    splitFile,
    isSplitting,
    splitResults,
    splitError,
    setSplitFile,
    clearSplit,
    splitPdf,
    type SplitKind,
  } from "./pdf.ts";

  interface Props {
    /** Owned by PdfPage so the choice survives switching to another PDF mode and back. */
    opts: PageRange & { kind: SplitKind };
  }
  let { opts = $bindable() }: Props = $props();

  const pages = new PdfPages(() => $splitFile?.path);
  let range = $derived(readRange(opts, pages.count));

  let kinds = $derived([
    {
      value: "range" as const,
      label: t("pdf.splitModeRange"),
      hint: t("pdf.splitRangeHint"),
    },
    { value: "each" as const, label: t("pdf.splitModeEach"), hint: t("pdf.splitEachHint") },
  ]);

  function take([path]: string[]) {
    if (!path) return;
    setSplitFile(path);
    opts.start = 1;
    opts.end = null;
  }

  async function start() {
    const [from, to] = (opts.kind === "range" && range) || [];
    await splitPdf(opts.kind, from, to, $resolvedOutputDir);
    if ($splitResults.length > 0) {
      activity.add({ type: "split", fileCount: $splitResults.length, savedBytes: 0 });
      savings.incrementOps(1);
    }
  }

  let go = $derived.by<Go | undefined>(() => {
    if (!$splitFile) return undefined;
    if ($splitResults.length > 0)
      return {
        title: t("pdf.done"),
        headline: t("pdf.splitDone"),
        note: t("pdf.originalIntact"),
        stage: "done",
        again: { label: t("pdf.otherPdf"), onclick: clearSplit },
        main: {
          label: t("common.showFiles"),
          onclick: () => revealPdfOutput($splitResults[0]),
        },
      };
    const lead =
      opts.kind === "each"
        ? t("pdf.splitSub")
        : range
          ? plural("splitLead", range[1] - range[0] + 1)
          : t("pdf.splitModeRange");
    if ($isSplitting)
      return {
        title: t("pdf.splitting"),
        headline: lead,
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeSplit"),
      headline: lead,
      note: t("pdf.originalKept"),
      main: {
        label: t("pdf.splitAction"),
        onclick: start,
        disabled: opts.kind === "range" && !range,
      },
    };
  });
</script>

<PdfTool mode="split" onfiles={take} {go} error={$splitError ?? pages.error}>
  {#if $splitResults.length > 0}
    <WrittenFiles
      title={plural("filesCreated", $splitResults.length)}
      from={$splitFile!.name}
      paths={$splitResults}
    />
  {:else if $splitFile}
    <FileCard
      title={$splitFile.name}
      sub={t(opts.kind === "each" ? "pdf.splitSub" : range ? "pdf.pagesOut" : "pdf.splitRangeHint")}
    >
      {#snippet actions()}
        {#if !$isSplitting}
          <Button variant="ghost" onclick={async () => take(await browse("split"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <PageGrid
        pages={pages.count}
        thumbs={pages.thumbs}
        loading={!pages.count && !pages.error}
        within={(opts.kind === "range" && range) || undefined}
      />
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $splitResults.length > 0}
      <Tell
        title={plural("where", $splitResults.length)}
        text={whereIs($splitResults[0], $splitFile!.path)}
      />
    {:else}
      <Card grow>
        <ChoiceGroup
          label={t("pdf.howToSplit")}
          options={kinds}
          value={opts.kind}
          onchange={(kind) => (opts.kind = kind)}
        />
      </Card>
      {#if $splitFile && opts.kind === "range"}
        <Card title={t("pdf.whichPages")}>
          <RangeFields bind:range={opts} count={pages.count} />
        </Card>
      {/if}
    {/if}
  {/snippet}
</PdfTool>
