<script lang="ts">
  import type { Snippet } from "svelte";
  import { pixels } from "./rows.ts";

  interface Size {
    id: string;
    label: string;
    width: number;
    height: number;
  }

  let {
    title,
    hint,
    control,
    sizes = [],
    chosen,
    onchoose,
  }: {
    title: string;
    hint?: string;
    control?: Snippet;
    /** Rows of sizes with a name; each list starts on its own line. */
    sizes?: Size[][];
    chosen: (size: Size) => boolean;
    onchoose: (size: Size) => void;
  } = $props();

  const id = $props.id();
</script>

<!-- Under the files. `still`: this column scrolls in a low window. -->
<section class="glass still sizes-card" aria-labelledby={id}>
  <header>
    <div>
      <h2 {id}>{title}</h2>
      {#if hint}<p>{hint}</p>{/if}
    </div>
    {#if control}<div class="control">{@render control()}</div>{/if}
  </header>
  {#if sizes.length > 0}
    <div class="well sizes" role="group" aria-labelledby={id}>
      {#each sizes as group, i (i)}
        {#each group as size, j (size.id)}
          <button
            type="button"
            class:first={j === 0}
            aria-pressed={chosen(size)}
            onclick={() => onchoose(size)}
          >
            {size.label}
            <small>{pixels(size.width, size.height)}</small>
          </button>
        {/each}
      {/each}
    </div>
  {/if}
</section>

<style>
  .sizes-card {
    flex-shrink: 0;
    padding: 18px 24px;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 16px;
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  p,
  small {
    color: var(--text-muted);
  }

  .control {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .sizes {
    display: grid;
    grid-template-columns: repeat(4, auto);
    gap: 4px;
    margin: 10px -14px -8px;
    padding: 4px;
  }

  button {
    min-height: 44px;
    padding: 0 10px;
    border-radius: var(--radius-md);
    color: var(--text-secondary);
    line-height: 1.3;
    text-align: left;
  }

  .first {
    grid-column-start: 1;
  }

  button:hover {
    background: var(--surface-2);
  }

  button[aria-pressed="true"] {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    color: var(--text-primary);
    font-weight: 650;
  }

  small {
    display: block;
    max-height: 1.5em;
    overflow: hidden;
    font-size: var(--text-xs);
    font-weight: 500;
    transition:
      max-height var(--duration-normal),
      opacity var(--duration-normal);
  }

  @media (hover: hover) {
    button:not(:hover, :focus-visible, [aria-pressed="true"]) small {
      max-height: 0;
      opacity: 0;
    }
  }

  @media (max-width: 1080px) {
    .sizes {
      grid-template-columns: repeat(3, auto);
    }
  }
</style>
