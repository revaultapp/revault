import { describe, it, expect, beforeEach, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import {
  lockFile,
  isLocking,
  lockResult,
  lockError,
  setLockFile,
  clearLock,
  lockPdf,
} from "./protect.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const mockInvoke = invoke as ReturnType<typeof vi.fn>;

describe("protect store", () => {
  beforeEach(() => {
    mockInvoke.mockReset().mockResolvedValueOnce([1200]); // the size of the first file
    clearLock();
  });

  it("protect calls protect_pdf and maps the result", async () => {
    setLockFile("/docs/contract.pdf");
    mockInvoke.mockResolvedValueOnce({
      output_path: "/out/contract_protected.pdf",
      output_size: 2048,
      page_count: 3,
    });

    await lockPdf("protect", "s3cret", "/out");

    expect(mockInvoke).toHaveBeenCalledWith("protect_pdf", {
      input: "/docs/contract.pdf",
      password: "s3cret",
      outputDir: "/out",
    });
    expect(get(lockResult)).toEqual({
      kind: "protect",
      outputPath: "/out/contract_protected.pdf",
      outputSize: 2048,
      pageCount: 3,
    });
    expect(get(isLocking)).toBe(false);
  });

  it("unlock calls unlock_pdf and surfaces a wrong password", async () => {
    setLockFile("/docs/contract.pdf");
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "Wrong password" });

    await lockPdf("unlock", "nope", null);

    expect(mockInvoke).toHaveBeenCalledWith("unlock_pdf", {
      input: "/docs/contract.pdf",
      password: "nope",
      outputDir: null,
    });
    expect(get(lockError)).toBe("Wrong password");
    expect(get(lockResult)).toBeNull();
    expect(get(isLocking)).toBe(false);
  });

  it("does nothing without a file, and a new file clears the last outcome", async () => {
    await lockPdf("protect", "x", null);
    expect(mockInvoke).not.toHaveBeenCalled();

    lockError.set("old");
    await setLockFile("C:\\docs\\a.pdf");
    expect(get(lockFile)).toEqual({ path: "C:\\docs\\a.pdf", name: "a.pdf", size: 1200 });
    expect(get(lockError)).toBeNull();
  });
});
