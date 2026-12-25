<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Attachment } from "svelte/attachments";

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
  <!-- Focusable, so the arrow keys scroll it. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <ul class="well file-list" tabindex="0" aria-labelledby={id}>{@render children()}</ul>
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
    overflow: hidden;
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.03em;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 14px 4px;
  }
</style>
