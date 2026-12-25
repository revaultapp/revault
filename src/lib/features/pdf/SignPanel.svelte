<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import Slider from "#lib/ui/Slider.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import { errorMessage } from "#lib/ipc/index.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { formatPercent } from "#lib/shared/utils.ts";
  import FileCard from "./FileCard.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import SignaturePad from "./SignaturePad.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, whereIs } from "./modes.ts";
  import { resolvedOutputDir, revealPdfOutput } from "./pdf.ts";
  import {
    signFile,
    isSigning,
    signResult,
    signedPage,
    signError,
    setSignFile,
    clearSign,
    signPdf,
    loadPagePreview,
    loadSignaturePreview,
    pickSignatureImage,
    boxHeight,
    clampPlacement,
    placeAt,
    nudge,
    DEFAULT_PLACEMENT,
    MIN_SIG_WIDTH,
    MAX_SIG_WIDTH,
    type Placement,
  } from "./sign.svelte.ts";

  let source = $state<"draw" | "import">("draw");
  let sources = $derived([
    { id: "draw", label: t("pdf.signDraw") },
    { id: "import", label: t("pdf.signImport") },
  ] as const);

  // The signature lives only in this component's memory: never stored or saved.
  let drawn = $state<{ url: string; aspect: number } | null>(null);
  let importedPath = $state<string | null>(null);
  let imported = $state<{ url: string; aspect: number } | null>(null);
  let removeWhite = $state(true);
  let sig = $derived(source === "draw" ? drawn : imported);

  let page = $state(1);
  let pageCount = $state(1);
  let preview = $state<{ url: string; aspect: number; page: number } | null>(null);
  let previewError = $state<string | null>(null);
  let placement = $state<Placement>({ ...DEFAULT_PLACEMENT });
  let dragging = false;
  let previewEl = $state<HTMLDivElement>();

  let height = $derived(
    sig && preview ? boxHeight(placement.width, preview.aspect, sig.aspect) : 0,
  );

  function take([path]: string[]) {
    if (!path) return;
    setSignFile(path);
    preview = null;
    page = 1;
  }

  // Natural size of a data URL image, for the aspect ratio of the page and of an import.
  function aspectOf(url: string): Promise<number> {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img.naturalHeight / img.naturalWidth);
      img.onerror = reject;
      img.src = url;
    });
  }

  $effect(() => {
    // Once signed, the file it wrote, read back: what is on screen is what is on the disk.
    const input = $signResult ?? $signFile?.path;
    const n = $signResult ? $signedPage : page;
    if (!input) return;
    let stale = false;
    previewError = null;
    loadPagePreview(input, n)
      .then(async (r) => {
        const aspect = 1 / (await aspectOf(r.image));
        if (stale) return;
        preview = { url: r.image, aspect, page: n };
        pageCount = r.pageCount;
      })
      .catch((e) => {
        if (!stale) previewError = errorMessage(e);
      });
    return () => {
      stale = true;
    };
  });

  // Re-clamp when the box size or the page shape changes.
  $effect(() => {
    const clamped = clampPlacement(placement, height);
    if (clamped.x !== placement.x || clamped.y !== placement.y) placement = clamped;
  });

  // What the import will stamp, redrawn when white removal is toggled.
  $effect(() => {
    const path = importedPath;
    const white = removeWhite;
    if (!path) return;
    let stale = false;
    loadSignaturePreview(path, white)
      .then(async (url) => {
        const aspect = await aspectOf(url);
        if (!stale) imported = { url, aspect };
      })
      .catch((e) => {
        if (!stale) signError.set(errorMessage(e));
      });
    return () => {
      stale = true;
    };
  });

  async function chooseImage() {
    const path = await pickSignatureImage(t("pdf.signImageFilter"));
    if (!path) return;
    imported = null;
    signError.set(null);
    importedPath = path;
  }

  function place(e: PointerEvent) {
    if (!sig || !previewEl) return;
    placement = placeAt(e.clientX, e.clientY, previewEl.getBoundingClientRect(), placement, height);
  }

  function onpreviewdown(e: PointerEvent) {
    if (!sig || $signResult) return;
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    place(e);
  }

  function onboxkey(e: KeyboardEvent) {
    const moved = nudge(placement, e.key, e.shiftKey, height);
    if (!moved) return;
    e.preventDefault();
    placement = moved;
  }

  async function startSign() {
    if (!sig) return;
    const signature =
      source === "draw" && drawn
        ? { kind: "drawn" as const, png: drawn.url.slice(drawn.url.indexOf(",") + 1) }
        : { kind: "imported" as const, path: importedPath!, removeWhite };
    await signPdf(signature, { ...placement, page }, $resolvedOutputDir);
    if (!$signResult) return;
    preview = null; // until the signed one is read
    savings.incrementOps(1);
  }

  function reset() {
    clearSign();
    preview = null;
    page = 1;
  }

  let go = $derived.by<Go | undefined>(() => {
    const output = $signResult;
    if (!$signFile) return undefined;
    if (output)
      return {
        title: t("pdf.done"),
        headline: t("pdf.signDone"),
        note: t("pdf.signOriginal"),
        stage: "done",
        again: { label: t("pdf.signAnother"), onclick: reset },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(output) },
      };
    const headline = sig ? t("pdf.signLead", { page }) : t("pdf.signNeed");
    if ($isSigning)
      return {
        title: t("pdf.signing"),
        headline,
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeSign"),
      headline,
      note: t("pdf.originalKept"),
      main: {
        label: t("pdf.signAction"),
        onclick: startSign,
        disabled: !sig || preview?.page !== page,
      },
    };
  });
