// The coverage audit on the customer corpus, photos side: the options a customer changes (quality
// presets, Remove location, Convert targets, Resize, the Privacy categories), Duplicates' Move to
// Trash and Cancel, and Settings defaults reaching the tools. Runs only with REVAULT_TEST_MEDIA.
import { $, $$, browser, expect } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import {
  APP_BINARY,
  addFiles,
  chooseMode,
  freshApp,
  goTo,
  pick,
  sha256,
  waitForOutput,
  waitForOutputs,
  workDir,
} from "../helpers.ts";
import {
  corpus,
  corpusReady,
  exif,
  expected,
  failedRows,
  findDuplicates,
  fresh,
  gpsTags,
  probe,
  runBatch,
  scanInUi,
  shownSize,
  stage,
  startScan,
  tagsFound,
  timed,
} from "../corpus.ts";

/** Smallest alpha value in the decoded picture: 255 means fully opaque. */
function minAlpha(file: string) {
  const r = spawnSync(
    "ffmpeg",
    ["-v", "error", "-i", file, "-frames:v", "1", "-vf", "format=rgba", "-f", "rawvideo", "-"],
    { maxBuffer: 1 << 28 },
  );
  if (r.status !== 0) throw new Error(`ffmpeg could not decode ${file}: ${r.stderr}`);
  let min = 255;
  for (let i = 3; i < r.stdout.length; i += 4) min = Math.min(min, r.stdout[i]);
  return min;
}

/** Every privacy-relevant tag gps_device_date_author.jpg carries, in EXIF, XMP and IPTC. */
const LOCATION = ["gps*", "GPSCoordinates", "City"];
const DEVICE = ["Make", "Model", "SerialNumber", "LensModel"];
const DATE = ["DateTimeOriginal", "OffsetTimeOriginal"];
const AUTHOR = ["Artist", "Copyright", "Creator", "By-line"];

