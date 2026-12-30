import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

import OptimizePanel from "./OptimizePanel.svelte";
import { files, isProcessing } from "./pdf.ts";
import { history } from "#lib/shared/history.ts";
import { savings } from "#lib/shared/savings.ts";

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve() })) as never;
Element.prototype.getAnimations ??= () => [];

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  files.set([]);
});

it("a finished batch joins the latest jobs, without the files that failed", async () => {
  const result = (input_path: string, output_size: number, error: string | null = null) => ({
    input_path,
    output_path: `${input_path}.out`,
    original_size: 100,
    output_size,
    error,
  });
  vi.mocked(invoke).mockImplementation(async (command) =>
    command === "process_pdfs"
      ? [
          result("/Flat/a.pdf", 40),
          result("/Flat/b.pdf", 150),
          result("/Other/c.pdf", 0, "damaged"),
        ]
      : [],
  );
  files.set(
    ["/Flat/a.pdf", "/Flat/b.pdf", "/Other/c.pdf"].map((path) => ({
      path,
      name: path,
      status: "pending" as const,
    })),
  );
  const target = document.createElement("div");
  document.body.append(target);
  instance = mount(OptimizePanel, { target });
  flushSync();

  target.querySelector<HTMLButtonElement>(".action-btn")!.click();
  await vi.waitFor(() => expect(get(history).jobs).toHaveLength(1));
  expect(get(isProcessing)).toBe(false);
  expect(get(history).jobs[0]).toMatchObject({
    kind: "pdf",
    folder: "Flat",
    files: 2,
    original: 200,
    saved: 10,
  });
  expect(target.querySelector(".figure")?.textContent?.trim()).toBe("10 B less");
  expect(target.querySelector("[role=status]")?.textContent).toContain("10 B less");
  // One PDF grew: the total of always counts what the screen says, not only the ones that shrank.
  expect(get(savings).totalSavedBytes).toBe(10);
});
