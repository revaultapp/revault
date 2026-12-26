<script lang="ts">
  import type { Snippet } from "svelte";
  import ActionPanel from "./ActionPanel.svelte";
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
{#snippet actions()}
  {#if secondaryLabel && onsecondary}
    <Button variant="ghost" onclick={onsecondary}>{secondaryLabel}</Button>
  {/if}
  {#if actionLabel && onaction}
    <Button onclick={onaction}>{actionLabel}</Button>
  {/if}
{/snippet}

<div class="result">
  <ActionPanel
    headline={title ?? [label, amount].filter(Boolean).join(" ")}
    {detail}
    children={extra}
    actions={(actionLabel && onaction) || (secondaryLabel && onsecondary) ? actions : undefined}
  />
</div>
