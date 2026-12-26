import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

// WCAG 2 contrast for the tokens in app.css. Text sits on glass, and the glass on the wall: every
// pair is measured on every stop of --mist, the wall as it looks through the blur.
const css = readFileSync("src/app.css", "utf8");
const block = (opener: string) => {
  const start = css.indexOf(opener);
  if (start < 0) throw new Error(`${opener} missing`);
  return css.slice(start, css.indexOf("\n}", start));
};
const ROOT = block(":root {");
const DARK = block('\n[data-theme="dark"] {');
const SOLID = block("@media (prefers-reduced-transparency: reduce)");
const LIT = block("\n.glass.lit {");
const DARK_LIT = block('\n[data-theme="dark"] .glass.lit {');

type RGBA = [number, number, number, number];
const COLOUR = /#[0-9a-f]{3,6}\b|rgba\([^)]+\)/gi;
const parse = (value: string): RGBA => {
  const hex = value.match(/^#([0-9a-f]{6}|[0-9a-f]{3})$/i)?.[1];
  if (hex) {
    const six = hex.length === 3 ? hex.replace(/./g, "$&$&") : hex;
    return [0, 2, 4].map((i) => parseInt(six.slice(i, i + 2), 16)).concat(1) as RGBA;
  }
  const rgba = value.match(/^rgba\(([^)]+)\)$/);
  if (rgba) return rgba[1].split(",").map(Number) as RGBA;
  throw new Error(`not a colour: ${value}`);
};

type Theme = "light" | "dark";
/** A token's text, through the blocks that apply, the last one first, like the cascade. */
const raw = (theme: Theme, name: string, lit = false): string => {
  const scopes = [ROOT, theme === "dark" && DARK, lit && LIT, lit && theme === "dark" && DARK_LIT];
  for (const scope of scopes.filter((s) => s !== false).reverse()) {
    const value = scope.match(new RegExp(`--${name}:\\s*([^;]+);`))?.[1].trim();
    const ref = value?.match(/^var\(--([a-z0-9-]+)\)$/);
    if (value) return ref ? raw(theme, ref[1], lit) : value;
  }
  throw new Error(`--${name} missing`);
};
/** Every colour in a token: one, or the stops of a gradient. */
const stops = (theme: Theme, name: string, lit = false) =>
  raw(theme, name, lit).match(COLOUR)!.map(parse);
const token = (theme: Theme, name: string, lit = false) => stops(theme, name, lit)[0];

