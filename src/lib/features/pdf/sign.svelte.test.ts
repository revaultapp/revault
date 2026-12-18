import { describe, it, expect, vi, beforeEach } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import {
  boxHeight,
  clampPlacement,
  placeAt,
  nudge,
  InkPad,
  signFile,
  signResult,
  signError,
  isSigning,
  setSignFile,
  clearSign,
  signPdf,
} from "./sign.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = invoke as ReturnType<typeof vi.fn>;

const close = (a: number, b: number) => expect(a).toBeCloseTo(b, 6);

describe("placement math", () => {
  it("box height follows page and signature aspect", () => {
    // Landscape 300x200 page, 2:1 signature at 40% width: 120x60 pt = 30% of height.
    close(boxHeight(0.4, 300 / 200, 0.5), 0.3);
  });

  it("centers the box on the pointer, in fractions of the preview", () => {
    const rect = { left: 100, top: 50, width: 400, height: 600 };
    const p = placeAt(300, 350, rect, { x: 0, y: 0, width: 0.2 }, 0.1);
    close(p.x, 0.5 - 0.1);
    close(p.y, 0.5 - 0.05);
    expect(p.width).toBe(0.2);
  });

  it("keeps the box on the page at the edges", () => {
    const rect = { left: 0, top: 0, width: 100, height: 100 };
    const corner = placeAt(99, 99, rect, { x: 0, y: 0, width: 0.3 }, 0.2);
    close(corner.x, 0.7);
    close(corner.y, 0.8);
    const origin = placeAt(-20, -20, rect, { x: 0.5, y: 0.5, width: 0.3 }, 0.2);
    expect(origin).toEqual({ x: 0, y: 0, width: 0.3 });
  });

  it("pins a box taller than the page to the top", () => {
    expect(clampPlacement({ x: 0.1, y: 0.4, width: 0.5 }, 1.5).y).toBe(0);
  });

  it("nudges 1% per arrow press, 5% with Shift, clamped", () => {
    const p = { x: 0.5, y: 0.5, width: 0.2 };
    close(nudge(p, "ArrowRight", false, 0.1)!.x, 0.51);
    close(nudge(p, "ArrowUp", true, 0.1)!.y, 0.45);
    expect(nudge({ ...p, x: 0.8 }, "ArrowRight", true, 0.1)!.x).toBe(0.8);
    expect(nudge(p, "Enter", false, 0.1)).toBeNull();
  });
});

describe("InkPad", () => {
  it("starts empty and draws nothing until a stroke begins", () => {
    const pad = new InkPad();
    expect(pad.empty).toBe(true);
    expect(pad.move({ x: 1, y: 1 })).toBeNull();
    expect(pad.bounds(4, 100, 100)).toBeNull();
  });

  it("chains segments within a stroke and stops after up()", () => {
    const pad = new InkPad();
    expect(pad.down({ x: 10, y: 10 })).toEqual([
      { x: 10, y: 10 },
      { x: 10, y: 10 },
    ]);
    expect(pad.empty).toBe(false);
    expect(pad.move({ x: 20, y: 15 })).toEqual([
      { x: 10, y: 10 },
      { x: 20, y: 15 },
    ]);
    pad.up();
    expect(pad.move({ x: 30, y: 30 })).toBeNull();
  });

  it("bounds the ink with padding, clipped to the canvas", () => {
    const pad = new InkPad();
    pad.down({ x: 2, y: 40 });
    pad.move({ x: 60, y: 95 });
    expect(pad.bounds(8, 100, 100)).toEqual({ x: 0, y: 32, w: 68, h: 68 });
  });

  it("clear() resets ink and bounds", () => {
    const pad = new InkPad();
    pad.down({ x: 5, y: 5 });
    pad.clear();
    expect(pad.empty).toBe(true);
    expect(pad.bounds(0, 100, 100)).toBeNull();
    pad.down({ x: 50, y: 50 });
    expect(pad.bounds(0, 100, 100)).toEqual({ x: 50, y: 50, w: 0, h: 0 });
  });
});

describe("sign store", () => {
  beforeEach(() => {
    clearSign();
    mockInvoke.mockReset();
  });

  it("sends the signature and placement and keeps the output path", async () => {
    setSignFile("/docs/contract.pdf");
    expect(get(signFile)?.name).toBe("contract.pdf");
    mockInvoke.mockResolvedValueOnce("/docs/contract_signed.pdf");
    const signature = { kind: "drawn" as const, png: "iVBOR" };
    await signPdf(signature, { page: 2, x: 0.1, y: 0.2, width: 0.3 }, "/out");
    expect(mockInvoke).toHaveBeenCalledWith("sign_pdf", {
      input: "/docs/contract.pdf",
      signature,
      placement: { page: 2, x: 0.1, y: 0.2, width: 0.3 },
      outputDir: "/out",
    });
    expect(get(signResult)).toBe("/docs/contract_signed.pdf");
    expect(get(isSigning)).toBe(false);
  });

  it("surfaces a failure as an error message", async () => {
    setSignFile("/docs/locked.pdf");
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "password-protected" });
    await signPdf(
      { kind: "imported", path: "/s.png", removeWhite: true },
      { page: 1, x: 0, y: 0, width: 0.2 },
      null,
    );
    expect(get(signError)).toBe("password-protected");
    expect(get(signResult)).toBeNull();
  });
});
