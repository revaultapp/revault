import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import { updates } from "./updates.ts";
import UpdateDialog from "./UpdateDialog.svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

let instance: ReturnType<typeof mount> | undefined;

beforeEach(async () => {
  localStorage.clear();
  updates.setAdapter({ check: async () => ({ version: "0.2.0" }) } as never);
  await updates.checkForUpdates();
  instance = mount(UpdateDialog, { target: document.body });
  flushSync();
});

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

const shown = () => document.querySelector(".update-dialog") !== null;
const escape = () => {
  document.activeElement!.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
  );
  flushSync();
};

it.each(["<dialog open></dialog>", '<div role="dialog" aria-modal="true"></div>'])(
  "Escape in %s closes that, not the notice of a new version",
  (over) => {
    expect(shown()).toBe(true);
    document.body.insertAdjacentHTML("beforeend", over);
    escape();
    expect(shown()).toBe(true);

    document.body.lastElementChild!.remove();
    escape();
    expect(shown()).toBe(false);
  },
);
