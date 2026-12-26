<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import FileList from "#lib/ui/FileList.svelte";
  import FileRow from "#lib/ui/FileRow.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { recordResult } from "#lib/shared/savings.ts";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, inWords, plural, whereIs } from "./modes.ts";
  import {
    files,
    isProcessing,
    summary,
    stripMetadata,
    compressStreams,
    compressImages,
    resolvedOutputDir,
    addFiles,
    removeFile,
    clearFiles,
    processPdfs,
    revealPdfOutput,
    type PdfFile,
  } from "./pdf.ts";

  let finished = $derived(!$isProcessing && $files.length > 0 && $summary.pending === 0);
  let first = $derived($files.find((f) => f.outputPath));
  let stripped = $derived($files.filter((f) => f.stripped).length);

  /** What `say` says of the finished PDFs, if it is the same for all: their runs may differ. */
  function ofAll(say: (f: PdfFile) => string) {
    const said = new Set($files.filter((f) => f.outputPath).map(say));
    return said.size === 1 ? [...said][0] : undefined;
  }
  let where = $derived(ofAll((f) => whereIs(f.outputPath!, f.path, "Ending")));
  let how = $derived(
    ofAll(
      (f) =>
        `${t(f.compacted ? "pdf.fileCompacted" : "pdf.fileSame")} ${t(
          f.imagesReduced ? "pdf.imagesSmaller" : "pdf.imagesSame",
        )}`,
    ),
  );
  let total = $derived($files.reduce((acc, f) => acc + (f.originalSize ?? 0), 0));

  async function start() {
    const run = await processPdfs(
      $resolvedOutputDir,
      $stripMetadata,
      $compressStreams,
      $compressImages,
    );
    const done = $files.filter((f) => f.status === "done" && run.has(f.path));
    if (done.length === 0) return;
    const sum = (key: "originalSize" | "outputSize") =>
      done.reduce((acc, f) => acc + (f[key] ?? 0), 0);
    const [original, compressed] = [sum("originalSize"), sum("outputSize")];
    // The net of the run, as this screen says it: a PDF that grew takes from the ones that shrank.
    const savedBytes = Math.max(0, original - compressed);
    activity.add({ type: "compress", fileCount: done.length, savedBytes });
    recordResult(
      "pdf",
      done.length,
      original,
      compressed,
      savedBytes,
      done.map((f) => f.path),
    );
  }

  /** "−78%"; the bytes when the share rounds to nothing, as in "−2.3 KB". */
  function change({ originalSize: from = 0, outputSize: to = 0 }: PdfFile) {
    if (from === to) return t("pdf.noChange");
    const share = Math.round((Math.abs(to - from) / from) * 100);
    return (
      (to < from ? "−" : "+") +
      (share > 0 ? formatPercent(share) : formatBytes(Math.abs(to - from)))
    );
  }

  let result = $derived.by<Partial<Go>>(() => {
    if ($summary.done === 0) return { headline: t("pdf.noneDone") };
    if ($summary.savedBytes === 0) return { headline: t("pdf.alreadyLight") };
    const [figure, unit] = formatBytes($summary.savedBytes).split(" ");
    const now = $files.reduce((acc, f) => acc + (f.outputSize ?? 0), 0);
    const before = now + $summary.savedBytes;
    return {
      figure,
      unit: t("pdf.less", { unit }),
      detail: t("pdf.fromTo", { from: formatBytes(before), to: formatBytes(now) }),
      part: now / before,
    };
  });

  let go = $derived.by<Go | undefined>(() => {
    const count = $files.length;
    if (count === 0) return undefined;
    if ($isProcessing)
      return {
        title: t("pdf.compressing"),
        headline: plural("pdfs", count),
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    // The ones not done yet: new, or failed, which may go well in another folder.
    const next = count - $summary.done;
    const run = { label: plural("compress", next), onclick: start };
    if (finished)
      return {
        title: t($summary.done > 0 ? "pdf.done" : "pdf.compressTitle"),
        ...result,
        note: t("pdf.originalsIntact"),
        stage: "done",
        again: { label: t("pdf.otherPdfs"), onclick: clearFiles },
        main:
          next > 0
            ? run
            : {
                label: t("common.showFiles"),
                onclick: () => revealPdfOutput(first!.outputPath!),
              },
      };
    return {
      title: t("pdf.compressTitle"),
      headline: plural("lighter", next),
      note: t("pdf.originalsKept"),
      main: run,
    };
  });
</script>

{#snippet saveTo()}<OutputFolderControl />{/snippet}

<PdfTool mode="optimize" onfiles={addFiles} {go}>
  <FileList
    title={plural("pdfs", $files.length)}
    footer={finished && $summary.failed === 0 ? undefined : saveTo}
  >
    {#snippet sub()}
      {#if finished && $summary.done > 0}
        {stripped > 0 ? plural("hiddenRemoved", stripped) : t("pdf.done")}{$summary.failed > 0
          ? t("common.failedSuffix", { count: $summary.failed })
          : ""}
      {:else if total > 0}
        {t("common.totalSize", { size: formatBytes(total) })}
      {/if}
    {/snippet}
    {#snippet actions()}
      {#if !$isProcessing && !finished}
        <Button variant="quiet" onclick={clearFiles}>{t("pdf.clearAction")}</Button>
        <Button variant="ghost" onclick={async () => addFiles(await browse("optimize"))}>
          {t("pdf.addMoreAction")}
        </Button>
      {/if}
    {/snippet}

    {#each $files as file (file.path)}
      <FileRow
        name={file.name}
        failed={file.status === "error"}
        detail={file.status === "error" ? reason : undefined}
        actions={file.status === "processing" ? undefined : rest}
      >
        {#if file.status === "done"}{change(file)}{:else if file.originalSize}{formatBytes(
            file.originalSize,
          )}{/if}
      </FileRow>
      {#snippet reason()}{inWords(file.error ?? "")}{/snippet}
      {#snippet rest()}
        {#if file.outputPath}
          <span>
            {t("pdf.fromTo", {
              from: formatBytes(file.originalSize ?? 0),
              to: formatBytes(file.outputSize ?? 0),
            })}
          </span>
          <Button
            variant="quiet"
            aria-label={t("pdf.revealNamedAriaLabel", { name: baseName(file.outputPath) })}
            onclick={() => revealPdfOutput(file.outputPath!)}
          >
            {t("pdf.show")}
          </Button>
        {:else}
          <Button
            variant="quiet"
            aria-label={t("pdf.removeFileAriaLabel", { name: file.name })}
            onclick={() => removeFile(file.path)}
          >
            {t("pdf.remove")}
          </Button>
        {/if}
      {/snippet}
    {/each}
  </FileList>

  {#snippet settings()}
    {#if finished && first}
      {#if where}
        <Tell title={t("pdf.whereOther")} text={where} path={baseName(first.outputPath!)} />
      {/if}
      {#if how}<Tell title={t("pdf.withSettings")} text={how} />{/if}
    {:else}
      <Card title={t("pdf.whatToDo")} grow>
        <ul class="options" inert={$isProcessing}>
          <li>
            <span>{t("pdf.stripMetadataLabel")}</span>
            <ToggleSwitch bind:checked={$stripMetadata} label={t("pdf.stripMetadataLabel")} />
          </li>
          <li>
            <span>{t("pdf.compressStreamsLabel")}</span>
            <ToggleSwitch bind:checked={$compressStreams} label={t("pdf.compressStreamsLabel")} />
          </li>
          <li>
            <span>{t("pdf.compressImagesLabel")}</span>
            <ToggleSwitch bind:checked={$compressImages} label={t("pdf.compressImagesLabel")} />
          </li>
        </ul>
        <p class="hint">{t("pdf.imagesHint")}</p>
      </Card>
      <Card title={t("pdf.hiddenTitle")} hint={t("pdf.hiddenText")} />
    {/if}
  {/snippet}
</PdfTool>

<style>
  .options {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: space-evenly;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 44px;
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--text-xs);
    line-height: 1.35;
    text-wrap: pretty;
  }
</style>
