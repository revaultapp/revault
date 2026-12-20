import { $, browser, expect } from "@wdio/globals";
import { readdirSync } from "node:fs";
import path from "node:path";
import {
  FIXTURES,
  MEDIA,
  addFiles,
  copyInto,
  freshApp,
  goTo,
  hasTool,
  run,
  waitForOutput,
  workDir,
} from "../helpers.ts";

/** GPS tags in any metadata block (Exif, XMP...), by exiftool or else the app's own reader. */
async function gpsTags(file: string): Promise<string[]> {
  if (hasTool("exiftool", "-ver")) {
    const [tags] = JSON.parse(run("exiftool", ["-json", "-a", "-G1", "-*GPS*", file]));
    return Object.keys(tags).filter((k) => k !== "SourceFile");
  }
  const meta = await browser.execute(
    (p) =>
      (
        window as unknown as {
          __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
        }
      ).__TAURI_INTERNALS__.invoke("read_metadata", { path: p }),
    file,
  );
  return (meta as { gps: unknown }).gps ? ["gps"] : [];
}

describe("privacy", () => {
  before(freshApp);

  it("strips GPS into a clean copy", async () => {
    const dir = workDir();
    const input = MEDIA
      ? copyInto(dir, path.join(MEDIA, "photos/formats/jpeg_phone_samsung_gps.jpg"))
      : copyInto(dir, path.join(FIXTURES, "photo_gps_iptc.jpg"));
    expect((await gpsTags(input)).length).toBeGreaterThan(0);
    const before = readdirSync(dir);

    await goTo("Privacy");
    await addFiles(input);
    // GPS is selected by default; the scan must finish (button enabled) before the strip runs.
    // Not waitForClickable: that needs a painted window, and the e2e window is hidden.
    await $(".action-btn").waitForEnabled();
    await $(".action-btn").click();
    const output = await waitForOutput(dir, before);

    expect(await gpsTags(output)).toEqual([]);
    expect((await gpsTags(input)).length).toBeGreaterThan(0);
  });
});
