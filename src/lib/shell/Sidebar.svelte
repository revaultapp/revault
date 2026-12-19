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
    SavedIcon,
  } from "#lib/ui/icons/index.ts";
  import { Tween, Spring, prefersReducedMotion } from "svelte/motion";
  import { tick } from "svelte";
  import { activePage } from "#lib/shared/nav.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isMac } from "#lib/shared/platform.ts";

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

  // Savings counter animation
  const displayedBytes = new Tween(0, {
    duration: 800,
    easing: (t: number) => (t < 0.5 ? 2 * t * t : -1 + (4 - 2 * t) * t),
  });

  $effect(() => {
    displayedBytes.set($savings.totalSavedBytes, {
      duration: prefersReducedMotion.current ? 0 : 800,
    });
  });

  let savingsJustUpdated = $state(false);
  let prevSavedBytes = $state($savings.totalSavedBytes);
  let savingsGlowTimer: ReturnType<typeof setTimeout>;

  $effect(() => {
    const current = $savings.totalSavedBytes;
    if (current > prevSavedBytes) {
      savingsJustUpdated = true;
      clearTimeout(savingsGlowTimer);
      savingsGlowTimer = setTimeout(() => {
        savingsJustUpdated = false;
      }, 1200);
    }
    prevSavedBytes = current;
  });

  // Sliding active indicator
  let sidebarInnerEl: HTMLElement | undefined = $state();
  let navRefs: Record<string, HTMLElement> = $state({});
  let indicatorVisible = $state(false);

  const indicatorY = new Spring(0, { stiffness: 0.25, damping: 0.75 });

  $effect(() => {
    const page = $activePage;
    tick().then(() => {
      const activeRef = navRefs[page];
      if (!sidebarInnerEl || !activeRef) return;
      const containerRect = sidebarInnerEl.getBoundingClientRect();
      const itemRect = activeRef.getBoundingClientRect();
      indicatorY.set(itemRect.top - containerRect.top + itemRect.height / 2 - 14, {
        instant: prefersReducedMotion.current,
      });
      indicatorVisible = true;
    });
  });
</script>

