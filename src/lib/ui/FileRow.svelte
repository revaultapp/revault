<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    name,
    thumbnail,
    detail,
    children,
    actions,
    failed = false,
    pressed,
    onpress,
  }: {
    name: string;
    /** The file's own picture; a plain tile until there is one. */
    thumbnail?: string;
    /** A small line under the name: why it failed, or what changes. */
    detail?: Snippet;
    /** The one thing worth knowing at a glance, at the end: a size, "−77%", "Compressing". */
    children?: Snippet;
    /**
     * What rests until the pointer or the keyboard gets to the row: figures, in a `<span>`, and
     * quiet buttons. In a narrow window the figures go if there is a button, and so does what is
     * marked `class="from"` ("From 5.8 MB to").
     */
    actions?: Snippet;
    failed?: boolean;
    /** For a list where one file is picked: whether it is this one. */
    pressed?: boolean;
    onpress?: () => void;
  } = $props();
</script>

{#snippet who()}
  {#if thumbnail}
    <img class="file-thumb" src={thumbnail} alt="" draggable="false" />
  {:else}
    <span class="file-thumb"></span>
  {/if}
  <span class="file-info">
    <span class="file-name" title={name}>{name}</span>
    {#if detail}<small class="file-detail">{@render detail()}</small>{/if}
  </span>
{/snippet}

<li class="file-row" class:failed class:pressed>
  {#if onpress}
    <button type="button" class="who" aria-pressed={pressed} onclick={onpress}>
      {@render who()}
    </button>
  {:else}
    <div class="who">{@render who()}</div>
  {/if}
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
  {#if children}<div class="file-status">{@render children()}</div>{/if}
</li>

<style>
  .file-row {
    display: flex;
    align-items: center;
    --gap: 16px;
    gap: var(--gap);
    min-height: 52px;
    padding: 5px 10px;
    border-radius: var(--radius-md);
    color: var(--text-muted);
  }

  .file-row:hover,
  .failed,
  .pressed {
    background: var(--surface-2);
  }

  .who {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 120px;
    text-align: left;
  }

  button.who {
    min-height: 42px;
    border-radius: var(--radius-sm);
  }

  .file-thumb {
    flex-shrink: 0;
    width: 46px;
    height: 34px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--border);
    object-fit: cover;
  }

  .file-info {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .file-name {
    overflow: hidden;
    color: var(--text-primary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .file-detail {
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .failed .file-detail {
    color: var(--text-primary);
    font-weight: 650;
  }

  .actions,
  .file-status {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  /* With a pointer it takes no room until the row is reached. A finger cannot hover: always there. */
  @media (hover: hover) {
    /* With the keyboard on the list itself they all show: a row with no button has no other way. */
    :global(.file-list:not(:focus-visible))
      > .file-row:not(:hover, :focus-within, .pressed)
      .actions {
      width: 0;
      margin-left: calc(var(--gap) * -1);
      opacity: 0;
    }
  }

  .file-status {
    flex-shrink: 0;
  }

  /* What does not fit is cut at its start, so the button stays. */
  .actions {
    justify-content: flex-end;
    min-width: 0;
    overflow: hidden;
    transition: opacity var(--duration-normal);
  }

  @media (max-width: 1080px) {
    .file-row {
      --gap: 8px;
    }

    .who {
      gap: 9px;
    }

    .file-thumb {
      width: 38px;
      height: 30px;
    }

    .actions :global(.btn-quiet:last-child) {
      margin-right: -8px;
    }

    .actions > :global(span:not(:only-child)),
    .actions :global(.from) {
      display: none;
    }
  }

  .actions :global(:focus-visible) {
    outline-offset: -3px;
  }

  .file-status :global(b) {
    color: var(--text-primary);
    font-weight: 650;
  }

  /* The marks and icon buttons of the pages not yet redesigned. */
  .file-status :global(svg:not(button svg)) {
    color: var(--accent-text);
  }

  .failed .file-status :global(svg:not(button svg)) {
    color: var(--text-primary);
  }

  .file-status :global(.btn-icon) {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    color: var(--text-muted);
  }

  .file-status :global(.btn-icon:hover) {
    background: var(--surface-2);
    color: var(--text-primary);
  }
</style>
