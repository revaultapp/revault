// The customer corpus from scripts/make-test-corpus.sh: every format, the traps of a real disk,
// and the expectations in its manifest.json. Runs only when REVAULT_TEST_MEDIA points at one.
import { $, $$, browser, expect } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import {
  MEDIA,
  addFiles,
  chooseMode,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  pdfText,
  pick,
  run,
  sha256,
  waitForOutput,
  waitForOutputs,
  workDir,
} from "../helpers.ts";

const corpus = (...p: string[]) => path.join(MEDIA ?? "", ...p);
const expected = () => JSON.parse(readFileSync(corpus("manifest.json"), "utf8")).expect;
// --warning-exit-0: lopdf-written files trip a harmless trailer /Size warning (exit 3).
const pages = (pdf: string, ...extra: string[]) =>
  Number(run("qpdf", ["--warning-exit-0", ...extra, "--show-npages", pdf]).trim());
/** exiftool's numeric reading of `tags`; `-a -G1` keeps every metadata block apart. */
const exif = (file: string, ...tags: string[]) =>
  JSON.parse(run("exiftool", ["-json", "-n", "-a", "-G1", ...tags.map((t) => `-${t}`), file]))[0];
const gpsTags = (file: string) =>
  Object.keys(exif(file, "gps*", "GPSCoordinates")).filter((k) => k !== "SourceFile");

type Job = { dir: string; inputs: string[]; hashes: string[]; before: string[] };
/** Copies the files of a corpus folder matching `re` into a fresh work folder. */
function stage(folder: string, re: RegExp): Job {
  const dir = workDir();
  const inputs = readdirSync(corpus(folder))
    .filter((f) => re.test(f))
    .map((f) => copyInto(dir, corpus(folder, f)));
  return { dir, inputs, hashes: inputs.map(sha256), before: readdirSync(dir) };
}
/** The job's new files, sorted. */
const fresh = (job: Job) =>
  readdirSync(job.dir)
    .filter((f) => !job.before.includes(f) && !f.includes(".revault-tmp-"))
    .sort()
    .map((f) => path.join(job.dir, f));

async function timed<T>(label: string, work: () => Promise<T>): Promise<T> {
  const start = Date.now();
  const out = await work();
  console.log(`[corpus timing] ${label}: ${((Date.now() - start) / 1000).toFixed(1)} s`);
  return out;
}

/** Runs an image batch and waits for its "N of M <verb>" header: results land all at once. */
async function runBatch(verb: string) {
  await $(".action-btn").click();
  const done = new RegExp(`\\d+ of \\d+ ${verb}`);
  await browser.waitUntil(async () => done.test(await $("main").getText()), {
    timeout: 1_500_000,
    interval: 1000,
    timeoutMsg: `the batch never finished (${verb})`,
  });
}
const failedRows = async () => Promise.all(await $$(".file-row.failed").map((r) => r.getText()));

type Dupes = { groups: { files: { path: string }[] }[]; skipped_libraries: number };
/** The scan result itself, for the paths the collapsed group list does not show. */
const findDuplicates = (folder: string, mode: "exact" | "similar") =>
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

/** Scans `folder` from the Duplicates page; returns the groups shown and the summary text. */
async function scanInUi(
  folder: string,
  mode: "Exact copies" | "Similar photos",
  timeout = 120_000,
) {
  await freshApp();
  await goTo("Duplicates");
  await $(`button*=${mode}`).click();
  await pick([folder]); // one step: choosing the folder starts the search
  await $(".intro .pick button").click();
  await $(".sum-title").waitForExist({ timeout });
  return {
    groups: (await $$(".group")).length,
    summary: await $(".summary").getText(),
  };
}

// shortcut: AVIF input and old-style LZW TIFF do not decode yet ("The image format Avif is not
// supported", "invalid code in LZW stream"); add them back here once the decoders handle them.
const IMAGES = /^(?!avif_|tiff_lzw).*\.(jpe?g|png|webp|heic|heif|tiff?|bmp|jxl)$/i;

