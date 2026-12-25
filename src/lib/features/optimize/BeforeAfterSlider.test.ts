import { describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));

import BeforeAfterSlider from "./BeforeAfterSlider.svelte";

describe("BeforeAfterSlider focus", () => {
  it("takes focus from a keyboard-focused opener and gives it back on close", async () => {
    const opener = document.createElement("button");
    document.body.append(opener);
    opener.focus();
    const target = document.createElement("div");
    document.body.append(target);

    const instance = mount(BeforeAfterSlider, {
      target,
      props: {
        beforePath: "/a.jpg",
        afterPath: "/b.jpg",
        beforeSize: 10,
        afterSize: 5,
        onclose: () => {},
      },
    });
    flushSync();
    expect(document.activeElement?.classList.contains("slider-close")).toBe(true);

    await unmount(instance);
    expect(document.activeElement).toBe(opener);
    document.body.replaceChildren();
  });
});

describe("BeforeAfterSlider sides", () => {
  it("shows each picture on the side of its own label, and keeps them there with the arrows", async () => {
    const target = document.createElement("div");
    document.body.append(target);
    const instance = mount(BeforeAfterSlider, {
      target,
      props: {
        beforePath: "/a.jpg",
        afterPath: "/b.jpg",
        beforeSize: 2_000_000,
        afterSize: 500_000,
        onclose: () => {},
      },
    });
    flushSync();

    // The later picture is painted on top, so its left inset is where it starts.
    const [before, after] = [...target.querySelectorAll<HTMLImageElement>("img")];
    expect(before.getAttribute("src")).toBe("/a.jpg");
    expect(after.getAttribute("src")).toBe("/b.jpg");
    expect(after.style.clipPath).toBe("inset(0px 0px 0px 50%)");
    expect(target.querySelector(".slider-label.left")?.textContent?.trim()).toBe("Original, 2 MB");
    expect(target.querySelector(".slider-label.right")?.textContent?.trim()).toBe(
      "Processed, 500 KB",
    );

    const slider = target.querySelector<HTMLElement>("[role=slider]")!;
    slider.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    flushSync();
    expect(slider.getAttribute("aria-valuenow")).toBe("55");
    expect(after.style.clipPath).toBe("inset(0px 0px 0px 55%)");
    expect(target.querySelector<HTMLElement>(".slider-divider")?.style.left).toBe("55%");

    await unmount(instance);
    document.body.replaceChildren();
  });
});
