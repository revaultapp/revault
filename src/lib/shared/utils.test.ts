import { readFileSync } from "node:fs";
import { describe, it, expect, beforeEach } from "vitest";
import { get, writable } from "svelte/store";
import { setLocale } from "./locale.svelte.ts";
import {
  addUniqueByPath,
  formatBytes,
  formatCount,
  inPlainWords,
  formatPercent,
  moveByPath,
  persisted,
  persistedWithGlobalDefault,
  removeByPath,
  runWithConcurrency,
} from "./utils";

describe("formatPercent", () => {
  it("spaces and places the sign the way each locale does", () => {
    expect(formatPercent(63, "en")).toBe("63%");
    expect(formatPercent(63, "pt")).toBe("63%");
    // A no-break space (narrow in some ICU builds for French): never split from its number.
    for (const l of ["es", "de", "fr"]) expect(formatPercent(67, l)).toMatch(/^67[\u00a0\u202f]%$/);
    expect(formatPercent(12.34, "en")).toBe("12.3%");
  });
});

it("formatCount groups four figures in Spanish too", () => {
  setLocale("es");
  expect(formatCount(1204)).toBe("1.204");
  setLocale("en");
  expect(formatCount(12480)).toBe("12,480");
});

describe("formatBytes", () => {
  it("rounds to fewer decimals when asked, and steps up a unit after rounding", () => {
    expect(formatBytes(48_230_000_000, "en", 1)).toBe("48.2 GB");
    expect(formatBytes(999_960_000_000, "en", 1)).toBe("1 TB");
  });

  it("uses decimal (SI) units like Finder: 1 MB = 1,000,000 bytes", () => {
    expect(formatBytes(500, "en")).toBe("500 B");
    expect(formatBytes(1_500, "en")).toBe("1.5 KB");
    expect(formatBytes(2_500_000, "en")).toBe("2.5 MB");
    expect(formatBytes(1_048_576, "en")).toBe("1 MB");
    expect(formatBytes(2_840_000_000, "en")).toBe("2.84 GB");
    expect(formatBytes(1_100_000_000_000, "en")).toBe("1.1 TB");
  });

  it("formats with the requested locale and drops trailing zeros", () => {
    expect(formatBytes(2_840_000_000, "es")).toBe("2,84 GB");
    expect(formatBytes(2_000, "de")).toBe("2 KB");
    expect(formatBytes(500.5, "en")).toBe("501 B");
  });

  it("moves to the next unit when rounding reaches 1000", () => {
    expect(formatBytes(999_949, "en")).toBe("999.9 KB");
    expect(formatBytes(999_950, "en")).toBe("1 MB");
    expect(formatBytes(999.6, "en")).toBe("1 KB");
    expect(formatBytes(999_999_999, "en")).toBe("1 GB");
  });

  it("keeps the sign for negative deltas", () => {
    expect(formatBytes(-500, "en")).toBe("-500 B");
    expect(formatBytes(-2_000, "en")).toBe("-2 KB");
  });

  it("returns zero bytes for zero and non-finite inputs", () => {
    for (const value of [0, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(formatBytes(value, "de")).toBe("0 B");
    }
  });
});

describe("runWithConcurrency", () => {
  beforeEach(() => {
    Object.defineProperty(navigator, "hardwareConcurrency", {
      value: 6,
      configurable: true,
    });
  });

  it("resolves immediately for an empty list without calling the task", async () => {
    let called = false;
    await runWithConcurrency([], async () => {
      called = true;
    });
    expect(called).toBe(false);
  });

  it("never runs more concurrent tasks than the computed limit", async () => {
    const items = Array.from({ length: 8 }, (_, i) => i);
    let active = 0;
    let maxActive = 0;
    await runWithConcurrency(items, async () => {
      active++;
      maxActive = Math.max(maxActive, active);
      await new Promise((r) => setTimeout(r, 5));
      active--;
    });
    // concurrency = min(max(2, hardwareConcurrency - 2), items.length) = min(4, 8) = 4
    expect(maxActive).toBe(4);
  });

  it("invokes tasks in input order even when earlier items resolve slower", async () => {
    // concurrency = min(max(2, hardwareConcurrency - 2), items.length) = min(4, 4) = 4,
    // so all 4 items get their own worker slot with no requeueing to complicate timing.
    const items = [0, 1, 2, 3];
    const invoked: number[] = [];
    const completed: number[] = [];
    await runWithConcurrency(items, async (item) => {
      invoked.push(item);
      await new Promise((r) => setTimeout(r, (items.length - item) * 5));
      completed.push(item);
    });
    expect(invoked).toEqual([0, 1, 2, 3]);
    expect(completed).toEqual([3, 2, 1, 0]);
  });
});

describe("persisted", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("uses the initial value when nothing is persisted", () => {
    const store = persisted("test_persisted_default", 5);
    expect(get(store)).toBe(5);
  });

  it("reads the persisted value instead of the initial value", () => {
    localStorage.setItem("test_persisted_existing", JSON.stringify(42));
    const store = persisted("test_persisted_existing", 0);
    expect(get(store)).toBe(42);
  });

  it("writes updates to localStorage as JSON", () => {
    const store = persisted("test_persisted_write", { a: 1 });
    store.set({ a: 2 });
    expect(localStorage.getItem("test_persisted_write")).toBe(JSON.stringify({ a: 2 }));
  });

  it("round-trips across separate store instances for the same key", () => {
    const first = persisted("test_persisted_roundtrip", "a");
    first.set("b");
    const second = persisted("test_persisted_roundtrip", "z");
    expect(get(second)).toBe("b");
  });

  it("falls back to the initial value on corrupt (non-JSON) stored data instead of throwing", () => {
    localStorage.setItem("test_persisted_corrupt", "{not json");
    const store = persisted("test_persisted_corrupt", "safe");
    expect(get(store)).toBe("safe");
  });

  it("falls back to the initial value when validate rejects the stored value", () => {
    localStorage.setItem("test_persisted_stale", JSON.stringify("Medium"));
    const isPreset = (v: unknown) => v === "Smallest" || v === "Balanced";
    const store = persisted("test_persisted_stale", "Balanced", isPreset);
    expect(get(store)).toBe("Balanced");
  });

  it("keeps the stored value when validate accepts it", () => {
    localStorage.setItem("test_persisted_valid", JSON.stringify("Smallest"));
    const isPreset = (v: unknown) => v === "Smallest" || v === "Balanced";
    const store = persisted("test_persisted_valid", "Balanced", isPreset);
    expect(get(store)).toBe("Smallest");
  });
});

