// The coverage audit on the customer corpus, video and documents side: the four video privacy
// modes on camera originals, trim / audio / GIF on real containers, the error paths a customer
// hits (no audio, broken PDFs, a wrong password, a broken .docx) and the PDF modes on a real form.
// Runs only with REVAULT_TEST_MEDIA.
import { $, browser, expect } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import {
  addFiles,
  chooseMode,
  freshApp,
  goTo,
  pdfText,
  pick,
  run,
  sha256,
  copyInto,
  waitForOutput,
  waitForOutputs,
  workDir,
} from "../helpers.ts";
import {
  type Stream,
  corpus,
  corpusReady,
  exif,
  failedRows,
  fresh,
  gpsTags,
  pages,
  probe,
  runBatch,
  stage,
  tagsFound,
  timed,
} from "../corpus.ts";

const DEVICE = ["Make", "Model", "AndroidMake", "AndroidModel"];
const createDate = (f: string) => String(exif(f, "CreateDate")["QuickTime:CreateDate"] ?? "");
const duration = (f: string) => Number(probe(f).format.duration);
const kinds = (f: string) => (probe(f).streams as Stream[]).map((s) => s.codec_type);
/** AcroForm fields of a PDF (qpdf JSON v2). */
const formFields = (pdf: string, ...extra: string[]) =>
  JSON.parse(run("qpdf", ["--warning-exit-0", ...extra, "--json=2", "--json-key=acroform", pdf]))
    .acroform.fields.length;
/** "w x h" page sizes in points, by pdfinfo. */
const pageSizes = (pdf: string) =>
  [...run("pdfinfo", ["-f", "1", "-l", "99", pdf]).matchAll(/size:\s+([\d.]+) x ([\d.]+)/g)].map(
    (m) => [Number(m[1]), Number(m[2])],
  );

/** Opens the Video page in `mode` (fresh app, settings accordion open) with `files` added. */
async function video(mode: string, ...files: string[]) {
  await freshApp();
  await goTo("Video");
  await chooseMode(mode);
  await addFiles(...files);
  await $(".accordion-header").click();
}

