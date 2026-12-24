import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import ProgressRing from "./ProgressRing.svelte";

const reducedMotion = vi.hoisted(() => ({ current: false }));
vi.mock("svelte/motion", async (importOriginal) => {
  const actual = await importOriginal<typeof import("svelte/motion")>();
  return { ...actual, prefersReducedMotion: reducedMotion };
});

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  reducedMotion.current = false;
});

describe("ProgressRing announcements", () => {
  it("announces 25% milestones, not every label or percent tick", () => {
    const target = document.createElement("div");
    document.body.append(target);
    const props = $state({ targetPct: 30, label: "3 of 10 files" });
    instances.push(mount(ProgressRing, { target, props }));
    const status = () => target.querySelector('[role="status"]')?.textContent;

    expect(status()).toBe("3 of 10 files · 25%");

    props.targetPct = 40;
    props.label = "4 of 10 files";
    flushSync();
    expect(status()).toBe("3 of 10 files · 25%");

    props.targetPct = 50;
    props.label = "5 of 10 files";
    flushSync();
    expect(status()).toBe("5 of 10 files · 50%");
    expect(target.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("50");
  });

  it("shows no percent while the run has no figure yet, only what is happening", () => {
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(
      mount(ProgressRing, { target, props: { targetPct: 0, label: "Compressing photos" } }),
    );
    flushSync();
    expect(target.querySelector('[role="status"]')?.textContent).toBe("Compressing photos");
    expect(target.querySelector('[role="progressbar"]')?.hasAttribute("aria-valuenow")).toBe(false);
    expect(target.textContent).not.toContain("%");
  });
});

describe("ProgressRing percentage", () => {
  const shown = () => parseInt(document.querySelector(".pct")!.textContent!);

  function mountAt80() {
    const target = document.createElement("div");
    document.body.append(target);
    instances.push(mount(ProgressRing, { target, props: { targetPct: 80, label: "Compressing" } }));
    flushSync();
  }

  it("shows the target at once when reduced motion is on", () => {
    reducedMotion.current = true;
    mountAt80();
    expect(document.querySelector(".pct")!.textContent).toBe("80%");
  });

  it("counts up when reduced motion is off", async () => {
    mountAt80();
    expect(shown()).toBe(0);
    await vi.waitFor(() => expect(shown()).toBeGreaterThan(0), { interval: 5 });
    expect(shown()).toBeLessThan(80);
  });
});
