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
