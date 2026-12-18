import { writable, get } from "svelte/store";
import { errorMessage, invoke } from "#lib/ipc/index.ts";

/** One output page: `page` is its 1-based number in the input, `rotate` the clockwise degrees added. */
export interface OrganizePage {
  page: number;
  rotate: number;
}

export const organizeFile = writable<{ path: string; name: string } | null>(null);
/** Page thumbnails as data URIs, indexed by input page number - 1. */
export const organizeThumbs = writable<string[]>([]);
export const organizePages = writable<OrganizePage[]>([]);
export const isLoadingPages = writable(false);
export const isOrganizing = writable(false);
export const organizeResult = writable<string | null>(null);
export const organizeError = writable<string | null>(null);

export async function setOrganizeFile(path: string) {
  clearOrganize();
  organizeFile.set({ path, name: path.split(/[\\/]/).pop() ?? path });
  isLoadingPages.set(true);
  try {
    const thumbs = await invoke<string[]>("pdf_page_thumbnails", { input: path });
    // Ignore a late answer for a file the user already cleared or replaced.
    if (get(organizeFile)?.path !== path) return;
    organizeThumbs.set(thumbs);
    resetPages();
  } catch (e) {
    if (get(organizeFile)?.path === path) organizeError.set(errorMessage(e));
  } finally {
    if (get(organizeFile)?.path === path) isLoadingPages.set(false);
  }
}

export function resetPages() {
  organizePages.set(get(organizeThumbs).map((_, i) => ({ page: i + 1, rotate: 0 })));
}

export function movePage(index: number, direction: -1 | 1) {
  organizePages.update((curr) => {
    const target = index + direction;
    if (target < 0 || target >= curr.length) return curr;
    const next = [...curr];
    [next[index], next[target]] = [next[target], next[index]];
    return next;
  });
}

export function rotatePage(index: number, degrees: -90 | 90) {
  organizePages.update((curr) =>
    curr.map((p, i) => (i === index ? { ...p, rotate: (p.rotate + degrees + 360) % 360 } : p)),
  );
}

/** A PDF needs at least one page, so the last one stays. */
export function deletePage(index: number) {
  organizePages.update((curr) => (curr.length > 1 ? curr.filter((_, i) => i !== index) : curr));
}

export function clearOrganize() {
  organizeFile.set(null);
  organizeThumbs.set([]);
  organizePages.set([]);
  organizeResult.set(null);
  organizeError.set(null);
  isLoadingPages.set(false);
  isOrganizing.set(false);
}

export async function organizePdf(outDir: string | null) {
  const input = get(organizeFile);
  const pages = get(organizePages);
  if (!input || pages.length === 0) return;
  isOrganizing.set(true);
  organizeError.set(null);
  try {
    organizeResult.set(
      await invoke<string>("organize_pdf", { input: input.path, pages, outputDir: outDir }),
    );
  } catch (e) {
    organizeError.set(errorMessage(e));
  } finally {
    isOrganizing.set(false);
  }
}
