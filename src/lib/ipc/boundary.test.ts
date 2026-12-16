import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

describe("IPC boundary", () => {
  it("only src/lib/ipc/ imports @tauri-apps (tests may mock it)", () => {
    const offenders = readdirSync("src", { recursive: true, encoding: "utf8" })
      .map((f) => join("src", f))
      .filter((f) => /\.(ts|svelte)$/.test(f) && !f.endsWith(".test.ts"))
      .filter((f) => !f.startsWith(join("src", "lib", "ipc")))
      .filter((f) => readFileSync(f, "utf8").includes("@tauri-apps/"));
    expect(offenders).toEqual([]);
  });
});
