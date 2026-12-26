import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import { isMovingToTrash } from "#lib/features/duplicates/dedupe.ts";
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
  isMovingToTrash.set(false);
  updates.errorOperation.set(null);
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

// The store ignores both buttons while a job runs; pressing them looked like a fault.
it.each([
  ["readyToRestart", null, "Restart to update"],
  ["readyToRestart", "restart", "Try again"],
  ["error", "download", "Try again"],
  ["error", "install", "Try again"],
] as const)("%s (%s): while a job runs, %s waits and says why", (status, operation, label) => {
  updates.status.set(status);
  updates.errorOperation.set(operation);
  flushSync();
  const button = () =>
    [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === label)!;
  const description = () => document.getElementById("update-dialog-description")!;
  expect(button().disabled).toBe(false);
  expect(description().classList.contains("error")).toBe(
    status === "error" || operation === "restart",
  );

  isMovingToTrash.set(true);
  flushSync();
  expect(button().disabled).toBe(true);
  expect(description().textContent?.trim()).toBe("Available once the current job finishes.");
  // In a low window the explanation of a failure is only for screen readers; the reason is not.
  expect(description().classList).not.toContain("error");

  isMovingToTrash.set(false);
  flushSync();
  expect(button().disabled).toBe(false);
  expect(description().textContent).not.toContain("current job");
});
