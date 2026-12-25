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
  import { imageFiles, p2iResults } from "./pdf.ts";
  import { setLockFile } from "./protect.ts";
  import { ThumbCache } from "./thumbs.svelte.ts";

  // `revault --action password <file.pdf>` (the MCP server's review_in_revault):
  // open Password with that PDF; the person types the password here.
  onMount(() =>
    onOpen("pdf", ({ files }) => {
      void setLockFile(files[0]);
      void goToMode("protect");
    }),
  );

  // Here, not in the panels, so they survive going from one job to another.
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
  <SplitPanel />
{:else if $pdfMode === "pdfToImages"}
  <PdfToImagesPanel thumbs={p2iThumbs} />
{:else if $pdfMode === "organize"}
  <OrganizePanel />
{:else if $pdfMode === "sign"}
  <SignPanel />
{:else if $pdfMode === "protect"}
  <ProtectPanel />
{:else}
  <OcrPanel />
{/if}
