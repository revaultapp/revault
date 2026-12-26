import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// WCAG 2 contrast for the Luz tokens in app.css. Glass is translucent, so every pair is
// measured where it is worst: composited over the aurora's brightest point.
const css = readFileSync("src/app.css", "utf8");
const block = (opener: string) => {
  const start = css.indexOf(opener);
  return css.slice(start, css.indexOf("\n}", start));
};
const ROOT = block(":root {");
const DARK = block('\n[data-theme="dark"] {');
const SOLID = block("@media (prefers-reduced-transparency: reduce)");

type RGBA = [number, number, number, number];
const parse = (value: string): RGBA => {
  const hex = value.match(/^#([0-9a-f]{6})$/i);
  if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16)).concat(1) as RGBA;
  const rgba = value.match(/^rgba\(([^)]+)\)$/);
  if (rgba) return rgba[1].split(",").map(Number) as RGBA;
  throw new Error(`not a colour: ${value}`);
};
const raw = (scope: string, name: string) => {
  const m = scope.match(new RegExp(`--${name}:\\s*([^;]+);`));
  if (!m) throw new Error(`--${name} missing`);
  return m[1].trim();
};
/** A token in the theme: dark overrides fall back to :root, like the cascade. */
const token = (theme: "light" | "dark", name: string): RGBA => {
  const scope = theme === "dark" && DARK.includes(`--${name}:`) ? DARK : ROOT;
  const value = raw(scope, name);
  const ref = value.match(/^var\(--([a-z0-9-]+)\)$/);
  return ref ? token(theme, ref[1]) : parse(value);
};
const over = (fg: RGBA, bg: RGBA): RGBA => {
  const a = fg[3];
  return [0, 1, 2].map((i) => fg[i] * a + bg[i] * (1 - a)).concat(1) as RGBA;
};
const luminance = ([r, g, b]: RGBA) => {
  const lin = (c: number) => ((c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
};
const ratio = (a: RGBA, b: RGBA) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

// The aurora's peaks, from --shell-bg: green top right, sky (light) or teal (dark) bottom left.
const base = { light: parse("#e9f0ed"), dark: parse("#050908") };
const peaks = {
  light: [
    over(parse("rgba(16, 216, 122, 0.26)"), base.light),
    over(parse("rgba(56, 189, 248, 0.18)"), base.light),
  ],
  dark: [
    over(parse("rgba(16, 216, 122, 0.24)"), base.dark),
    over(parse("rgba(20, 184, 166, 0.16)"), base.dark),
  ],
};
/** Every background a text token can sit on in a theme: the page and glass cards, calm and at a peak. */
const surfaces = (theme: "light" | "dark") => {
  const pages = [base[theme], ...peaks[theme]];
  return [...pages, ...pages.map((p) => over(token(theme, "bg-card"), p))];
};
const worst = (fg: RGBA, bgs: RGBA[]) => Math.min(...bgs.map((bg) => ratio(fg, bg)));

describe.each(["light", "dark"] as const)("Luz %s theme meets WCAG AA", (theme) => {
  it.each([
    "text-primary",
    "text-secondary",
    "text-muted",
    "accent-text",
    "danger-text",
    "warning-text",
  ])("--%s on the page and on glass, even at the aurora's brightest point", (name) => {
    expect(worst(token(theme, name), surfaces(theme))).toBeGreaterThanOrEqual(4.5);
  });

  it("--accent-text on the done card's green tint", () => {
    const cards = surfaces(theme).map((bg) => over([16, 216, 122, 0.1], bg));
    expect(worst(token(theme, "accent-text"), cards)).toBeGreaterThanOrEqual(4.5);
  });

  it("--warning-text on --warning-bg (the privacy verdict)", () => {
    const tinted = surfaces(theme).map((bg) => over(token(theme, "warning-bg"), bg));
    expect(worst(token(theme, "warning-text"), tinted)).toBeGreaterThanOrEqual(4.5);
  });

  it("the focus ring (--accent-text) against the page, 3:1", () => {
    expect(
      worst(token(theme, "accent-text"), [base[theme], ...peaks[theme]]),
    ).toBeGreaterThanOrEqual(3);
  });

  it("dark ink on the lit button and on both scan-button gradient stops", () => {
    for (const bg of ["primary-bg", "primary-hover", "chart-hero-a", "chart-hero-b"]) {
      expect(ratio(token(theme, "text-on-accent"), token(theme, bg))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("sidebar text on its dark glass, over either peak", () => {
    const sidebar = peaks[theme].map((p) => over(token(theme, "sidebar-bg"), p));
    expect(worst(token(theme, "chrome-text-muted"), sidebar)).toBeGreaterThanOrEqual(4.5);
  });
});

// Without it Windows and Linux draw white scrollbars and number arrows on the dark theme.
it("each theme tells the system how to paint scrollbars and native controls", () => {
  expect(ROOT).toContain("color-scheme: light;");
  expect(DARK).toContain("color-scheme: dark;");
});

describe("no-transparency fallback", () => {
  it("swaps glass for solid surfaces, with no blur", () => {
    expect(raw(SOLID, "glass-blur")).toBe("none");
    expect(raw(SOLID, "shell-bg")).toBe("var(--bg-main)");
    expect(SOLID).toMatch(
      /--bg-card:\s*#[0-9a-f]{6};[\s\S]*\[data-theme="dark"\][\s\S]*--bg-card:\s*#[0-9a-f]{6};/i,
    );
  });

  it("keeps muted text at AA on the solid cards", () => {
    const cards = [...SOLID.matchAll(/--bg-card:\s*(#[0-9a-f]{6});/gi)].map((m) => parse(m[1]));
    expect(ratio(token("light", "text-muted"), cards[0])).toBeGreaterThanOrEqual(4.5);
    expect(ratio(token("dark", "text-muted"), cards[1])).toBeGreaterThanOrEqual(4.5);
  });
});
