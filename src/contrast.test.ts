import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync("src/app.css", "utf8");
const block = (selector: string) => {
  const start = css.indexOf(`${selector} {`);
  return css.slice(start, css.indexOf("\n}", start));
};
const token = (scope: string, name: string) =>
  block(scope).match(new RegExp(`--${name}:\\s*(#[0-9a-fA-F]{6});`))![1];

const luminance = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: string, b: string) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

describe("muted text tokens meet WCAG AA (4.5:1)", () => {
  it.each([":root", '[data-theme="dark"]'])("--text-muted in %s", (scope) => {
    const muted = token(scope, "text-muted");
    for (const bg of ["bg-main", "bg-card", "navy-bg"]) {
      expect(ratio(muted, token(scope, bg))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("--chrome-text-muted on --chrome-bg", () => {
    expect(
      ratio(token(":root", "chrome-text-muted"), token(":root", "chrome-bg")),
    ).toBeGreaterThanOrEqual(4.5);
  });

  it("--chrome-label (instrument labels) on recessed and plain graphite", () => {
    for (const bg of ["chrome-deep", "chrome-bg"]) {
      expect(ratio(token(":root", "chrome-label"), token(":root", bg))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("--accent-text on the light steel and panel surfaces", () => {
    for (const bg of ["bg-main", "bg-card", "navy-bg"]) {
      expect(ratio(token(":root", "accent-text"), token(":root", bg))).toBeGreaterThanOrEqual(4.5);
    }
  });
});
