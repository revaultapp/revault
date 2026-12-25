<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    hint,
    control,
    grow = false,
    children,
  }: {
    title?: string;
    hint?: string;
    /** One control beside the words: a switch, a value button, a slider. */
    control?: Snippet;
    /** Takes the height left in its column. */
    grow?: boolean;
    children?: Snippet;
  } = $props();
</script>

<!-- One subject of the settings column. -->
<section class="glass card" class:grow class:line={control}>
  {#if title}
    <div>
      <h2>{title}</h2>
      {#if hint}<p>{hint}</p>{/if}
    </div>
  {/if}
  {@render control?.()}
  {@render children?.()}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    gap: 10px;
    padding: 22px 24px 24px;
  }

  .line {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-block: 18px;
  }

  .grow {
    flex: 1 0 auto;
  }

  /* A selector's well comes closer to the edges than the words: 10 px. */
  .card > :global(.segmented-control) {
    margin-inline: -14px;
  }

  .card > :global(:is(.segmented-control, .choice-group):last-child) {
    margin-bottom: -14px;
  }

  .card > :global(.segmented-control > .segment) {
    flex-basis: 0;
    padding: 0 4px;
  }

  @media (max-width: 1080px) {
    .card > :global(.segmented-control > .segment) {
      padding: 0 2px;
      font-size: 14px;
    }
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  p {
    color: var(--text-muted);
    text-wrap: pretty;
  }
</style>