<aside class="sidebar" class:mac={isMac}>
  <div class="sidebar-inner" bind:this={sidebarInnerEl}>
    {#if indicatorVisible}
      <span
        class="sliding-indicator"
        style="transform: translateY({indicatorY.current}px)"
        aria-hidden="true"
      ></span>
    {/if}

    {#if isMac}
      <!-- Room for the native traffic lights, level with the toolbar, and a window handle. -->
      <div class="traffic-band" data-tauri-drag-region></div>
    {/if}

    <!-- On Windows/Linux this row is the sidebar's part of the title bar. -->
    <div class="logo-row" data-tauri-drag-region="deep">
      <img class="logo-icon" src="/logo-mark.png" alt="" />
      <span class="logo-text">ReVault</span>
    </div>

    <nav class="nav" aria-label={t("sidebar.primaryNavAriaLabel")}>
      {#each navItems as item (item.id)}
        <button
          type="button"
          class="nav-item"
          class:active={$activePage === item.id}
          aria-current={$activePage === item.id ? "page" : undefined}
          onclick={() => activePage.set(item.id)}
          bind:this={navRefs[item.id]}
        >
          <item.icon size={18} strokeWidth={1.8} />
          <span>{item.label}</span>
        </button>
      {/each}

      <div class="saved-badge" class:just-updated={savingsJustUpdated}>
        <SavedIcon size={16} strokeWidth={1.8} />
        <span>{t("sidebar.savedBadge", { amount: formatBytes(displayedBytes.current) })}</span>
      </div>
    </nav>

    <div class="spacer"></div>

    <div class="divider"></div>

    <nav aria-label={t("sidebar.navSettings")}>
      <button
        type="button"
        class="nav-item settings"
        class:active={$activePage === "settings"}
        aria-current={$activePage === "settings" ? "page" : undefined}
        onclick={() => activePage.set("settings")}
        bind:this={navRefs["settings"]}
      >
        <SettingsIcon size={18} strokeWidth={1.8} />
        <span>{t("sidebar.navSettings")}</span>
      </button>
    </nav>
  </div>
</aside>

<style>
  .sidebar {
    width: 220px;
    height: 100%;
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    background: var(--chrome-bg);
  }

  .sidebar-inner {
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 0 18px 20px;
    overflow: hidden;
    position: relative;
  }

  .sliding-indicator {
    position: absolute;
    left: 0;
    top: 0;
    width: 3px;
    height: 28px;
    border-radius: 2px;
    background: var(--accent);
    pointer-events: none;
    will-change: transform;
  }

  .traffic-band {
    flex-shrink: 0;
    height: var(--topbar-height);
  }

  .logo-row {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 12px;
    height: var(--topbar-height);
    margin-bottom: 8px;
  }

  .sidebar.mac .logo-row {
    height: 36px;
    margin-bottom: 16px;
  }

  .logo-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    flex-shrink: 0;
  }

  .logo-text {
    color: var(--chrome-text-primary);
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 16px 0 8px;
    border-radius: var(--radius-sm);
    color: var(--chrome-text-muted);
    font-size: 14px;
    font-weight: 500;
    transition:
      background var(--duration-fast),
      backdrop-filter var(--duration-fast),
      border-color var(--duration-fast),
      color var(--duration-fast);
  }

  .nav-item :global(svg) {
    flex-shrink: 0;
  }

  .nav-item span {
    overflow: hidden;
    color: var(--chrome-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .nav-item:hover {
    background: var(--chrome-hover-bg);
    color: var(--chrome-text-muted);
    /* Faint accent hint on the icon's duo layer — a preview of the fill it
       gets on activation. Read by icons/*.svelte via `.icon-duo`. */
    --icon-duo: color-mix(in oklch, var(--accent) 12%, transparent);
  }

  .nav-item:hover span {
    color: var(--chrome-text-muted);
  }

  .nav-item.active {
    background: rgba(255, 255, 255, 0.06);
    backdrop-filter: blur(8px) saturate(150%);
    -webkit-backdrop-filter: blur(8px) saturate(150%);
    border: 1px solid rgba(255, 255, 255, 0.09);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.07);
    color: var(--accent);
    border-radius: 10px;
    /* Full accent tint, kept well under 100% so the duo fill doesn't blur
       into the now-accent-colored primary stroke sitting on top of it. */
    --icon-duo: color-mix(in oklch, var(--accent) 32%, transparent);
  }

  .nav-item.active span {
    color: var(--chrome-text-primary);
    font-weight: 600;
  }

  /* Settings sits in a plain <nav>, not the flex column, so a <button>
     won't stretch on its own — force it to match the nav items' width. */
  .nav-item.settings {
    width: 100%;
  }

  .spacer {
    flex: 1;
  }

  .divider {
    height: 1px;
    margin: 16px 0;
    background: var(--chrome-border);
  }

  .saved-badge {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    background: linear-gradient(
      90deg,
      color-mix(in oklch, var(--accent) 12%, transparent),
      color-mix(in oklch, var(--accent) 6%, transparent)
    );
    border: 1px solid color-mix(in oklch, var(--accent) 16%, transparent);
    color: var(--accent);
    font-size: 13px;
    font-weight: 600;
    letter-spacing: -0.01em;
    margin: 4px 0;
    transition: box-shadow var(--duration-slow) var(--ease-out);
    /* Not a nav-item, so there's no hover/active toggle to drive this —
       the vault dial stays permanently tinted, matching the badge's
       always-on accent state. */
    --icon-duo: color-mix(in oklch, var(--accent) 30%, transparent);
  }

  .saved-badge :global(svg) {
    flex-shrink: 0;
  }

  .saved-badge.just-updated {
    animation: savings-pulse 1200ms var(--ease-out) forwards;
  }

  @keyframes savings-pulse {
    0% {
      box-shadow:
        0 0 0 3px color-mix(in oklch, var(--accent) 35%, transparent),
        0 0 20px color-mix(in oklch, var(--accent) 20%, transparent);
    }
    100% {
      box-shadow:
        0 0 0 0px transparent,
        0 0 0px transparent;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .saved-badge {
      animation: none !important;
      transition: none !important;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    /* backdrop-filter is not motion, so it stays; only transitions are disabled. */
    .nav-item {
      transition: none !important;
    }
  }
</style>