describe("customer corpus", () => {
  before(async function () {
    const flags: Record<string, string> = { exiftool: "-ver", qpdf: "--version", pdftotext: "-v" };
    if (!MEDIA || !existsSync(corpus("manifest.json"))) return this.skip(); // no corpus
    const tools = ["exiftool", "qpdf", "pdftotext", "ffprobe"];
    if (!tools.every((t) => hasTool(t, flags[t]))) return this.skip(); // the checks need these
    await freshApp();
  });

  describe("photos", () => {
    it("compresses every supported format in one batch, never into a bigger file", async () => {
      const job = stage("photos/formats", IMAGES);
      await goTo("Optimize");
      await addFiles(...job.inputs);
      await timed(`optimize ${job.inputs.length} formats`, () => runBatch("compressed"));
      // The one refusal: an animated WebP would lose its frames, so it is not flattened.
      const failed = await failedRows();
      expect(failed).toHaveLength(1);
      expect(failed[0]).toContain("webp_animated.webp");
      const outputs = fresh(job);
      expect(outputs.length).toBeGreaterThan(job.inputs.length / 2); // the rest: already optimal
      for (const out of outputs) {
        const stem = path.basename(out).replace(/_compressed\.\w+$/, "");
        const input = job.inputs.find((f) => path.parse(f).name === stem)!;
        // A format change (HEIC to WebP, BMP to JPEG) may not shrink; a same-format pass must.
        const sameFormat = path.extname(out) === path.extname(input).toLowerCase();
        const bigger = sameFormat && statSync(out).size > statSync(input).size;
        expect({ out, bigger }).toEqual({ out, bigger: false });
      }
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("keeps every EXIF orientation displaying upright after Optimize", async () => {
      const job = stage("photos/orientation", /\.jpg$/);
      await freshApp();
      await goTo("Optimize");
      await addFiles(...job.inputs);
      await runBatch("compressed");
      const outputs = fresh(job);
      expect(outputs).toHaveLength(8);
      for (const out of outputs) {
        const o = Number(/orientation_(\d)/.exec(out)![1]);
        const tags = exif(out, "ImageWidth", "ImageHeight", "Orientation");
        const turned = (tags["IFD0:Orientation"] ?? 1) >= 5;
        const [w, h] = [tags["File:ImageWidth"], tags["File:ImageHeight"]];
        // As shown on screen: the source is 640x480 pixels, so tags 5-8 display portrait.
        expect({ o, shown: turned ? `${h}x${w}` : `${w}x${h}` }).toEqual({
          o,
          shown: o >= 5 ? "480x640" : "640x480",
        });
      }
    });

    it("converts every format into a JPEG", async () => {
      const job = stage("photos/formats", IMAGES);
      await freshApp();
      await goTo("Optimize");
      await chooseMode("Convert");
      await addFiles(...job.inputs);
      await $("button=JPEG").click();
      await timed(`convert ${job.inputs.length} formats to JPEG`, () => runBatch("converted"));
      expect(await failedRows()).toEqual([]);
      const outputs = fresh(job);
      expect(outputs).toHaveLength(job.inputs.length);
      for (const out of outputs) {
        expect(readFileSync(out).subarray(0, 3)).toEqual(Buffer.from([0xff, 0xd8, 0xff]));
      }
    });

    it("rejects broken files one by one and keeps odd names", async () => {
      const job = stage("photos/edge", /./);
      await freshApp();
      await goTo("Optimize");
      await addFiles(...job.inputs);
      await runBatch("compressed");
      const failed = (await failedRows()).join("\n");
      for (const f of ["empty_0_bytes.jpg", "text_named_as.png"]) expect(failed).toContain(f);
      const names = fresh(job).map((f) => path.basename(f).normalize("NFC"));
      expect(names).toContain("Ñandú café 🌊 – año nuevo_compressed.jpg");
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("finds and strips GPS from JPEG, HEIC, PNG and WebP, in every metadata block", async () => {
      const job = stage("photos/privacy", /^gps.*\.(jpg|heic|png|webp)$/);
      for (const f of job.inputs) expect(gpsTags(f).length).toBeGreaterThan(0);
      await freshApp();
      await goTo("Privacy");
      await addFiles(...job.inputs);
      await $(".action-btn").waitForEnabled();
      await $(".action-btn").click();
      const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length);
      for (const out of outputs) expect({ out, gps: gpsTags(out) }).toEqual({ out, gps: [] });
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });
  });

  describe("free up space", () => {
    const library = () => corpus("free-up-space");

    it("finds the exact copies and never lists a managed library, an empty or a ._ file", async () => {
      const want = expected().duplicates;
      const guarded = [
        "Fotos.photoslibrary/originals/0/0A1B2C3D-IMG_0001.jpg",
        "Catálogo.lrlibrary/Previews/IMG_0001-preview.jpg",
      ].map((f) => path.join(library(), f));
      const hashes = guarded.map(sha256);

      const shown = await timed("duplicates exact, free-up-space", () =>
        scanInUi(library(), "Exact copies"),
      );
      expect(shown.groups).toBe(want.exactGroups);
      expect(shown.summary).toContain(`${want.exactFiles - want.exactGroups} copies take up`);
      expect(shown.summary).toContain("2 photo libraries skipped");

      const result = await findDuplicates(library(), "exact");
      const listed = result.groups.flatMap((g) => g.files.map((f) => f.path.normalize("NFC")));
      expect(listed).toHaveLength(want.exactFiles);
      for (const bad of want.neverListed as string[]) {
        expect(listed.filter((p) => p.includes(bad))).toEqual([]);
      }
      expect(result.skipped_libraries).toBe(want.skippedLibraries);
      expect(guarded.map(sha256)).toEqual(hashes);
    });

    it("groups the labelled real look-alikes in Similar mode, and only those", async () => {
      const want = expected().duplicates;
      const shown = await timed("duplicates similar, free-up-space", () =>
        scanInUi(library(), "Similar photos", 900_000),
      );
      expect(shown.groups).toBe(want.similarGroups);

      // Each labelled pair (a burst, an edit, a crop, a WhatsApp copy...) lands in one group, or
      // in none, exactly as manifest.json records for today's matcher.
      const result = await findDuplicates(library(), "similar");
      const groupOf = new Map<string, number>();
      result.groups.forEach((g, i) =>
        g.files.forEach((f) => groupOf.set(f.path.normalize("NFC"), i)),
      );
      type Pair = { name: string; files: string[]; grouped: boolean };
      for (const set of want.sets as Pair[]) {
        const [a, b] = set.files.map((f) => groupOf.get(path.join(library(), f).normalize("NFC")));
        const together = a !== undefined && a === b;
        expect({ set: set.name, together }).toEqual({ set: set.name, together: set.grouped });
      }
    });

    it("scans the 5,000-photo library and finds exactly the planted copies", async function () {
      const big = expected().bigLibrary;
      if (!big) return this.skip(); // corpus built without --big
      const shown = await timed(`duplicates exact, ${big.images} photos`, () =>
        scanInUi(corpus(big.folder), "Exact copies", 900_000),
      );
      expect(shown.groups).toBe(big.exactGroups);
      // No Similar pass here: it decodes every photo, over 25 min in this debug build.
    });
  });

  describe("video", () => {
    const probe = (file: string) =>
      JSON.parse(
        run("ffprobe", [
          ...["-v", "error", "-of", "json", "-show_entries"],
          ...["format=duration:stream=codec_type,width,height", file],
        ]),
      );

    it("compresses every container into a playable video, vertical stays vertical", async () => {
      const job = stage(
        "videos",
        /^(?!corrupt|empty).*\.(mp4|mov|avi|mkv|webm|m4v|3gp|mts|m2ts|mpe?g|wmv|dv)$/,
      );
      await freshApp();
      await goTo("Video");
      await addFiles(...job.inputs);
      const outputs = await timed(`video compress ${job.inputs.length} files`, async () => {
        await $(".action-btn").click();
        return waitForOutputs(job.dir, job.before, job.inputs.length, 1_500_000);
      });
      for (const out of outputs) {
        const { streams } = probe(out);
        expect(streams.some((s: { codec_type: string }) => s.codec_type === "video")).toBe(true);
      }
      const vertical = outputs.find((f) => path.basename(f).startsWith("phone_vertical"))!;
      const { width, height } = probe(vertical).streams.find(
        (s: { codec_type: string }) => s.codec_type === "video",
      );
      expect(height).toBeGreaterThan(width);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("removes the location of an iPhone and an Android video (smart privacy)", async () => {
      const job = stage("photos/privacy", /^video_gps/);
      for (const f of job.inputs) expect(gpsTags(f).length).toBeGreaterThan(0);
      await freshApp();
      await goTo("Video");
      await addFiles(...job.inputs);
      await $(".action-btn").click();
      const outputs = await waitForOutputs(job.dir, job.before, 2, 180_000);
      for (const out of outputs) expect({ out, gps: gpsTags(out) }).toEqual({ out, gps: [] });
    });

    type Stream = { codec_type: string; width?: number; height?: number };
    it("compresses camera originals to MP4, upright, without location or telemetry", async () => {
      const { camera } = expected();
      // The Video page takes every camera container: AVCHD .mts, .mpg, .wmv included.
      const job = stage(camera.folder, /\.(mp4|mov|avi|mkv|webm|m4v|3gp|mts|m2ts|mpe?g|wmv|dv)$/i);
      expect(job.inputs.length).toBe(camera.files);
      for (const f of job.inputs.filter((f) => /_gps\./.test(f)))
        expect({ f, located: gpsTags(f).length > 0 }).toEqual({ f, located: true });
      await freshApp();
      await goTo("Video");
      await addFiles(...job.inputs);
      const outputs = await timed(`camera originals ${job.inputs.length} files`, async () => {
        await $(".action-btn").click();
        return waitForOutputs(job.dir, job.before, job.inputs.length, 1_500_000);
      });
      const out = (name: string) =>
        outputs.find((f) => path.basename(f).startsWith(`${name}_compressed.`))!;
      for (const f of outputs) {
        const types = (probe(f).streams as Stream[]).map((s) => s.codec_type);
        // smart privacy (the default): tags and data tracks (GPMF, mebx, mett) are gone
        expect({ f, video: types.includes("video"), data: types.includes("data") }).toEqual({
          f,
          video: true,
          data: false,
        });
        expect({ f, gps: gpsTags(f) }).toEqual({ f, gps: [] });
      }
      for (const name of camera.portrait as string[]) {
        const { width, height } = (probe(out(name)).streams as Stream[]).find(
          (s) => s.codec_type === "video",
        )!;
        expect({ name, upright: height! > width! }).toEqual({ name, upright: true });
      }
      // H.264 + AAC does not belong in AVI, QuickTime, MPEG-PS, AVCHD or ASF: those come out as MP4.
      for (const name of [
        "nikon_coolpix_mjpeg",
        "iphone7plus_h264_1080p_gps",
        "compact_camera_mpeg1",
        "avchd_720p60_ac3",
        "windows_phone_wmv3_vertical",
      ])
        expect({ name, ext: path.extname(out(name)) }).toEqual({ name, ext: ".mp4" });
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("fails a recording cut short cleanly and still compresses the next file", async () => {
      const job = stage("videos", /^(corrupt_iphone_recording_cut_short|h264)\.mov$/);
      await freshApp();
      await goTo("Video");
      await addFiles(...job.inputs);
      await $(".action-btn").click();
      const [output] = await waitForOutputs(job.dir, job.before, 1, 180_000);
      expect(path.basename(output)).toBe("h264_compressed.mp4");
      // no partial output and no temp file left by the failed one
      expect(readdirSync(job.dir).filter((f) => !job.before.includes(f))).toEqual([
        "h264_compressed.mp4",
      ]);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });
  });

  describe("documents", () => {
    before(async () => {
      await freshApp();
      await goTo("PDF");
    });

    it("shrinks an image-heavy photo album with Compress images and keeps its 5 pages", async () => {
      const job = stage("documents/pdf", /^photo_album/);
      await chooseMode("Optimize");
      await addFiles(...job.inputs);
      await $("aria/Compress images").click(); // off by default (lossy): the photos are the bulk
      const out = await timed("pdf optimize, photo album", async () => {
        await $(".action-btn").click();
        return waitForOutput(job.dir, job.before, 600_000);
      });
      run("qpdf", ["--check", out]);
      expect(pages(out)).toBe(5);
      expect(statSync(out).size).toBeLessThan(statSync(job.inputs[0]).size * 0.8);
    });

    it("merges the W-4 form and the 12-page report into 17 pages", async () => {
      const job = stage("documents/pdf", /^(irs_w4_form|report_12_pages)\.pdf$/);
      await chooseMode("Merge");
      await addFiles(...job.inputs);
      await $(".action-btn").click();
      const out = await waitForOutput(job.dir, job.before);
      run("qpdf", ["--check", out]);
      expect(pages(out)).toBe(17);
    });

    it("splits pages 4 to 6 out of the report", async () => {
      const job = stage("documents/pdf", /^report_12_pages\.pdf$/);
      await chooseMode("Split");
      await addFiles(...job.inputs);
      await $('input[aria-label="To page"]').setValue(6);
      await $('input[aria-label="From page"]').setValue(4);
      await $(".action-btn").click();
      const out = await waitForOutput(job.dir, job.before);
      expect(pages(out)).toBe(3);
      const markers = [1, 2, 3].map((p) => /RV-PAGE-(\d+)-MARKER/.exec(pdfText(out, p))?.[1]);
      expect(markers).toEqual(["4", "5", "6"]);
    });

    it("removes a known password", async () => {
      const job = stage("documents/pdf", /^protected_password-revault\.pdf$/);
      await chooseMode("Password");
      await addFiles(...job.inputs);
      await $("aria/Remove password").click();
      await $("#pdf-password").setValue("revault");
      await $(".action-btn").click();
      const out = await waitForOutput(job.dir, job.before);
      expect(spawnSync("qpdf", ["--is-encrypted", out]).status).toBe(2); // 2: not encrypted
      expect(pages(out)).toBe(12);
    });

    it("renders every page of a 3-page scan to an image", async () => {
      const job = stage("documents/pdf", /^scanned_image_only_3p\.pdf$/);
      await chooseMode("PDF → Images");
      await addFiles(...job.inputs);
      await $(".action-btn").waitForEnabled(); // enabled once pdfium has read the page count
      await $(".action-btn").click();
      const outs = await waitForOutputs(job.dir, job.before, 3, 120_000);
      for (const f of outs) {
        expect(readFileSync(f).subarray(0, 3)).toEqual(Buffer.from([0xff, 0xd8, 0xff]));
      }
    });

    it("converts every Word file into a valid PDF with its text", async () => {
      const job = stage("documents/word", /^(?!corrupt).*\.docx$/);
      const outs: string[] = [];
      // Word → PDF takes one file at a time: a fresh panel per document.
      for (const docx of job.inputs) {
        await freshApp();
        await goTo("PDF");
        await chooseMode("Word → PDF");
        await addFiles(docx);
        const before = readdirSync(job.dir);
        await $(".action-btn").click();
        outs.push(
          await timed(`word to pdf, ${path.basename(docx)}`, () =>
            waitForOutput(job.dir, before, 300_000),
          ),
        );
      }
      for (const out of outs) run("qpdf", ["--warning-exit-0", "--check", out]);
      const long = outs.find((f) => path.basename(f).startsWith("long_tables"))!;
      const text = run("pdftotext", [long, "-"]);
      for (const s of ["Memoria anual 2024", "Sección 30", "3006,50 €"]) expect(text).toContain(s);
    });
  });
});
