import { isLinux } from "./platform.ts";

export interface BaseFile {
  path: string;
  name: string;
  status: string;
}

// HEIC and AVIF are opened by the operating system, and Linux has nothing for it (`image::heic`).
const opens = (format: string) => !isLinux || !/^(heic|heif|avif)$/i.test(format);

/** What a file picker offers. */
export const IMAGE_EXTENSIONS = [
  "jpg",
  "jpeg",
  "png",
  "webp",
  "heic",
  "heif",
  "tiff",
  "tif",
  "bmp",
  "avif",
  "jxl",
].filter(opens);

/** `IMAGE_EXTENSIONS` as a drop zone names them. */
export const IMAGE_FORMATS = ["JPEG", "PNG", "WebP", "HEIC", "TIFF", "BMP", "AVIF", "JXL"].filter(
  opens,
);

/** What a drop takes, on Linux too: a HEIC goes into the list, and its row says why it can't open. */
export const IMAGE_EXTENSIONS_RE = /\.(jpe?g|png|webp|heic|heif|tiff?|bmp|avif|jxl)$/i;

export const VIDEO_EXTENSIONS = [
  "mp4",
  "mov",
  "avi",
  "mkv",
  "webm",
  "m4v",
  "3gp",
  "mts",
  "m2ts",
  "mpg",
  "mpeg",
  "wmv",
  "dv",
] as const;

export const VIDEO_EXTENSIONS_RE = /\.(mp4|mov|avi|mkv|webm|m4v|3gp|mts|m2ts|mpe?g|wmv|dv)$/i;
