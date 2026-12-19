import { $, expect } from "@wdio/globals";
import { copyFileSync } from "node:fs";
import path from "node:path";
import {
  MEDIA,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  makeJpeg,
  pick,
  run,
  workDir,
} from "../helpers.ts";

describe("duplicates", () => {
  before(freshApp);

  it("groups an exact copy and a resized near-duplicate in Similar mode", async function () {
    const dir = workDir();
    let base: string;
    if (MEDIA) {
      base = copyInto(dir, path.join(MEDIA, "wikimedia-commons/jeep_neardup_1280.jpg"));
      copyInto(dir, path.join(MEDIA, "wikimedia-commons/jeep_neardup_960.jpg"));
    } else if (hasTool("ffmpeg")) {
      base = makeJpeg(path.join(dir, "base.jpg"));
      run("ffmpeg", [
        "-v",
        "error",
        "-i",
        base,
        "-vf",
        "scale=640:-1",
        "-q:v",
        "4",
        path.join(dir, "near.jpg"),
      ]);
    } else return this.skip(); // needs ffmpeg (or REVAULT_TEST_MEDIA) to make the near-duplicate
    copyFileSync(base, path.join(dir, "exact-copy.jpg"));

    await goTo("Duplicates");
    await $("button*=Similar photos").click();
    // One step: choosing the folder starts the search.
    await pick([dir]);
    await $(".intro .pick button").click();

    // One group, as before the redesign: Similar mode first groups the byte-identical copy
    // (core dedupe, stage 1) and only matches the resized file against photos left ungrouped.
    await expect($(".group .g-count")).toHaveText("2 alike", { wait: 60_000 });
    await expect($(".sum-title")).toHaveText(expect.stringContaining("1 copy takes up"));
  });
});
