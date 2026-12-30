import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { ScanText } from "@lucide/svelte";

import DownloadGate from "./DownloadGate.svelte";

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

const text = {
  ariaLabel: "Setup",
  title: "Title",
  line1: "Line 1",
  line2: "Line 2",
  trust: ["Private", "Offline", "Quality"] as [string, string, string],
  error: "Download failed",
  button: "Download",
  finePrint: "31 MB",
  downloadingAriaLabel: "Downloading",
  preparingTitle: "Preparing",
  preparingSubtitle: "Once",
};

function render(props: Record<string, unknown>) {
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(
    mount(DownloadGate, {
      target,
      props: {
        progress: { downloaded: 5, total: 10, percent: 50 },
        icon: ScanText,
        text,
        failed: false,
        ondownload: async () => {},
        ...props,
      } as never,
    }),
  );
  flushSync();
  return target;
}

describe("DownloadGate", () => {
  it("offers the download, and says so when the last try failed", () => {
    const ondownload = vi.fn();
    const target = render({ status: "needs_download", ondownload });
    expect(target.querySelector('[role="alert"]')).toBeNull();
    target.querySelector<HTMLButtonElement>(".btn-download")!.click();
    expect(ondownload).toHaveBeenCalledOnce();

    const again = render({ status: "needs_download", failed: true });
    expect(again.querySelector('[role="alert"]')?.textContent).toContain("Download failed");
  });

  it("shows progress and a cancel button only when one is given", () => {
    const oncancel = vi.fn();
    const target = render({ status: "downloading", oncancel, cancelLabel: "Stop" });
    expect(target.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("50");
    target.querySelector<HTMLButtonElement>(".btn-cancel")!.click();
    expect(oncancel).toHaveBeenCalledOnce();

    const plain = render({ status: "downloading" });
    expect(plain.querySelector(".btn-cancel")).toBeNull();
  });
});
