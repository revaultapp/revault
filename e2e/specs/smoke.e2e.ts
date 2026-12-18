import { $, $$, browser, expect } from "@wdio/globals";
import { freshApp } from "../helpers.ts";

describe("smoke", () => {
  before(freshApp);

  it("starts on the Dashboard and navigates every sidebar page", async () => {
    const items = await $$("aside .nav-item");
    expect(items.length).toBe(7);
    await expect(items[0]).toHaveAttribute("aria-current", "page");
    const seen = new Set<string>();
    for (const item of items) {
      await item.click();
      await expect(item).toHaveAttribute("aria-current", "page");
      seen.add(await $("main").getText());
    }
    // Every page rendered something of its own.
    expect(seen.size).toBe(7);
  });
});
