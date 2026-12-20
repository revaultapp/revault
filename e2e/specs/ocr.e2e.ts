import { $, browser, expect } from "@wdio/globals";
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import {
  FIXTURES,
  MEDIA,
  addFiles,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  pdfText,
  run,
  waitForOutput,
  workDir,
} from "../helpers.ts";

const PAGE = path.join(FIXTURES, "ocr_page.jpg");
// Lines of ocr_page.txt (the reference reading) that need the full Latin set right.
const MUST_READ = ["«El Pañuelo»", "1.284,50 €", "Größe der Bäume", "coração"];

describe("ocr", () => {
  before(async function () {
    if (!hasTool("qpdf", "--version") || !hasTool("pdftotext", "-v")) return this.skip();
    await freshApp();
    await goTo("PDF");
    await $("aria/Text (OCR)").click();
    // Without the models (~31 MB) the gate offers the download: take it, like a first-time
    // user. CI caches the app's models folder, so this runs only when the pinned models change.
    const ready = $(".drop .pick button");
    const download = $(".btn-download");
    await browser.waitUntil(
      async () => (await ready.isExisting()) || (await download.isExisting()),
    );
    if (await download.isExisting()) await download.click();
    await ready.waitForExist({ timeout: 300_000, timeoutMsg: "OCR models did not install" });
  });

  it("reads the text of an image and saves it as .txt", async () => {
    const dir = workDir();
    const image = copyInto(dir, PAGE);
    const before = readdirSync(dir);

    await addFiles(image);
    await $(".action-btn").click(); // Recognize text
    const box = $("aria/Recognized text");
    await box.waitForExist({ timeout: 120_000 });
    const text = await box.getValue();
    expect(text.split("\n")).toHaveLength(7);
    for (const s of MUST_READ) expect(text).toContain(s);

    await $("button=Save as .txt").click();
    const saved = await waitForOutput(dir, before);
    expect(path.basename(saved)).toBe("ocr_page.txt");
    expect(readFileSync(saved, "utf8")).toBe(text);
    await $("button*=Clear").click();
  });

  it("makes a scanned PDF searchable", async () => {
    const dir = workDir();
    const image = copyInto(dir, PAGE, "scan.jpg");

    // The scan, made the way a user would: Images → PDF. It has no text yet.
    let before = readdirSync(dir);
    await $("aria/Images → PDF").click();
    await addFiles(image);
    await $(".action-btn").click();
    const scan = await waitForOutput(dir, before);
    expect(pdfText(scan, 1).trim()).toBe("");

    before = readdirSync(dir);
    await $("aria/Text (OCR)").click();
    await addFiles(scan);
    await $(".action-btn").click(); // Make searchable
    const output = await waitForOutput(dir, before, 120_000);

    expect(path.basename(output)).toBe(`${path.basename(scan, ".pdf")}_searchable.pdf`);
    run("qpdf", ["--check", output]);
    expect(Number(run("qpdf", ["--show-npages", output]).trim())).toBe(1);
    // The invisible text layer is what a viewer's search and copy read.
    const text = pdfText(output, 1);
    for (const s of MUST_READ) expect(text).toContain(s);
  });

  it("makes a real image-only book scan searchable", async function () {
    if (!MEDIA) return this.skip(); // the corpus from scripts/make-test-corpus.sh
    const dir = workDir();
    const scan = copyInto(dir, path.join(MEDIA, "documents/pdf/scanned_image_only_1p.pdf"));
    const before = readdirSync(dir);
    expect(pdfText(scan, 1).trim()).toBe("");

    // The previous test leaves its PDF in the panel: start fresh (the models stay installed).
    await freshApp();
    await goTo("PDF");
    await $("aria/Text (OCR)").click();
    await $(".drop .pick button").waitForExist({ timeout: 60_000 });
    await addFiles(scan);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before, 120_000);

    run("qpdf", ["--check", output]);
    // Huckleberry Finn, chapter III, a 19th-century print scan.
    const text = pdfText(output, 1);
    for (const s of ["Miss Watson", "hooks", "widow"]) expect(text).toContain(s);
  });
});
