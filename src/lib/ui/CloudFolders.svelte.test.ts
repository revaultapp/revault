import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

import CloudFolders from "./CloudFolders.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

describe("CloudFolders", () => {
  it("shows one labelled button per detected folder and passes its path on click", async () => {
    vi.mocked(invoke).mockResolvedValueOnce([
      { label: "Google Drive", path: "/Users/me/Library/CloudStorage/GoogleDrive-me@x.com" },
      { label: "Dropbox", path: "/Users/me/Dropbox" },
    ]);
    const onpick = vi.fn();
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(CloudFolders, { target, props: { onpick } }));
    await tick();
    flushSync();

    const buttons = [...target.querySelectorAll("button")];
    expect(invoke).toHaveBeenCalledWith("detect_cloud_folders");
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(["Google Drive", "Dropbox"]);
    expect(buttons[1].getAttribute("aria-label")).toBe("Scan your Dropbox folder");

    buttons[1].click();
    expect(onpick).toHaveBeenCalledWith("/Users/me/Dropbox");
  });
});
