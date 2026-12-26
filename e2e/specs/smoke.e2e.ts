import { $, $$, browser, expect } from "@wdio/globals";
import { freshApp, goTo, reload } from "../helpers.ts";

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

  // The longest names are here, in half a column: at the 900px minWidth (tauri.conf.json) one
  // could be cut, or push its card out.
  it("fits the names of the PDF jobs in their cards at the minimum width in every locale", async () => {
    await browser.setWindowSize(900, 600);
    for (const locale of ["en", "es", "fr", "de", "pt"]) {
      await browser.execute((l) => localStorage.setItem("revault:locale", l), locale);
      await reload();
      await goTo("PDF");
      await $("#pdf-ocr").waitForExist();
      const cut = await browser.execute(() => {
        const right = document.querySelector("main")!.getBoundingClientRect().right;
        return [...document.querySelectorAll('main button[id^="pdf-"]')]
          .filter((e) => {
            // The words themselves: scrollWidth also counts the 4px a Button adds around to be pressed.
            const words = document.createRange();
            words.selectNodeContents(e);
            const box = e.getBoundingClientRect();
            return words.getBoundingClientRect().right > box.right || box.right > right;
          })
          .map((e) => e.id);
      });
      expect(cut).toEqual([]);
    }
    await browser.execute(() => localStorage.setItem("revault:locale", "en"));
    await reload();
  });
});