describe("persistedWithGlobalDefault", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("seeds from a non-null global default over an existing persisted value", () => {
    localStorage.setItem("test_pwgd_seed", JSON.stringify("HighQuality"));
    const global = writable<string | null>("Smallest");
    const store = persistedWithGlobalDefault("test_pwgd_seed", "Balanced", global);
    expect(get(store)).toBe("Smallest");
  });

  it("falls back to the persisted value when the global default is null", () => {
    localStorage.setItem("test_pwgd_persisted", JSON.stringify("HighQuality"));
    const global = writable<string | null>(null);
    const store = persistedWithGlobalDefault("test_pwgd_persisted", "Balanced", global);
    expect(get(store)).toBe("HighQuality");
  });

  it("falls back to the fallback when the global is null and nothing is persisted", () => {
    const global = writable<string | null>(null);
    const store = persistedWithGlobalDefault("test_pwgd_fallback", "Balanced", global);
    expect(get(store)).toBe("Balanced");
  });

  it("propagates a live non-null global change to the store and persists it", () => {
    const global = writable<string | null>(null);
    const store = persistedWithGlobalDefault("test_pwgd_live", "Balanced", global);
    global.set("HighQuality");
    expect(get(store)).toBe("HighQuality");
    expect(localStorage.getItem("test_pwgd_live")).toBe(JSON.stringify("HighQuality"));
  });

  it("treats a live null global change as a no-op (remember-last)", () => {
    const global = writable<string | null>("Smallest");
    const store = persistedWithGlobalDefault("test_pwgd_null_noop", "Balanced", global);
    store.set("HighQuality");
    global.set(null);
    expect(get(store)).toBe("HighQuality");
  });

  it("persists post-seed writes normally and never writes back to the global", () => {
    const global = writable<string | null>("Smallest");
    const store = persistedWithGlobalDefault("test_pwgd_writeback", "Balanced", global);
    store.set("HighQuality");
    expect(localStorage.getItem("test_pwgd_writeback")).toBe(JSON.stringify("HighQuality"));
    expect(get(global)).toBe("Smallest");
  });

  it("applies validate to the persisted fallback path under a null global", () => {
    localStorage.setItem("test_pwgd_validate", JSON.stringify("Medium"));
    const global = writable<string | null>(null);
    const isPreset = (v: unknown) => v === "Smallest" || v === "Balanced" || v === "HighQuality";
    const store = persistedWithGlobalDefault("test_pwgd_validate", "Balanced", global, isPreset);
    expect(get(store)).toBe("Balanced");
  });

  it("falls back on corrupt persisted data under a null global instead of throwing", () => {
    localStorage.setItem("test_pwgd_corrupt", "{not json");
    const global = writable<string | null>(null);
    const store = persistedWithGlobalDefault("test_pwgd_corrupt", "Balanced", global);
    expect(get(store)).toBe("Balanced");
  });
});

