<script lang="ts">
  import type { Snippet } from "svelte";
  import { isMac } from "#lib/shared/platform.ts";
  import { keepScrollbar } from "#lib/shared/scrollbar.ts";

  let {
    selector,
    children,
    settings,
    panel,
  }: {
    /** The tool selector, over the files. */
    selector?: Snippet;
    /** The files (FileList or DropZone), and any card under them. */
    children: Snippet;
    /** The settings, one Card each. They scroll by themselves in a low window. */
    settings?: Snippet;
    /** The green ActionPanel, under the settings. */
    panel?: Snippet;
  } = $props();
</script>

<!-- Every tool: the files on the left; on the right, the settings and what to do now. On macOS its
     own gaps drag the window, as the strip around it does: in a low window it covers that strip. -->
<div class="tool-layout" data-tauri-drag-region={isMac ? "" : undefined} {@attach keepScrollbar}>
  <div class="column files-column">
    {@render selector?.()}
    {@render children()}
  </div>
  {#if settings || panel}
    <div class="column" class:both={settings && panel}>
      {#if settings}<div class="settings">{@render settings()}</div>{/if}
      {@render panel?.()}
    </div>
  {/if}
</div>

<style>
  .tool-layout {
    display: flex;
    gap: 16px;
    height: 100%;
  }

  .column {
    display: flex;
    flex: 0 0 clamp(264px, 25.6vw, 400px);
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    min-height: 0;
  }

  .files-column {
    flex: 1;
  }

  .both {
    display: grid;
    grid-template-rows: minmax(0, 438fr) minmax(min-content, 334fr);
    grid-template-columns: minmax(0, 1fr);
  }

  /* Out by 16 px and back in, so the shadows are not cut where it scrolls. */
  .settings {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    margin: -16px -16px -18px;
    padding: 16px 16px 18px;
    overflow: hidden auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
    /* What the keyboard gets to stops clear of the edge that fades, with its error under it. */
    scroll-padding-block: 48px;
    /* The edge that fades says there is more. With nothing more it falls on the padding. */
    mask: linear-gradient(#000 calc(100% - 18px), transparent);
  }

  /* It scrolls, and a mask would leave a blur with nothing to blur. */
  .settings :global(.glass) {
    background:
      var(--glass),
      var(--mist) fixed;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }

  @media (max-height: 787px), (max-width: 1080px) {
    .both {
      grid-template-rows: minmax(0, 1fr) auto;
    }

    /* The files and what is under them scroll; the right column stays. */
    .tool-layout {
      align-items: flex-start;
      height: calc(100% + 32px);
      margin: -16px;
      padding: 16px;
      overflow: hidden auto;
    }

    .column {
      height: 100%;
    }

    .column + .column {
      position: sticky;
      top: 0;
    }
  }

  /* Only a zoomed page is this narrow: one column, and everything scrolls together. */
  @media (max-width: 800px) {
    .tool-layout {
      flex-direction: column;
      align-items: stretch;
    }

    .column,
    .column + .column {
      position: static;
      flex: none;
      height: auto;
    }

    .both {
      display: flex;
    }

    .settings {
      flex: none;
      overflow: visible;
      mask: none;
    }

    .files-column > :global(.files) {
      flex: none;
      height: 340px;
    }

    .files-column > :global(.drop) {
      flex: none;
      height: auto;
    }
  }
</style>
