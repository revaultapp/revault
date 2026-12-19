<script lang="ts">
  import { activePage } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import { toolbar } from "#lib/shared/toolbar.svelte.ts";
  import WindowControls from "./WindowControls.svelte";

  // One line: the page's name. What the page does is said once, by the page itself.
  let titles: Record<string, string> = $derived({
    dashboard: t("topBar.dashboardTitle"),
    optimize: t("topBar.optimizeTitle"),
    duplicates: t("topBar.duplicatesTitle"),
    privacy: t("topBar.privacyTitle"),
    video: t("topBar.videoTitle"),
    pdf: t("topBar.pdfTitle"),
    settings: t("topBar.settingsTitle"),
  });
</script>

<!-- The bar is the window's title bar: "deep" lets any part of it drag the
     window, while its buttons keep working (Tauri skips clickable elements). -->
<header class="topbar" class:caption={!isMac} data-tauri-drag-region="deep">
  <h1>{titles[$activePage] ?? titles.dashboard}</h1>
  {#if toolbar.actions}
    <div class="actions">{@render toolbar.actions()}</div>
  {/if}
  {#if !isMac}<WindowControls />{/if}
</header>

<style>
  .topbar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 16px;
    height: var(--topbar-height);
    padding: 0 28px;
  }

  /* Windows/Linux: the caption buttons reach the window's right edge. */
  .topbar.caption {
    padding-right: 0;
  }

  h1 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-primary);
    font-size: 20px;
    font-weight: 750;
    line-height: 1.3;
    letter-spacing: -0.025em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 8px;
  }
</style>
