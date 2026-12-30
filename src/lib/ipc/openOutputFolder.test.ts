import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const read = (path: string) => readFileSync(path, "utf8");

describe("Open output folder", () => {
  it("never calls openPath, which the opener capability does not grant", () => {
    const capability = read("src-tauri/capabilities/default.json");
    expect(capability).not.toContain("allow-open-path");
    for (const file of ["optimize/OptimizePage.svelte", "pdf/pdf.ts"]) {
      const source = read(`src/lib/features/${file}`);
      expect(source).not.toMatch(/\bopenPath\(/);
      expect(source).toMatch(/revealError(\.set\(| = )whyNotShown\(errorMessage\(e\)/);
    }
  });
});
