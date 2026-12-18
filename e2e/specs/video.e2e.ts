import { $, expect } from "@wdio/globals";
import { readdirSync, statSync } from "node:fs";
import path from "node:path";
import { addFiles, freshApp, goTo, hasTool, run, waitForOutput, workDir } from "../helpers.ts";

describe("video", () => {
  before(freshApp);

  it("compresses a clip into a smaller, playable H.264 copy", async function () {
    // The app runs ffmpeg too (a downloaded sidecar or the one on PATH).
    if (!hasTool("ffmpeg") || !hasTool("ffprobe")) return this.skip(); // ffmpeg/ffprobe not installed
    const dir = workDir();
    const input = path.join(dir, "clip.mp4");
    run("ffmpeg", [
      ...["-v", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30"],
      ...["-f", "lavfi", "-i", "sine=frequency=440", "-t", "5"],
      ...["-c:v", "libx264", "-crf", "10", "-pix_fmt", "yuv420p", "-c:a", "aac", input],
    ]);
    const before = readdirSync(dir);

    await goTo("Video");
    await addFiles(input);
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before, 120_000);

    const probe = JSON.parse(
      run("ffprobe", [
        ...["-v", "error", "-of", "json"],
        ...["-show_entries", "format=duration:stream=codec_type,codec_name", output],
      ]),
    );
    expect(probe.streams).toContainEqual({ codec_type: "video", codec_name: "h264" });
    expect(Math.abs(Number(probe.format.duration) - 5)).toBeLessThan(0.5);
    expect(statSync(output).size).toBeLessThan(statSync(input).size);
  });
});
