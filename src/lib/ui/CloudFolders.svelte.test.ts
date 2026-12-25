import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

import CloudFolders, { skipNote } from "./CloudFolders.svelte";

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

  it("says which folder is opening, and opens no other meanwhile", async () => {
    // Asked once per session: the folders of the test above.
    let done!: () => void;
    const onpick = vi.fn(() => new Promise<void>((resolve) => (done = resolve)));
    instances.push(mount(CloudFolders, { target: document.body, props: { onpick } }));
    await tick();
    flushSync();
    const [drive, dropbox] = document.querySelectorAll("button");

    dropbox.click();
    flushSync();
    expect(dropbox.textContent?.trim()).toBe("Opening Dropbox");
    expect(dropbox.disabled).toBe(true);
    // The words on the button are its name while they last.
    expect(dropbox.hasAttribute("aria-label")).toBe(false);
    expect(drive.getAttribute("aria-disabled")).toBe("true");
    drive.click();
    expect(onpick).toHaveBeenCalledOnce();

    done();
    await vi.waitFor(() => expect(dropbox.textContent?.trim()).toBe("Dropbox"));
    expect(drive.getAttribute("aria-disabled")).toBeNull();
  });

  it("words the skip note per count and leaves it empty when nothing was skipped", () => {
    expect(skipNote(0, 0)).toBe("");
    expect(skipNote(0, 1)).toBe(
      "1 photo library skipped: managed by another app (Photos, Lightroom...)",
    );
    expect(skipNote(2, 3)).toBe(
      "2 online-only items skipped: not downloaded to this computer · 3 photo libraries skipped: managed by other apps (Photos, Lightroom...)",
    );
  });
});
