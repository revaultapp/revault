import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import RunSummary from "./RunSummary.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

function render(props: Record<string, unknown>) {
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(RunSummary, { target, props: props as never });
  flushSync();
  return target;
}

describe("RunSummary", () => {
  it("shows the result and runs its action", () => {
    const onaction = vi.fn();
    const target = render({
      value: "Saved 19.8 MB",
      detail: "61% smaller",
      actionLabel: "Open output folder",
      onaction,
    });
    expect(target.querySelector("strong")?.textContent).toBe("Saved 19.8 MB");
    target.querySelector<HTMLButtonElement>("button.action")?.click();
    expect(onaction).toHaveBeenCalledOnce();
  });

  it("renders no button without both a label and a handler", () => {
    const target = render({ value: "Saved 1 MB", actionLabel: "Open output folder" });
    expect(target.querySelector("button")).toBeNull();
  });
});
