<script lang="ts">
  import { onMount } from "svelte";
  import { isTauri } from "@tauri-apps/api/core";
  import "@fontsource-variable/plus-jakarta-sans";
  import "../app.css";
  import { updates } from "#lib/stores/updates.ts";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import TopBar from "#lib/components/TopBar.svelte";
  import UpdateDialog from "#lib/components/UpdateDialog.svelte";
  import WindowControls from "#lib/components/WindowControls.svelte";
  import { scheduleStartupUpdateCheck } from "#lib/components/startUpdateCheck.ts";
  import { tauriUpdateAdapter } from "#lib/components/tauriUpdateAdapter.ts";
  import { t } from "#lib/stores/locale.svelte.ts";

  let { children } = $props();

  onMount(() => {
    updates.setAdapter(tauriUpdateAdapter);
    return scheduleStartupUpdateCheck(
      isTauri(),
      requestAnimationFrame,
      cancelAnimationFrame,
      () => {
        void updates.checkForUpdates();
      },
    );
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

<div class="titlebar" data-tauri-drag-region>
  <WindowControls />
</div>

<UpdateDialog />

<div class="shell">
  <Sidebar />
  <div class="main">
    <TopBar />
    <main id="main-content" class="content-area" tabindex="-1">
      {@render children()}
    </main>
  </div>
</div>

<style>
  .skip-link {
    position: fixed;
    top: 8px;
    left: 8px;
    z-index: 20;
    padding: 8px 14px;
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    color: var(--text-primary);
    font-weight: 600;
    box-shadow: var(--shadow-md);
    transform: translateY(-200%);
  }

  .skip-link:focus {
    transform: none;
  }

  .content-area:focus {
    outline: none;
  }

  .titlebar {
    display: flex;
    justify-content: flex-end;
    align-items: stretch;
    width: 100%;
    height: 28px;
    background: var(--bg-card);
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .shell {
    display: flex;
    width: 100vw;
    height: calc(100vh - 28px);
  }

  .main {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    background: var(--bg-main);
  }

  .content-area {
    flex: 1;
    padding: 28px;
    overflow-y: auto;
    /* Defense-in-depth: no child (chart cards, tables, etc.) should ever be
       able to push horizontal scroll onto the shell — it must stay contained
       and scroll internally instead of escaping this area. */
    overflow-x: hidden;
  }
</style>