</script>

{#snippet saveTo()}<OutputFolderControl />{/snippet}

<PdfTool mode="sign" onfiles={take} {go} error={$signError ?? previewError}>
  {#if $signFile}
    <FileCard
      title={$signFile.name}
      footer={$signResult ? undefined : saveTo}
      sub={$signResult ? t("pdf.signedOn", { page: $signedPage }) : t("pdf.signHint")}
    >
      {#snippet actions()}
        {#if !$isSigning && !$signResult}
          <Button variant="ghost" onclick={async () => take(await browse("sign"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <div class="well sheet" inert={$isSigning}>
        <div class="page-fit">
          {#if preview}
            <div
              class="page-preview"
              class:placing={sig && !$signResult}
              style:--aspect={preview.aspect}
              bind:this={previewEl}
              role="presentation"
              onpointerdown={onpreviewdown}
              onpointermove={(e) => dragging && place(e)}
              onpointerup={() => (dragging = false)}
              onpointercancel={() => (dragging = false)}
            >
              <img
                class="page"
                src={preview.url}
                alt={t("pdf.signPreviewAlt", { page: $signResult ? $signedPage : page })}
                draggable="false"
              />
              {#if sig && !$signResult}
                <button
                  type="button"
                  class="sig-box"
                  style:left="{placement.x * 100}%"
                  style:top="{placement.y * 100}%"
                  style:width="{placement.width * 100}%"
                  style:height="{height * 100}%"
                  aria-label={t("pdf.signBoxAriaLabel")}
                  onkeydown={onboxkey}
                >
                  <img src={sig.url} alt="" draggable="false" />
                </button>
              {/if}
            </div>
          {:else if !previewError}
            <p>{t("pdf.openingPages")}</p>
          {/if}
        </div>
        {#if !$signResult}
          <div class="pager">
            <Button
              variant="ghost"
              disabled={page <= 1}
              aria-label={t("pdf.signPrevPage")}
              onclick={() => page--}
            >
              {t("pdf.previous")}
            </Button>
            <span aria-live="polite">{t("pdf.pageOf", { current: page, total: pageCount })}</span>
            <Button
              variant="ghost"
              disabled={page >= pageCount}
              aria-label={t("pdf.signNextPage")}
              onclick={() => page++}
            >
              {t("pdf.next")}
            </Button>
          </div>
        {/if}
      </div>
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $signFile && $signResult}
      <Tell
        title={t("pdf.whereOne")}
        text={whereIs($signResult, $signFile.path)}
        path={baseName($signResult)}
      />
      <Tell title={t("pdf.signTitle")} text={t("pdf.signNotSaved")} />
    {:else if $signFile}
      <Card title={t("pdf.signTitle")} grow>
        <SegmentedControl segments={sources} bind:selected={source} label={t("pdf.signTitle")} />
        <!-- Hidden, not unmounted, so switching sources keeps the drawing. -->
        <div class="source" hidden={source !== "draw"}>
          <SignaturePad kept={drawn} onchange={(s) => (drawn = s)} />
        </div>
        {#if source === "import"}
          <div class="source import">
            <div class="picture">
              {#if imported && importedPath}
                <img src={imported.url} alt={baseName(importedPath)} />
              {/if}
            </div>
            <Button variant="ghost" onclick={chooseImage}>{t("pdf.signChooseImage")}</Button>
            <div class="option">
              <span>{t("pdf.signRemoveWhite")}</span>
              <ToggleSwitch bind:checked={removeWhite} label={t("pdf.signRemoveWhite")} />
            </div>
          </div>
        {/if}
        <p class="hint">{t("pdf.signPrivacyNote")}</p>
      </Card>
      <Card title={t("pdf.signSizeLabel")}>
        {#snippet control()}
          <Slider
            label={t("pdf.signSizeAriaLabel")}
            min={MIN_SIG_WIDTH * 100}
            max={MAX_SIG_WIDTH * 100}
            unit={formatPercent(1).slice(1)}
            bind:value={
              () => Math.round(placement.width * 100),
              (percent) => (placement = { ...placement, width: percent / 100 })
            }
          />
        {/snippet}
      </Card>
    {:else}
      <Tell title={t("pdf.signTitle")} text={t("pdf.signPrivacyNote")} />
    {/if}
  {/snippet}
</PdfTool>

<style>
  .sheet {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 14px;
  }

  /* The room the page may take. The preview is always the whole page at its own shape: the
     signature's place is measured against it. */
  .page-fit {
    container-type: size;
    display: flex;
    flex: 1;
    align-items: center;
    align-self: stretch;
    justify-content: center;
    min-height: 0;
  }

  /* No border: the signature's box is placed inside it, and measured outside it. */
  .page-preview {
    position: relative;
    flex-shrink: 0;
    width: min(100cqw, 100cqh * var(--aspect));
    aspect-ratio: var(--aspect);
    box-shadow:
      0 0 0 0.5px rgba(11, 21, 18, 0.24),
      0 6px 12px -8px rgba(11, 21, 18, 0.4);
    touch-action: none;
    user-select: none;
  }

  .page-preview.placing {
    cursor: crosshair;
  }

  .page-preview img {
    display: block;
    width: 100%;
    height: 100%;
  }

  /* Paper at night is still paper, without the glare. */
  :global([data-theme="dark"]) .page {
    filter: brightness(0.82);
  }

  /* The dashes go around: a border would shrink the signature inside its box. */
  .sig-box {
    position: absolute;
    padding: 0;
    outline: 2px dashed #0a7f4b;
    outline-offset: 2px;
    background: rgba(16, 216, 122, 0.16);
    cursor: move;
  }

  .sig-box:focus-visible {
    outline: 3px solid #055c34;
  }

  .pager {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
    font-variant-numeric: tabular-nums;
  }

  .source:not([hidden]) {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    margin: 0 -14px;
  }

  .picture {
    display: grid;
    flex: 1;
    place-items: center;
    min-height: 76px;
    padding: 8px;
    border-radius: var(--radius-lg);
    /* Paper, so dark ink on a transparent background is seen in both themes. */
    background: linear-gradient(160deg, #fff, #eef4f1);
    box-shadow: var(--well-shadow);
  }

  :global([data-theme="dark"]) .picture {
    background: linear-gradient(160deg, #c3cec8, #aab8b1);
  }

  .picture img {
    max-width: 100%;
    max-height: 60px;
  }

  .import > :global(button) {
    margin: 0 14px;
  }

  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 36px;
    padding: 0 14px;
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--text-xs);
    line-height: 1.35;
    text-wrap: pretty;
  }
</style>
