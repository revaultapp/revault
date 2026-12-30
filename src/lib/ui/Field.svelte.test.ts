import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import Field from "./Field.svelte";
import Slider from "./Slider.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

const input = () => document.querySelector("input")!;

it("Field: named by its label, passes the input's own attributes and says why it is wrong", () => {
  const props = $state({
    label: "Width",
    type: "number",
    max: 8192,
    value: 0,
    unit: "px",
    error: "",
  });
  instance = mount(Field, { target: document.body, props });
  flushSync();
  expect(input().labels?.[0].textContent).toContain("Width");
  expect(input().max).toBe("8192");
  expect(input().hasAttribute("aria-invalid")).toBe(false);

  props.error = "Between 1 and 8192";
  flushSync();
  expect(input().getAttribute("aria-invalid")).toBe("true");
  const reason = document.getElementById(input().getAttribute("aria-describedby")!)!;
  expect([reason.role, reason.textContent]).toEqual(["alert", "Between 1 and 8192"]);
});

it("Slider: says its value with the unit and fills the track up to it", () => {
  const props = $state({ label: "Size", value: 30, min: 5, max: 55, unit: " %" });
  instance = mount(Slider, { target: document.body, props });
  flushSync();
  expect(input().getAttribute("aria-label")).toBe("Size");
  expect(input().getAttribute("aria-valuetext")).toBe("30 %");
  expect(input().style.getPropertyValue("--at")).toBe("50%");

  input().value = "55";
  input().dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  expect(document.querySelector("b")?.textContent).toBe("55 %");
});
