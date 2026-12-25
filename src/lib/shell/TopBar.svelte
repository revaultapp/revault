<script lang="ts">
  import { activePage } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import { toolbar } from "#lib/shared/toolbar.svelte.ts";

  let {
    nameOnly = false,
  }: {
    /** A redesigned page draws its own top: only its name stays, for a screen reader. */
    nameOnly?: boolean;
  } = $props();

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
  let title = $derived(titles[$activePage] ?? titles.dashboard);
</script>

{#if nameOnly}
  <h1 class="visually-hidden">{title}</h1>
{:else}
  <!-- On macOS this strip is part of the window's title bar: "deep" lets any part of it drag the
     window, while its buttons keep working (Tauri skips clickable elements). -->
  <header class="topbar" data-tauri-drag-region={isMac ? "deep" : undefined}>
    <h1>{title}</h1>
    {#if toolbar.actions}
      <div class="actions">{@render toolbar.actions()}</div>
    {/if}
  </header>
{/if}

<style>
  .topbar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 16px;
    height: var(--topbar-height);
    padding: 0 28px;
  }

  .topbar h1 {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: var(--text-2xl);
    font-weight: 650;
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
