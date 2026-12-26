<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    sub,
    actions,
    footer,
    children,
  }: {
    title: string;
    sub?: string;
    actions?: Snippet;
    footer?: Snippet;
    /** What fills the card: the pages, a form, a text. */
    children: Snippet;
  } = $props();

  const id = $props.id();
</script>

<!-- FileList for one file: the same card, with something other than rows inside. -->
<section class="glass still files" aria-labelledby={id}>
  <header>
    <div class="words">
      <h2 {id}>{title}</h2>
      {#if sub}<p>{sub}</p>{/if}
    </div>
    {@render actions?.()}
  </header>
  {@render children()}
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
  }

  p {
    color: var(--text-muted);
    text-wrap: pretty;
  }

  /* A narrow window gives the name the whole line: it is a file name, and breaks badly. */
  @media (max-width: 1080px) {
    header {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: center;
    }

    .words {
      display: contents;
    }

    h2 {
      grid-column: 1 / -1;
      font-size: 24px;
    }
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 14px 4px;
  }
</style>
