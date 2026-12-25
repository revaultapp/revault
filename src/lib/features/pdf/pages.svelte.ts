import { untrack } from "svelte";
import { errorMessage, invoke } from "#lib/ipc/index.ts";
import { loadPagePreview } from "./sign.svelte.ts";

// shortcut: a longer PDF shows blank sheets with their numbers, since every picture is drawn and
// kept, seen or not; raise it when they can be drawn as they scroll into view.
const MAX_PICTURES = 200;
// pdfium has one thread: a job that starts waits for these, and no more.
const BATCH = 10;

/**
 * The pages of one PDF: how many, and a picture of each. Create it during component init: it
 * follows `path` for as long as the component lives, and leaves the engine alone while `busy`.
 */
export class PdfPages {
  count = $state(0);
  thumbs = $state.raw<string[]>([]);
  error = $state<string | null>(null);

  constructor(path: () => string | undefined, busy: () => boolean = () => false) {
    $effect(() => {
      const input = path();
      let stale = false;
      this.count = 0;
      this.thumbs = [];
      this.error = null;
      if (input) {
        loadPagePreview(input, 1).then(
          ({ pageCount }) => {
            if (!stale) this.count = pageCount;
          },
          (e) => {
            if (!stale) this.error = errorMessage(e);
          },
        );
      }
      return () => {
        stale = true;
      };
    });

    $effect(() => {
      const input = path();
      const total = this.count;
      if (!input || busy() || total > MAX_PICTURES) return;
      let stale = false;
      const draw = async () => {
        while (!stale && this.thumbs.length < total) {
          const start = this.thumbs.length + 1;
          const end = Math.min(start + BATCH - 1, total);
          const next = await invoke<string[]>("pdf_page_thumbnails", { input, start, end });
          if (next.length === 0) return;
          if (!stale) this.thumbs = [...this.thumbs, ...next];
        }
      };
      untrack(draw).catch(() => {}); // the sheets that are left stay blank
      return () => {
        stale = true;
      };
    });
  }
}
