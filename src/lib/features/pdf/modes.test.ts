import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { inWords, KNOWN, whereIs } from "./modes.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

describe("inWords", () => {
  it("knows messages the engine really writes", () => {
    const core = "src-tauri/core/src";
    const rust = readdirSync(core, { recursive: true, encoding: "utf8" })
      .filter((f) => f.endsWith(".rs"))
      .map((f) => readFileSync(`${core}/${f}`, "utf8"))
      .join("\n");
    for (const [message] of KNOWN) expect(rust).toContain(`"${message}"`);
  });

  it("keeps the name of the file in front, and any other message as it is", () => {
    expect(inWords("a.pdf: This file is not a valid PDF or is corrupted")).toBe(
      "a.pdf: The file is not a PDF or is damaged.",
    );
    expect(inWords("Invalid output dir '/usb/Out': No such file or directory (os error 2)")).toBe(
      "The folder “Out” can’t be found. Choose another one.",
    );
    expect(inWords("Failed to write page 3: disk full")).toBe("Failed to write page 3: disk full");
  });
});

describe("whereIs", () => {
  it.each([
    ["/docs/a_merged.pdf", "/docs/a.pdf", "In the same folder, next to the original."],
    ["/Users/ana/Out/a.pdf", "/docs/a.pdf", "In the folder Out."],
    ["C:\\Out\\a.pdf", "C:\\docs\\a.pdf", "In the folder Out."],
    ["/a.pdf", "/docs/a.pdf", "In the folder /."],
  ])("%s, from %s", (output, input, text) => expect(whereIs(output, input)).toBe(text));
});