describe("addUniqueByPath / removeByPath / moveByPath", () => {
  const make = (path: string, name: string) => ({ path, name });

  it("appends only unseen paths, preserving order, and dedupes within one call", () => {
    const curr = [{ path: "/a", name: "a" }];
    const next = addUniqueByPath(curr, ["/a", "/b", "/b", "/c"], make);
    expect(next.map((f) => f.path)).toEqual(["/a", "/b", "/c"]);
  });

  it("derives the name from the last path segment (both separators)", () => {
    const next = addUniqueByPath([], ["/x/y/photo.jpg", "C:\\dir\\doc.pdf"], make);
    expect(next.map((f) => f.name)).toEqual(["photo.jpg", "doc.pdf"]);
  });

  it("removeByPath removes the match and no-ops on unknown paths", () => {
    const curr = [
      { path: "/a", name: "a" },
      { path: "/b", name: "b" },
    ];
    expect(removeByPath(curr, "/a").map((f) => f.path)).toEqual(["/b"]);
    expect(removeByPath(curr, "/nope")).toHaveLength(2);
  });

  it("moveByPath swaps neighbours and no-ops at the boundaries", () => {
    const curr = [
      { path: "/a", name: "a" },
      { path: "/b", name: "b" },
      { path: "/c", name: "c" },
    ];
    expect(moveByPath(curr, "/b", -1).map((f) => f.path)).toEqual(["/b", "/a", "/c"]);
    expect(moveByPath(curr, "/a", -1).map((f) => f.path)).toEqual(["/a", "/b", "/c"]);
    expect(moveByPath(curr, "/c", 1).map((f) => f.path)).toEqual(["/a", "/b", "/c"]);
    expect(moveByPath(curr, "/missing", 1)).toBe(curr);
  });
});

it("says in plain words that the folder to save in or the file is gone, on every system", () => {
  // The sentences it looks for are the ones the engine writes.
  const engine = readFileSync("src-tauri/core/src/paths.rs", "utf8");
  expect(engine).toContain("Invalid output dir '{}': {}");
  expect(engine).toContain("invalid path '{}': {}");
  const gone = "The folder “Fotos” can’t be found. Choose another one.";
  for (const message of [
    "Invalid output dir '/Volumes/USB/Fotos': No such file or directory (os error 2)",
    "Invalid output dir 'E:\\Fotos\\': El sistema no puede encontrar la ruta especificada. (os error 3)",
  ])
    expect(inPlainWords(message)).toBe(gone);
  for (const message of [
    "invalid path '/trip/it's me.jpg': No such file or directory (os error 2)",
    "invalid path 'C:\\trip\\it's me.jpg': The system cannot find the file specified. (os error 2)",
  ])
    expect(inPlainWords(message)).toBe("“it's me.jpg” can’t be found.");
  const denied = "Invalid output dir '/root/x': Permission denied (os error 13)";
  expect(inPlainWords(denied)).toBe(denied);
});
