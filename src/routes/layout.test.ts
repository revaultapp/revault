import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const source = readFileSync("src/routes/+layout.svelte", "utf8");

describe("app shell landmarks", () => {
  it("wraps page content in a focusable <main> reached by a skip link", () => {
    expect(source).toMatch(/<main\s+id="main-content"[^>]*tabindex="-1"/);
    expect(source).toMatch(/<a\s+class="skip-link"\s+href="#main-content"/);
    expect(source.indexOf("skip-link")).toBeLessThan(source.indexOf("<Sidebar"));
  });
});
