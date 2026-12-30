<script lang="ts">
  import { onMount, type Component } from "svelte";
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import DownloadGate from "#lib/ui/DownloadGate.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import { errorMessage } from "#lib/ipc/index.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isLinux } from "#lib/shared/platform.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import FileCard from "./FileCard.svelte";
  import NewPdf from "./NewPdf.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PageGrid from "./PageGrid.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, whereIs } from "./modes.ts";
  import { PdfPages } from "./pages.svelte.ts";
  import { resolvedOutputDir, revealPdfOutput } from "./pdf.ts";
  import { ThumbCache } from "./thumbs.svelte.ts";
  import {
    ocrModelStatus,
    ocrDownloadProgress,
    ocrDownloadFailed,
    checkOcrModels,
    downloadOcrModels,
    ocrFile,
    isRecognizing,
    ocrProgress,
    ocrResult,
    ocrError,
    setOcrFile,
    clearOcr,
    recognize,
    cancelOcr,
    saveOcrText,
  } from "./ocr.ts";

  // DownloadGate still asks for a pictogram, and this screen has none.
  const NoIcon: Component = () => ({});

  // Feedback for the text actions; reset whenever the text changes.
  let copied = $state(false);
  let savedPath = $state<string | null>(null);
  let saveError = $state<string | null>(null);

  const pages = new PdfPages(
    () => ($ocrFile?.isPdf ? $ocrFile.path : undefined),
    () => $isRecognizing,
  );
  const photo = new ThumbCache(() => ($ocrFile && !$ocrFile.isPdf ? [$ocrFile.path] : []));
  // The event counts the pages already read; the one after them is the one being read.
  let reading = $derived(
    $ocrProgress ? Math.min($ocrProgress.current + 1, $ocrProgress.total) : undefined,
  );

  // Only the first visit checks: re-checking mid-download would offer the
  // download again while it is still running.
  onMount(() => {
    if ($ocrModelStatus === "checking") checkOcrModels();
  });

  function forget() {
    copied = false;
    savedPath = null;
    saveError = null;
  }

  function take([path]: string[]) {
    if (!path) return;
    forget();
    setOcrFile(path);
  }

  function again() {
    forget();
    clearOcr();
  }

  async function start() {
    forget();
    await recognize($ocrFile?.isPdf ? $resolvedOutputDir : null);
  }

  async function copy(text: string) {
    saveError = null;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch (e) {
      saveError = errorMessage(e);
    }
  }

  async function save(text: string) {
    saveError = null;
    try {
      savedPath = await saveOcrText(text, $resolvedOutputDir);
    } catch (e) {
      saveError = errorMessage(e);
    }
  }

  let go = $derived.by<Go | undefined>(() => {
    const result = $ocrResult;
    if (!$ocrFile) return undefined;
    const { isPdf } = $ocrFile;
    const other = { label: t("pdf.ocrAnother"), onclick: again };
    if (result?.kind === "pdf") {
      const [figure, unit] = formatBytes(result.outputSize).split(" ");
      return {
        title: t("pdf.done"),
        figure,
        unit,
        detail: t("pdf.ocrPagesDone", { done: result.ocrPages, total: result.pageCount }),
        note: t("pdf.originalIntact"),
        stage: "done",
        again: other,
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(result.outputPath) },
      };
    }
    if (result)
      return {
        title: t("pdf.textReadyTitle"),
        headline: t("pdf.textReady"),
        note: t("pdf.photoKept"),
        stage: "done",
        again: other,
        main: { label: t("pdf.ocrCopy"), onclick: () => copy(result.text) },
      };
    const headline = t(isPdf ? "pdf.ocrPdfLead" : "pdf.ocrImageLead");
    if ($isRecognizing)
      return {
        title: t("pdf.ocrWorking"),
        headline:
          $ocrProgress && reading
            ? t("pdf.pageOf", { current: reading, total: $ocrProgress.total })
            : headline,
        part: $ocrProgress && $ocrProgress.current / Math.max(1, $ocrProgress.total),
        note: t("pdf.cancelNote"),
        stage: "working",
        main: { label: t("common.cancel"), onclick: cancelOcr },
      };
    return {
      title: t("pdf.modeOcr"),
      headline,
      note: t(isPdf ? "pdf.originalKept" : "pdf.photoKept"),
      main: { label: t(isPdf ? "pdf.ocrPdfAction" : "pdf.ocrImageAction"), onclick: start },
    };
  });
</script>

<PdfTool
  mode="ocr"
  onfiles={take}
  {go}
  error={$ocrError ?? saveError ?? pages.error}
  facts={[
    [
      t("pdf.worksWith"),
      ["PDF", "JPG", "PNG", ...(isLinux ? [] : ["HEIC"]), "WebP", "TIFF"].join(", "),
    ],
  ]}
  gate={$ocrModelStatus === "ready" ? undefined : gate}
