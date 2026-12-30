import { afterEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import SignPanel from "./SignPanel.svelte";
import { clearSign, setSignFile } from "./sign.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

// jsdom loads no images: one 600x800 page and a 300x150 signature.
vi.stubGlobal(
  "Image",
  class {
    onload = () => {};
    naturalWidth = 0;
    naturalHeight = 0;
    set src(url: string) {
      [this.naturalWidth, this.naturalHeight] = url === "data:sig" ? [300, 150] : [600, 800];
      queueMicrotask(() => this.onload());
    }
  },
);
HTMLCanvasElement.prototype.getContext = (() => null) as never;

let instance: ReturnType<typeof mount>;

afterEach(async () => {
  await unmount(instance);
  document.body.replaceChildren();
  clearSign();
});

const settle = async () => {
  for (let i = 0; i < 10; i++) await tick();
  flushSync();
};
const main = () => document.querySelector<HTMLButtonElement>(".action-btn")!;

it("signs only the page on screen, where its box is, and then shows the file it wrote", async () => {
  const pages: { input: string; page: number; show: () => void }[] = [];
  vi.mocked(invoke).mockImplementation(((command: string, args: never) => {
    if (command === "signature_preview") return Promise.resolve("data:sig");
    if (command === "sign_pdf") return Promise.resolve("/a_signed.pdf");
    const { input, page } = args as { input: string; page: number };
    return new Promise((ok) =>
      pages.push({ input, page, show: () => ok({ image: `data:${input}:${page}`, pageCount: 3 }) }),
    );
  }) as never);
  vi.mocked(open).mockResolvedValue("/sig.png" as never);
  setSignFile("/a.pdf");
  instance = mount(SignPanel, { target: document.body });
  flushSync();
  pages.shift()!.show();
  await settle();
  expect(main().disabled).toBe(true); // no signature yet

  document.querySelectorAll<HTMLButtonElement>(".segment")[1].click();
  flushSync();
  document.querySelector<HTMLButtonElement>(".import button")!.click();
  await settle();
  expect(main().disabled).toBe(false);

  // The next page is asked for but not drawn: its shape is unknown, so nothing is signed yet.
  document.querySelectorAll<HTMLButtonElement>(".pager button")[1].click();
  await settle();
  expect(main().disabled).toBe(true);
  pages.shift()!.show();
  await settle();
  expect(main().disabled).toBe(false);

  const box = document.querySelector<HTMLElement>(".sig-box")!;
  // 30% of a 3:4 page, for a 2:1 signature: 0.3 * 0.75 * 0.5 of its height.
  expect(parseFloat(box.style.height)).toBeCloseTo(11.25);
  const at = [box.style.left, box.style.top, box.style.width].map((s) => parseFloat(s) / 100);
  main().click();
  await settle();
  const [, sent] = vi.mocked(invoke).mock.calls.find(([command]) => command === "sign_pdf")!;
  const { placement } = sent as { placement: Record<string, number> };
  expect(placement.page).toBe(2);
  expect(placement.x).toBeCloseTo(at[0]);
  expect(placement.y).toBeCloseTo(at[1]);
  expect(placement.width).toBeCloseTo(at[2]);

  expect(pages.at(-1)).toMatchObject({ input: "/a_signed.pdf", page: 2 });
  pages.at(-1)!.show();
  await settle();
  expect(document.querySelector<HTMLImageElement>(".page")?.src).toBe("data:/a_signed.pdf:2");
  expect(document.querySelector(".sig-box")).toBeNull();
  expect(document.body.textContent).toContain("Signed on page 2");
});

it("keeps the signature when the same image is chosen again", async () => {
  vi.mocked(invoke).mockImplementation((async (command: string) =>
    command === "signature_preview" ? "data:sig" : { image: "data:page", pageCount: 1 }) as never);
  vi.mocked(open).mockResolvedValue("/sig.png" as never);
  setSignFile("/a.pdf");
  instance = mount(SignPanel, { target: document.body });
  await settle();
  document.querySelectorAll<HTMLButtonElement>(".segment")[1].click();
  flushSync();
  for (let i = 0; i < 2; i++) {
    document.querySelector<HTMLButtonElement>(".import button")!.click();
    await settle();
    expect(document.querySelector(".sig-box")).not.toBeNull();
  }
});
