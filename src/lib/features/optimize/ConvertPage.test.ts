import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import ConvertPage from "./ConvertPage.svelte";
import { files, selectedPlatforms } from "./convert.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  files.set([]);
  selectedPlatforms.set([]);
});

describe("ConvertPage", () => {
  it("lights one action only, even with a social export picked", () => {
    files.set([
      { path: "/a.png", name: "a.png", size: 100, status: "pending", sourceFormat: "PNG" },
    ]);
    selectedPlatforms.set(["youtube"]);
    const target = document.createElement("div");
    document.body.append(target);
    instance = mount(ConvertPage, { target });
    flushSync();

    expect(target.querySelector(".social-export-btn")?.classList).toContain("btn-ghost");
    expect(target.querySelectorAll(".btn-primary")).toHaveLength(1);
  });
});
