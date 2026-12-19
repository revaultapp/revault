import type { Snippet } from "svelte";

/** The current page's own controls (tool switch, page action), shown at the right of the TopBar. */
export const toolbar = $state<{ actions: Snippet | null }>({ actions: null });

/**
 * For a page's `$effect`: shows `actions` in the TopBar while the page is mounted.
 * The cleanup only clears its own snippet, so it never wipes the next page's.
 */
export function useToolbar(actions: Snippet): () => void {
  toolbar.actions = actions;
  return () => {
    if (toolbar.actions === actions) toolbar.actions = null;
  };
}
