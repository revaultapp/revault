import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import Meter from "./Meter.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

/** How many squares are strong, from the path: "M0 4H98" ends at 98, ten a square. */
async function strong(value: number | null) {
  if (instance) await unmount(instance);
  instance = mount(Meter, { target: document.body, props: { value } });
  flushSync();
  const d = document.querySelector(".strong")!.getAttribute("d")!;
  return d ? (Number(d.split("H")[1]) + 2) / 10 : 0;
}

it("fills the strip in proportion, and never leaves something looking like nothing", async () => {
  expect(await strong(0)).toBe(0);
  expect(await strong(0.001)).toBe(1);
  expect(await strong(52 / 86)).toBe(16);
  expect(await strong(1)).toBe(27);
  expect(await strong(1.4)).toBe(27);
});

it("breathes while there is no figure", async () => {
  await strong(null);
  expect(document.querySelector(".meter")!.classList).toContain("waiting");
  await strong(0);
  expect(document.querySelector(".meter")!.classList).not.toContain("waiting");
});
