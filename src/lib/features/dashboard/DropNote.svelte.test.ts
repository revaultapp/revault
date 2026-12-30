import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import DropNote from "./DropNote.svelte";
import { activePage, clearDropNews, dropNews } from "#lib/shared/nav.ts";

let note: ReturnType<typeof mount>;
const says = (news: { video?: string[]; pdf?: string[]; unopened?: string[] }) => {
  dropNews.set({ video: [], pdf: [], unopened: [], ...news });
  flushSync();
  return document.querySelector(".notice p")?.textContent;
};

beforeEach(() => {
  note = mount(DropNote, { target: document.body });
});
afterEach(async () => {
  await unmount(note);
  clearDropNews();
  activePage.set("dashboard");
});

it("says what waits and where", () => {
  expect(says({ video: ["a"] })).toBe("1 video is waiting for you in Video.");
  expect(says({ pdf: ["a", "b", "c"] })).toBe("3 PDFs are waiting for you in PDF.");
  expect(says({ video: ["a", "b"], pdf: ["c", "d", "e"] })).toBe(
    "2 videos and 3 PDFs are waiting for you in Video and PDF.",
  );
  // Something waits, so it is news and not an error.
  expect(document.querySelector("[role=alert]")).toBeNull();
});

it("names what was left alone, and counts the rest", () => {
  expect(says({ unopened: ["C:\\x\\a.xlsx"] })).toContain("“a.xlsx” can’t be dropped here.");
  expect(says({ unopened: ["/a.xlsx", "/b.txt", "/c"] })).toContain(
    "“a.xlsx” and 2 more can’t be dropped here.",
  );
});

it("forgets a page's files once the person goes there, and the rest with the button", () => {
  says({ video: ["a", "b"], pdf: ["c", "d", "e"] });
  activePage.set("video");
  flushSync();
  expect(document.querySelector(".notice p")?.textContent).toBe(
    "3 PDFs are waiting for you in PDF.",
  );
  document.querySelector("button")!.click();
  flushSync();
  expect(document.querySelector(".notice")).toBeNull();
});
