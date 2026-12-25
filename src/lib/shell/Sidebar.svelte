<script lang="ts">
  import type { Snippet } from "svelte";
  import { activePage } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import { keepScrollbar } from "#lib/shared/scrollbar.ts";
  import Seal from "#lib/ui/Seal.svelte";

  let {
    counts = {},
    notice,
  }: {
    /** How many files wait in a page, by its id: beside its name, and read with it. */
    counts?: Partial<Record<string, number>>;
    /** News the person can act on (a new version): over Settings, so it never covers a button. */
    notice?: Snippet;
  } = $props();

  let pages = $derived([
    { id: "dashboard", label: t("sidebar.navDashboard") },
    { id: "optimize", label: t("sidebar.navOptimize") },
    { id: "duplicates", label: t("sidebar.navDuplicates") },
    { id: "privacy", label: t("sidebar.navPrivacy") },
    { id: "video", label: t("sidebar.navVideo") },
    { id: "pdf", label: t("sidebar.navPdf") },
  ]);
</script>

{#snippet navButton(id: string, label: string)}
  <button
    type="button"
    class="nav-item"
    aria-current={$activePage === id ? "page" : undefined}
    onclick={() => activePage.set(id)}
  >
    {label}
    {#if counts[id]}<b>{counts[id]}</b>{/if}
  </button>
{/snippet}

<!-- On macOS the window's three buttons sit in the room over the logo, and the card drags the
     window. Windows and Linux have the system's own title bar. -->
<aside class="glass sidebar" class:mac={isMac} data-tauri-drag-region={isMac ? "deep" : undefined}>
  <div class="scroll" {@attach keepScrollbar}>
    <span class="logo"><Seal size={21} />Revault</span>

    <nav aria-label={t("sidebar.primaryNavAriaLabel")}>
      {#each pages as page (page.id)}{@render navButton(page.id, page.label)}{/each}
    </nav>

    <div class="notice">{@render notice?.()}</div>

    <nav class="settings" aria-label={t("sidebar.navSettings")}>
      {@render navButton("settings", t("sidebar.navSettings"))}
    </nav>
  </div>
</aside>

<style>
  /* 220 px in any window at its own size; narrower only when the page is zoomed. */
  .sidebar {
    flex: 0 0 clamp(156px, 30vw, 220px);
    min-width: 0;
  }

  /* Inside the card, so its rim does not scroll. */
  .scroll {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: 22px 10px 10px;
    overflow: hidden auto;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--text-muted) 45%, transparent) transparent;
  }

  .mac .scroll {
    padding-top: 42px;
  }

  .logo {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 9px;
    padding: 0 14px 14px;
    font-size: 17px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  nav {
    display: flex;
    flex-shrink: 0;
    flex-direction: column;
  }

  .nav-item {
    position: relative;
    z-index: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: clamp(40px, 7vh, 70px);
    padding: 0 14px;
    color: var(--text-secondary);
    font-size: var(--text-lg);
    text-align: left;
  }

  b {
    color: var(--accent-text);
    font-size: var(--text-xs);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  .nav-item:is(:hover, [aria-current]) b {
    color: inherit;
  }

  .nav-item::before {
    content: "";
    position: absolute;
    z-index: -1;
    inset: max(2px, 50% - 24px) 0;
    border-radius: 16px;
  }

  .nav-item:hover::before {
    background: var(--surface-2);
  }

  .nav-item[aria-current]::before {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
  }

  .nav-item:hover,
  .nav-item[aria-current] {
    color: var(--text-primary);
  }

  .nav-item[aria-current] {
    font-weight: 650;
  }

  .nav-item:focus-visible {
    outline: none;
  }

  .nav-item:focus-visible::before {
    outline: 3px solid var(--accent-text);
    outline-offset: -1px;
  }

  .notice {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
  }

  .settings {
    margin-top: 6px;
  }

  .settings .nav-item {
    height: 40px;
  }
</style>
