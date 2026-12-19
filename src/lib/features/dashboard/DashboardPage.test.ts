import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { get } from "svelte/store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import DashboardPage from "./DashboardPage.svelte";
import { savings } from "#lib/shared/savings.ts";
import { activePage, activeTool } from "#lib/shared/nav.ts";

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

async function render() {
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(DashboardPage, { target }));
  await tick();
  flushSync();
  return target;
}

describe("Home", () => {
  it("welcomes a first run instead of showing zeros", async () => {
    const target = await render();
    expect(target.querySelector("#hero-title")?.textContent).toBe("Your files, lighter and yours");
    expect(target.querySelector(".hero-value")).toBeNull();
  });

  it("leads with the one figure once something was saved", async () => {
    savings.add(5 * 1024 * 1024);
    savings.incrementOps(3);
    const target = await render();
    expect(target.querySelector("#hero-title")?.textContent).toBe("Recovered");
    expect(target.querySelector(".hero-line")?.textContent).toBe(
      "across 3 files since you installed ReVault",
    );
  });

  it("opens each of the three tasks, Compress first in Optimize", async () => {
    const target = await render();
    const tasks = [...target.querySelectorAll<HTMLButtonElement>(".task")];
    expect(tasks.map((t) => t.querySelector(".task-title")?.textContent)).toEqual([
      "Make photos smaller",
      "Remove hidden details",
      "Find repeated photos",
    ]);
    activeTool.set("resize");
    tasks[0].click();
    expect(get(activePage)).toBe("optimize");
    expect(get(activeTool)).toBe("compress");
    tasks[2].click();
    expect(get(activePage)).toBe("duplicates");
  });

  it("keeps the folder scan as the app's only gradient button", () => {
    const source = readFileSync("src/lib/features/dashboard/DashboardPage.svelte", "utf8");
    expect(source.match(/linear-gradient\(/g)).toHaveLength(1);
    expect(source).toMatch(/\.scan-cta\s*\{[^}]*linear-gradient\(135deg, var\(--chart-hero-a\)/);
  });
});
