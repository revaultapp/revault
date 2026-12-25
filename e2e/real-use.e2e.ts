// The app used the way a person uses it, in one sitting: FFmpeg and gifski come from the app's own
// download buttons, the photos, videos and PDFs are real ones, and every written file is opened
// with another tool. Driven: Optimize (Compress, Convert, Resize), Privacy, Duplicates (Similar),
// Video (Compress, Trim, Audio, GIF), every PDF mode but Text (OCR), the theme in Settings, and a
// look at each page in both themes. Outside specs/ on purpose, so `pnpm e2e` never runs it: only
// .github/workflows/real-use.yml does, on Linux and Windows, with the files it downloads in
// REVAULT_TEST_MEDIA. Leaves a screenshot of every step and a screen recording in REVAULT_SHOTS.
import { $, $$, browser, expect } from "@wdio/globals";
import { type ChildProcess, spawn } from "node:child_process";
import { mkdirSync, readFileSync, readdirSync, statSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import {
  FIXTURES,
  addFiles,
  chooseMode,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  pdfText,
  pick,
  reload,
  run,
  sha256,
  waitForOutput,
  waitForOutputs,
  workDir,
} from "./helpers.ts";
import {
  type Stream,
  corpus,
  exif,
  failedRows,
  gpsTags,
  pages,
  probe,
  runBatch,
  shownSize,
  tagsFound,
} from "./corpus.ts";

const WINDOWS = process.platform === "win32";
const SHOTS = path.resolve(process.env.REVAULT_SHOTS ?? "screenshots");
/** Where the app installs FFmpeg and gifski (`dirs::data_dir()` in core/src/tools). */
const APP_DATA = path.join(
  WINDOWS ? process.env.APPDATA! : path.join(homedir(), ".local/share"),
  "com.revault.desktop",
);
/** Every sidebar page and a text that only that page shows. */
const PAGES = {
  Home: "Pick a task",
  Optimize: "Drop photos to make them smaller",
  Duplicates: "Choose a folder. We show you the copies",
  Privacy: "Remove location and other hidden details",
  Video: "Drop videos here",
  PDF: "Drop PDFs here",
  Settings: "Default output folder",
};

const JEEP = "wikimedia/jeep_gps_samsung.jpg";
const SUNRISE = "nasa/ksc_sunrise_canon5d4.jpg";
const SCAN_PNG = "wikimedia/looters_scan_page.png";
const SCAN_PDF = "wikimedia/birds_insects_6p_scan.pdf";
const FORM_PDF = "irs/fw4_text_form.pdf";
const FORM_PAGES = 5;
const PIXEL = "pixel9_h264_1080p_rotated_gps.mp4";
const IPHONE = "iphone7plus_h264_1080p_gps.mov";

let shots = 0;
/** What the person sees. On Linux the screen itself: WebKitGTK's own snapshot is drawn apart. */
async function shot(name: string) {
  await browser.pause(1000); // entrance animations
  const file = path.join(SHOTS, `${String(++shots).padStart(2, "0")}-${name}.png`);
  if (WINDOWS) {
    await browser.saveScreenshot(file);
    return;
  }
  // A blank window has one colour, a painted page thousands. The first paint can take seconds.
  await browser.waitUntil(
    () => {
      run("import", ["-window", "root", file]);
      return Number(run("identify", ["-format", "%k", file])) > 1000;
    },
    { timeout: 30_000, interval: 1000, timeoutMsg: `the window stayed blank (${name})` },
  );
}

/** Copies the real files into a fresh folder, as the person's own. */
function own(...files: string[]) {
  const dir = workDir();
  const inputs = files.map((f) => copyInto(dir, corpus(f)));
  return { dir, inputs, before: readdirSync(dir) };
}

/** What the file is by its content, not its name. */
const fileType = (file: string) => exif(file, "FileType")["File:FileType"];
const streams = (file: string) => probe(file).streams as Stream[];
/** How many images a PDF holds, by poppler. */
const images = (pdf: string) => run("pdfimages", ["-list", pdf]).trim().split("\n").length - 2;
const seconds = (file: string) => Number(probe(file).format.duration);
/** The input an output was made from: the tools only add to the name. */
const sourceOf = (out: string, inputs: string[]) =>
  inputs.find((f) => path.basename(out).startsWith(path.parse(f).name))!;

describe("a person's first sitting with ReVault", () => {
  let recorder: ChildProcess | undefined;
  /** Every original handed to the app, and its hash: none may ever change. */
  let originals = new Map<string, string>();
  const use = (...files: string[]) => {
    const job = own(...files);
    for (const f of job.inputs) originals.set(f, sha256(f));
    return job;
  };

  before(async () => {
    mkdirSync(SHOTS, { recursive: true });
    await freshApp();
  });

  beforeEach(() => {
    originals = new Map();
  });

  afterEach(async function () {
    if (this.currentTest?.state === "failed") {
      await shot(`FAILED-${this.currentTest.title.replace(/\W+/g, "-")}`);
    }
    for (const [file, hash] of originals) expect(sha256(file)).toBe(hash);
    await reload(); // the lists empty; settings, theme and history stay
  });

  after(async () => {
    if (!recorder || recorder.exitCode !== null || recorder.signalCode) return; // none, or it died
    const closed = new Promise((done) => recorder!.once("close", done));
    recorder.stdin!.end("q"); // lets ffmpeg write the end of the file
    await closed;
  });

  it("opens on a welcome", async () => {
    await expect($("main")).toHaveText(expect.stringContaining("Your files, lighter and yours"));
    await shot("first-run-home");
  });

  it("installs FFmpeg from the Video page", async () => {
    expect(hasTool("ffmpeg")).toBe(false); // or the app would use that one and never ask
    // From here on the checks (ffprobe) and the recording use what the button installs.
    process.env.PATH = APP_DATA + path.delimiter + process.env.PATH;
    await goTo("Video");
    await $(".btn-download").waitForExist();
    await shot("video-before-ffmpeg");
    await $(".btn-download").click();
    await browser.waitUntil(
      async () =>
        (await $(".drop .pick button").isExisting()) || (await $(".download-error").isExisting()),
      { timeout: 600_000, interval: 1000, timeoutMsg: "the FFmpeg download never finished" },
    );
    if (await $(".download-error").isExisting()) {
      // The page does not say why, so ask the command itself.
      await browser.setTimeout({ script: 600_000 });
      const again = await browser.execute(() =>
        (
          window as unknown as {
            __TAURI_INTERNALS__: { invoke: (cmd: string) => Promise<unknown> };
          }
        ).__TAURI_INTERNALS__
          .invoke("download_ffmpeg")
          .then(
            () => "none, the second try worked",
            (e) => JSON.stringify(e),
          ),
      );
      throw new Error(`FFmpeg did not install. Reason on a second try: ${again}`);
    }

    expect(hasTool("ffmpeg") && hasTool("ffprobe")).toBe(true);
    const screen = WINDOWS
      ? ["-f", "gdigrab", "-framerate", "5", "-i", "desktop"]
      : ["-f", "x11grab", "-framerate", "5", "-i", process.env.DISPLAY!];
    recorder = spawn(
      "ffmpeg",
      [
        ...["-v", "error", "-y", ...screen, "-c:v", "libx264", "-preset", "ultrafast"],
        ...["-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2", "-pix_fmt", "yuv420p"],
        path.join(SHOTS, "recording.mp4"),
      ],
      { stdio: ["pipe", "ignore", "inherit"] },
    );
  });

  it("optimizes real photos", async () => {
    const job = use(
      JEEP,
      SUNRISE,
      SCAN_PNG,
      "real/pets/clyde_the_bulldog.jpg",
      "real/food/brioche_aux_pepites_de_chocolat.jpg",
    );
    await goTo("Optimize");
    await addFiles(...job.inputs);
    await $(".estimate-pct").waitForExist({ timeout: 120_000 });
    await shot("optimize-ready");
    await runBatch("compressed");
    expect(await failedRows()).toEqual([]);
    const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length);
    await shot("optimize-done");
    for (const out of outputs) {
      const input = sourceOf(out, job.inputs);
      expect(path.extname(out)).toBe(path.extname(input));
      expect(shownSize(out)).toBe(shownSize(input));
      expect(statSync(out).size).toBeLessThan(statSync(input).size);
    }
  });

  for (const target of ["WebP", "AVIF"]) {
    it(`converts real photos to ${target}`, async () => {
      const job = use("real/food/roasted_coffee_beans.jpg", SCAN_PNG);
      await goTo("Optimize");
      await chooseMode("Convert");
      await addFiles(...job.inputs);
      await $(`button=${target}`).click();
      await runBatch("converted");
      expect(await failedRows()).toEqual([]);
      const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length);
      await shot(`convert-${target.toLowerCase()}-done`);
      for (const out of outputs) {
        expect(fileType(out)).toBe(target.toUpperCase());
        expect(shownSize(out)).toBe(shownSize(sourceOf(out, job.inputs)));
      }
    });
  }

  it("resizes a real photo to fit a box", async () => {
    const job = use(JEEP); // 3229x2527
    await goTo("Optimize");
    await chooseMode("Resize");
    await addFiles(...job.inputs);
    await $("aria/Width").setValue(1280);
    await $("aria/Height").setValue(1280);
    await runBatch("resized");
    expect(await failedRows()).toEqual([]);
    const out = await waitForOutput(job.dir, job.before);
    await shot("resize-done");
    expect(shownSize(out)).toBe("1280x1002");
  });

  // No HEIC decoder on Linux, and Windows needs Microsoft's extensions, which these machines lack.
  it("says why it cannot open a HEIC photo, and writes nothing", async () => {
    const job = use("libheif/example.heic");
    await goTo("Optimize");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const row = $(".file-row.failed");
    await row.waitForExist({ timeout: 60_000 });
    await shot("heic-refused");
    expect(await row.getText()).toContain(
      WINDOWS
        ? "install HEIF Image Extension and HEVC Video Extensions from the Microsoft Store"
        : "ReVault can't open HEIC or AVIF photos on Linux. Save the photo as JPEG or PNG where it came from, and use that copy",
    );
    expect(readdirSync(job.dir)).toEqual(job.before);
  });

  it("removes the location and the camera from real photos", async () => {
    const job = use(JEEP, SUNRISE);
    expect(gpsTags(job.inputs[0]).length).toBeGreaterThan(0);
    await goTo("Privacy");
    await addFiles(...job.inputs);
    await $(".action-btn").waitForEnabled();
    await shot("privacy-found");
    await $(".action-btn").click();
    const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length);
    await shot("privacy-done");
    for (const out of outputs) {
      const input = sourceOf(out, job.inputs);
      expect(gpsTags(out)).toEqual([]);
      expect(tagsFound(input, "Make", "Model")).not.toEqual([]);
      expect(tagsFound(out, "Make", "Model")).toEqual([]);
      // The date stays unless asked for, and so does the picture.
      expect(exif(out, "DateTimeOriginal")["ExifIFD:DateTimeOriginal"]).toBe(
        exif(input, "DateTimeOriginal")["ExifIFD:DateTimeOriginal"],
      );
      expect(shownSize(out)).toBe(shownSize(input));
    }
  });

  // The four jeeps are one photo, but since #200 the app keeps the full-size one apart from the
  // reductions Wikimedia made of it: in doubt, it does not offer to throw a photo away. If this
  // goes red with "4 alike", the search got better: expect one group again.
  it("finds the copies of a photo and moves them to the trash", async () => {
    const { dir } = own(
      JEEP,
      "wikimedia/jeep_neardup_1280.jpg",
      "wikimedia/jeep_neardup_960.jpg",
      "real/pets/clyde_the_bulldog.jpg",
      "real/food/roasted_coffee_beans.jpg",
    );
    copyInto(dir, corpus(JEEP), "jeep_exact_copy.jpg");
    await goTo("Duplicates");
    await $("button*=Similar photos").click();
    await pick([dir]);
    await $(".intro .pick button").click();
    await expect($(".group .g-count")).toHaveText("2 alike", { wait: 120_000 });
    expect(await $$(".group .g-count").map((g) => g.getText())).toEqual(["2 alike", "2 alike"]);
    await shot("duplicates-found");
    await $(".move-all").click();
    await $(".confirm-move").click();
    await expect($(".done")).toExist({ wait: 60_000 });
    await shot("duplicates-done");

    const left = readdirSync(dir);
    expect(left).toHaveLength(4);
    expect(left).toContain("clyde_the_bulldog.jpg");
    expect(left).toContain("roasted_coffee_beans.jpg");
    // The larger reduction and one of the two full-size photos stay; the others wait in the trash.
    expect(left).toContain("jeep_neardup_1280.jpg");
    const fullSize = ["jeep_gps_samsung", "jeep_exact_copy"];
    const kept = fullSize.find((f) => left.includes(`${f}.jpg`))!;
    const moved = fullSize.find((f) => f !== kept)!;
    expect(sha256(path.join(dir, `${kept}.jpg`))).toBe(sha256(corpus(JEEP)));
    const trash = WINDOWS
      ? run("powershell", [
          "-NoProfile",
          "-Command",
          "(New-Object -ComObject Shell.Application).NameSpace(10).Items() | % Name",
        ])
      : readdirSync(path.join(homedir(), ".local/share/Trash/files")).join();
    for (const f of [moved, "jeep_neardup_960"]) expect(trash).toContain(f);
  });

  it("switches to dark in Settings", async () => {
    await goTo("Settings");
    await $("aria/Dark").click();
    await expect($("html")).toHaveAttribute("data-theme", "dark");
  });

  it("compresses phone and camcorder videos", async () => {
    const job = use(
      PIXEL,
      "pixel_hevc_10bit_hlg_gps.mp4", // HDR
      "panasonic_avchd_interlaced_pgs.mts", // interlaced, Dolby sound
    );
    await goTo("Video");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    await $(".progress-wrap").waitForExist();
    await shot("video-working");
    const outputs = await waitForOutputs(job.dir, job.before, job.inputs.length, 600_000);
    await $(".progress-wrap").waitForExist({ reverse: true });
    await shot("video-done");
    expect(await failedRows()).toEqual([]);
    for (const out of outputs) {
      const input = sourceOf(out, job.inputs);
      expect(streams(out).map((s) => s.codec_name)).toContain("h264");
      expect(streams(out).map((s) => s.codec_type)).toContain("audio");
      expect(Math.abs(seconds(out) - seconds(input))).toBeLessThan(0.5);
      expect(statSync(out).size).toBeLessThan(statSync(input).size);
      expect(gpsTags(out)).toEqual([]);
      run("ffmpeg", ["-v", "error", "-xerror", "-i", out, "-f", "null", "-"]); // plays to the end
    }
  });

  it("trims an iPhone video", async () => {
    const job = use(IPHONE);
    await goTo("Video");
    await chooseMode("Trim");
    await addFiles(...job.inputs);
    await $(".accordion-header").click();
    await $("aria/End second").setValue(2);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("trim-done");
    expect(streams(out).map((s) => s.codec_name)).toContain("h264");
    expect(Math.abs(seconds(out) - 2)).toBeLessThan(0.5);
  });

  it("takes the sound out of a phone video", async () => {
    const job = use(PIXEL);
    await goTo("Video");
    await chooseMode("Audio");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("audio-done");
    expect(streams(out).map((s) => s.codec_type)).toEqual(["audio"]);
    expect(Math.abs(seconds(out) - seconds(job.inputs[0]))).toBeLessThan(0.5);
  });

  it("installs gifski from its button and makes a GIF", async () => {
    const job = use(IPHONE);
    await goTo("Video");
    await chooseMode("GIF");
    await addFiles(...job.inputs);
    await $(".accordion-header").click();
    await $(".gif-gate button").click();
    // Only with gifski installed does the page offer the export.
    await $(".action-btn").waitForExist({ timeout: 180_000 });
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before, 300_000);
    await shot("gif-done");
    expect(readFileSync(out).toString("latin1", 0, 6)).toBe("GIF89a");
    expect(Math.abs(seconds(out) - 3)).toBeLessThan(0.5);
  });

  it("optimizes a scanned PDF", async () => {
    const job = use(SCAN_PDF);
    await goTo("PDF");
    await chooseMode("Optimize");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before, 120_000);
    await shot("pdf-optimize-done");
    expect(pages(out)).toBe(6);
    expect(images(out)).toBe(images(job.inputs[0]));
    expect(statSync(out).size).toBeLessThan(statSync(job.inputs[0]).size);
  });

  it("merges a tax form and a scan", async () => {
    const job = use(FORM_PDF, SCAN_PDF);
    await goTo("PDF");
    await chooseMode("Merge");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before, 120_000);
    await shot("pdf-merge-done");
    expect(pages(out)).toBe(FORM_PAGES + 6);
    expect(pdfText(out, 1)).toBe(pdfText(job.inputs[0], 1));
    expect(images(out)).toBe(images(job.inputs[0]) + images(job.inputs[1]));
  });

  it("splits two pages out of a tax form", async () => {
    const job = use(FORM_PDF);
    await goTo("PDF");
    await chooseMode("Split");
    await addFiles(...job.inputs);
    await $('input[aria-label="To page"]').setValue(3);
    await $('input[aria-label="From page"]').setValue(2);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("pdf-split-done");
    expect(pages(out)).toBe(2);
    expect(pdfText(out, 1)).toBe(pdfText(job.inputs[0], 2));
    expect(pdfText(out, 2)).toBe(pdfText(job.inputs[0], 3));
  });

  it("takes a page out of a tax form", async () => {
    const job = use(FORM_PDF);
    await goTo("PDF");
    await chooseMode("Organize");
    await addFiles(...job.inputs);
    await $("aria/Delete page 3").waitForExist({ timeout: 60_000 }); // the page thumbnails
    await shot("pdf-organize-pages");
    await $("aria/Delete page 3").click();
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("pdf-organize-done");
    expect(pages(out)).toBe(FORM_PAGES - 1);
    expect(pdfText(out, 2)).toBe(pdfText(job.inputs[0], 2));
    expect(pdfText(out, 3)).toBe(pdfText(job.inputs[0], 4));
  });

  it("signs a tax form with a picture of a signature", async () => {
    const job = use(FORM_PDF);
    await goTo("PDF");
    await chooseMode("Sign");
    await addFiles(...job.inputs);
    await $("aria/Import image").click();
    await pick(path.join(FIXTURES, "portrait_orientation6.png"));
    await $("button=Choose image…").click();
    await $(".action-btn").waitForEnabled();
    await shot("pdf-sign-placed");
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("pdf-sign-done");
    expect(pages(out)).toBe(FORM_PAGES);
    expect(pdfText(out, 1)).toBe(pdfText(job.inputs[0], 1));
    expect(images(out)).toBeGreaterThan(images(job.inputs[0]));
  });

  it("locks a tax form with a password", async () => {
    const job = use(FORM_PDF);
    await goTo("PDF");
    await chooseMode("Password");
    await addFiles(...job.inputs);
    await $("#pdf-password").setValue("correct horse");
    await $("#pdf-password-confirm").setValue("correct horse");
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before);
    await shot("pdf-password-done");
    expect(() => pages(out)).toThrow(/password/);
    expect(pages(out, "--password=correct horse")).toBe(FORM_PAGES);
  });

  it("turns the pages of a scan into photos", async () => {
    const job = use(SCAN_PDF);
    await goTo("PDF");
    await chooseMode("PDF → Images");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const outputs = await waitForOutputs(job.dir, job.before, 6, 120_000);
    await shot("pdf-images-done");
    for (const out of outputs) expect(fileType(out)).toBe("JPEG");
    expect(new Set(outputs.map(sha256)).size).toBe(6); // blank pages would all be the same file
  });

  it("puts two photos in a PDF", async () => {
    const job = use(JEEP, "real/food/roasted_coffee_beans.jpg");
    await goTo("PDF");
    await chooseMode("Images → PDF");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before, 120_000);
    await shot("images-to-pdf-done");
    expect(pages(out)).toBe(2);
    expect(images(out)).toBe(2);
  });

  it("turns a Word document into a PDF", async () => {
    const job = use("apache-poi/SampleDoc.docx");
    await goTo("PDF");
    await chooseMode("Word → PDF");
    await addFiles(...job.inputs);
    await $(".action-btn").click();
    const out = await waitForOutput(job.dir, job.before, 120_000);
    await shot("word-to-pdf-done");
    expect(pages(out)).toBe(2);
    expect(pdfText(out, 1)).toContain("This is page 1");
    expect(pdfText(out, 2)).toContain("This is page two");
  });

  for (const theme of ["Light", "Dark"]) {
    it(`shows every page in ${theme}`, async () => {
      await goTo("Settings");
      await $(`aria/${theme}`).click();
      if (theme === "Dark") await expect($("html")).toHaveAttribute("data-theme", "dark");
      else await expect($("html")).not.toHaveAttribute("data-theme");
      for (const [page, text] of Object.entries(PAGES)) {
        await goTo(page);
        await expect($("main")).toHaveText(expect.stringContaining(text));
        await shot(`${theme.toLowerCase()}-${page.toLowerCase()}`);
      }
    });
  }
});
