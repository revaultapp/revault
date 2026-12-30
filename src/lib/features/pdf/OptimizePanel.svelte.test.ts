import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";

import OptimizePanel from "./OptimizePanel.svelte";
import { addFiles, compressImages, files, isProcessing, outputDir, stripMetadata } from "./pdf.ts";
import { savings } from "#lib/shared/savings.ts";

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: vi.fn().mockResolvedValue(() => {}) }),
}));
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
  expect(document.querySelector(".action-btn")?.textContent?.trim()).toBe("Compress 1 PDF");
});

it("offers to compress only the PDFs that came in while the others were running", () => {
  files.set([
    { path: "/a.pdf", name: "a.pdf", status: "done", originalSize: 9, outputSize: 5 },
    { path: "/late.pdf", name: "late.pdf", status: "pending" },
  ]);
  render();
  expect(document.querySelector(".action-btn")?.textContent?.trim()).toBe("Compress 1 PDF");
});

it("lets the PDFs that failed be tried again, somewhere else, without repeating the others", async () => {
  outputDir.set("/Volumes/Gone");
  files.set([
    { path: "/a.pdf", name: "a.pdf", status: "done", originalSize: 900, outputSize: 500 },
    { path: "/b.pdf", name: "b.pdf", status: "error", error: "no such folder" },
  ]);
  render();
  expect(document.querySelector("footer")?.textContent).toContain("Gone");
  const main = document.querySelector<HTMLButtonElement>(".action-btn")!;
  expect(main.textContent?.trim()).toBe("Compress 1 PDF");

  vi.mocked(invoke).mockResolvedValue([
    { input_path: "/b.pdf", output_path: "/b_p.pdf", original_size: 300, output_size: 200 },
  ]);
  main.click();
  await vi.waitFor(() => expect(get(files).map((f) => f.status)).toEqual(["done", "done"]));
  await tick();
  expect(invoke).toHaveBeenLastCalledWith(
    "process_pdfs",
    expect.objectContaining({ paths: ["/b.pdf"] }),
  );
  // On screen the whole list; in the total of always, only what this run saved.
  expect(document.querySelector(".figure")?.textContent?.trim()).toBe("500 B less");
  expect(get(savings).totalSavedBytes).toBe(100);
  outputDir.set(null);
});

it("says of the finished PDFs only what is true of each, when two runs were not alike", async () => {
  const answers: ((r: unknown) => void)[] = [];
  vi.mocked(invoke).mockImplementation(((command: string) =>
    command === "process_pdfs"
      ? new Promise((ok) => answers.push(ok))
      : Promise.resolve([])) as never);
  const main = () => document.querySelector<HTMLButtonElement>(".action-btn")!;
  const finish = async (name: string, folder: string) => {
    answers.shift()!([
      {
        input_path: `/in/${name}.pdf`,
        output_path: `${folder}/${name}_optimized.pdf`,
        original_size: 300,
        output_size: 200,
      },
    ]);
    await vi.waitFor(() => expect(get(isProcessing)).toBe(false));
    flushSync();
  };
  stripMetadata.set(false);
  await addFiles(["/in/a.pdf"]);
  render();
  main().click();
  await addFiles(["/in/b.pdf"]); // dropped on the cover meanwhile
  await finish("a", "/in");

  stripMetadata.set(true);
  compressImages.set(true);
  flushSync();
  main().click();
  await finish("b", "/other");
  expect(document.body.textContent).toContain("Hidden data removed from 1");
  expect(document.body.textContent).not.toContain("With these settings");
  expect(document.body.textContent).not.toContain("Where they are");
  compressImages.set(false);
});

it("says where they are and with what settings when it was the same for all", async () => {
  const done = { status: "done" as const, originalSize: 9, outputSize: 5, compacted: true };
  files.set([
    { path: "/in/a.pdf", name: "a.pdf", outputPath: "/out/a_optimized.pdf", ...done },
    { path: "/in/b.pdf", name: "b.pdf", outputPath: "/out/b_optimized.pdf", ...done },
  ]);
  render();
  expect(document.body.textContent).toContain(
    "In the folder out, with a name that ends like this:",
  );
  expect(document.body.textContent).toContain("The file, compacted. The images, as they were.");
});
