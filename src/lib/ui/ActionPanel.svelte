<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    figure,
    unit,
    headline,
    detail,
    note,
    children,
    actions,
  }: {
    /** What this is about, in a few words ("Estimated saving"). */
    title?: string;
    /** The one big figure of the screen, already formatted, and what it counts. */
    figure?: string;
    unit?: string;
    /** One short sentence instead of a figure. */
    headline?: string;
    detail?: string;
    /** What reassures, right above the buttons ("Your originals are not touched."). */
    note?: string;
    /** Under the words: a Meter, or whatever the tool has to say. */
    children?: Snippet;
    /** The buttons. The primary one takes the room left. */
    actions?: Snippet;
  } = $props();

  const id = $props.id();
</script>

<!-- The green panel, once per screen: what to do now, with its button always in the same spot. -->
<section class="glass lit panel" aria-labelledby={title || headline ? id : undefined}>
  <div class="words">
    {#if title}<h2 {id}>{title}</h2>{/if}
    {#if figure}
      <p class="figure">
        <b>{figure}</b>{#if unit}{" "}{unit}{/if}
      </p>
    {/if}
    {#if headline}
      <svelte:element this={title ? "p" : "h2"} id={title ? undefined : id} class="headline">
        {headline}
      </svelte:element>
    {/if}
    {#if detail}<p>{detail}</p>{/if}
    {@render children?.()}
  </div>
  {#if note || actions}
    <div class="tray">
      {#if note}<p>{note}</p>{/if}
      {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </div>
  {/if}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    padding: 22px 10px 10px;
  }

  /* Takes the height left, so the buttons stay at the bottom. */
  .words {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    padding: 0 14px 14px;
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  .figure {
    color: var(--text-muted);
    font-size: 23px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.02em;
  }

  b {
    color: var(--text-primary);
    font-size: var(--text-figure);
    font-weight: 650;
    line-height: 1.12;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
  }

  .headline {
    font-size: var(--text-say);
    font-weight: 650;
    line-height: 1.1;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }

  .words > :global(.meter) {
    margin-top: 8px;
  }

  .tray {
    display: grid;
    gap: 12px;
    padding: 14px;
    border-radius: var(--radius-lg);
    background: var(--surface-2);
  }

  /* Two buttons that do not fit side by side go one over the other. */
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .actions :global(button) {
    flex-shrink: 1;
    min-height: 44px;
  }

  .actions :global(.btn-primary) {
    flex: 1 1 auto;
  }

  /* A low or narrow window needs the room for the settings over it. */
  @media (max-height: 787px), (max-width: 1080px) {
    .figure {
      font-size: 20px;
    }

    b {
      font-size: 44px;
    }

    .headline {
      font-size: 26px;
    }

    .actions :global(button) {
      padding-inline: 8px;
    }
  }
</style>
