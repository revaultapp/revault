import { $, $$, expect } from "@wdio/globals";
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
    let near: string;
    if (MEDIA) {
      base = copyInto(dir, path.join(MEDIA, "wikimedia-commons/jeep_neardup_1280.jpg"));
      near = copyInto(dir, path.join(MEDIA, "wikimedia-commons/jeep_neardup_960.jpg"));
    } else if (hasTool("ffmpeg")) {
      near = path.join(dir, "near.jpg");
      base = makeJpeg(path.join(dir, "base.jpg"));
      run("ffmpeg", ["-v", "error", "-i", base, "-vf", "scale=640:-1", "-q:v", "4", near]);
    } else return this.skip(); // needs ffmpeg (or REVAULT_TEST_MEDIA) to make the near-duplicate
    copyFileSync(base, path.join(dir, "exact-copy.jpg"));

    await goTo("Duplicates");
    await $("button*=Similar photos").click();
    // One step: choosing the folder starts the search.
    await pick([dir]);
    await $(".intro .pick button").click();

    // One group with all three: the resized file joins the photo and its byte-identical copy.
    await expect($(".group .g-count")).toHaveText("3 alike", { wait: 60_000 });
    await expect($(".sum-title")).toHaveText(expect.stringContaining("2 copies take up"));
    // By the title (the full path): the visible name may be cut short with an ellipsis.
    const names = await $$(".group .name").map(async (el) =>
      path.basename((await el.getAttribute("title")) ?? ""),
    );
    expect(names.sort()).toEqual(
      [path.basename(base), "exact-copy.jpg", path.basename(near)].sort(),
    );
  });
});
