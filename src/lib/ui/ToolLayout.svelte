<script lang="ts">
  import type { Snippet } from "svelte";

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

<!-- Every tool: the files on the left; on the right, the settings and what to do now. -->
<div class="tool-layout">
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
  }

  /* Out by 16 px and back in, so the shadows are not cut where it scrolls. */
  .settings {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    margin: -16px;
    padding: 16px;
    overflow: hidden auto;
    overscroll-behavior: contain;
    scrollbar-width: none;
  }

  /* It scrolls in a low window: no blur there. The edge that fades says there is more. */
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

    .settings {
      padding-bottom: 18px;
      mask: linear-gradient(#000 calc(100% - 18px), transparent);
    }

    .settings :global(.glass) {
      background:
        var(--glass),
        var(--mist) fixed;
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }
  }
</style>
