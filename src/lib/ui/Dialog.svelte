<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onclose,
    wide = false,
    children,
    actions,
  }: {
    /** The question, or what is shown. */
    title: string;
    /** Escape closed it: the page unmounts the dialog, as its own buttons do. */
    onclose: () => void;
    /** For a picture: 900 px instead of 440. */
    wide?: boolean;
    /** The consequence, in a <p>. */
    children?: Snippet;
    /** The way out first, then the primary button. */
    actions: Snippet;
  } = $props();

  const id = $props.id();

  function show(el: HTMLDialogElement) {
    const before = document.activeElement;
    el.showModal();
    // Unmounted without close(), so the browser does not give the focus back by itself.
    return () => {
      if (before instanceof HTMLElement) before.focus();
    };
  }
</script>

<dialog
  class:wide
  aria-labelledby={id}
  aria-describedby={children ? `${id}-text` : undefined}
  {@attach show}
  {onclose}
>
  <h2 {id}>{title}</h2>
  {#if children}<div id="{id}-text">{@render children()}</div>{/if}
  <div class="actions">{@render actions()}</div>
</dialog>

<style>
  dialog {
    width: min(440px, calc(100% - 64px));
    max-height: calc(100% - 64px);
    margin: auto;
    padding: 26px 28px 24px;
    overflow-y: auto;
    border: 0;
    border-radius: var(--radius-xl);
    background: var(--bg-solid);
    box-shadow:
      0 0 0 1px var(--border),
      0 30px 80px -20px rgba(0, 0, 0, 0.6);
    color: var(--text-secondary);
  }

  .wide {
    width: min(900px, calc(100% - 64px));
  }

  /* --overlay-scrim, written out: before Safari 17.4 a backdrop does not see the page's variables. */
  dialog::backdrop {
    background: rgba(7, 11, 10, 0.44);
  }

  h2 {
    margin-bottom: 8px;
    color: var(--text-primary);
    font-size: var(--text-2xl);
    font-weight: 650;
    line-height: 1.22;
    letter-spacing: -0.025em;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 22px;
  }

  .actions :global(button) {
    min-height: 40px;
  }
</style>
