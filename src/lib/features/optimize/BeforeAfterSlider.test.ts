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
        name: "a.jpg",
        beforePath: "/a.jpg",
        afterPath: "/b.jpg",
        beforeSize: 10,
        afterSize: 5,
        onclose: () => {},
      },
    });
    flushSync();
    expect(document.querySelector("dialog")!.open).toBe(true);
    // A browser focuses the first thing in a dialog, the slider; jsdom does not.
    target.querySelector<HTMLElement>("[role=slider]")!.focus();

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
        name: "a.jpg",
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
    // Both are cut: a see-through photo must not show the other one behind it.
    expect(before.style.clipPath).toBe("inset(0px 50% 0px 0px)");
    expect(after.style.clipPath).toBe("inset(0px 0px 0px 50%)");
    expect(target.querySelector(".label.left")?.textContent?.trim()).toBe("Before, 2 MB");
    expect(target.querySelector(".label.right")?.textContent?.trim()).toBe("After, 500 KB");

    const slider = target.querySelector<HTMLElement>("[role=slider]")!;
    slider.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    flushSync();
    expect(slider.getAttribute("aria-valuenow")).toBe("55");
    expect(before.style.clipPath).toBe("inset(0px 45% 0px 0px)");
    expect(after.style.clipPath).toBe("inset(0px 0px 0px 55%)");
    expect(slider.style.getPropertyValue("--at")).toBe("55%");

    await unmount(instance);
    document.body.replaceChildren();
  });
});
