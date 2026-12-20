<script lang="ts">
  import {
    Minimize2,
    Combine,
    Scissors,
    Images,
    FileImage,
    FileText,
    LayoutGrid,
    Signature,
    LockKeyhole,
    ScanText,
  } from "@lucide/svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import PrivacyToast from "#lib/ui/PrivacyToast.svelte";
  import OptimizePanel from "./OptimizePanel.svelte";
  import MergePanel from "./MergePanel.svelte";
  import SplitPanel from "./SplitPanel.svelte";
  import ImagesToPdfPanel from "./ImagesToPdfPanel.svelte";
  import WordToPdfPanel from "./WordToPdfPanel.svelte";
  import PdfToImagesPanel from "./PdfToImagesPanel.svelte";
  import OrganizePanel from "./OrganizePanel.svelte";
  import SignPanel from "./SignPanel.svelte";
  import ProtectPanel from "./ProtectPanel.svelte";
  import OcrPanel from "./OcrPanel.svelte";
  import { ThumbCache } from "./thumbs.svelte.ts";
  import { imageFiles, p2iResults, type PdfPagesMode, type SplitKind } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { onOpen } from "#lib/shared/nav.ts";
  import { setLockFile } from "./protect.ts";
  import { onMount } from "svelte";

  let showToast = $state(false);
  let toastMessage = $state("");
  let toastTimer: ReturnType<typeof setTimeout>;

  let modes = $derived([
    { id: "optimize", label: t("pdf.modeOptimize"), icon: Minimize2 },
    { id: "merge", label: t("pdf.modeMerge"), icon: Combine },
    { id: "split", label: t("pdf.modeSplit"), icon: Scissors },
    { id: "imagesToPdf", label: t("pdf.modeImagesToPdf"), icon: Images },
    { id: "wordToPdf", label: t("pdf.modeWordToPdf"), icon: FileText },
    { id: "pdfToImages", label: t("pdf.modePdfToImages"), icon: FileImage },
    { id: "organize", label: t("pdf.modeOrganize"), icon: LayoutGrid },
    { id: "sign", label: t("pdf.modeSign"), icon: Signature },
    { id: "protect", label: t("pdf.modeProtect"), icon: LockKeyhole },
    { id: "ocr", label: t("pdf.modeOcr"), icon: ScanText },
  ] as const);

  let mode = $state<(typeof modes)[number]["id"]>("optimize");

  // `revault --action password <file.pdf>` (the MCP server's review_in_revault):
  // open Password with that PDF; the person types the password here.
  onMount(() =>
    onOpen("pdf", ({ files }) => {
      mode = "protect";
      setLockFile(files[0]);
    }),
  );

  // Per-mode UI state lives here, not in the panels, so it survives switching
  // modes (each panel unmounts when another mode is selected).
  let revealError = $state("");
  let splitOpts = $state({ kind: "range" as SplitKind, start: 1, end: 1 });
  let p2iOpts = $state({ pages: "all" as PdfPagesMode, start: 1, end: 1 });
  const imageThumbs = new ThumbCache(() => $imageFiles.map((f) => f.path));
  // Lazily fetch a thumbnail for each rasterized output image.
  const p2iThumbs = new ThumbCache(() => $p2iResults);

  function showPrivacyToast(count: number) {
    toastMessage =
      count === 1
        ? t("pdf.metadataRemovedOne", { count })
        : t("pdf.metadataRemovedOther", { count });
    showToast = true;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      showToast = false;
    }, 3000);
  }
</script>

<div class="pdf-page">
  <div class="mode-header">
    <SegmentedControl segments={modes} bind:selected={mode} label={t("pdf.modeAriaLabel")} />
  </div>

  <div class="mode-content">
    {#if mode === "optimize"}
      <OptimizePanel bind:revealError onprivacy={showPrivacyToast} />
    {:else if mode === "merge"}
      <MergePanel />
    {:else if mode === "imagesToPdf"}
      <ImagesToPdfPanel thumbs={imageThumbs} />
    {:else if mode === "wordToPdf"}
      <WordToPdfPanel />
    {:else if mode === "split"}
      <SplitPanel bind:opts={splitOpts} />
    {:else if mode === "pdfToImages"}
      <PdfToImagesPanel bind:opts={p2iOpts} thumbs={p2iThumbs} />
    {:else if mode === "organize"}
      <OrganizePanel />
    {:else if mode === "sign"}
      <SignPanel />
    {:else if mode === "protect"}
      <ProtectPanel />
    {:else if mode === "ocr"}
      <OcrPanel />
    {/if}
  </div>
</div>

<PrivacyToast visible={showToast} message={toastMessage} />

<style>
  .pdf-page {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .mode-header {
    display: flex;
    justify-content: center;
    padding-bottom: 20px;
    container-type: inline-size;
  }

  /* Ten modes never fit one row at minWidth, and free wrapping leaves a
     ragged last row (or a lone orphan in DE/FR). A fixed 5×2 grid keeps
     both rows even in every locale; the control's measured pill already
     follows segments on both axes. */
  .mode-header :global(.segmented-control) {
    display: grid;
    grid-template-columns: repeat(5, auto);
  }

  .mode-header :global(.segment) {
    justify-content: center;
  }

  /* The widest locale (de) needs 688px at the default 16px segment padding;
     the header is 624px at the 900px minWidth. Halving the padding there
     keeps the grid inside the content area in every locale. */
  @container (width < 688px) {
    .mode-header :global(.segment) {
      padding-inline: 8px;
    }
  }

  .mode-content {
    flex: 1;
    min-height: 0;
  }
</style>
