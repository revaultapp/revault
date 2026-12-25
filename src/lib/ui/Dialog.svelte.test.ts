import { afterEach, describe, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import Dialog from "./Dialog.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  instance = undefined;
  document.body.replaceChildren();
});

describe("Dialog", () => {
  it("is modal, named by its question, and gives the focus back when it goes", async () => {
    const opener = document.createElement("button");
    document.body.append(opener);
    opener.focus();
    const showModal = vi.spyOn(HTMLDialogElement.prototype, "showModal");
    const onclose = vi.fn();
    instance = mount(Dialog, {
      target: document.body,
      props: {
        title: "Move 3 copies to the Trash?",
        onclose,
        children: createRawSnippet(() => ({ render: () => "<p>You can get them back.</p>" })),
        actions: createRawSnippet(() => ({ render: () => "<button>Cancel</button>" })),
      },
    });
    flushSync();
    const dialog = document.querySelector("dialog")!;
    expect(showModal).toHaveBeenCalledOnce();
    expect(document.getElementById(dialog.getAttribute("aria-labelledby")!)?.textContent).toBe(
      "Move 3 copies to the Trash?",
    );
    expect(
      document.getElementById(dialog.getAttribute("aria-describedby")!)?.textContent?.trim(),
    ).toBe("You can get them back.");
    dialog.querySelector("button")!.focus();

    // What the browser does on Escape.
    dialog.close();
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce());

    await unmount(instance!);
    instance = undefined;
    expect(document.activeElement).toBe(opener);
  });
});
