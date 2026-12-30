import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { get } from "svelte/store";
import { createSavingsStore, recordResult, savings } from "./savings";
import { history } from "./history";

const SAVED_KEY = "revault_saved_bytes";
const OPS_KEY = "revault_operations_count";
const FILES_KEY = "revault_files_processed";
const HEIC_KEY = "revault_heic_count";
const ORIG_KEY = "revault_original_bytes";
const COMP_KEY = "revault_compressed_bytes";

describe("savings store", () => {
  let store: ReturnType<typeof createSavingsStore>;

  beforeEach(() => {
    localStorage.clear();
    store = createSavingsStore();
  });

  describe("add", () => {
    it("increases totalSavedBytes and persists", () => {
      store.add(500);
      expect(get(store).totalSavedBytes).toBe(500);
      expect(localStorage.getItem(SAVED_KEY)).toBe("500");

      store.add(300);
      expect(get(store).totalSavedBytes).toBe(800);
      expect(localStorage.getItem(SAVED_KEY)).toBe("800");
    });

    it("ignores zero and negative", () => {
      store.add(0);
      store.add(-1);
      expect(get(store).totalSavedBytes).toBe(0);
      expect(localStorage.getItem(SAVED_KEY)).toBeNull();
    });
  });

  describe("incrementOps", () => {
    it("increases operationsCount and filesProcessed, persists both", () => {
      store.incrementOps(3);
      const s = get(store);
      expect(s.operationsCount).toBe(3);
      expect(s.filesProcessed).toBe(3);
      expect(localStorage.getItem(OPS_KEY)).toBe("3");
      expect(localStorage.getItem(FILES_KEY)).toBe("3");
    });

    it("ignores zero and negative", () => {
      store.incrementOps(0);
      store.incrementOps(-5);
      const s = get(store);
      expect(s.operationsCount).toBe(0);
      expect(s.filesProcessed).toBe(0);
    });
  });

  describe("incrementHeic", () => {
    it("increases heicCount and persists", () => {
      store.incrementHeic(2);
      expect(get(store).heicCount).toBe(2);
      expect(localStorage.getItem(HEIC_KEY)).toBe("2");
    });

    it("ignores zero and negative", () => {
      store.incrementHeic(0);
      store.incrementHeic(-1);
      expect(get(store).heicCount).toBe(0);
    });
  });

  describe("addOriginalBytes / addCompressedBytes", () => {
    it("accumulates original bytes", () => {
      store.addOriginalBytes(1024);
      expect(get(store).totalOriginalBytes).toBe(1024);
      expect(localStorage.getItem(ORIG_KEY)).toBe("1024");
    });

    it("accumulates compressed bytes", () => {
      store.addCompressedBytes(512);
      expect(get(store).totalCompressedBytes).toBe(512);
      expect(localStorage.getItem(COMP_KEY)).toBe("512");
    });

    it("ignores zero and negative for both", () => {
      store.addOriginalBytes(0);
      store.addOriginalBytes(-100);
      store.addCompressedBytes(0);
      store.addCompressedBytes(-1);
      expect(get(store).totalOriginalBytes).toBe(0);
      expect(get(store).totalCompressedBytes).toBe(0);
    });
  });

  describe("initial state from localStorage", () => {
    it("reads all persisted values on creation", () => {
      localStorage.setItem(SAVED_KEY, "9000");
      localStorage.setItem(OPS_KEY, "42");
      localStorage.setItem(FILES_KEY, "42");
      localStorage.setItem(HEIC_KEY, "7");
      localStorage.setItem(ORIG_KEY, "8000");
      localStorage.setItem(COMP_KEY, "4000");

      const fresh = createSavingsStore();
      const s = get(fresh);
      expect(s.totalSavedBytes).toBe(9000);
      expect(s.operationsCount).toBe(42);
      expect(s.filesProcessed).toBe(42);
      expect(s.heicCount).toBe(7);
      expect(s.totalOriginalBytes).toBe(8000);
      expect(s.totalCompressedBytes).toBe(4000);
    });

    it("defaults corrupt localStorage values to 0", () => {
      localStorage.setItem(SAVED_KEY, "not-a-number");
      const fresh = createSavingsStore();
      expect(get(fresh).totalSavedBytes).toBe(0);
    });
  });
});

describe("recordResult", () => {
  it("feeds the all-time totals and the monthly history", () => {
    const before = get(savings);
    recordResult("pdf", 2, 1000, 600, 300);
    recordResult("img", 1, 500, 700); // grew: net saved is negative, add() ignores it
    const after = get(savings);
    expect(after.operationsCount - before.operationsCount).toBe(3);
    expect(after.totalOriginalBytes - before.totalOriginalBytes).toBe(1500);
    expect(after.totalCompressedBytes - before.totalCompressedBytes).toBe(1300);
    expect(after.totalSavedBytes - before.totalSavedBytes).toBe(300);
    // The month grows by what the total grew, or the months would never add up to it.
    expect(Object.values(get(history).months).some((b) => b.pdf === 300 && b.ops >= 2)).toBe(true);
  });

  it("adds a job to the latest ones only when it is told the files", () => {
    history.clearJobs();
    recordResult("vid", 1, 1000, 600);
    expect(get(history).jobs).toEqual([]);
    recordResult("img", 2, 1000, 600, 450, ["/Leo/a.jpg", "/Leo/b.jpg"]);
    // 450 is what the total takes, file by file; the job says what the batch did, as its page does.
    expect(get(history).jobs).toMatchObject([{ folder: "Leo", original: 1000, saved: 400 }]);
    recordResult("img", 1, 10, 40, 0, ["/Leo/a.jpg"]);
    expect(get(history).jobs[0]).toMatchObject({ original: 10, saved: -30 });
  });
});

describe("savedUpTo", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("ends at the all-time total after 15 months of use, and never goes down", async () => {
    const store = await import("./savings");
    for (let i = 0; i < 15; i++) {
      vi.setSystemTime(new Date(2025, i, 15)); // 2025-01 .. 2026-03
      store.recordResult("img", 1, 100, 50);
    }
    const bars = get(store.savedUpTo).map((m) => m.upTo);
    expect(bars).toEqual([200, 250, 300, 350, 400, 450, 500, 550, 600, 650, 700, 750]);
    expect(get(store.savings).totalSavedBytes).toBe(750);
  });

  it("keeps savings made with the clock ahead out of the months before them", async () => {
    const store = await import("./savings");
    vi.setSystemTime(new Date(2027, 5, 15));
    store.recordResult("img", 1, 100, 60);
    vi.setSystemTime(new Date(2026, 2, 15));
    store.recordResult("img", 1, 100, 50);
    expect(get(store.savedUpTo).map((m) => m.upTo)).toEqual([...Array(11).fill(0), 90]);
  });

  it("ends at the total too when the total is older than the months, or was damaged", async () => {
    vi.setSystemTime(new Date(2026, 2, 15));
    localStorage.setItem(SAVED_KEY, "9000");
    const store = await import("./savings");
    expect(get(store.savedUpTo).map((m) => m.upTo)).toEqual(Array(12).fill(9000));

    vi.resetModules();
    store.recordResult("img", 1, 100, 50);
    localStorage.setItem(SAVED_KEY, "broken");
    const damaged = await import("./savings");
    expect(get(damaged.savedUpTo).map((m) => m.upTo)).toEqual(Array(12).fill(0));
  });
});
