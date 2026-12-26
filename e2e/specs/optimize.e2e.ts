import { $, expect } from "@wdio/globals";
import { readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import {
  MEDIA,
  addFiles,
  chooseMode,
  copyInto,
  dimensions,
  freshApp,
  goTo,
  hasTool,
  makeJpeg,
  reload,
  sha256,
  waitForOutput,
  workDir,
} from "../helpers.ts";

describe("optimize", () => {
  before(freshApp);

  it("compresses a JPEG into a smaller copy and leaves the original untouched", async function () {
    const dir = workDir();
    let input: string;
    if (MEDIA) input = copyInto(dir, path.join(MEDIA, "photos/formats/jpeg_phone_samsung_gps.jpg"));
    else if (hasTool("ffmpeg")) input = makeJpeg(path.join(dir, "pattern.jpg"));
    else return this.skip(); // needs ffmpeg (or REVAULT_TEST_MEDIA) to make a compressible input
    const before = readdirSync(dir);
    const originalHash = sha256(input);

    await goTo("Optimize");
    await addFiles(input);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);

    expect(readFileSync(output).subarray(0, 3)).toEqual(Buffer.from([0xff, 0xd8, 0xff]));
    expect(statSync(output).size).toBeLessThan(statSync(input).size);
    expect(sha256(input)).toBe(originalHash);
  });

  describe("convert and resize", () => {
    // ffmpeg makes the 1280x720 input, ffprobe reads the output's pixel size.
    before(function () {
      if (!hasTool("ffmpeg") || !hasTool("ffprobe")) return this.skip();
    });

    it("converts a JPEG into a WebP with the same pixel size", async () => {
      const dir = workDir();
      const input = makeJpeg(path.join(dir, "pattern.jpg"));
      const before = readdirSync(dir);
      const originalHash = sha256(input);

      await goTo("Optimize");
      await chooseMode("Convert");
      await addFiles(input);
      await $("button=WebP").click();
      await $(".action-btn").click();
      const output = await waitForOutput(dir, before);

      const bytes = readFileSync(output);
      expect(bytes.toString("latin1", 0, 4)).toBe("RIFF");
      expect(bytes.toString("latin1", 8, 12)).toBe("WEBP");
      expect(dimensions(output)).toBe("1280,720");
      expect(sha256(input)).toBe(originalHash);
    });

    it("stops a batch on Cancel, keeps the finished photos and leaves nothing else", async () => {
      const dir = workDir();
      const first = makeJpeg(path.join(dir, "0.jpg"));
      const inputs = [first];
      for (let i = 1; i < 60; i++) inputs.push(copyInto(dir, first, `${i}.jpg`));
      const before = readdirSync(dir);

      await reload(); // the files of the tests above are still in the list
      await goTo("Optimize");
      await chooseMode("Convert");
      await addFiles(...inputs);
      // Not AVIF: a cancel lets the photos being encoded finish, and in this unoptimized build that
      // took 40 to 100 s when Cancel came after the first ones were decoded.
      await $("button=WebP").click();
      await $(".action-btn").click();
      const cancel = $(".cancel-btn");
      await cancel.waitForExist();
      await cancel.click();
      await cancel.waitForExist({ timeout: 60_000, reverse: true });

      const rows = await $$(".file-row").map((row) => row.getText());
      const cancelled = rows.filter((text) => text.includes("Cancelled")).length;
      expect(rows).toHaveLength(60);
      expect(cancelled).toBeGreaterThan(0);
      const outputs = readdirSync(dir).filter((name) => !before.includes(name));
      expect(outputs).toHaveLength(60 - cancelled);
      expect(outputs.every((name) => name.endsWith("_converted.webp"))).toBe(true);
    });

    it("resizes a JPEG down to the typed width and height", async () => {
      const dir = workDir();
      const input = makeJpeg(path.join(dir, "pattern.jpg"));
      const before = readdirSync(dir);
      const originalHash = sha256(input);

      await goTo("Optimize");
      await chooseMode("Resize");
      await addFiles(input);
      await $('input[aria-label="Width"]').setValue(640);
      await $('input[aria-label="Height"]').setValue(360);
      await $(".action-btn").click();
      const output = await waitForOutput(dir, before);

      expect(readFileSync(output).subarray(0, 3)).toEqual(Buffer.from([0xff, 0xd8, 0xff]));
      expect(dimensions(output)).toBe("640,360");
      expect(sha256(input)).toBe(originalHash);
    });
  });
});
