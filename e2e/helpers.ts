import { $, browser } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readdirSync, statSync } from "node:fs";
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
    (window as { stale?: boolean }).stale = true;
  });
  await browser.refresh();
  await browser.waitUntil(() =>
    browser.execute(
      () => !(window as { stale?: boolean }).stale && !!document.querySelector("aside .nav-item"),
    ),
  );
}

export async function goTo(page: string) {
  await $("aside").$(`button*=${page}`).click();
}

/** Presets the answer of the next native file dialog (the `VITE_E2E` seam in src/lib/ipc/). */
export async function pick(paths: string | string[]) {
  await browser.execute((p) => {
    (window as { __REVAULT_E2E_PICK__?: unknown }).__REVAULT_E2E_PICK__ = p;
  }, paths);
}

/** Picks `paths` through the empty drop zone of the current tool (a multi-select dialog). */
export async function addFiles(...paths: string[]) {
  await pick(paths);
  await $(".empty[role=button]").click();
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
  let found = "";
  let last = "";
  await browser.waitUntil(
    () => {
      const fresh = readdirSync(dir).filter((f) => !before.includes(f));
      if (fresh.length !== 1) return false;
      found = path.join(dir, fresh[0]);
      const size = statSync(found, { throwIfNoEntry: false })?.size ?? 0;
      // Same name and size on two polls in a row: a temp file renamed in between never counts.
      const seen = `${found}:${size}`;
      const stable = size > 0 && seen === last;
      last = seen;
      return stable;
    },
    { timeout, interval: 500, timeoutMsg: `no output appeared in ${dir}` },
  );
  return found;
}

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
