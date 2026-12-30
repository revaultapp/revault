import { invoke } from "#lib/ipc/index.ts";
import { runWithConcurrency } from "#lib/shared/utils.ts";

/**
 * Lazily fetched thumbnail data URIs, each path requested once until reset().
 * Create it during component init: the effect lives as long as the component.
 */
export class ThumbCache {
  uris = $state<Record<string, string>>({});
  #requested = new Set<string>();

  constructor(paths: () => string[]) {
    // A picture whose turn comes after its file left the list, or the person the page, is not made.
    let listed = new Set<string>();
    $effect(() => () => (listed = new Set()));
    $effect(() => {
      listed = new Set(paths());
      const pending = [...listed].filter((path) => !this.#requested.has(path));
      for (const path of pending) this.#requested.add(path);
      runWithConcurrency(pending, async (path) => {
        if (!listed.has(path)) {
          this.#requested.delete(path);
          return;
        }
        try {
          this.uris[path] = await invoke<string>("generate_thumbnail", { path });
        } catch {
          // The row keeps its plain tile.
        }
      });
    });
  }

  reset() {
    this.uris = {};
    this.#requested.clear();
  }
}
