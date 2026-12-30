<script lang="ts">
  import ActionPanel from "#lib/ui/ActionPanel.svelte";
  import Button from "#lib/ui/Button.svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Meter from "#lib/ui/Meter.svelte";
  import ToolLayout from "#lib/ui/ToolLayout.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { browse, goToMode, pdfMode, plural, rejected, say, type PdfMode } from "./modes.ts";
  import { addFiles, files, isProcessing, PDF_SUPPORTED_RE, summary } from "./pdf.ts";

  function compress(paths: string[]) {
    if (paths.length === 0) return;
    void addFiles(paths);
    void goToMode("optimize");
  }

  let waiting = $derived($summary.pending);
</script>

{#snippet group(title: string, modes: PdfMode[], grow = 1)}
  <section class="glass menu" style:flex-grow={grow}>
    <h2>{t(`pdf.${title}`)}</h2>
    <ul class="well">
      {#each modes as mode (mode)}
        <li>
          <button
            type="button"
            id="pdf-{mode}"
            aria-describedby="pdf-{mode}-hint"
            onclick={() => goToMode(mode)}
          >
            <b>{say("mode", mode)}</b>
            <span id="pdf-{mode}-hint">{say("hint", mode)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/snippet}

<ToolLayout>
  <DropZone
    onfiles={compress}
    onrejectedfiles={() => rejected.set($pdfMode !== null)}
    dropTitle={say("drop", "optimize")}
    dropSub={t("pdf.coverSub")}
    acceptedExtensions={PDF_SUPPORTED_RE}
    button={false}
    facts={[]}
  />
  <div class="duo">
    {@render group("groupArrange", ["merge", "split", "organize"])}
    {@render group("groupConvert", ["imagesToPdf", "wordToPdf", "pdfToImages"])}
  </div>

  {#snippet settings()}
    {@render group("groupSign", ["sign", "protect"], 1.72)}
    {@render group("groupRead", ["ocr"])}
  {/snippet}

  {#snippet panel()}
    <ActionPanel
      title={$isProcessing ? t("pdf.compressing") : say("mode", "optimize")}
      headline={waiting > 0 && !$isProcessing
        ? plural("waiting", waiting)
        : $files.length > 0
          ? plural("pdfs", $files.length)
          : say("hint", "optimize")}
      note={t("pdf.local")}
    >
      {#if $isProcessing}<Meter value={null} />{/if}
      {#snippet actions()}
        {#if $files.length > 0}
          <Button id="pdf-optimize" class="action-btn" onclick={() => goToMode("optimize")}>
            {$summary.pending > 0 ? t("pdf.goOn") : t("pdf.show")}
          </Button>
        {:else}
          <Button
            id="pdf-optimize"
            class="action-btn"
            onclick={async () => compress(await browse("optimize"))}
          >
            {say("choose", "optimize")}
          </Button>
        {/if}
      {/snippet}
    </ActionPanel>
  {/snippet}
</ToolLayout>

<style>
  .duo {
    display: grid;
    flex: 0 0 auto;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
    height: 48%;
    min-height: 236px;
  }

  .menu {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
    padding: 22px 10px 10px;
  }

  h2 {
    padding: 0 14px 10px;
    font-size: var(--text-base);
    font-weight: 600;
  }

  ul {
    display: flex;
    flex: 1;
    flex-direction: column;
    padding: 4px;
    list-style: none;
  }

  li {
    display: flex;
    flex: 1;
  }

  button {
    display: flex;
    flex: 1;
    flex-direction: column;
    justify-content: center;
    min-height: 48px;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    text-align: left;
  }

  button:is(:hover, :focus-visible) {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
  }

  button:focus-visible {
    outline-offset: -3px;
  }

  b {
    font-size: var(--text-xl);
    font-weight: 650;
    line-height: 1.25;
    letter-spacing: -0.02em;
  }

  /* Names only until one is reached. A finger cannot hover: there it always shows. */
  li span {
    max-height: 4.5em;
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--text-base);
    transition:
      max-height 0.2s,
      opacity var(--duration-normal);
  }

  @media (hover: hover) {
    button:not(:hover, :focus-visible) span {
      max-height: 0;
      opacity: 0;
    }
  }

  /* The three cards on the right, whole in the smallest window. */
  @media (max-height: 787px), (max-width: 1080px) {
    .menu {
      padding-top: 16px;
    }

    h2 {
      padding-bottom: 6px;
    }

    button {
      min-height: 44px;
      padding-block: 4px;
    }

    li span {
      font-size: var(--text-xs);
      line-height: 1.3;
    }
  }
</style>
