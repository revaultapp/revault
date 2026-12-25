import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import OptimizePanel from "./OptimizePanel.svelte";
import { files } from "./pdf.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
  files.set([]);
});

function render() {
  instance = mount(OptimizePanel, { target: document.body });
  flushSync();
}

it.each([
  [538_400, 536_100, "−2.3 KB"],
  [536_100, 538_400, "+2.3 KB"],
  [1_000_000, 600_000, "−40%"],
  [538_400, 538_400, "No change"],
])("a PDF that went from %d to %d bytes says so", (originalSize, outputSize, text) => {
  files.set([{ path: "/a.pdf", name: "a.pdf", status: "done", originalSize, outputSize }]);
  render();
  expect(document.querySelector(".file-status")?.textContent).toBe(text);
});

it("a batch where every PDF failed says why on each row and does not claim a result", () => {
  files.set([
    {
      path: "/a.pdf",
      name: "a.pdf",
      status: "error",
      error: "This file is not a valid PDF or is corrupted",
    },
  ]);
  render();
  expect(document.querySelector(".file-row.failed")?.textContent).toContain(
    "The file is not a PDF or is damaged.",
  );
  expect(document.querySelector(".panel")?.textContent).toContain("None could be compressed");
  expect(document.querySelector(".action-btn")?.textContent?.trim()).toBe("Other PDFs");
});

it("offers to compress only the PDFs that came in while the others were running", () => {
  files.set([
    { path: "/a.pdf", name: "a.pdf", status: "done", originalSize: 9, outputSize: 5 },
    { path: "/late.pdf", name: "late.pdf", status: "pending" },
  ]);
  render();
  expect(document.querySelector(".action-btn")?.textContent?.trim()).toBe("Compress 1 PDF");
});
