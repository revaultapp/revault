import { createRawSnippet } from "svelte";
import { describe, expect, it } from "vitest";
import { toolbar, useToolbar } from "./toolbar.svelte.ts";

const snippet = () => createRawSnippet(() => ({ render: () => "<span></span>" }));

describe("useToolbar", () => {
  it("shows a page's actions and clears them when the page unmounts", () => {
    const actions = snippet();
    const stop = useToolbar(actions);
    expect(toolbar.actions).toBe(actions);
    stop();
    expect(toolbar.actions).toBeNull();
  });

  it("does not wipe the next page's actions when the previous page unmounts late", () => {
    const stopOld = useToolbar(snippet());
    const next = snippet();
    const stopNext = useToolbar(next);
    stopOld();
    expect(toolbar.actions).toBe(next);
    stopNext();
  });
});
