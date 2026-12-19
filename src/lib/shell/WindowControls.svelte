<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { getCurrentWindow } from "#lib/ipc/index.ts";
  import { Minus, Square, X, Copy } from "@lucide/svelte";
  import { t } from "#lib/shared/locale.svelte.ts";

  // Only mounted on Windows/Linux (TopBar): macOS keeps its native traffic lights.
  let isMaximized = $state(false);

  const win = getCurrentWindow();
  let unlisten: (() => void) | undefined;

  onMount(async () => {
    isMaximized = await win.isMaximized();
    unlisten = await win.onResized(async () => {
      isMaximized = await win.isMaximized();
    });
  });

  onDestroy(() => unlisten?.());

  async function toggleMax() {
    await win.toggleMaximize();
  }
</script>

<div class="window-controls">
  <button
    class="ctrl min"
    onclick={() => win.minimize()}
    aria-label={t("windowControls.minimizeAriaLabel")}
  >
    <Minus size={14} />
  </button>
  <button
    class="ctrl max"
    onclick={toggleMax}
    aria-label={isMaximized
      ? t("windowControls.restoreAriaLabel")
      : t("windowControls.maximizeAriaLabel")}
  >
    {#if isMaximized}
      <Copy size={12} />
    {:else}
      <Square size={12} />
    {/if}
  </button>
  <button
    class="ctrl close"
    onclick={() => win.close()}
    aria-label={t("windowControls.closeAriaLabel")}
  >
    <X size={14} />
  </button>
</div>

<style>
  /* Caption buttons sit in the window's top-right corner, as on Windows. */
  .window-controls {
    display: flex;
    align-self: flex-start;
    align-items: stretch;
    height: 32px;
  }

  .ctrl {
    width: 46px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: transparent;
    border: 0;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }

  .ctrl:hover {
    background: var(--navy-bg);
    color: var(--text-primary);
  }

  .ctrl.close:hover {
    /* Windows close red, intentional — platform convention, not a design token */
    background: #e81123;
    color: white;
  }
</style>
