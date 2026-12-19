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
  it("says the result in one line and runs both actions", () => {
    const onaction = vi.fn();
    const onsecondary = vi.fn();
    const target = render({
      title: "Done: 19.8 MB smaller",
      detail: "61% smaller",
      actionLabel: "Show files",
      onaction,
      secondaryLabel: "Compress more",
      onsecondary,
    });
    expect(target.querySelector("h2")?.textContent).toBe("Done: 19.8 MB smaller");
    const [primary, secondary] = target.querySelectorAll<HTMLButtonElement>("button");
    primary.click();
    secondary.click();
    expect(onaction).toHaveBeenCalledOnce();
    expect(onsecondary).toHaveBeenCalledOnce();
  });

  it("joins label and amount without a title, and shows no button without a handler", () => {
    const target = render({ label: "Saved", amount: "19.8 MB", actionLabel: "Open output folder" });
    expect(target.querySelector("h2")?.textContent).toBe("Saved 19.8 MB");
    expect(target.querySelector("button")).toBeNull();
  });
});
