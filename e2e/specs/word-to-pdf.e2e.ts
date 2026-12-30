import { $, expect } from "@wdio/globals";
import { readdirSync } from "node:fs";
import path from "node:path";
import {
  FIXTURES,
  addFiles,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  pdfMode,
  pdfText,
  run,
  waitForOutput,
  workDir,
} from "../helpers.ts";

describe("word to pdf", () => {
  before(async function () {
    if (!hasTool("qpdf", "--version") || !hasTool("pdftotext", "-v")) return this.skip();
    await freshApp();
    await goTo("PDF");
  });

  it("converts a two-page .docx into a valid PDF with each page's text", async () => {
    const dir = workDir();
    const docx = copyInto(dir, path.join(FIXTURES, "two_pages.docx"));
    const before = readdirSync(dir);

    await pdfMode("wordToPdf");
    await addFiles(docx);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);

    expect(path.basename(output)).toBe("two_pages.pdf");
    run("qpdf", ["--check", output]);
    expect(Number(run("qpdf", ["--show-npages", output]).trim())).toBe(2);
    // The page break in the .docx survives: each paragraph on its own page.
    expect(pdfText(output, 1)).toContain("Copper lantern on page one");
    expect(pdfText(output, 2)).toContain("Quiet harbour on page two");
  });
});
