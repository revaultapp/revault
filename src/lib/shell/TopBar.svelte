<script lang="ts">
  import { activePage } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import { toolbar } from "#lib/shared/toolbar.svelte.ts";
  import WindowControls from "./WindowControls.svelte";

  let titles: Record<string, [string, string]> = $derived({
    dashboard: [t("topBar.dashboardTitle"), t("topBar.dashboardSubtitle")],
    optimize: [t("topBar.optimizeTitle"), t("topBar.optimizeSubtitle")],
    duplicates: [t("topBar.duplicatesTitle"), t("topBar.duplicatesSubtitle")],
    privacy: [t("topBar.privacyTitle"), t("topBar.privacySubtitle")],
    video: [t("topBar.videoTitle"), t("topBar.videoSubtitle")],
    pdf: [t("topBar.pdfTitle"), t("topBar.pdfSubtitle")],
    settings: [t("topBar.settingsTitle"), t("topBar.settingsSubtitle")],
  });

  let current = $derived(titles[$activePage] ?? titles.dashboard);
</script>

<!-- The bar is the window's title bar: "deep" lets any part of it drag the
     window, while its buttons keep working (Tauri skips clickable elements). -->
<header class="topbar" class:caption={!isMac} data-tauri-drag-region="deep">
  <div class="title-area">
    <h1>{current[0]}</h1>
    <p>{current[1]}</p>
  </div>
  {#if toolbar.actions}
    <div class="actions">{@render toolbar.actions()}</div>
  {/if}
  {#if !isMac}<WindowControls />{/if}
</header>

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: 16px;
    height: var(--topbar-height);
    padding: 0 28px;
    background: var(--bg-main);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  /* Windows/Linux: the caption buttons reach the window's right edge. */
  .topbar.caption {
    padding-right: 0;
  }

  .title-area {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .title-area h1,
  .title-area p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title-area h1 {
    font-size: 20px;
    font-weight: 800;
    letter-spacing: -0.03em;
    color: var(--text-primary);
  }

  /* Instrument label: what the page does, stamped under its name. */
  .title-area p {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 8px;
  }
</style>
