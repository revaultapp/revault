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
    $effect(() => {
      const pending = paths().filter((path) => !this.#requested.has(path));
      for (const path of pending) this.#requested.add(path);
      runWithConcurrency(pending, (path) =>
        invoke<string>("generate_thumbnail", { path }).then(
          (uri) => {
            this.uris[path] = uri;
          },
          () => {},
        ),
      );
    });
  }

  reset() {
    this.uris = {};
    this.#requested.clear();
  }
}