const over = (fg: RGBA, bg: RGBA): RGBA => {
  const a = fg[3];
  return [0, 1, 2].map((i) => fg[i] * a + bg[i] * (1 - a)).concat(1) as RGBA;
};
const each = (layers: RGBA[], bgs: RGBA[]) => layers.flatMap((l) => bgs.map((bg) => over(l, bg)));
const luminance = ([r, g, b]: RGBA) => {
  const lin = (c: number) => ((c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
};
const ratio = (a: RGBA, b: RGBA) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};
const worst = (fg: RGBA, bgs: RGBA[]) => Math.min(...bgs.map((bg) => ratio(fg, bg)));

const TEXTS = ["text-primary", "text-secondary", "text-muted", "accent-text"];

describe.each(["light", "dark"] as const)("the %s theme meets WCAG AA", (theme) => {
  // The transparent end of each arc is not a colour of the wall.
  const wall = stops(theme, "mist").filter((c) => c[3] === 1);
  const glass = each([...stops(theme, "glass"), token(theme, "bg-card")], wall);
  const well = each([token(theme, "well")], glass);
  const quiet = [token(theme, "surface-2")];
  // Text sits in the middle of a key, not at its lit edge.
  const [top, bottom] = stops(theme, "lift");
  const lift = [top.map((v, i) => (v + bottom[i]) / 2) as RGBA];
  const legacy = ["danger-text", "warning-text"];

  it.each([
    ["the wall", wall, [...TEXTS, ...legacy]],
    ["glass", glass, [...TEXTS, ...legacy]],
    ["a well", well, [...TEXTS, ...legacy]],
    ["a row under the pointer", each(quiet, well), [...TEXTS, ...legacy]],
    ["a notice", each(quiet, glass), ["text-primary"]],
    ["a key on glass", each(lift, glass), ["text-primary"]],
    ["the chosen option, in its well", each(lift, well), ["text-primary", "text-secondary"]],
    ["a sheet", [token(theme, "bg-solid")], [...TEXTS, ...legacy]],
  ])("text on %s", (_, surface, texts) => {
    for (const text of texts)
      expect.soft(worst(token(theme, text), surface), text).toBeGreaterThanOrEqual(4.5);
  });

  it("text on the green panel, its tray and its buttons", () => {
    const panel = stops(theme, "glass", true);
    const tray = each([token(theme, "surface-2", true)], panel);
    const button = each([token(theme, "surface-2", true)], tray);
    for (const text of TEXTS)
      expect.soft(worst(token(theme, text, true), [...panel, ...tray]), text).toBeGreaterThan(4.5);
    expect(worst(token(theme, "text-primary", true), button)).toBeGreaterThanOrEqual(4.5);
    for (const bg of ["primary-bg", "primary-hover"])
      expect(
        worst(token(theme, "text-on-accent", true), stops(theme, bg, true)),
      ).toBeGreaterThanOrEqual(4.5);
  });

  it("ink on the main button, on the accent and on the scan button's gradient", () => {
    for (const bg of ["primary-bg", "primary-hover", "accent", "chart-hero-a", "chart-hero-b"])
      expect
        .soft(ratio(token(theme, "text-on-accent"), token(theme, bg)), bg)
        .toBeGreaterThanOrEqual(4.5);
  });

  it("the tag of the photo that stays, over any photo", () => {
    expect(ratio(parse("#fff"), token(theme, "keep-bg"))).toBeGreaterThanOrEqual(4.5);
  });

  it("what is not text, 3:1: the focus ring, and the outline of a switch or a field", () => {
    expect(worst(token(theme, "accent-text"), [...wall, ...glass, ...well])).toBeGreaterThan(3);
    expect(worst(token(theme, "accent-text", true), stops(theme, "glass", true))).toBeGreaterThan(
      3,
    );
    // The ring is translucent: measured as painted, against the card it is on.
    for (const card of glass)
      expect(ratio(over(token(theme, "ring"), card), card)).toBeGreaterThanOrEqual(3);
  });

  it("the tinted cards of the pages not yet redesigned", () => {
    const tinted = each([token(theme, "warning-bg")], glass);
    expect(worst(token(theme, "warning-text"), tinted)).toBeGreaterThanOrEqual(4.5);
    // Only icons sit on this one.
    const accent = each([token(theme, "accent-subtle")], glass);
    expect(worst(token(theme, "accent-text"), accent)).toBeGreaterThanOrEqual(3);
  });
});

// Without it Windows and Linux draw white scrollbars and number arrows on the dark theme.
it("each theme tells the system how to paint scrollbars and native controls", () => {
  expect(ROOT).toContain("color-scheme: light;");
  expect(DARK).toContain("color-scheme: dark;");
});

it("no transparency: solid cards on a flat page, with no blur", () => {
  const solid = (name: string) => SOLID.match(new RegExp(`--${name}:\\s*([^;]+);`))?.[1];
  expect(solid("glass")).toBe("linear-gradient(var(--bg-solid) 0 0)");
  expect(solid("bg-card")).toBe("var(--bg-solid)");
  expect(solid("shell-bg")).toBe("var(--bg-main)");
  expect(solid("glass-blur")).toBe("none");
  // `.glass` writes its blur out, so the variable alone does not turn it off.
  const reduced = css.slice(css.lastIndexOf("@media (prefers-reduced-transparency: reduce)"));
  expect(reduced).toMatch(/\.glass \{\s*-webkit-backdrop-filter: none;\s*backdrop-filter: none;/);
});

// Its green is 3:1 on the key of the current page and on a row under the pointer.
it("a count in the menu takes the ink of its row where the green would not read", () => {
  const menu = readFileSync("src/lib/shell/Sidebar.svelte", "utf8");
  expect(menu).toMatch(/\.nav-item:is\(:hover, \[aria-current\]\) b \{\s*color: inherit;/);
});

// WebKitGTK repaints a blur behind a list on every frame of a scroll.
it("a card with a list does not blur", () => {
  expect(block("\n.glass.still {")).toMatch(/[^-]backdrop-filter: none;/);
  expect(readFileSync("src/lib/ui/FileList.svelte", "utf8")).toContain('class="glass still files"');
});
