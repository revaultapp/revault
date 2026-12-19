import { describe, expect, it } from "vitest";
import { splitAmount } from "./Odometer.svelte";

describe("splitAmount", () => {
  it("splits a formatted size into digit cells and its unit", () => {
    expect(splitAmount("19.76 GB")).toEqual({ chars: ["1", "9", ".", "7", "6"], unit: "GB" });
  });

  it("keeps locale separators and drops the space before the unit", () => {
    expect(splitAmount("7,5 GB")).toEqual({ chars: ["7", ",", "5"], unit: "GB" });
    expect(splitAmount("1\u202f234,5\u00a0MB")).toEqual({
      chars: ["1", "2", "3", "4", ",", "5"],
      unit: "MB",
    });
  });

  it("shows text without digits as a plain unit", () => {
    expect(splitAmount("—")).toEqual({ chars: [], unit: "—" });
  });
});
