import { afterEach, describe, expect, it } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import Button from "./Button.svelte";

const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
});

describe("Button", () => {
  it("stays disabled while loading even when disabled={false} is passed", () => {
    const target = document.createElement("div");
    document.body.append(target);
    const children = createRawSnippet(() => ({ render: () => "<span>Go</span>" }));
    instances.push(mount(Button, { target, props: { loading: true, disabled: false, children } }));
    flushSync();

    expect(target.querySelector("button")?.disabled).toBe(true);
  });
});
