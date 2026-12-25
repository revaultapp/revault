import { afterEach, describe, expect, it, vi } from "vitest";

async function on(platform: string) {
  vi.stubGlobal("navigator", { platform });
  vi.resetModules();
  return import("./types.ts");
}

describe("image formats by system", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("does not offer on Linux what Linux cannot open", async () => {
    const { IMAGE_EXTENSIONS, IMAGE_FORMATS, IMAGE_EXTENSIONS_RE } = await on("Linux x86_64");
    expect(IMAGE_EXTENSIONS).toEqual(["jpg", "jpeg", "png", "webp", "tiff", "tif", "bmp", "jxl"]);
    expect(IMAGE_FORMATS).toEqual(["JPEG", "PNG", "WebP", "TIFF", "BMP", "JXL"]);
    // Still taken when dropped, so the row can say why.
    expect(IMAGE_EXTENSIONS_RE.test("/a/photo.heic")).toBe(true);
  });

  it.each(["MacIntel", "Win32"])("offers HEIC and AVIF on %s", async (platform) => {
    const { IMAGE_EXTENSIONS, IMAGE_FORMATS } = await on(platform);
    expect(IMAGE_EXTENSIONS).toEqual(expect.arrayContaining(["heic", "heif", "avif"]));
    expect(IMAGE_FORMATS).toEqual(expect.arrayContaining(["HEIC", "AVIF"]));
  });
});
