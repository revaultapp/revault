import { afterEach, expect, it } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import LatestJobs from "./LatestJobs.svelte";
import { history } from "#lib/shared/history.ts";

let list: ReturnType<typeof mount>;
afterEach(async () => {
  await unmount(list);
  history.reset();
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
