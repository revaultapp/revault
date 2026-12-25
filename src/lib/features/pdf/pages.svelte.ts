import { errorMessage, invoke } from "#lib/ipc/index.ts";
import { loadPagePreview } from "./sign.svelte.ts";

// shortcut: a longer PDF shows blank sheets with their numbers; the pictures share pdfium's one
// thread with the job, so raise it when they can be drawn as they scroll into view.
const MAX_PICTURES = 200;

/**
 * The pages of one PDF: how many, and a picture of each. Create it during component init: it
 * follows `path` for as long as the component lives.
 */
export class PdfPages {
  count = $state(0);
  thumbs = $state.raw<string[]>([]);
  error = $state<string | null>(null);

  constructor(path: () => string | undefined) {
    $effect(() => {
      const input = path();
      let stale = false;
      this.count = 0;
      this.thumbs = [];
      this.error = null;
      if (input) {
        const load = async () => {
          const { pageCount } = await loadPagePreview(input, 1);
          if (stale) return;
          this.count = pageCount;
          if (pageCount > MAX_PICTURES) return;
          const thumbs = await invoke<string[]>("pdf_page_thumbnails", { input });
          if (!stale) this.thumbs = thumbs;
        };
        load().catch((e) => {
          if (!stale) this.error = errorMessage(e);
        });
      }
      return () => {
        stale = true;
      };
    });
  }
}