>
  {#if $ocrFile && $ocrResult?.kind === "pdf"}
    <NewPdf title={$ocrFile.name} path={$ocrResult.outputPath} count={$ocrResult.pageCount} />
  {:else if $ocrFile}
    <FileCard
      title={$ocrFile.name}
      sub={t(
        $ocrFile.isPdf ? "pdf.ocrPdfHint" : $ocrResult ? "pdf.ocrImageText" : "pdf.ocrImageHint",
      )}
    >
      {#snippet actions()}
        {#if !$isRecognizing}
          <Button variant="ghost" onclick={async () => take(await browse("ocr"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      {#if $ocrResult?.kind === "text"}
        <textarea
          class="well"
          readonly
          aria-label={t("pdf.ocrTextAriaLabel")}
          value={$ocrResult.text}></textarea>
      {:else if $ocrFile.isPdf}
        <PageGrid
          pages={pages.count || ($ocrProgress?.total ?? 0)}
          thumbs={pages.thumbs}
          loading={!pages.count && !pages.error && !$isRecognizing}
          within={reading ? [1, reading] : undefined}
          {reading}
        />
      {:else}
        <div class="well photo">
          {#if photo.uris[$ocrFile.path]}<img src={photo.uris[$ocrFile.path]} alt="" />{/if}
        </div>
      {/if}
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}
  <!-- Always in the page, so a screen reader hears what comes up in it. -->
  <div class="notes" class:none={!copied && !savedPath} role="status">
    {#if copied}<Notice>{t("pdf.ocrCopied")}</Notice>{/if}
    {#if savedPath}
      <Notice>
        {t("pdf.ocrSavedTo", { name: baseName(savedPath) })}
        {#snippet action()}
          <Button variant="ghost" onclick={() => revealPdfOutput(savedPath!)}>
            {t("pdf.show")}
          </Button>
        {/snippet}
      </Notice>
    {/if}
  </div>

  {#snippet settings()}
    {#if $ocrFile && $ocrResult?.kind === "pdf"}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($ocrResult.outputPath, $ocrFile.path)}
        path={baseName($ocrResult.outputPath)}
      />
    {:else if $ocrFile && $ocrResult?.kind === "text"}
      {@const text = $ocrResult.text}
      {@const name = $ocrFile.name.replace(/\.[^.]+$/, ".txt")}
      <Tell title={t("pdf.reviewTitle")} text={t("pdf.reviewText")} />
      <Card
        title={t("pdf.inFileTitle")}
        hint="{$resolvedOutputDir
          ? t('pdf.inFileFolder', { name, folder: baseName($resolvedOutputDir) })
          : t('pdf.inFileSame', { name })} {t('pdf.ifTaken')}"
      >
        <Button variant="ghost" onclick={() => save(text)}>{t("pdf.ocrSaveTxt")}</Button>
      </Card>
    {:else if $isRecognizing && $ocrFile?.isPdf}
      <Tell title={t("pdf.ocrDoingTitle")} text={t("pdf.ocrDoingText")} />
    {:else}
      <Tell title={t("pdf.languagesTitle")} text={t("pdf.languagesText")} />
      {#if $ocrModelStatus !== "ready"}
        <Tell title={t("pdf.restTitle")} text={t("pdf.restText")} />
      {/if}
    {/if}
  {/snippet}
</PdfTool>

{#snippet gate()}
  <div class="glass gate">
    <div>
      <DownloadGate
        status={$ocrModelStatus}
        progress={$ocrDownloadProgress}
        failed={$ocrDownloadFailed}
        icon={NoIcon}
        ondownload={downloadOcrModels}
        oncancel={cancelOcr}
        cancelLabel={t("common.cancel")}
        text={{
          ariaLabel: t("pdf.modeOcr"),
          title: t("pdf.ocrSetupTitle"),
          line1: t("pdf.ocrSetupLine1"),
          line2: t("pdf.ocrSetupLine2"),
          trust: [t("pdf.ocrTrustPrivate"), t("pdf.ocrTrustOffline"), t("pdf.ocrTrustLanguages")],
          error: t("video.downloadErrorMessage"),
          button: t("pdf.ocrDownloadButton"),
          finePrint: t("pdf.ocrDownloadFinePrint"),
          downloadingAriaLabel: t("pdf.ocrDownloadingAriaLabel"),
          preparingTitle: t("pdf.ocrPreparingTitle"),
          preparingSubtitle: t("video.preparingSubtitle"),
        }}
      />
    </div>
  </div>
{/snippet}

<style>
  textarea {
    flex: 1;
    width: 100%;
    min-height: 0;
    padding: 18px 20px;
    border: 0;
    resize: none;
    color: var(--text-primary);
    font: inherit;
    font-size: var(--text-lg);
    line-height: 1.55;
    user-select: text;
  }

  textarea:focus-visible {
    outline-offset: -3px;
  }

  .photo {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 0;
  }

  .photo img {
    border-radius: var(--radius-sm);
    box-shadow: var(--lift-shadow);
  }

  .notes {
    display: grid;
    gap: 8px;
  }

  /* Takes the gap over it too. */
  .notes.none {
    margin-top: -16px;
  }

  .gate {
    flex: 1;
    min-height: 0;
    padding: 10px;
    overflow: hidden auto;
  }

  /* The gate centres itself in the height it is given; in a low window it needs its own, or its
     top goes out of reach. */
  .gate > div {
    display: grid;
    min-height: 100%;
  }

  .gate :global(:is(.hero-icon, .trust-item svg, .btn-download svg, .download-error svg)) {
    display: none;
  }
</style>
