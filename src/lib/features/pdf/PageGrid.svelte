<script lang="ts">
  import { flip } from "svelte/animate";
  import { prefersReducedMotion } from "svelte/motion";
  import Notice from "#lib/ui/Notice.svelte";
  import { nextSegmentIndex } from "#lib/ui/segmentedNav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import type { OrganizePage } from "./organize.ts";

  let {
    pages,
    thumbs,
    loading = false,
    within,
    reading,
    chosen,
    onchoose,
  }: {
    /** How many there are, or the ones left with how each is turned, in order. */
    pages: number | OrganizePage[];
    /** A picture of each, by its number in the PDF - 1; a blank sheet until there is one. */
    thumbs: string[];
    loading?: boolean;
    /** The first and the last that count; the others fade. */
    within?: [number, number];
    /** The one being read now. */
    reading?: number;
    /** For a grid where one page is picked: its number. */
    chosen?: number;
    onchoose?: (page: number) => void;
  } = $props();

  let list = $derived(
    typeof pages === "number"
      ? Array.from({ length: pages }, (_, i) => ({ page: i + 1, rotate: 0 }))
      : pages,
  );
  let grid = $state<HTMLElement>();
  // A long PDF moves without the slide: measuring hundreds of sheets on each change is slow.
  let slide = $derived(prefersReducedMotion.current || list.length > 60 ? 0 : 200);

  const label = ({ page, rotate }: OrganizePage) =>
    page === reading
      ? t("pdf.pageReading", { n: page })
      : rotate
        ? t("pdf.pageTurned", { n: page })
        : String(page);

  // The picked page may have moved, or be another one: keep it in sight. By its place in the
  // layout, since scrollIntoView goes by where the slide has it now.
  $effect(() => {
    const at = list.findIndex((p) => p.page === (chosen ?? reading));
    const li = grid?.querySelectorAll<HTMLElement>("li[data-page]")[at];
    if (!grid || !li) return;
    const top = li.offsetTop - 14;
    const under = li.offsetTop + li.offsetHeight + 14 - grid.clientHeight;
    if (grid.scrollTop > top) grid.scrollTop = top;
    else if (grid.scrollTop < under) grid.scrollTop = under;
  });

  // One stop for Tab however many pages there are; the arrows go from one to another.
  function onkeydown(e: KeyboardEvent, index: number) {
    const next = nextSegmentIndex(index, e.key, list.length);
    if (next === null) return;
    e.preventDefault();
    onchoose?.(list[next].page);
    grid?.querySelectorAll<HTMLElement>("[role=radio]")[next].focus();
  }
</script>

{#snippet sheet({ page, rotate }: OrganizePage)}
  <span class="sheet" class:sideways={rotate % 180} style:--turn="{rotate}deg">
    {#if thumbs[page - 1]}
      <img src={thumbs[page - 1]} alt="" draggable="false" />
    {:else}
      <span class="blank"></span>
    {/if}
  </span>
{/snippet}

<!-- Focusable, so the arrow keys scroll it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<ul
  class="well"
  class:small={list.length > 12}
  bind:this={grid}
  tabindex={onchoose ? undefined : 0}
  role={onchoose ? "radiogroup" : "list"}
  aria-label={t("pdf.pagesAriaLabel")}
>
  {#if loading}
    <li class="wide" role={onchoose && "presentation"}><Notice>{t("pdf.openingPages")}</Notice></li>
  {/if}
  {#each list as p, i (p.page)}
    <li
      class:out={within && (p.page < within[0] || p.page > within[1])}
      class:on={p.page === chosen || p.page === reading}
      data-page={p.page}
      role={onchoose && "presentation"}
      animate:flip={{ duration: slide }}
    >
      {#if onchoose}
        <button
          type="button"
          role="radio"
          aria-checked={p.page === chosen}
          aria-label={t("pdf.organizePageLabel", { n: label(p) })}
          tabindex={p.page === chosen ? 0 : -1}
          onclick={() => onchoose(p.page)}
          onkeydown={(e) => onkeydown(e, i)}
        >
          {@render sheet(p)}{label(p)}
        </button>
      {:else}
        {@render sheet(p)}{label(p)}
      {/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    position: relative; /* the pages count their place from here */
    display: grid;
    flex: 1;
    grid-template-columns: repeat(auto-fill, minmax(124px, 1fr));
    align-content: start;
    gap: 14px 12px;
    min-height: 0;
    padding: 14px;
    overflow: hidden auto;
    overscroll-behavior: contain;
    list-style: none;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--text-muted) 45%, transparent) transparent;
  }

  .small {
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
  }

  ul:focus-visible {
    outline-offset: -3px;
  }

  li {
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .wide {
    grid-column: 1 / -1;
    font-size: var(--text-base);
    text-align: left;
  }

  button {
    display: block;
    width: 100%;
    border-radius: var(--radius-sm);
    color: inherit;
    font-size: inherit;
  }

  .sheet {
    display: grid;
    place-items: center;
    aspect-ratio: 210 / 297;
    min-height: 0;
    margin-bottom: 6px;
  }

  .sheet > * {
    min-width: 0;
    min-height: 0;
    max-width: 100%;
    max-height: 100%;
    border-radius: 6px;
    background: linear-gradient(160deg, #fff, #eef4f1);
    box-shadow:
      0 0 0 0.5px rgba(11, 21, 18, 0.24),
      0 6px 12px -8px rgba(11, 21, 18, 0.4);
    transform: rotate(var(--turn));
    transition: transform var(--duration-normal) var(--ease-out);
  }

  /* At its size it would come out of its place. */
  .sideways > * {
    transform: rotate(var(--turn)) scale(0.7);
  }

  .blank {
    width: 100%;
    height: 100%;
  }

  /* Paper at night is still paper, without the glare. */
  :global([data-theme="dark"]) img {
    filter: brightness(0.82);
  }

  :global([data-theme="dark"]) .blank {
    background: linear-gradient(160deg, #c3cec8, #aab8b1);
  }

  .out .sheet {
    opacity: 0.4;
  }

  .on {
    color: var(--text-primary);
    font-weight: 650;
  }

  .on .sheet > * {
    outline: 2.5px solid var(--accent-text);
    outline-offset: 2px;
  }
</style>
