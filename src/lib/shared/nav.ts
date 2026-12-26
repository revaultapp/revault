import { writable } from "svelte/store";
import type { OpenRequest } from "#lib/ipc/index.ts";
import { IMAGE_EXTENSIONS_RE, VIDEO_EXTENSIONS_RE } from "#lib/shared/types.ts";

export const activePage = writable("dashboard");
/**
 * Pages already on the new design. They bring their own top and tool selector, so the shell gives
 * them the whole height, without the TopBar, and keeps the page's name as a hidden `h1`: what they
 * add starts at `h2`. A page adds itself here when it is redesigned;
 * the TopBar and this list go with the last one.
 */
export const redesigned = new Set<string>([
  "dashboard",
  "optimize",
  "duplicates",
  "pdf",
  "settings",
]);
export const activeTool = writable<"compress" | "convert" | "resize">("compress");

interface DropNews {
  /** Paths waiting in Video and in PDF, until the person goes there. */
  video: string[];
  pdf: string[];
  /** Paths with no place in a drop on Home: they were left alone. */
  unopened: string[];
}

const NO_NEWS: DropNews = { video: [], pdf: [], unopened: [] };

/** What the last drop on Home left for the person to know: the menu's counts and DropNote. */
export const dropNews = writable<DropNews>(NO_NEWS);
export const clearDropNews = () => dropNews.set(NO_NEWS);
activePage.subscribe((page) => {
  if (page === "video" || page === "pdf") dropNews.update((n) => ({ ...n, [page]: [] }));
});

interface PendingOpen {
  page: string;
  files: string[];
  folders: string[];
}

/** Paths from the OS file manager waiting for their page to mount and take them. */
const pendingOpens = writable<PendingOpen[]>([]);

/**
 * Shows the page for a right-click / Open With request and queues its paths
 * there. Optimize sends images to Compress and videos to the Video page,
 * Password sends one PDF to the PDF page's Password mode,
 * other files are dropped like an unsupported drop. Nothing starts until the
 * user presses the page's button.
 */
export function routeOpen(req: OpenRequest) {
  const entries: PendingOpen[] =
    req.action === "optimize"
      ? [
          {
            page: "optimize",
            files: req.files.filter((p) => IMAGE_EXTENSIONS_RE.test(p)),
            folders: [],
          },
          {
            page: "video",
            files: req.files.filter((p) => VIDEO_EXTENSIONS_RE.test(p)),
            folders: [],
          },
        ]
      : [
          {
            page: { dedupe: "duplicates", privacy: "privacy", password: "pdf" }[req.action],
            files: req.files,
            folders: req.folders,
          },
        ];
  const toOpen = entries.filter((e) => e.files.length + e.folders.length > 0);
  if (toOpen.length === 0) return;
  pendingOpens.update((q) => [...q, ...toOpen]);
  if (toOpen[0].page === "optimize") activeTool.set("compress");
  activePage.set(toOpen[0].page);
}

/** For a page's onMount: hands it its queued paths now and as more arrive; returns the unsubscribe. */
export function onOpen(
  page: string,
  handle: (paths: { files: string[]; folders: string[] }) => void,
) {
  return pendingOpens.subscribe((q) => {
    const mine = q.filter((e) => e.page === page);
    if (mine.length === 0) return;
    pendingOpens.set(q.filter((e) => e.page !== page));
    handle({ files: mine.flatMap((e) => e.files), folders: mine.flatMap((e) => e.folders) });
  });
}
