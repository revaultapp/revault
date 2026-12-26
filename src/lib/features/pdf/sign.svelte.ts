import { writable, get } from "svelte/store";
import { errorMessage, invoke, open } from "#lib/ipc/index.ts";

/**
 * Signature box in fractions of the page as displayed (the preview image):
 * `x`/`y` is the top-left corner, `width` the share of the page width.
 * Rust maps it to PDF points through CropBox and /Rotate.
 */
export interface Placement {
  x: number;
  y: number;
  width: number;
}

export const MIN_SIG_WIDTH = 0.05;
export const MAX_SIG_WIDTH = 0.6;
export const DEFAULT_PLACEMENT: Placement = { x: 0.55, y: 0.78, width: 0.3 };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Box height as a share of page height; `pageAspect` is page w/h, `sigAspect` signature h/w. */
export function boxHeight(width: number, pageAspect: number, sigAspect: number): number {
  return width * pageAspect * sigAspect;
}

/** Keeps the box on the page (a box taller than the page sticks to the top). */
export function clampPlacement(p: Placement, height: number): Placement {
  return {
    width: p.width,
    x: clamp(p.x, 0, 1 - p.width),
    y: clamp(p.y, 0, Math.max(0, 1 - height)),
  };
}

/** Centers the box on a pointer position over the preview element. */
export function placeAt(
  clientX: number,
  clientY: number,
  rect: { left: number; top: number; width: number; height: number },
  p: Placement,
  height: number,
): Placement {
  const fx = (clientX - rect.left) / rect.width;
  const fy = (clientY - rect.top) / rect.height;
  return clampPlacement({ x: fx - p.width / 2, y: fy - height / 2, width: p.width }, height);
}

const NUDGE: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** Arrow-key move: 1% of the page per press, 5% with Shift. Null for other keys. */
export function nudge(p: Placement, key: string, big: boolean, height: number): Placement | null {
  const dir = NUDGE[key];
  if (!dir) return null;
  const step = big ? 0.05 : 0.01;
  return clampPlacement({ ...p, x: p.x + dir[0] * step, y: p.y + dir[1] * step }, height);
}

export interface Point {
  x: number;
  y: number;
}

/** Stroke state of the drawing pad, kept apart from the canvas so it is testable. */
export class InkPad {
  empty = $state(true);
  #last: Point | null = null;
  #min: Point = { x: Infinity, y: Infinity };
  #max: Point = { x: -Infinity, y: -Infinity };

  #grow(p: Point) {
    this.#min = { x: Math.min(this.#min.x, p.x), y: Math.min(this.#min.y, p.y) };
    this.#max = { x: Math.max(this.#max.x, p.x), y: Math.max(this.#max.y, p.y) };
  }

  /** Starts a stroke; returns the segment to draw (a dot, so a tap leaves a mark). */
  down(p: Point): [Point, Point] {
    this.#last = p;
    this.#grow(p);
    this.empty = false;
    return [p, p];
  }

  /** Returns the segment to draw, or null when no stroke is in progress. */
  move(p: Point): [Point, Point] | null {
    if (!this.#last) return null;
    const segment: [Point, Point] = [this.#last, p];
    this.#last = p;
    this.#grow(p);
    return segment;
  }

  up() {
    this.#last = null;
  }

  clear() {
    this.#last = null;
    this.#min = { x: Infinity, y: Infinity };
    this.#max = { x: -Infinity, y: -Infinity };
    this.empty = true;
  }

  /** Ink bounding box grown by `pad` and kept inside the w×h canvas; null when empty. */
  bounds(pad: number, w: number, h: number) {
    if (this.empty) return null;
    const x = Math.max(0, Math.floor(this.#min.x - pad));
    const y = Math.max(0, Math.floor(this.#min.y - pad));
    return {
      x,
      y,
      w: Math.min(w, Math.ceil(this.#max.x + pad)) - x,
      h: Math.min(h, Math.ceil(this.#max.y + pad)) - y,
    };
  }
}

export type SignatureInput =
  { kind: "drawn"; png: string } | { kind: "imported"; path: string; removeWhite: boolean };

export const signFile = writable<{ path: string; name: string } | null>(null);
export const isSigning = writable(false);
export const signResult = writable<string | null>(null);
/** The page the last signature is on. */
export const signedPage = writable(1);
export const signError = writable<string | null>(null);

export function setSignFile(path: string) {
  signFile.set({ path, name: path.split(/[\\/]/).pop() ?? path });
  signResult.set(null);
  signError.set(null);
}

export function clearSign() {
  signFile.set(null);
  signResult.set(null);
  signError.set(null);
  isSigning.set(false);
}

export function loadPagePreview(input: string, page: number) {
  return invoke<{ image: string; pageCount: number }>("pdf_page_preview", { input, page });
}

/** PNG data URL of an imported signature as it will be stamped. */
export function loadSignaturePreview(path: string, removeWhite: boolean) {
  return invoke<string>("signature_preview", { path, removeWhite });
}

export async function pickSignatureImage(filterName: string): Promise<string | null> {
  const path = await open({
    multiple: false,
    filters: [{ name: filterName, extensions: ["png", "jpg", "jpeg"] }],
  });
  return typeof path === "string" ? path : null;
}

export async function signPdf(
  signature: SignatureInput,
  placement: Placement & { page: number },
  outDir: string | null,
) {
  const input = get(signFile);
  if (!input) return;
  isSigning.set(true);
  signError.set(null);
  try {
    const output = await invoke<string>("sign_pdf", {
      input: input.path,
      signature,
      placement,
      outputDir: outDir,
    });
    signedPage.set(placement.page);
    signResult.set(output);
  } catch (e) {
    signError.set(errorMessage(e));
  } finally {
    isSigning.set(false);
  }
}
