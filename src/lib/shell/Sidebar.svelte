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
  import Odometer from "#lib/ui/Odometer.svelte";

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

  // The lit LED slides to the active item (6px dot, centred on the row).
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
      indicatorY.set(itemRect.top - containerRect.top + itemRect.height / 2 - 3, {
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
    </nav>

    <div class="spacer"></div>

    <!-- The vault's counter: everything ReVault has saved, in split-flap cells. -->
    <div class="vault-counter" class:just-updated={savingsJustUpdated}>
      <div class="counter-head">
        <SavedIcon size={14} strokeWidth={1.8} />
        <span>{t("common.savedLabel")}</span>
        <span class="led" aria-hidden="true"></span>
      </div>
      <Odometer value={formatBytes(displayedBytes.current)} />
    </div>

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
  /* Graphite hardware: the sidebar is always dark, with a faint grain. */
  .sidebar {
    width: 220px;
    height: 100%;
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    border-right: 1px solid var(--chrome-edge);
    background: var(--chrome-surface);
  }

  .sidebar-inner {
    flex: 1;
    display: flex;
    flex-direction: column;
    padding: 0 18px 20px;
    overflow: hidden;
    position: relative;
  }

  /* The lit LED. It sits over the active item's own (unlit) LED and springs
     to the next one on navigation. */
  .sliding-indicator {
    position: absolute;
    left: 30px;
    top: 0;
    z-index: 1;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: var(--led-glow);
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
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    flex-shrink: 0;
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

  /* Each item is a slot with its own LED (the ::before dot). */
  .nav-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 12px 0 32px;
    border-radius: var(--radius-sm);
    color: var(--chrome-text-muted);
    font-size: 14px;
    font-weight: 500;
    transition:
      background var(--duration-fast),
      color var(--duration-fast);
  }

  .nav-item::before {
    content: "";
    position: absolute;
    top: 50%;
    left: 12px;
    width: 6px;
    height: 6px;
    margin-top: -3px;
    border-radius: 50%;
    background: var(--led-off);
    box-shadow: inset 0 1px 1px rgba(0, 0, 0, 0.6);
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

  /* Active: the slot is recessed into the panel and its LED is lit. */
  .nav-item.active {
    background: var(--chrome-deep);
    box-shadow: var(--shadow-slot);
    color: var(--accent);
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

  /* An engraved line: a dark cut with a highlight under it. */
  .divider {
    height: 1px;
    margin: 16px 0;
    background: var(--chrome-edge);
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.05);
  }

  .vault-counter {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 12px;
    padding: 12px;
    border-radius: 10px;
    background: var(--chrome-deep);
    box-shadow: var(--shadow-slot);
    /* The SavedIcon's duo layer stays tinted: the counter is always on. */
    --icon-duo: color-mix(in oklch, var(--accent) 30%, transparent);
  }

  .counter-head {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--chrome-label);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  .counter-head :global(svg) {
    flex-shrink: 0;
    color: var(--chrome-text-muted);
  }

  .led {
    width: 6px;
    height: 6px;
    margin-left: auto;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: var(--led-glow);
  }

  /* New savings: the counter's LED blinks once. */
  .vault-counter.just-updated .led {
    animation: led-blink 1200ms var(--ease-out);
  }

  @keyframes led-blink {
    0%,
    40% {
      opacity: 0.25;
      transform: scale(1.6);
    }
    100% {
      opacity: 1;
      transform: scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .vault-counter.just-updated .led {
      animation: none;
    }

    .nav-item {
      transition: none;
    }
  }
</style>
