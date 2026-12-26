import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import ValueButton from "./ValueButton.svelte";

let instance: ReturnType<typeof mount> | undefined;
const onchange = vi.fn();

beforeEach(() => {
  instance = mount(ValueButton, {
    target: document.body,
    props: {
      label: "Format",
      value: "auto",
      onchange,
      options: [
        { value: "auto", label: "Automatic", hint: "The smallest one" },
        { value: "jpeg", label: "JPEG" },
        { value: "png", label: "PNG" },
      ],
    },
  });
  flushSync();
});

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  onchange.mockReset();
});

const button = () => document.querySelector<HTMLButtonElement>("[aria-haspopup=listbox]")!;
const sheet = () => document.querySelector("dialog")!;
const options = () => [...document.querySelectorAll<HTMLButtonElement>("[role=option]")];
const key = (el: Element, k: string) =>
  el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }));

it("ValueButton: with nothing chosen it says what to do, and opens on the first option", async () => {
  await unmount(instance!);
  const props = $state({
    label: "Look in",
    placeholder: "Choose folder",
    value: null as string | null,
    onchange: (v: string) => (props.value = v),
    options: [
      { value: "disk", label: "On this computer" },
      { value: "icloud", label: "iCloud Drive" },
    ],
  });
  instance = mount(ValueButton, { target: document.body, props });
  flushSync();
  expect(button().textContent?.trim()).toBe("Choose folder");
  expect(button().getAttribute("aria-label")).toBe("Look in: Choose folder");
  button().click();
  expect(document.activeElement).toBe(options()[0]);
  options()[1].click();
  flushSync();
  expect(button().textContent?.trim()).toBe("iCloud Drive");
});

describe("ValueButton", () => {
  it("says what it is for and its value, and opens on the chosen option", () => {
    expect(button().getAttribute("aria-label")).toBe("Format: Automatic");
    expect(button().getAttribute("aria-expanded")).toBe("false");
    button().click();
    flushSync();
    expect(sheet().open).toBe(true);
    expect(button().getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(options()[0]);
  });

  it("moves with the arrows without choosing; pressing one chooses it and closes", async () => {
    button().click();
    key(options()[0], "ArrowDown");
    expect(document.activeElement).toBe(options()[1]);
    key(options()[1], "End");
    expect(document.activeElement).toBe(options()[2]);
    expect(onchange).not.toHaveBeenCalled();

    options()[2].click();
    expect(onchange).toHaveBeenCalledExactlyOnceWith("png");
    expect(sheet().open).toBe(false);
    await vi.waitFor(() => expect(button().getAttribute("aria-expanded")).toBe("false"));
  });

  it("closes without a change on a press outside, or on what was already chosen", () => {
    button().click();
    sheet().click();
    expect(sheet().open).toBe(false);
    button().click();
    options()[0].click();
    expect(sheet().open).toBe(false);
    expect(onchange).not.toHaveBeenCalled();
  });
});
