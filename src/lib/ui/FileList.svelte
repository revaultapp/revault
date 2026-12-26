<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Attachment } from "svelte/attachments";
  import { t } from "#lib/shared/locale.svelte.ts";

  let {
    title,
    sub,
    actions,
    notice,
    footer,
    heading,
    children,
  }: {
    /** "86 photos". */
    title: string;
    /** Where they come from, or how it went. */
    sub?: Snippet;
    /** "Clear list" (quiet) and "Add more" (ghost). */
    actions?: Snippet;
    /** A Notice between the heading and the rows. */
    notice?: Snippet;
    /** Where the results go. */
    footer?: Snippet;
    /** For a page that moves the focus to the heading. */
    heading?: Attachment<HTMLElement>;
    /** FileRow, one per file. */
    children: Snippet;
  } = $props();

  const id = $props.id();
  let end = $state<HTMLElement>();
</script>

<!-- `still`: no backdrop blur on a card with a list that scrolls. -->
<section class="glass still files" aria-labelledby={id}>
  <header>
    <div class="words">
      <h2 {id} tabindex="-1" {@attach heading}>{title}</h2>
      {#if sub}<p>{@render sub()}</p>{/if}
    </div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </header>
  {@render notice?.()}
  <!-- Every row can have a button: with hundreds of files, this is the way to the settings. -->
  <a
    class="skip-link"
    href="#{id}-end"
    onclick={(e) => {
      e.preventDefault();
      end?.focus();
    }}
  >
    {t("common.skipList")}
  </a>
  <!-- Focusable, so the arrow keys scroll it. The role is for WebKit, which forgets that a list
       with no markers is one. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <ul class="well file-list" role="list" tabindex="0" aria-labelledby={id}>
    {@render children()}
  </ul>
  <span id="{id}-end" tabindex="-1" bind:this={end}></span>
  {#if footer}<footer>{@render footer()}</footer>{/if}
</section>

<style>
  .files {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    min-height: 220px;
    padding: 20px 10px 10px;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 8px 16px;
    padding: 0 14px 4px;
  }

  .words {
    min-width: 0;
  }

  h2 {
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.03em;
    overflow-wrap: anywhere;
    /* It takes the focus after a run, to be read; there is nothing to press. */
    outline: none;
    font-variant-numeric: tabular-nums;
  }

  p {
    color: var(--text-muted);
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  ul {
    flex: 1;
    min-height: 0;
    padding: 4px;
    overflow: hidden auto;
    overscroll-behavior: contain;
    list-style: none;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--text-muted) 45%, transparent) transparent;
  }

  /* Inside: the card would cut an outline that goes out. */
  ul:focus-visible {
    outline-offset: -3px;
  }

  /* It takes the focus only to pass it on. */
  span {
    position: absolute;
    outline: none;
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 14px 4px;
  }
</style>
