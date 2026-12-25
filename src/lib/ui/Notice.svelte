<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    error = false,
    action,
    children,
  }: {
    /** Something failed: a line around it, and it is announced. */
    error?: boolean;
    /** One ghost button ("Got it", "Try again"). */
    action?: Snippet;
    children: Snippet;
  } = $props();
</script>

<div class="notice" class:error role={error ? "alert" : undefined}>
  <p>{@render children()}</p>
  {@render action?.()}
</div>

<style>
  .notice {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 8px 8px 14px;
    border-radius: var(--radius-lg);
    background: var(--surface-2);
  }

  .error {
    background: var(--bg-solid);
    box-shadow: inset 0 0 0 2px var(--text-primary);
    color: var(--text-primary);
  }

  p {
    flex: 1;
    min-width: 0;
    padding: 3px 0;
    overflow-wrap: anywhere;
  }
</style>
