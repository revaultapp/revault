<script lang="ts">
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import { errorMessage } from "#lib/ipc/index.ts";
  import { savings } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import OutputList from "./OutputList.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import SignaturePad from "./SignaturePad.svelte";
  import { resolvedOutputDir, PDF_SUPPORTED_EXTENSIONS, PDF_SUPPORTED_RE } from "./pdf.ts";
  import {
    signFile,
    isSigning,
    signResult,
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
  import { t } from "#lib/shared/locale.svelte.ts";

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
  let preview = $state<{ url: string; aspect: number } | null>(null);
  let previewError = $state<string | null>(null);
  let placement = $state<Placement>({ ...DEFAULT_PLACEMENT });
  let dragging = false;
  let previewEl = $state<HTMLDivElement>();

  let height = $derived(
    sig && preview ? boxHeight(placement.width, preview.aspect, sig.aspect) : 0,
  );

  function handleAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length === 0) return;
    setSignFile(valid[0]);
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
    const file = $signFile;
    const n = page;
    if (!file) return;
    let stale = false;
    previewError = null;
    loadPagePreview(file.path, n)
      .then(async (r) => {
        const aspect = 1 / (await aspectOf(r.image));
        if (stale) return;
        preview = { url: r.image, aspect };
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
    if (!sig) return;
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
    if ($signResult) savings.incrementOps(1);
  }

  function reset() {
    clearSign();
    preview = null;
    page = 1;
  }
</script>

{#if !$signFile}
  <div class="mode-empty">
    <DropZone
      kind="pdf"
      chooseLabel={t("dropZone.chooseFiles")}
      onfiles={handleAdd}
      dropTitle={t("pdf.dropTitleSign")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $signResult}
  <ResultCard title={t("pdf.signDone")} againLabel={t("pdf.signAnotherAction")} onagain={reset}>
    <OutputList paths={[$signResult]} />
  </ResultCard>
{:else}
  <PdfToolView
    title={$signFile.name}
    sub={t("pdf.signHint")}
    onclear={reset}
    error={$signError ?? previewError}
  >
    <div class="sign-layout">
      <div class="page-column">
        <div class="page-nav">
          <button
            type="button"
            class="btn-icon"
            disabled={page <= 1}
            onclick={() => page--}
            aria-label={t("pdf.signPrevPage")}
          >
            <ChevronLeft size={16} />
          </button>
          <span aria-live="polite">
            {t("pdf.signPageLabel", { current: page, total: pageCount })}
          </span>
          <button
            type="button"
            class="btn-icon"
            disabled={page >= pageCount}
            onclick={() => page++}
            aria-label={t("pdf.signNextPage")}
          >
            <ChevronRight size={16} />
          </button>
        </div>
        {#if preview}
          <div class="page-fit">
            <div
              class="page-preview"
              class:placing={!!sig}
              style:--aspect={preview.aspect}
              bind:this={previewEl}
              role="presentation"
              onpointerdown={onpreviewdown}
              onpointermove={(e) => dragging && place(e)}
              onpointerup={() => (dragging = false)}
              onpointercancel={() => (dragging = false)}
            >
              <img src={preview.url} alt={t("pdf.signPreviewAlt", { page })} draggable="false" />
              {#if sig}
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
          </div>
          {#if sig}
            <span class="hint">{t("pdf.signPlaceHint")}</span>
          {/if}
        {/if}
      </div>

      <div class="sig-column">
        <SegmentedControl
          segments={sources}
          bind:selected={source}
          label={t("pdf.signSourceAriaLabel")}
        />
        <!-- Hidden, not unmounted, so switching sources keeps the drawing. -->
        <div hidden={source !== "draw"}>
          <SignaturePad onchange={(s) => (drawn = s)} />
        </div>
        {#if source === "import"}
          <div class="import">
            <button type="button" class="btn-ghost" onclick={chooseImage}>
              {t("pdf.signChooseImage")}
            </button>
            {#if imported}
              <img class="import-thumb" src={imported.url} alt="" />
            {/if}
            <label class="toggle-row">
              <ToggleSwitch bind:checked={removeWhite} label={t("pdf.signRemoveWhite")} />
              {t("pdf.signRemoveWhite")}
            </label>
          </div>
        {/if}
        <span class="hint">{t("pdf.signPrivacyNote")}</span>
      </div>
    </div>

    {#snippet controls()}
      <div class="control-group">
        <label class="label" for="sig-size">{t("pdf.signSizeLabel")}</label>
        <input
          id="sig-size"
          type="range"
          min={MIN_SIG_WIDTH}
          max={MAX_SIG_WIDTH}
          step="0.01"
          bind:value={placement.width}
        />
      </div>

      <OutputFolderControl />

      <Button class="action-btn" loading={$isSigning} disabled={!sig} onclick={startSign}>
        {t("pdf.signAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }

  .sign-layout {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 20px;
    /* A short window scrolls to the foot of the page; the padding leaves room for focus rings. */
    margin: -4px;
    padding: 4px;
    overflow-y: auto;
  }

  .page-column {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .page-nav {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }

  .btn-icon {
    display: flex;
    padding: 4px;
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    background: none;
    border: 1px solid var(--border);
    cursor: pointer;
  }

  .btn-icon:disabled {
    opacity: 0.4;
    cursor: default;
  }

  /* The room the page may take. The preview is always the whole page at its own shape: the
     signature's place is measured against it. */
  .page-fit {
    container-type: size;
    display: flex;
    flex: 1;
    align-items: flex-start;
    align-self: stretch;
    justify-content: center;
    min-height: 280px;
    max-height: 52vh;
  }

  .page-preview {
    position: relative;
    flex-shrink: 0;
    width: min(100cqw, 100cqh * var(--aspect));
    aspect-ratio: var(--aspect);
    box-shadow: var(--shadow-xs);
    border: 1px solid var(--border);
    touch-action: none;
    user-select: none;
  }

  .page-preview.placing {
    cursor: crosshair;
  }

  .page-preview > img {
    display: block;
    width: 100%;
    height: 100%;
  }

  .sig-box {
    position: absolute;
    padding: 0;
    background: none;
    border: 1px dashed var(--accent-text);
    cursor: move;
  }

  .sig-box:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  .sig-box img {
    display: block;
    width: 100%;
    height: 100%;
  }

  .sig-column {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .import {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }

  .import-thumb {
    max-width: 100%;
    max-height: 120px;
    /* Paper white, so dark ink on a transparent background stays visible in dark mode. */
    background: #fff;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .toggle-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .btn-ghost {
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
  }

  .hint {
    font-size: 11px;
    color: var(--text-muted);
  }

  input[type="range"] {
    width: 160px;
    accent-color: var(--accent);
  }
</style>
