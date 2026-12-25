import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import SegmentedControl from "./SegmentedControl.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

it.each([true, false])("is one tab stop the arrows move through (tools: %s)", (tools) => {
  const segments = ["Compress", "Convert", "Resize"].map((label) => ({ id: label, label }));
  const props = $state({ label: "Tool", segments, selected: "Convert", tools });
  instance = mount(SegmentedControl, { target: document.body, props });
  flushSync();
  const radios = [...document.querySelectorAll<HTMLButtonElement>("[role=radio]")];
  const checked = () => radios.map((r) => r.getAttribute("aria-checked"));
  expect(radios.map((r) => r.tabIndex)).toEqual([-1, 0, -1]);
  expect(checked()).toEqual(["false", "true", "false"]);

  radios[1].dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  flushSync();
  expect(checked()).toEqual(["false", "false", "true"]);
  expect(document.activeElement).toBe(radios[2]);
});
