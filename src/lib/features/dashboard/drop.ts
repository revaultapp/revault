import { goToMode } from "#lib/features/pdf/modes.ts";
import { addFiles, PDF_SUPPORTED_RE } from "#lib/features/pdf/pdf.ts";
import { activePage, dropNews, routeOpen } from "#lib/shared/nav.ts";
import { IMAGE_EXTENSIONS_RE, VIDEO_EXTENSIONS_RE } from "#lib/shared/types.ts";

export function sortFiles(paths: string[]) {
  const [photos, videos, pdfs] = [IMAGE_EXTENSIONS_RE, VIDEO_EXTENSIONS_RE, PDF_SUPPORTED_RE].map(
    (kind) => paths.filter((p) => kind.test(p)),
  );
  const known = new Set([...photos, ...videos, ...pdfs]);
  return { photos, videos, pdfs, unopened: paths.filter((p) => !known.has(p)) };
}

/** Each file to the list of its tool, and the person to the first of them. Nothing starts there. */
export function shareOut(paths: string[]) {
  const { photos, videos, pdfs, unopened } = sortFiles(paths);
  // On top of what an earlier drop left waiting; the same file twice is one, as in its list.
  dropNews.update((n) => ({
    video: [...new Set([...n.video, ...videos])],
    pdf: [...new Set([...n.pdf, ...pdfs])],
    unopened,
  }));
  addFiles(pdfs);
  if (pdfs.length > 0) void goToMode(null); // the cover says that they wait there
  if (photos.length + videos.length > 0) {
    routeOpen({ action: "optimize", files: [...photos, ...videos], folders: [] });
  } else if (pdfs.length > 0) {
    activePage.set("pdf");
  }
}
