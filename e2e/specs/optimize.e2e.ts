import { $, expect } from "@wdio/globals";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import {
  MEDIA,
  addFiles,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  makeJpeg,
  waitForOutput,
  workDir,
} from "../helpers.ts";

const sha = (f: string) => createHash("sha256").update(readFileSync(f)).digest("hex");

describe("optimize", () => {
  before(freshApp);

  it("compresses a JPEG into a smaller copy and leaves the original untouched", async function () {
    const dir = workDir();
    let input: string;
    if (MEDIA) input = copyInto(dir, path.join(MEDIA, "wikimedia-commons/jeep_gps_samsung.jpg"));
    else if (hasTool("ffmpeg")) input = makeJpeg(path.join(dir, "pattern.jpg"));
    else return this.skip(); // needs ffmpeg (or REVAULT_TEST_MEDIA) to make a compressible input
    const before = readdirSync(dir);
    const originalHash = sha(input);

    await goTo("Optimize");
    await addFiles(input);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);

    expect(readFileSync(output).subarray(0, 3)).toEqual(Buffer.from([0xff, 0xd8, 0xff]));
    expect(statSync(output).size).toBeLessThan(statSync(input).size);
    expect(sha(input)).toBe(originalHash);
  });
});
