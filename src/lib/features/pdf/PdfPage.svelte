<script lang="ts">
  import { onMount } from "svelte";
  import { onOpen } from "#lib/shared/nav.ts";
  import ImagesToPdfPanel from "./ImagesToPdfPanel.svelte";
  import MergePanel from "./MergePanel.svelte";
  import OcrPanel from "./OcrPanel.svelte";
  import OptimizePanel from "./OptimizePanel.svelte";
  import OrganizePanel from "./OrganizePanel.svelte";
  import PdfCover from "./PdfCover.svelte";
  import PdfToImagesPanel from "./PdfToImagesPanel.svelte";
  import ProtectPanel from "./ProtectPanel.svelte";
  import SignPanel from "./SignPanel.svelte";
  import SplitPanel from "./SplitPanel.svelte";
  import WordToPdfPanel from "./WordToPdfPanel.svelte";
  import { goToMode, pdfMode } from "./modes.ts";
  import { imageFiles, p2iResults, type PdfPagesMode, type SplitKind } from "./pdf.ts";
  import { setLockFile } from "./protect.ts";
  import type { PageRange } from "./RangeFields.svelte";
  import { ThumbCache } from "./thumbs.svelte.ts";

  // `revault --action password <file.pdf>` (the MCP server's review_in_revault):
  // open Password with that PDF; the person types the password here.
  onMount(() =>
    onOpen("pdf", ({ files }) => {
      void setLockFile(files[0]);
      void goToMode("protect");
    }),
  );

  // Per-mode UI state lives here, not in the panels, so it survives going from one mode to another
  // (each panel unmounts when another one is on screen).
  let splitOpts = $state<PageRange & { kind: SplitKind }>({ kind: "range", start: 1, end: null });
  let p2iOpts = $state<PageRange & { pages: PdfPagesMode }>({ pages: "all", start: 1, end: null });
  const imageThumbs = new ThumbCache(() => $imageFiles.map((f) => f.path));
  // Lazily fetch a thumbnail for each rasterized output image.
  const p2iThumbs = new ThumbCache(() => $p2iResults);
</script>

{#if $pdfMode === null}
  <PdfCover />
{:else if $pdfMode === "optimize"}
  <OptimizePanel />
{:else if $pdfMode === "merge"}
  <MergePanel />
{:else if $pdfMode === "imagesToPdf"}
  <ImagesToPdfPanel thumbs={imageThumbs} />
{:else if $pdfMode === "wordToPdf"}
  <WordToPdfPanel />
{:else if $pdfMode === "split"}
  <SplitPanel bind:opts={splitOpts} />
{:else if $pdfMode === "pdfToImages"}
  <PdfToImagesPanel bind:opts={p2iOpts} thumbs={p2iThumbs} />
{:else if $pdfMode === "organize"}
  <OrganizePanel />
{:else if $pdfMode === "sign"}
  <SignPanel />
{:else if $pdfMode === "protect"}
  <ProtectPanel />
{:else}
  <OcrPanel />
{/if}
