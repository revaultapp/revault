import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import Art from "./Art.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

it("paints the glow as a gradient that fades to nothing", () => {
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(Art, { target, props: { kind: "done" } });
  flushSync();
  const gradient = target.querySelector("radialGradient")!;
  expect(target.querySelector(`circle[fill="url(#${gradient.id})"]`)).not.toBeNull();
  const last = gradient.querySelector("stop:last-child")!;
  expect([last.getAttribute("offset"), last.getAttribute("stop-opacity")]).toEqual(["1", "0"]);
});