describe("customer corpus: video and documents, every option", () => {
  before(async function () {
    await corpusReady(this);
  });

  describe("video", () => {
    // BUG (video-privacy-keep): "No changes" and "Location only" lose what they promise to keep.
    // Steps: Video > Compress, add videos/camera/iphone7plus_h264_1080p_gps.mov and
    // pixel9_h264_1080p_rotated_gps.mp4, Settings > privacy "No changes" (or "Location only"),
    // Compress. Expected (the mode hints): "No changes" keeps location, camera and capture date;
    // "Location only" keeps camera and date. Actual: both outputs lose the capture date (QuickTime
    // CreateDate 0, ffmpeg does not carry creation_time over), the camera tags (Apple and Android
    // Keys are dropped by the MP4 muxer without -movflags use_metadata_tags), and with "No changes"
    // the iPhone's Keys location too. "Recommended" and "Maximum" are right.
    const MODES = [
      { label: "No changes", location: true, device: true, date: true, bug: true },
      { label: "Location only", location: false, device: true, date: true, bug: true },
      { label: "Recommended", location: false, device: false, date: true, bug: false },
      { label: "Maximum", location: false, device: false, date: false, bug: false },
    ];
    for (const { bug, ...mode } of MODES) {
      (bug ? it.skip : it)(
        `applies the "${mode.label}" privacy mode to a Pixel and an iPhone original`,
        async () => {
          const job = stage(
            "videos/camera",
            /^(pixel9_h264_1080p_rotated_gps\.mp4|iphone7plus_h264_1080p_gps\.mov)$/,
          );
          await video("Compress", ...job.inputs);
          await $('[aria-label="Privacy mode"]').$(`button*=${mode.label}`).click();
          await $(".action-btn").click();
          for (const out of await waitForOutputs(job.dir, job.before, 2, 600_000)) {
            const input = job.inputs.find((f) =>
              path.basename(out).startsWith(path.parse(f).name),
            )!;
            expect(kinds(out)).toContain("video");
            const got = {
              out: path.basename(out),
              location: gpsTags(out).length > 0,
              device: tagsFound(out, ...DEVICE).length > 0,
              date: /[1-9]/.test(createDate(out)) && createDate(out) === createDate(input),
            };
            const { label: _, ...want } = mode;
            expect(got).toEqual({ out: path.basename(out), ...want });
          }
          expect(job.inputs.map(sha256)).toEqual(job.hashes);
        },
      );
    }

    it("compresses and trims a Matroska with two audio tracks and subtitles, losing none", async () => {
      const job = stage("videos", /^mkv_two_audio_subtitles\.mkv$/);
      await video("Compress", ...job.inputs);
      await $(".action-btn").click();
      const compressed = await waitForOutput(job.dir, job.before, 300_000);
      expect(kinds(compressed).filter((k) => k === "audio")).toHaveLength(2);

      await video("Trim", ...job.inputs);
      await $("aria/Start second").setValue(1);
      await $("aria/End second").setValue(4);
      const before = readdirSync(job.dir);
      await $(".action-btn").click();
      const trimmed = await waitForOutput(job.dir, before);
      expect(kinds(trimmed).sort()).toEqual(["audio", "audio", "subtitle", "video"]);
      // A lossless trim starts on the keyframe before 1 s, so the picture runs up to ~1 s
      // longer than asked. (The container reports ~5 s: the last subtitle cue keeps its end.)
      const videoSeconds = run("ffprobe", [
        ...["-v", "error", "-select_streams", "v:0", "-show_entries", "stream_tags=DURATION"],
        ...["-of", "csv=p=0", trimmed],
      ])
        .trim()
        .split(":")
        .reduce((acc, part) => acc * 60 + Number(part), 0);
      expect(videoSeconds).toBeGreaterThan(2.9);
      expect(videoSeconds).toBeLessThan(4.5);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("extracts the sound of every kind of video, a damaged one included", async () => {
      const files = [
        ["videos", "vp9_opus.webm"],
        ["videos", "h264_opus.mkv"],
        ["videos", "mpeg4_mp3.avi"],
        ["videos", "h263_old_phone.3gp"],
        ["videos", "corrupt_gopro_damaged_middle.mp4"],
        ["videos/camera", "canon_powershot_h264_lpcm.mov"],
        ["videos/camera", "old_android_h263_amr_97s.3gp"],
        ["videos/camera", "gopro_hero5_gpmf_gps.mp4"],
      ];
      const results: { file: string; ok: boolean; seconds?: number; error?: string }[] = [];
      for (const [folder, name] of files) {
        const job = stage(folder, new RegExp(`^${name.replace(".", "\\.")}$`));
        await video("Audio", ...job.inputs);
        await $(".action-btn").click();
        const error = $(".gif-error-card[role=alert]");
        await browser.waitUntil(async () => fresh(job).length > 0 || (await error.isExisting()), {
          timeout: 300_000,
          timeoutMsg: `audio extract of ${name} never ended`,
        });
        if (await error.isExisting()) {
          results.push({ file: name, ok: false, error: await error.getText() });
          continue;
        }
        const out = await waitForOutput(job.dir, job.before);
        const input = duration(job.inputs[0]);
        expect({ name, audioOnly: kinds(out).every((k) => k === "audio") }).toEqual({
          name,
          audioOnly: true,
        });
        // The whole soundtrack: within half a second of the video.
        const close = Math.abs(duration(out) - input) < 0.5;
        results.push({ file: name, ok: close, seconds: duration(out) });
        expect(job.inputs.map(sha256)).toEqual(job.hashes);
      }
      expect(results.filter((r) => !r.ok)).toEqual([]);
    });

    it("says a video has no sound instead of writing an empty file", async () => {
      const job = stage("videos", /^no_audio\.mp4$/);
      await video("Audio", ...job.inputs);
      await $(".action-btn").click();
      const error = $(".gif-error-card[role=alert]");
      await error.waitForExist({ timeout: 60_000 });
      expect((await error.getText()).toLowerCase()).toMatch(/audio|sound/);
      expect(readdirSync(job.dir)).toEqual(job.before);
    });

    it("exports a vertical 60 fps phone clip and a damaged GoPro clip as GIFs", async function () {
      if (!process.env.REVAULT_GIFSKI_PATH) return this.skip(); // the pinned gifski
      for (const name of ["fps60_720p.mp4", "corrupt_gopro_damaged_middle.mp4"]) {
        const job = stage("videos", new RegExp(`^${name.replace(".", "\\.")}$`));
        await video("GIF", ...job.inputs);
        await $(".action-btn").click();
        const out = await timed(`gif, ${name}`, () => waitForOutput(job.dir, job.before, 300_000));
        expect(readFileSync(out).toString("latin1", 0, 6)).toBe("GIF89a");
        expect(Math.abs(duration(out) - 3)).toBeLessThan(0.5);
        const { width, height } = (probe(out).streams as Stream[])[0];
        expect({ name, vertical: height! > width! }).toEqual({
          name,
          vertical: name.startsWith("fps60"), // 720x1280 phone footage; the GoPro is landscape
        });
        expect(job.inputs.map(sha256)).toEqual(job.hashes);
      }
    });
  });

  describe("documents", () => {
    it("optimizes every readable real PDF: valid, same pages, the W-4 keeps its form", async () => {
      const job = stage("documents/pdf", /^(?!corrupt|encrypted|protected).*\.pdf$/);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Optimize");
      await addFiles(...job.inputs);
      await timed(`pdf optimize ${job.inputs.length} files`, () => runBatch("processed"));
      const failed = await failedRows();
      expect(failed).toHaveLength(1); // a JPEG named .pdf
      expect(failed[0]).toContain("photo_named_as.pdf");
      const outputs = fresh(job);
      expect(outputs).toHaveLength(job.inputs.length - 1);
      for (const out of outputs) {
        const input = job.inputs.find((f) => path.basename(out).startsWith(path.parse(f).name))!;
        run("qpdf", ["--warning-exit-0", "--check", out]);
        expect({ out, pages: pages(out) }).toEqual({ out, pages: pages(input) });
      }
      const w4 = outputs.find((f) => path.basename(f).startsWith("irs_w4_form"))!;
      expect(formFields(w4)).toBe(48);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    // BUG (pdf-optimize-broken-output): PDF > Optimize reports success for a truncated PDF and for
    // password-protected PDFs, and writes an unreadable file. Steps: PDF > Optimize, add
    // documents/pdf/corrupt_truncated.pdf, encrypted_aes256_password-view.pdf,
    // protected_password-revault.pdf, encrypted_rc4_40bit_legacy.pdf, Optimize. Expected: each fails
    // on its own row with a clear message ("damaged" / "password-protected"), nothing written.
    // Actual: "4 of 4 processed", a "_private.pdf" of 745 to 2,256 bytes each ("95 % smaller") that
    // qpdf cannot open (no /Root; with the right password neither). Reproduced in core with
    // pdf::optimize::process_batch. A user who trusts the result and deletes the original loses it.
    it.skip("fails a damaged or password-protected PDF on its own row and writes nothing", async () => {
      const job = stage("documents/pdf", /^(corrupt|encrypted|protected).*\.pdf$/);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Optimize");
      await addFiles(...job.inputs);
      await runBatch("processed");
      expect(await failedRows()).toHaveLength(job.inputs.length);
      expect(fresh(job)).toEqual([]);
    });

    it("refuses a wrong password clearly, then unlocks with the right one", async () => {
      const job = stage("documents/pdf", /^encrypted_aes256_password-view\.pdf$/);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Password");
      await addFiles(...job.inputs);
      await $("aria/Remove password").click();
      await $("#pdf-password").setValue("not-the-password");
      await $(".action-btn").click();
      await $(".error-card").waitForExist({ timeout: 30_000 });
      expect((await $(".error-card").getText()).toLowerCase()).toContain("password");
      expect(readdirSync(job.dir)).toEqual(job.before);

      await $("#pdf-password").setValue("view");
      await $(".action-btn").click();
      const out = await waitForOutput(job.dir, job.before);
      expect(spawnSync("qpdf", ["--is-encrypted", out]).status).toBe(2); // 2: not encrypted
      expect(pages(out)).toBe(30);
    });

    it("organizes and signs the real W-4 form, keeping its fields", async () => {
      const job = stage("documents/pdf", /^irs_w4_form\.pdf$/);
      const signature = stage("photos/formats", /^png_alpha\.png$/).inputs[0];
      const w4 = job.inputs[0];
      await freshApp();
      await goTo("PDF");

      await chooseMode("Organize");
      await addFiles(w4);
      await $("aria/Delete page 2").click();
      let before = readdirSync(job.dir);
      await $(".action-btn").click();
      const organized = await waitForOutput(job.dir, before, 120_000);
      expect(pages(organized)).toBe(4);
      expect(pdfText(organized, 2)).toBe(pdfText(w4, 3));

      await freshApp();
      await goTo("PDF");
      await chooseMode("Sign");
      await addFiles(w4);
      await $("aria/Import image").click();
      await pick(signature);
      await $("button=Choose image…").click();
      await $(".action-btn").waitForEnabled();
      before = readdirSync(job.dir);
      await $(".action-btn").click();
      const signed = await waitForOutput(job.dir, before, 120_000);
      run("qpdf", ["--warning-exit-0", "--check", signed]);
      expect(pages(signed)).toBe(5);
      expect(formFields(signed)).toBe(48);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    // BUG (pdf-protect-w4): adding a password to the real IRS W-4 fails. Steps: PDF > Password,
    // add documents/pdf/irs_w4_form.pdf (5 pages, 48 form fields, object streams), type and confirm
    // a password, Protect. Expected: an AES-256 "_protected.pdf" that opens with the password, 5
    // pages, 48 fields. Actual: "Protecting this PDF failed a safety check — nothing was written"
    // (pdf::protect::protect_pdf's re-open check). Protect works on the generated fixtures.
    it.skip("password-protects the real W-4 form, keeping its fields", async () => {
      const job = stage("documents/pdf", /^irs_w4_form\.pdf$/);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Password");
      await addFiles(job.inputs[0]);
      await $("#pdf-password").setValue("e2e-secret");
      await $("#pdf-password-confirm").setValue("e2e-secret");
      await $(".action-btn").click();
      const locked = await waitForOutput(job.dir, job.before);
      expect(spawnSync("qpdf", ["--requires-password", locked]).status).toBe(0);
      expect(pages(locked, "--password=e2e-secret")).toBe(5);
      expect(formFields(locked, "--password=e2e-secret")).toBe(48);
      expect(job.inputs.map(sha256)).toEqual(job.hashes);
    });

    it("builds a PDF from an iPhone HEIC, a rotated JPEG, a PNG and a WebP, each page upright", async () => {
      const dir = workDir();
      const inputs = [
        "photos/formats/heic_iphone_like.heic",
        "photos/orientation/orientation_6.jpg",
        "photos/formats/png_alpha.png",
        "photos/formats/webp_lossy_altvater.webp",
      ].map((f) => copyInto(dir, corpus(f)));
      const before = readdirSync(dir);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Images → PDF");
      await addFiles(...inputs);
      await $('[aria-label="Page size"]').$("button*=Fit image").click();
      await $(".action-btn").click();
      const out = await waitForOutput(dir, before);
      run("qpdf", ["--warning-exit-0", "--check", out]);
      const sizes = pageSizes(out);
      expect(sizes).toHaveLength(4);
      const portrait = sizes.map(([w, h]) => h > w);
      // HEIC 2688x4032 and orientation 6 display portrait; the PNG (1200x800) is landscape.
      expect(portrait.slice(0, 3)).toEqual([true, true, false]);
    });

    it("fails a broken .docx with a clear message and writes nothing", async () => {
      const job = stage("documents/word", /^corrupt\.docx$/);
      await freshApp();
      await goTo("PDF");
      await chooseMode("Word → PDF");
      await addFiles(...job.inputs);
      await $(".action-btn").click();
      await $(".error-card").waitForExist({ timeout: 60_000 });
      expect((await $(".error-card").getText()).length).toBeGreaterThan(10);
      expect(readdirSync(job.dir)).toEqual(job.before);
    });
  });

  // Last: without a Cancel, the compression it starts runs on in the background.
  // BUG (video-cancel-hidden): a running Video job cannot be cancelled. Steps: Video > Compress
  // (or Audio, or GIF), add a long video, start. Expected: the Cancel the page wires up
  // (video.compressCancel, audioExtractCancel, gifExportCancel) is on screen. Actual: while a job
  // runs ToolShell shows only the progress ring (`{:else if isProcessing}` in
  // src/lib/ui/ToolShell.svelte), so the action button that turns into Cancel never renders.
  describe("video cancel", () => {
    it.skip("offers Cancel while a video compresses, and a cancelled job leaves nothing behind", async () => {
      const job = stage("videos/real", /^nasa_vertical_artemis_avatar\.mp4$/);
      await video("Compress", ...job.inputs);
      await $(".action-btn").click();
      await $(".progress-wrap").waitForExist({ timeout: 30_000 });
      const cancel = $("main").$("button*=Cancel");
      expect(await cancel.isExisting()).toBe(true);
      await cancel.click();
      await browser.pause(5000);
      expect(readdirSync(job.dir)).toEqual(job.before);
    });
  });
});
