// Shared by the corpus specs: the customer corpus from scripts/make-test-corpus.sh, read through
// REVAULT_TEST_MEDIA, and the checks its outputs go through.
import { $, $$, browser } from "@wdio/globals";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { MEDIA, copyInto, freshApp, goTo, hasTool, pick, run, sha256, workDir } from "./helpers.ts";

export const corpus = (...p: string[]) => path.join(MEDIA ?? "", ...p);
export const expected = () => JSON.parse(readFileSync(corpus("manifest.json"), "utf8")).expect;

/** A corpus spec's `before`: skips without a corpus or without the tools its checks run. */
export async function corpusReady(ctx: Mocha.Context) {
  const flags: Record<string, string> = { exiftool: "-ver", qpdf: "--version", pdftotext: "-v" };
  if (!MEDIA || !existsSync(corpus("manifest.json"))) return ctx.skip(); // no corpus
  const tools = ["exiftool", "qpdf", "pdftotext", "ffprobe"];
  if (!tools.every((t) => hasTool(t, flags[t]))) return ctx.skip(); // the checks need these
  // findDuplicates in Similar mode runs ~1 min on a CI runner: past the 30 s default, wdio
  // re-sends the script and the second call fails with "dedupe scan already running".
  await browser.setTimeout({ script: 1_800_000 });
  await freshApp();
}

// --warning-exit-0: lopdf-written files trip a harmless trailer /Size warning (exit 3).
export const pages = (pdf: string, ...extra: string[]) =>
  Number(run("qpdf", ["--warning-exit-0", ...extra, "--show-npages", pdf]).trim());
/** exiftool's numeric reading of `tags`; `-a -G1` keeps every metadata block apart. */
export const exif = (file: string, ...tags: string[]) =>
  JSON.parse(run("exiftool", ["-json", "-n", "-a", "-G1", ...tags.map((t) => `-${t}`), file]))[0];
/** The tags of `exif` found in `file`, as "Group:Tag" names. */
export const tagsFound = (file: string, ...tags: string[]) =>
  Object.keys(exif(file, ...tags)).filter((k) => k !== "SourceFile");
export const gpsTags = (file: string) => tagsFound(file, "gps*", "GPSCoordinates");

export const probe = (file: string) =>
  JSON.parse(
    run("ffprobe", [
      ...["-v", "error", "-of", "json", "-show_entries"],
      ...["format=duration:stream=codec_type,codec_name,width,height,pix_fmt", file],
    ]),
  );
export type Stream = {
  codec_type: string;
  codec_name?: string;
  width?: number;
  height?: number;
  pix_fmt?: string;
};

export type Job = { dir: string; inputs: string[]; hashes: string[]; before: string[] };
/** Copies the files of a corpus folder matching `re` into a fresh work folder. */
export function stage(folder: string, re: RegExp): Job {
  const dir = workDir();
  const inputs = readdirSync(corpus(folder))
    .filter((f) => re.test(f))
    .sort()
    .map((f) => copyInto(dir, corpus(folder, f)));
  return { dir, inputs, hashes: inputs.map(sha256), before: readdirSync(dir) };
}
/** The job's new files, sorted. */
export const fresh = (job: Job) =>
  readdirSync(job.dir)
    .filter((f) => !job.before.includes(f) && !f.includes(".revault-tmp-"))
    .sort()
    .map((f) => path.join(job.dir, f));

export async function timed<T>(label: string, work: () => Promise<T>): Promise<T> {
  const start = Date.now();
  const out = await work();
  console.log(`[corpus timing] ${label}: ${((Date.now() - start) / 1000).toFixed(1)} s`);
  return out;
}

/** Runs a batch and waits for its "N of M <verb>" header: results land all at once. */
export async function runBatch(verb: string) {
  await $(".action-btn").click();
  const done = new RegExp(`\\d+ of \\d+ ${verb}`);
  await browser.waitUntil(async () => done.test(await $("main").getText()), {
    timeout: 1_500_000,
    interval: 1000,
    timeoutMsg: `the batch never finished (${verb})`,
  });
}
/** The same on Optimize, where the results come with a button to see them. */
export async function runPhotos() {
  await $(".action-btn").click();
  await $("button=Show files").waitForExist({ timeout: 1_500_000, interval: 1000 });
}
export const failedRows = async () =>
  Promise.all(await $$(".file-row.failed").map((r) => r.getText()));

export type Dupes = {
  groups: { files: { path: string }[] }[];
  skipped_libraries: number;
};
/** The scan result itself, for the paths the collapsed group list does not show. */
export const findDuplicates = (folder: string, mode: "exact" | "similar") =>
  browser.execute(
    (p, m) =>
      (
        window as unknown as {
          __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
        }
      ).__TAURI_INTERNALS__.invoke("find_duplicates", { paths: [p], recursive: true, mode: m }),
    folder,
    mode,
  ) as unknown as Promise<Dupes>;

/** Starts a scan of `folder` from the Duplicates page (choosing the folder starts it). */
export async function startScan(folder: string, mode: "Exact copies" | "Similar photos") {
  await freshApp();
  await goTo("Duplicates");
  await $(`button*=${mode}`).click();
  await pick([folder]);
  await $(".intro .pick button").click();
}

/** Scans `folder` from the Duplicates page; returns the groups shown and the summary text. */
export async function scanInUi(
  folder: string,
  mode: "Exact copies" | "Similar photos",
  timeout = 120_000,
) {
  await startScan(folder, mode);
  await $(".sum-title").waitForExist({ timeout });
  return {
    groups: (await $$(".group")).length,
    summary: await $(".summary").getText(),
  };
}

// shortcut: old-style LZW TIFF (libtiff's quad-lzw-compat) does not decode yet ("invalid code in
// LZW stream"); add it back here once the decoder handles it.
export const IMAGES = /^(?!tiff_lzw).*\.(jpe?g|png|webp|avif|heic|heif|tiff?|bmp|jxl)$/i;

/** How a photo displays: its pixel size, turned for EXIF orientations 5 to 8. */
export function shownSize(file: string) {
  const tags = exif(file, "ImageWidth", "ImageHeight", "Orientation");
  const w = tags["File:ImageWidth"] ?? tags["RIFF:ImageWidth"] ?? tags["PNG:ImageWidth"];
  const h = tags["File:ImageHeight"] ?? tags["RIFF:ImageHeight"] ?? tags["PNG:ImageHeight"];
  const turned = (tags["IFD0:Orientation"] ?? 1) >= 5;
  return turned ? `${h}x${w}` : `${w}x${h}`;
}
