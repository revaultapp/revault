import { $, $$, browser } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

/** Committed, synthetic fixtures (see src-tauri/core/tests/fixtures/README.md). */
export const FIXTURES = path.resolve(import.meta.dirname, "../src-tauri/core/tests/fixtures");
/** The app under test, the same binary wdio.conf.ts launches. */
export const APP_BINARY = path.resolve(import.meta.dirname, "../src-tauri/target/debug/revault");
/** Optional local corpus of real-world files; never required, never committed. */
export const MEDIA = process.env.REVAULT_TEST_MEDIA;

/** Wipes persisted settings and pins English, so every spec file starts from the same app. */
export async function freshApp() {
  await $("aside .nav-item").waitForExist();
  await browser.execute(() => {
    localStorage.clear();
    localStorage.setItem("revault:locale", "en");
  });
  await reload();
}

/**
 * Reloads the app and waits for the new page, telling it from the old one by element lookups
 * alone. The embedded driver's `execute` runs a script, then polls `window` for its result: one
 * sent while the reload is pending starts in the old page and polls the new one until the script
 * timeout (30 s). An element lookup is a single evaluation, so it never straddles the two.
 */
export async function reload() {
  await browser.execute(() => document.documentElement.setAttribute("data-stale", ""));
  await browser.refresh();
  await $("html:not([data-stale]) aside .nav-item").waitForExist();
}

export async function goTo(page: string) {
  await $("aside").$(`button*=${page}`).click();
}

/** Picks a mode in the page's first segmented control (Optimize tools and Video modes). */
export async function chooseMode(name: string) {
  await $("[role=radiogroup]").$(`aria/${name}`).click();
}

/** Opens a job from the PDF cover, going back to it first. Compress needs no call: the cover takes its files. */
export async function pdfMode(
  id:
    | "merge"
    | "split"
    | "organize"
    | "imagesToPdf"
    | "wordToPdf"
    | "pdfToImages"
    | "sign"
    | "protect"
    | "ocr",
) {
  const back = $("button=Back to PDF");
  if (await back.isExisting()) await back.click();
  await $(`#pdf-${id}`).click();
}

/** Fills "From page" and "To page". */
export async function setPages(from: number, to: number) {
  const fields = await $$('main input[type="number"]');
  await fields[1].setValue(to);
  await fields[0].setValue(from);
}

/** Presets the answer of the next native file dialog (the `VITE_E2E` seam in src/lib/ipc/). */
export async function pick(paths: string | string[]) {
  await browser.execute((p) => {
    (window as { __REVAULT_E2E_PICK__?: unknown }).__REVAULT_E2E_PICK__ = p;
  }, paths);
}

/**
 * Picks `paths` through the empty screen of the current tool (a multi-select dialog): the button is
 * in the drop zone, or in the green panel on the pages already redesigned.
 */
export async function addFiles(...paths: string[]) {
  await pick(paths);
  await $(".drop .pick button, .panel .action-btn").click();
}

/** A fresh temp folder per test: outputs land beside their inputs, so nothing else is touched. */
export function workDir(): string {
  return mkdtempSync(path.join(tmpdir(), "revault-e2e-"));
}

export function copyInto(dir: string, src: string, name = path.basename(src)): string {
  const dest = path.join(dir, name);
  copyFileSync(src, dest);
  return dest;
}

export function hasTool(tool: string, versionFlag = "-version"): boolean {
  return spawnSync(tool, [versionFlag]).status === 0;
}

/** Runs a CLI tool and returns stdout; throws with stderr on a non-zero exit. */
export function run(tool: string, args: string[]): string {
  const r = spawnSync(tool, args, { encoding: "utf8" });
  if (r.status !== 0) throw new Error(`${tool} ${args.join(" ")} failed: ${r.stderr}`);
  return r.stdout;
}

/** Text of one PDF page (`pdftotext`, poppler-utils), so a check reads what a viewer would find. */
export function pdfText(pdf: string, page: number): string {
  return run("pdftotext", ["-f", `${page}`, "-l", `${page}`, pdf, "-"]);
}

/**
 * Waits for the job's output: the one new file in `dir`, once its size stops changing.
 * The tools write next to the input under a new name and never overwrite.
 */
export async function waitForOutput(dir: string, before: string[], timeout = 60_000) {
  return (await waitForOutputs(dir, before, 1, timeout))[0];
}

/** Like `waitForOutput`, for a job that writes `count` files (sorted by name). */
export async function waitForOutputs(
  dir: string,
  before: string[],
  count: number,
  timeout = 60_000,
) {
  let found: string[] = [];
  let last = "";
  await browser.waitUntil(
    () => {
      const fresh = readdirSync(dir)
        // The app writes to a hidden `.<name>.revault-tmp-…` file and renames it when done.
        .filter((f) => !before.includes(f) && !f.startsWith(".") && !f.includes(".revault-tmp-"))
        .sort();
      if (fresh.length !== count) return false;
      found = fresh.map((f) => path.join(dir, f));
      const sizes = found.map((f) => statSync(f, { throwIfNoEntry: false })?.size ?? 0);
      // Same names and sizes on two polls in a row: a temp file renamed in between never counts.
      const seen = `${fresh.join()}:${sizes.join()}`;
      const stable = sizes.every((s) => s > 0) && seen === last;
      last = seen;
      return stable;
    },
    { timeout, interval: 500, timeoutMsg: `no output appeared in ${dir}` },
  );
  return found;
}

export const sha256 = (file: string) =>
  createHash("sha256").update(readFileSync(file)).digest("hex");

/** "width,height" of an image or a video's first stream, by ffprobe. */
export const dimensions = (file: string) =>
  run("ffprobe", ["-v", "error", "-show_entries", "stream=width,height", "-of", "csv=p=0", file])
    .trim()
    .split("\n")[0];

/** Generates a large, very compressible JPEG: ffmpeg's test pattern at maximum quality. */
export function makeJpeg(out: string) {
  run("ffmpeg", [
    "-v",
    "error",
    "-f",
    "lavfi",
    "-i",
    "testsrc2=size=1280x720",
    "-frames:v",
    "1",
    "-q:v",
    "1",
    out,
  ]);
  return out;
}
