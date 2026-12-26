<script lang="ts">
  import { onMount } from "svelte";
  import { isTauri, onOpenRequests } from "#lib/ipc/index.ts";
  import { activePage, dropNews, redesigned, routeOpen } from "#lib/shared/nav.ts";
  import { isMac } from "#lib/shared/platform.ts";
  import { keepScrollbar } from "#lib/shared/scrollbar.ts";
  import "@fontsource-variable/inter/opsz.css";
  import "../app.css";
  import { updates } from "#lib/features/updates/updates.ts";
  import Sidebar from "#lib/shell/Sidebar.svelte";
  import TopBar from "#lib/shell/TopBar.svelte";
  import UpdateDialog from "#lib/features/updates/UpdateDialog.svelte";
  import LatestJobs from "#lib/features/dashboard/LatestJobs.svelte";
  import { scheduleStartupUpdateCheck } from "#lib/features/updates/startUpdateCheck.ts";
  import { tauriUpdateAdapter } from "#lib/ipc/updater.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let { children } = $props();
  let ownFrame = $derived(redesigned.has($activePage));

  onMount(() => {
    updates.setAdapter(tauriUpdateAdapter);
    const stopOpens = isTauri() ? onOpenRequests(routeOpen).catch(() => undefined) : null;
    const stopUpdateCheck = scheduleStartupUpdateCheck(
      isTauri(),
      requestAnimationFrame,
      cancelAnimationFrame,
      () => {
        void updates.checkForUpdates();
      },
    );
    return () => {
      stopUpdateCheck();
      void stopOpens?.then((stop) => stop?.());
    };
  });
</script>

<a
  class="skip-link"
  href="#main-content"
  onclick={(e) => {
    e.preventDefault();
    document.getElementById("main-content")?.focus();
  }}
>
  {t("common.skipToContent")}
</a>

<!-- macOS has no title bar here: the edge around the menu and, with no TopBar, the strip around the
     cards move the window. A bare attribute takes only the presses on the element itself. -->
<div class="shell" class:own-frame={ownFrame} data-tauri-drag-region={isMac ? "" : undefined}>
  <Sidebar counts={{ video: $dropNews.video.length, pdf: $dropNews.pdf.length }}>
    {#snippet notice()}
      {#if $activePage === "dashboard"}<LatestJobs />{/if}
      <UpdateDialog />
    {/snippet}
  </Sidebar>
  <div class="main">
    <TopBar nameOnly={ownFrame} />
    <main
      id="main-content"
      class="content-area"
      tabindex="-1"
      data-tauri-drag-region={isMac && ownFrame ? "" : undefined}
      {@attach keepScrollbar}
    >
      {@render children()}
    </main>
  </div>
</div>

<style>
  /* Under the window's three buttons on macOS. */
  .skip-link {
    position: fixed;
    top: 64px;
    left: 24px;
  }

  /* The pages not yet redesigned have text straight on the wall: there it is the soft one, with
     no sharp line behind the words. */
  .shell {
    display: flex;
    width: 100vw;
    height: 100vh;
    padding: 16px 0 16px 16px;
    background: var(--mist);
  }

  .own-frame {
    background: var(--shell-bg);
  }

  .main {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    margin: -16px 0;
  }

  .content-area {
    flex: 1;
    min-height: 0;
    padding: 8px 28px 28px;
    /* No child may push a sideways scroll onto the shell. */
    overflow: hidden auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--text-muted) 45%, transparent) transparent;
  }

  .own-frame .content-area {
    padding: 16px;
  }

  .content-area:focus {
    outline: none;
  }
</style>
