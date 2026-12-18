import { $, expect } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import path from "node:path";
import {
  FIXTURES,
  addFiles,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  pick,
  run,
  waitForOutput,
  workDir,
} from "../helpers.ts";

const THREE_PAGES = path.join(FIXTURES, "three_pages.pdf");
const pages = (pdf: string, ...extra: string[]) =>
  Number(run("qpdf", [...extra, "--show-npages", pdf]).trim());

/** Fresh folder holding a copy of the 3-page fixture; returns [dir, pdf, files before the job]. */
function setup(): [string, string, string[]] {
  const dir = workDir();
  const pdf = copyInto(dir, THREE_PAGES);
  return [dir, pdf, readdirSync(dir)];
}

describe("pdf", () => {
  before(async function () {
    if (!hasTool("qpdf", "--version")) return this.skip(); // qpdf checks every output
    await freshApp();
    await goTo("PDF");
  });

  it("merges two PDFs into one with every page", async () => {
    const [dir, pdf] = setup();
    const second = copyInto(dir, THREE_PAGES, "second.pdf");
    const before = readdirSync(dir);
    await $("aria/Merge").click();
    await addFiles(pdf, second);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);
    run("qpdf", ["--check", output]);
    expect(pages(output)).toBe(6);
  });

  it("organizes a PDF: deleting a page saves a shorter copy", async () => {
    const [dir, pdf, before] = setup();
    await $("aria/Organize").click();
    await addFiles(pdf);
    await $("aria/Delete page 3").click();
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);
    run("qpdf", ["--check", output]);
    expect(pages(output)).toBe(2);
    expect(pages(pdf)).toBe(3);
  });

  it("signs a PDF with an imported signature image", async () => {
    const [dir, pdf, before] = setup();
    const signature = path.join(FIXTURES, "portrait_orientation6.png");
    await $("aria/Sign").click();
    await addFiles(pdf);
    await $("aria/Import image").click();
    await pick(signature); // a single-select dialog answers with one path
    await $("button=Choose image…").click();
    await $(".action-btn").waitForEnabled();
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);
    run("qpdf", ["--check", output]);
    expect(pages(output)).toBe(3);
  });

  it("protects a PDF with a password", async () => {
    const [dir, pdf, before] = setup();
    await $("aria/Password").click();
    await addFiles(pdf);
    await $("#pdf-password").setValue("e2e-secret");
    await $("#pdf-password-confirm").setValue("e2e-secret");
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);
    // Exit 0: opening the file needs a password.
    expect(spawnSync("qpdf", ["--requires-password", output]).status).toBe(0);
    expect(pages(output, "--password=e2e-secret")).toBe(3);
  });
});