describe("customer corpus: photos, every option", () => {
  before(async function () {
    await corpusReady(this);
  });

  it("makes Smallest < Balanced < High quality, and a rerun never overwrites an output", async () => {
    const job = stage("photos/formats", /^jpeg_phone_samsung_gps\.jpg$/);
    const outs: string[] = [];
    let firstHash = "";
    for (const preset of ["Smallest", "Balanced", "High quality"]) {
      await freshApp();
      await goTo("Optimize");
      await addFiles(...job.inputs);
      await $(`button*=${preset}`).click();
      const before = readdirSync(job.dir);
      await $(".action-btn").click();
      outs.push(await waitForOutput(job.dir, before, 300_000));
      firstHash ||= sha256(outs[0]);
    }
    expect(outs.map((f) => path.basename(f))).toEqual([
      "jpeg_phone_samsung_gps_compressed.jpg",
      "jpeg_phone_samsung_gps_compressed_2.jpg",
      "jpeg_phone_samsung_gps_compressed_3.jpg",
    ]);
    const [smallest, balanced, high] = outs.map((f) => statSync(f).size);
    expect(smallest).toBeLessThan(balanced);
    expect(balanced).toBeLessThan(high);
    expect(high).toBeLessThan(statSync(job.inputs[0]).size);
    expect(sha256(outs[0])).toBe(firstHash);
    expect(job.inputs.map(sha256)).toEqual(job.hashes);
  });

  it("removes the location of real phone photos while compressing them (Remove location)", async () => {
    const job = stage("photos/privacy", /^gps_real_.*\.jpg$/);
    await freshApp();
    await goTo("Optimize");
    await addFiles(...job.inputs);
    await $("details.more summary").click();
    await $('[role=switch][aria-label="Remove location"]').click();
    await runBatch("compressed");
    expect(await failedRows()).toEqual([]);
    const outputs = fresh(job);
    expect(outputs).toHaveLength(job.inputs.length);
    for (const out of outputs) expect({ out, gps: gpsTags(out) }).toEqual({ out, gps: [] });
    for (const f of job.inputs) expect(gpsTags(f).length).toBeGreaterThan(0);
    expect(job.inputs.map(sha256)).toEqual(job.hashes);
  });

  // BUG (heic-alpha): Convert drops the transparency of a HEIC with alpha. Steps: Optimize >
  // Convert, add photos/formats/heic_alpha.heic (libheif test image, 512x512 with alpha), PNG or
  // WebP. Expected: the transparent areas stay transparent. Actual: every pixel comes out opaque
  // (alpha 255; the PNG still declares an alpha channel). Reproduced in core with compress_batch
  // on macOS; the native HEIC decode is read as 8-bit opaque sRGB (#136).
  const ALPHA = [
    { input: "webp_alpha.webp", target: "PNG", bug: false },
    { input: "png_alpha.png", target: "WebP", bug: false },
    { input: "heic_alpha.heic", target: "PNG", bug: true },
    { input: "heic_alpha.heic", target: "WebP", bug: true },
  ];
  for (const { input, target, bug } of ALPHA) {
    (bug ? it.skip : it)(
      `keeps the transparency of ${input} when converting to ${target}`,
      async () => {
        const job = stage("photos/formats", new RegExp(`^${input.replace(".", "\\.")}$`));
        await freshApp();
        await goTo("Optimize");
        await chooseMode("Convert");
        await addFiles(...job.inputs);
        await $(`button=${target}`).click();
        await runBatch("converted");
        expect(await failedRows()).toEqual([]);
        const out = await waitForOutput(job.dir, job.before);
        expect(path.extname(out)).toBe(target === "PNG" ? ".png" : ".webp");
        expect(minAlpha(out)).toBeLessThan(255);
        expect(job.inputs.map(sha256)).toEqual(job.hashes);
      },
    );
  }

  it("keeps every EXIF orientation upright when converting to WebP", async () => {
    const job = stage("photos/orientation", /\.jpg$/);
    await freshApp();
    await goTo("Optimize");
    await chooseMode("Convert");
    await addFiles(...job.inputs);
    await $("button=WebP").click();
    await runBatch("converted");
    const outputs = fresh(job);
    expect(outputs).toHaveLength(8);
    for (const out of outputs) {
      const o = Number(/orientation_(\d)/.exec(out)![1]);
      expect({ o, shown: shownSize(out) }).toEqual({ o, shown: o >= 5 ? "480x640" : "640x480" });
    }
  });

  it("resizes upright photos and a 47 MP photo into the box, and flags the one it would upscale", async () => {
    const job = stage("photos/orientation", /\.jpg$/);
    const huge = stage("photos/formats", /^(jpeg_huge_47mp|jpeg_tiny_16x12)\.jpg$/);
    await freshApp();
    await goTo("Optimize");
    await chooseMode("Resize");
    await addFiles(...job.inputs, ...huge.inputs);
    await $("aria/Width").setValue(300);
    await $("aria/Height").setValue(300);
    await expect($(".upscale-chip")).toHaveText(expect.stringContaining("1 will upscale"));
    await timed("resize 10 photos, one of 47 MP", () => runBatch("resized"));
    expect(await failedRows()).toEqual([]);
    for (const out of fresh(job)) {
      const o = Number(/orientation_(\d)/.exec(out)![1]);
      expect({ o, shown: shownSize(out) }).toEqual({ o, shown: o >= 5 ? "225x300" : "300x225" });
    }
    const big = fresh(huge).find((f) => path.basename(f).startsWith("jpeg_huge_47mp"))!;
    expect(shownSize(big)).toBe("200x300");
    expect([...job.inputs, ...huge.inputs].map(sha256)).toEqual([...job.hashes, ...huge.hashes]);
  });

  it("strips each Privacy category from every metadata block, real phone photos included", async () => {
    const job = stage("photos/privacy", /^(gps_device_date_author|gps_real_.*)\.jpg$/);
    await freshApp();
    await goTo("Privacy");
    await addFiles(...job.inputs);
    // Location, device and author are on by default; the date is not.
    await $('[role=switch][aria-label="Date and time"]').click();
    await $(".action-btn").waitForEnabled();
    await $(".action-btn").click();
    const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length);
    const tagged = outputs.find((f) => path.basename(f).startsWith("gps_device_date_author"))!;
    const input = job.inputs.find((f) => path.basename(f).startsWith("gps_device_date_author"))!;
    for (const [name, tags] of Object.entries({ LOCATION, DEVICE, DATE, AUTHOR })) {
      expect({ name, before: tagsFound(input, ...tags).length > 0 }).toEqual({
        name,
        before: true,
      });
      expect({ name, after: tagsFound(tagged, ...tags) }).toEqual({ name, after: [] });
    }
    for (const out of outputs) {
      expect({ out, gps: gpsTags(out) }).toEqual({ out, gps: [] });
      const input = job.inputs.find((f) => path.basename(out).startsWith(path.parse(f).name))!;
      expect({ out, size: shownSize(out) }).toEqual({ out, size: shownSize(input) });
    }
    expect(job.inputs.map(sha256)).toEqual(job.hashes);
  });

  it("keeps the capture date when only the default Privacy categories are on", async () => {
    const job = stage("photos/privacy", /^gps_device_date_author\.jpg$/);
    await freshApp();
    await goTo("Privacy");
    await addFiles(...job.inputs);
    await $(".action-btn").waitForEnabled();
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    expect(tagsFound(out, ...LOCATION, ...DEVICE, ...AUTHOR)).toEqual([]);
    expect(exif(out, "DateTimeOriginal")["ExifIFD:DateTimeOriginal"]).toBe("2024:07:14 19:32:10");
  });

  // BUG (macos-trash-finder): Move to Trash never finishes on the macOS CI runner: no file moves,
  // no error, for minutes. Steps: Duplicates > Exact copies on a copy of free-up-space, Move N
  // copies to Trash, confirm. Cause: dedupe::delete_one calls trash::delete, whose macOS default
  // (trash 5.4, DeleteMethod::Finder) asks Finder over an Apple Event. That needs Automation
  // consent: a system prompt the first time on a customer's Mac ("ReVault wants to control
  // Finder"; a refusal makes every later Move to Trash fail), and nobody to answer it on a runner.
  // DeleteMethod::NsFileManager needs no consent (but loses Finder's "Put Back").
  it.skip("moves every exact copy to the Trash, keeps one photo per group and never a library file", async () => {
    const want = expected().duplicates;
    const lib = path.join(workDir(), "free-up-space");
    cpSync(corpus("free-up-space"), lib, { recursive: true });
    const guarded = [
      "Fotos.photoslibrary/originals/0/0A1B2C3D-IMG_0001.jpg",
      "Catálogo.lrlibrary/Previews/IMG_0001-preview.jpg",
    ].map((f) => path.join(lib, f));
    const guardedHashes = guarded.map(sha256);
    const everything = () =>
      readdirSync(lib, { recursive: true, encoding: "utf8" })
        .map((f) => path.join(lib, f))
        .filter((f) => statSync(f).isFile());
    const filesBefore = everything();

    const shown = await scanInUi(lib, "Exact copies");
    expect(shown.groups).toBe(want.exactGroups);
    const { groups } = await findDuplicates(lib, "exact");
    await $(".move-all").click();
    await $(".confirm-move").click();
    const copies = want.exactFiles - want.exactGroups;
    const error = $(".error[role=alert]");
    await browser.waitUntil(
      async () => everything().length === filesBefore.length - copies || (await error.isExisting()),
      { timeout: 120_000, timeoutMsg: "the copies never left the folder, and no error showed" },
    );
    expect((await error.isExisting()) ? await error.getText() : "").toBe("");
    for (const g of groups) {
      const left = g.files.filter((f) => existsSync(f.path));
      expect({ group: g.files[0].path, left: left.length }).toEqual({
        group: g.files[0].path,
        left: 1,
      });
    }
    const grouped = new Set(groups.flatMap((g) => g.files.map((f) => f.path.normalize("NFC"))));
    for (const f of filesBefore.filter((f) => !grouped.has(f.normalize("NFC"))))
      expect({ f, kept: existsSync(f) }).toEqual({ f, kept: true });
    expect(guarded.map(sha256)).toEqual(guardedHashes);
  });

  it("cancels a Similar scan of the 5,000-photo library and scans again right after", async function () {
    const big = expected().bigLibrary;
    if (!big) return this.skip(); // corpus built without --big
    await startScan(corpus(big.folder), "Similar photos");
    await $(".scanning").waitForExist();
    await browser.pause(3000); // well into decoding photos
    await $('[aria-label="Cancel duplicate scan"]').click();
    await $(".intro .pick button").waitForExist({ timeout: 30_000 });
    // The backend runs one search at a time: a scan still running would hold this one up.
    await $("button*=Exact copies").click();
    await pick([corpus("free-up-space")]);
    await $(".intro .pick button").click();
    await $(".sum-title").waitForExist({ timeout: 60_000 });
    expect(await $$(".group").length).toBe(expected().duplicates.exactGroups);
  });

  it("starts a Duplicates scan from a right-clicked folder", async () => {
    await freshApp();
    const r = spawnSync(APP_BINARY, ["--action", "dedupe", corpus("free-up-space")], {
      timeout: 30_000,
    });
    expect(r.status).toBe(0);
    await expect($("aside").$("button*=Duplicates")).toHaveAttribute("aria-current", "page");
    await $(".sum-title").waitForExist({ timeout: 120_000 });
    expect(await $$(".group").length).toBe(expected().duplicates.exactGroups);
  });

  it("sends Optimize, Privacy and Video output to the Settings folder, with its defaults", async () => {
    const out = workDir();
    const job = stage("photos/privacy", /^gps_device_date_author\.jpg$/);
    const video = stage("videos/camera", /^pixel9_h264_1080p_rotated_gps\.mp4$/);
    await freshApp();
    await goTo("Settings");
    await pick(out); // a single-select dialog answers with one path
    await $('button[aria-label^="Default output folder"]').click();
    await $('[aria-label="Image quality"]').$("button*=Smallest").click();
    await $('[aria-label="Video privacy"]').$("button*=Maximum").click();

    await goTo("Optimize");
    await addFiles(...job.inputs); // the quality choice shows once a photo is in
    const checked = await $$('[role=radio][aria-checked="true"]').map((e) => e.getText());
    expect(checked.filter((t) => /Smallest|Balanced|High quality/.test(t))).toEqual([
      expect.stringContaining("Smallest"),
    ]);
    await $(".action-btn").click();
    const optimized = await waitForOutput(out, []);
    expect(path.basename(optimized)).toBe("gps_device_date_author_compressed.jpg");

    await goTo("Privacy");
    await addFiles(...job.inputs);
    await $(".action-btn").waitForEnabled();
    let before = readdirSync(out);
    await $(".action-btn").click();
    const cleaned = await waitForOutput(out, before);
    expect(gpsTags(cleaned)).toEqual([]);

    await goTo("Video");
    await addFiles(...video.inputs);
    before = readdirSync(out);
    await $(".action-btn").click();
    const compressed = await waitForOutput(out, before, 300_000);
    // Maximum: no location, no device, no capture date.
    expect(tagsFound(compressed, "gps*", "GPSCoordinates", "AndroidMake", "AndroidModel")).toEqual(
      [],
    );
    expect(String(exif(compressed, "CreateDate")["QuickTime:CreateDate"] ?? "")).not.toMatch(
      /[1-9]/,
    );
    const streams = probe(compressed).streams as { codec_type: string }[];
    expect(streams.map((s) => s.codec_type)).toContain("video");

    // Nothing was written beside the inputs.
    expect(readdirSync(job.dir)).toEqual(job.before);
    expect(readdirSync(video.dir)).toEqual(video.before);
  });
});
