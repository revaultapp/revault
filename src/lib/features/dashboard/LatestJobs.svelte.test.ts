import { afterEach, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import { get } from "svelte/store";
import LatestJobs from "./LatestJobs.svelte";
import Layout from "../../../routes/+layout.svelte";
import { createHistoryStore, history } from "#lib/shared/history.ts";
import { clearDropNews, dropNews } from "#lib/shared/nav.ts";
import { createSavingsStore, recordResult, savings } from "#lib/shared/savings.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => []), isTauri: () => false }));

let list: ReturnType<typeof mount>;
afterEach(async () => {
  await unmount(list);
  history.reset();
  clearDropNews();
});

it("names each job by its folder or by its files, with how it went; nothing without jobs", () => {
  list = mount(LatestJobs, { target: document.body });
  flushSync();
  expect(document.querySelector("section")).toBeNull();

  history.recordJob("pdf", ["/a/1.pdf"], 100, 0);
  history.recordJob("img", ["/a/1.jpg", "/b/2.jpg"], 100, -5);
  history.recordJob("img", ["/Clara’s wedding/1.jpg"], 100, 76);
  flushSync();
  const rows = [...document.querySelectorAll("li")].map((li) => li.textContent);
  expect(rows).toEqual(["Clara’s wedding −76%", "2 photos +5%", "a 0%"]);
});

it("Clear empties the list for good, and nothing else", () => {
  recordResult("img", 2, 1000, 400, 600, ["/Clara’s wedding/1.jpg", "/Clara’s wedding/2.jpg"]);
  history.setDuplicates({ ts: 1, mode: "exact", copies: 3, bytes: 900, old: true });
  dropNews.set({ video: ["/a.mov"], pdf: [], unopened: [] });
  const [before, total] = [get(history), get(savings)];
  const children = createRawSnippet(() => ({ render: () => "<p>page</p>" }));
  list = mount(Layout, { target: document.body, props: { children } });
  flushSync();
  const status = document.querySelector(".notice > [role=status]")!;
  const button = document.querySelector<HTMLElement>(".notice section button")!;
  const menu = document.querySelector("nav")!.textContent;
  expect(before.jobs).toHaveLength(1);
  expect(status.textContent?.trim()).toBe("");

  button.focus();
  button.click();
  flushSync();
  expect(document.querySelector(".notice section")).toBeNull();
  expect(status.isConnected && status.textContent?.trim()).toBe("List cleared.");
  expect(document.activeElement?.textContent?.trim()).toBe("Home");
  expect(document.querySelector("nav")!.textContent).toBe(menu);
  expect(menu).toMatch(/Video\s*1/);
  expect(get(savings)).toEqual(total);

  // What the next start of the app reads.
  expect(JSON.stringify({ ...localStorage })).not.toContain("Clara");
  expect(get(createHistoryStore())).toEqual({ ...before, jobs: [] });
  expect(get(createSavingsStore())).toEqual(total);

  // A job that ends later starts the list again, and the next clearing is said again.
  history.recordJob("pdf", ["/a/1.pdf"], 100, 50);
  flushSync();
  expect(document.querySelectorAll(".notice li")).toHaveLength(1);
  expect(status.textContent?.trim()).toBe("");
});
