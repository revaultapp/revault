import { $, $$, browser, expect } from "@wdio/globals";
import { freshApp, goTo } from "../helpers.ts";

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

  // The 10-mode PDF grid is the widest control in the app; longer labels push it
  // past the content area at the 900px minWidth (tauri.conf.json).
  it("fits the PDF mode grid inside the content area at the minimum width in every locale", async () => {
    await browser.setWindowSize(900, 600);
    for (const locale of ["en", "es", "fr", "de", "pt"]) {
      await browser.execute((l) => localStorage.setItem("revault:locale", l), locale);
      await browser.refresh();
      await goTo("PDF");
      await $(".mode-header .segmented-control").waitForExist();
      const overflow = await browser.execute(() => {
        const main = document.querySelector("main")!;
        const grid = document
          .querySelector(".mode-header .segmented-control")!
          .getBoundingClientRect();
        const box = main.getBoundingClientRect();
        const pad = parseFloat(getComputedStyle(main).paddingLeft);
        return Math.max(box.left + pad - grid.left, grid.right - (box.right - pad));
      });
      expect(overflow).toBeLessThanOrEqual(0);
    }
    await browser.execute(() => localStorage.setItem("revault:locale", "en"));
    await browser.refresh();
  });
});
