import { expect, it, vi } from "vitest";
import { flushSync } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { PdfPages } from "./pages.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

it("draws the pages a few at a time, and lets a job go first", async () => {
  const waiting: (() => void)[] = [];
  vi.mocked(invoke).mockImplementation(((command: string, args: { start: number; end: number }) =>
    command === "pdf_page_preview"
      ? Promise.resolve({ image: "", pageCount: 25 })
      : new Promise((ok) =>
          waiting.push(() =>
            ok(Array.from({ length: args.end - args.start + 1 }, (_, i) => `p${args.start + i}`)),
          ),
        )) as never);
  let busy = $state(false);
  let pages!: PdfPages;
  const stop = $effect.root(() => {
    pages = new PdfPages(
      () => "/a.pdf",
      () => busy,
    );
  });
  const next = async () => {
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    waiting.shift()!();
  };
  flushSync();
  await next();
  await vi.waitFor(() => expect(pages.thumbs).toHaveLength(10));

  // The job starts: what was asked for ends, and nothing else is asked for.
  busy = true;
  flushSync();
  await next();
  await new Promise((r) => setTimeout(r, 20));
  expect(waiting).toHaveLength(0);

  busy = false;
  flushSync();
  await next();
  await next();
  await vi.waitFor(() => expect(pages.thumbs).toHaveLength(25));
  expect(pages.thumbs).toEqual(Array.from({ length: 25 }, (_, i) => `p${i + 1}`));
  stop();
});
