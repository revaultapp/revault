<script lang="ts">
  import type { Component } from "svelte";
  import {
    DashboardIcon,
    OptimizeIcon,
    DuplicatesIcon,
    PrivacyIcon,
    VideoIcon,
    PdfIcon,
    SettingsIcon,
  } from "#lib/ui/icons/index.ts";
  import { Tween, prefersReducedMotion } from "svelte/motion";
  import { activePage } from "#lib/shared/nav.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import Seal from "#lib/ui/Seal.svelte";

  type IconComponent = Component<{ size?: number; strokeWidth?: number; class?: string }>;
  type NavItem = { icon: IconComponent; id: string; label: string };
  let navItems: NavItem[] = $derived([
    { icon: DashboardIcon, id: "dashboard", label: t("sidebar.navDashboard") },
    { icon: OptimizeIcon, id: "optimize", label: t("sidebar.navOptimize") },
    { icon: DuplicatesIcon, id: "duplicates", label: t("sidebar.navDuplicates") },
    { icon: PrivacyIcon, id: "privacy", label: t("sidebar.navPrivacy") },
    { icon: VideoIcon, id: "video", label: t("sidebar.navVideo") },
    { icon: PdfIcon, id: "pdf", label: t("sidebar.navPdf") },
  ]);

  const saved = new Tween(0, { duration: 800 });
  $effect(() => {
    saved.set($savings.totalSavedBytes, { duration: prefersReducedMotion.current ? 0 : 800 });
  });
</script>

{#snippet navButton(item: NavItem)}
  <button
    type="button"
    class="nav-item"
    class:active={$activePage === item.id}
    aria-current={$activePage === item.id ? "page" : undefined}
    onclick={() => activePage.set(item.id)}
  >
    <span class="nav-tile"><item.icon size={18} strokeWidth={1.8} /></span>
    <span class="nav-label">{item.label}</span>
  </button>
{/snippet}

<aside class="sidebar" class:mac={isMac}>
  {#if isMac}
    <!-- Room for the native traffic lights, level with the toolbar, and a window handle. -->
    <div class="traffic-band" data-tauri-drag-region></div>
  {/if}

  <!-- On Windows/Linux this row is the sidebar's part of the title bar. -->
  <div class="logo-row" data-tauri-drag-region="deep">
    <span class="logo-icon"><Seal size={20} /></span>
    <span class="logo-text">ReVault</span>
  </div>

  <nav class="nav" aria-label={t("sidebar.primaryNavAriaLabel")}>
    {#each navItems as item (item.id)}{@render navButton(item)}{/each}
  </nav>

  <div class="spacer"></div>

  {#if $savings.totalSavedBytes > 0}
    <div class="saved">
      <Seal size={28} variant="check" glow />
      <div class="saved-text">
        <span class="saved-value">{formatBytes(saved.current)}</span>
        <span class="saved-label">{t("sidebar.savedLabel")}</span>
      </div>
    </div>
  {/if}

  <nav class="nav foot" aria-label={t("sidebar.navSettings")}>
    {@render navButton({ icon: SettingsIcon, id: "settings", label: t("sidebar.navSettings") })}
  </nav>
</aside>

<style>
  /* Dark glass in both themes: the aurora shows through, the text stays on dark. */
  .sidebar {
    /* Accent text on dark glass in both themes (the light theme's dark green is for light surfaces). */
    --accent-text: var(--accent);
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    width: 220px;
    height: 100%;
    padding: 0 12px 16px;
    border-right: 1px solid var(--chrome-border);
    background: var(--sidebar-bg);
    backdrop-filter: var(--glass-blur);
    color: var(--chrome-text-muted);
  }

  .traffic-band {
    flex-shrink: 0;
    height: 52px;
  }

  .logo-row {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    height: var(--topbar-height);
    padding: 0 8px;
  }

  .sidebar.mac .logo-row {
    height: 40px;
    margin-bottom: 16px;
  }

  .logo-icon {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 28px;
    height: 28px;
  }

  .logo-text {
    color: var(--chrome-text-primary);
    font-size: 18px;
    font-weight: 800;
    letter-spacing: -0.03em;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 40px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    color: var(--chrome-text-muted);
    font-size: 14px;
    font-weight: 550;
    text-align: left;
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .nav-item:hover {
    --icon-duo: color-mix(in oklch, var(--accent) 14%, transparent);
    background: var(--chrome-hover-bg);
    color: var(--chrome-text-primary);
  }

  .nav-item:active {
    transform: scale(0.98);
  }

  .nav-item.active {
    --icon-duo: color-mix(in oklch, var(--accent) 38%, transparent);
    background: var(--sidebar-active-bg);
    color: var(--chrome-text-primary);
    font-weight: 650;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.06);
  }

  /* The door's light: the active page is lit by a thin vertical glow, the logo's slot. */
  .nav-item.active::before {
    content: "";
    position: absolute;
    top: 8px;
    bottom: 8px;
    left: -12px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
    box-shadow: 0 0 12px 1px rgba(16, 216, 122, 0.8);
  }

  .nav-tile {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
  }

  .nav-item.active .nav-tile {
    color: var(--accent);
    filter: drop-shadow(0 0 6px rgba(16, 216, 122, 0.55));
  }

  .nav-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spacer {
    flex: 1;
  }

  .saved {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 4px 12px;
    padding: 12px;
    border-radius: var(--radius-lg);
    background: rgba(255, 255, 255, 0.05);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.06),
      0 0 0 1px rgba(255, 255, 255, 0.06);
  }

  .saved-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .saved-value {
    color: var(--chrome-text-primary);
    font-size: 18px;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }

  .saved-label {
    color: var(--chrome-text-muted);
    font-size: 12px;
    font-weight: 500;
  }

  .foot {
    padding-top: 8px;
    border-top: 1px solid var(--chrome-border);
  }
</style>
