import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import Art from "./Art.svelte";

const platform = vi.hoisted(() => ({ isMac: false }));
vi.mock("#lib/shared/platform.ts", () => platform);

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

function render(isMac: boolean) {
  platform.isMac = isMac;
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(Art, { target, props: { kind: "done" } });
  flushSync();
  return target;
}

it("paints the glow as a gradient that fades to nothing off macOS", () => {
  const target = render(false);
  const gradient = target.querySelector("radialGradient")!;
  expect(target.querySelector(`circle[fill="url(#${gradient.id})"]`)).not.toBeNull();
  const last = gradient.querySelector("stop:last-child")!;
  expect([last.getAttribute("offset"), last.getAttribute("stop-opacity")]).toEqual(["1", "0"]);
});

it("keeps the plain disc on macOS", () => {
  const target = render(true);
  expect(target.querySelector("radialGradient")).toBeNull();
  expect(target.querySelector("circle.halo")?.getAttribute("r")).toBe("50");
});
