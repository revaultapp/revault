import { $, $$, expect } from "@wdio/globals";
import { copyFileSync, readdirSync } from "node:fs";
import path from "node:path";
import {
  FIXTURES,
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
  beforeEach(freshApp);

  it("groups an exact copy and a resized near-duplicate in Similar mode", async function () {
    const dir = workDir();
    let base: string;
    let near: string;
    if (MEDIA) {
      base = copyInto(dir, path.join(MEDIA, "sources/wikimedia/jeep_neardup_1280.jpg"));
      near = copyInto(dir, path.join(MEDIA, "sources/wikimedia/jeep_neardup_960.jpg"));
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
    await $(".action-btn").click();

    // One group with all three: the resized file joins the photo and its byte-identical copy.
    await expect($(".group .head b")).toHaveText("3 alike", { wait: 60_000 });
    await expect($(".panel .words")).toHaveText(expect.stringContaining("in 2 photos"));
    // By the title (the full path): the visible name may be cut short with an ellipsis.
    const names = await $$(".group .tile").map(async (el) =>
      path.basename((await el.getAttribute("title")) ?? ""),
    );
    expect(names.sort()).toEqual(
      [path.basename(base), "exact-copy.jpg", path.basename(near)].sort(),
    );
  });

  it("moves an exact copy to the Trash and keeps one photo", async () => {
    const dir = workDir();
    const photo = copyInto(dir, path.join(FIXTURES, "drone_xmp_gps.jpg"), "revault-e2e.jpg");
    copyInto(dir, photo, "revault-e2e-copy.jpg");

    await goTo("Duplicates");
    await $("button*=Exact copies").click();
    await pick([dir]);
    await $(".action-btn").click();
    await $(".group").waitForExist({ timeout: 60_000 });
    await $(".action-btn").click();
    await $(".confirm-move").click();

    // Finder's permission prompt once left this waiting for ever on macOS, with no error.
    await expect($(".panel .words")).toHaveText(
      expect.stringContaining("free when you empty the Trash"),
      { wait: 30_000 },
    );
    expect(readdirSync(dir)).toHaveLength(1);
  });
});
