import { $, expect } from "@wdio/globals";
import { readFileSync, readdirSync, statSync } from "node:fs";
import path from "node:path";
import {
  addFiles,
  chooseMode,
  copyInto,
  dimensions,
  freshApp,
  goTo,
  hasTool,
  run,
  sha256,
  waitForOutput,
  workDir,
} from "../helpers.ts";

const probe = (file: string) =>
  JSON.parse(
    run("ffprobe", [
      ...["-v", "error", "-of", "json"],
      ...["-show_entries", "format=duration:stream=codec_type,codec_name", file],
    ]),
  );
const duration = (file: string) => Number(probe(file).format.duration);

describe("video", () => {
  let clip = "";
  let job: { dir: string; input: string; before: string[]; hash: string };

  before(function () {
    // The app runs ffmpeg too (a downloaded sidecar or the one on PATH).
    if (!hasTool("ffmpeg") || !hasTool("ffprobe")) return this.skip(); // ffmpeg/ffprobe not installed
    clip = path.join(workDir(), "clip.mp4");
    run("ffmpeg", [
      ...["-v", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30"],
      ...["-f", "lavfi", "-i", "sine=frequency=440", "-t", "5"],
      ...["-c:v", "libx264", "-crf", "10", "-pix_fmt", "yuv420p", "-c:a", "aac", clip],
    ]);
  });

  // Each test gets a fresh app (default mode and settings) and its own copy of the clip.
  beforeEach(async () => {
    await freshApp();
    await goTo("Video");
    const dir = workDir();
    const input = copyInto(dir, clip);
    job = { dir, input, before: readdirSync(dir), hash: sha256(input) };
  });

  afterEach(() => {
    expect(sha256(job.input)).toBe(job.hash);
  });

  it("compresses a clip into a smaller, playable H.264 copy", async () => {
    await addFiles(job.input);
    await $(".action-btn").click();
    const output = await waitForOutput(job.dir, job.before, 120_000);

    expect(probe(output).streams).toContainEqual({ codec_type: "video", codec_name: "h264" });
    expect(Math.abs(duration(output) - 5)).toBeLessThan(0.5);
    expect(statSync(output).size).toBeLessThan(statSync(job.input).size);
  });

  it("trims a clip to the typed range", async () => {
    await chooseMode("Trim");
    await addFiles(job.input);
    await $(".accordion-header").click();
    await $("aria/End second").setValue(2);
    await $(".action-btn").click();
    const output = await waitForOutput(job.dir, job.before);

    expect(probe(output).streams).toContainEqual({ codec_type: "video", codec_name: "h264" });
    expect(Math.abs(duration(output) - 2)).toBeLessThan(0.5);
  });

  it("extracts the audio track into an audio-only file", async () => {
    await chooseMode("Audio");
    await addFiles(job.input);
    await $(".action-btn").click();
    const output = await waitForOutput(job.dir, job.before);

    const { streams } = probe(output);
    expect(streams.length).toBeGreaterThan(0);
    expect(streams.every((s: { codec_type: string }) => s.codec_type === "audio")).toBe(true);
    expect(Math.abs(duration(output) - 5)).toBeLessThan(0.5);
  });

  it("exports the default 3-second fragment as an animated GIF", async function () {
    // The app runs the pinned gifski only; CI fetches it, locally point this at one.
    if (!process.env.REVAULT_GIFSKI_PATH) return this.skip();
    await chooseMode("GIF");
    await addFiles(job.input);
    await $(".action-btn").click();
    const output = await waitForOutput(job.dir, job.before, 120_000);

    expect(readFileSync(output).toString("latin1", 0, 6)).toBe("GIF89a");
    expect(Math.abs(duration(output) - 3)).toBeLessThan(0.5);
    expect(Number(dimensions(output).split(",")[0])).toBeLessThanOrEqual(640);
  });
});
