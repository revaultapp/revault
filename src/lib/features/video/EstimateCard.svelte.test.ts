import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import EstimateCard from "./EstimateCard.svelte";
import { videoFiles, videoMode } from "./video.ts";
import { setLocale } from "#lib/shared/locale.svelte.ts";
import type { VideoFile } from "./video.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  videoFiles.set([]);
  setLocale("en");
});

function heroText() {
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(EstimateCard, {
    target,
    props: {
      estimate: { kind: "ready", filesTotal: 1, totalOriginal: 1000 },
      pct: 63.4,
      bytes: 366,
      gifBytes: 0,
    },
  });
  flushSync();
  return target.querySelector(".estimate-hero-num")?.textContent?.trim();
}

describe("EstimateCard", () => {
  it("writes the estimated percent the way the locale does", () => {
    videoMode.set("compress");
    videoFiles.set([{ path: "/a.mp4" } as VideoFile]);
    expect(heroText()).toBe("63%");
  });

  it("keeps the no-break space before the sign in German", () => {
    setLocale("de");
    videoMode.set("compress");
    videoFiles.set([{ path: "/a.mp4" } as VideoFile]);
    expect(heroText()).toMatch(/^63[\u00a0\u202f]%$/);
  });
});
