import { afterEach, describe, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";

import ProgressRing from "./ProgressRing.svelte";

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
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
