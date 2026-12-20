<script lang="ts">
  import type { Snippet } from "svelte";
  import Art from "./Art.svelte";
  import Button from "./Button.svelte";

  let {
    label = "",
    amount,
    title,
    detail,
    actionLabel,
    onaction,
    secondaryLabel,
    onsecondary,
    extra,
  }: {
    /** What the run did, e.g. "Saved" (joined with `amount` when there is no `title`). */
    label?: string;
    /** The figure, already formatted, e.g. "19.8 MB". */
    amount?: string;
    /** The whole result in one line, e.g. "Done: 19.8 MB smaller". */
    title?: string;
    detail?: string;
    actionLabel?: string;
    onaction?: () => void;
    secondaryLabel?: string;
    onsecondary?: () => void;
    extra?: Snippet;
  } = $props();
</script>

<!-- The payoff: what happened in one line, then what to do next. -->
<section class="result">
  <div class="result-in">
    <div class="result-art"><Art kind="done" /></div>
    <div class="result-text">
      <h2 class="result-title">{title ?? [label, amount].filter(Boolean).join(" ")}</h2>
      {#if detail}<p class="result-detail">{detail}</p>{/if}
      {#if extra}{@render extra()}{/if}
    </div>
    {#if (actionLabel && onaction) || (secondaryLabel && onsecondary)}
      <div class="result-actions">
        {#if actionLabel && onaction}
          <Button onclick={onaction}>{actionLabel}</Button>
        {/if}
        {#if secondaryLabel && onsecondary}
          <Button variant="ghost" onclick={onsecondary}>{secondaryLabel}</Button>
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  /* Never shrinks below its content: in a short window (900 × 600) the list below scrolls
     instead, where the card used to clip its own buttons. */
  .result {
    container: result / inline-size;
    position: relative;
    flex-shrink: 0;
    overflow: hidden;
    border: 1px solid color-mix(in oklch, var(--accent) 30%, transparent);
    border-radius: var(--radius-xl);
    background: color-mix(in oklch, var(--accent) 10%, var(--bg-card));
    box-shadow: var(--glass-shadow);
  }

  /* Done: one sweep of light across the card, then it rests. */
  .result::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 30%,
      rgba(255, 255, 255, 0.16) 50%,
      transparent 70%
    );
    transform: translateX(-100%);
    animation: sweep 900ms var(--ease-out) 150ms 1 both;
    pointer-events: none;
  }

  @keyframes sweep {
    to {
      transform: translateX(100%);
    }
  }

  .result-in {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr) auto;
    gap: 20px;
    align-items: center;
    padding: 20px 24px;
  }

  .result-art {
    width: 96px;
    height: 96px;
  }

  .result-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .result-title {
    color: var(--text-primary);
    font-size: 28px;
    font-weight: 800;
    line-height: 1.15;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
  }

  .result-detail {
    color: var(--text-secondary);
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  .result-actions {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  @container result (max-width: 640px) {
    .result-in {
      grid-template-columns: 72px minmax(0, 1fr);
    }

    .result-art {
      width: 72px;
      height: 72px;
    }

    .result-title {
      font-size: 22px;
    }

    .result-actions {
      grid-column: 1 / -1;
      flex-direction: row;
      flex-wrap: wrap;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .result::after {
      display: none;
    }
  }
</style>
