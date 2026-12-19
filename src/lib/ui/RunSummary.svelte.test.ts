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
  it("reads out the amount in cells and runs its action", () => {
    const onaction = vi.fn();
    const target = render({
      label: "Saved",
      amount: "19.8 MB",
      detail: "61% smaller",
      actionLabel: "Open output folder",
      onaction,
    });
    expect(target.querySelectorAll(".cell")).toHaveLength(3);
    expect(target.textContent).toContain("19.8 MB");
    target.querySelector<HTMLButtonElement>("button.action")?.click();
    expect(onaction).toHaveBeenCalledOnce();
  });

  it("shows the label alone when there is no amount, and no button without a handler", () => {
    const target = render({ label: "Already optimal", actionLabel: "Open output folder" });
    expect(target.querySelector("strong")?.textContent).toBe("Already optimal");
    expect(target.querySelector("button")).toBeNull();
  });
});
