import { afterEach, describe, expect, it } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";
import ActionPanel from "./ActionPanel.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  instance = undefined;
  document.body.replaceChildren();
});

const text = (html: string) => createRawSnippet(() => ({ render: () => `<span>${html}</span>` }));

function render(props: Record<string, unknown>) {
  instance = mount(ActionPanel, { target: document.body, props });
  flushSync();
  return document.querySelector("section")!;
}

describe("ActionPanel", () => {
  it("is a region named by its title, with one figure and its unit", () => {
    const panel = render({ title: "Estimated saving", figure: "−76", unit: "%" });
    const name = document.getElementById(panel.getAttribute("aria-labelledby")!)!;
    expect([name.tagName, name.textContent]).toEqual(["H2", "Estimated saving"]);
    expect(panel.querySelector(".figure")?.textContent?.trim()).toBe("−76 %");
  });

  it("takes its sentence as the heading when it has no title", () => {
    const panel = render({ headline: "Done: 19.8 MB smaller" });
    expect(panel.querySelectorAll("h2")).toHaveLength(1);
    expect(document.getElementById(panel.getAttribute("aria-labelledby")!)?.textContent).toContain(
      "19.8 MB",
    );
  });

  it("has no tray without buttons or a note", () => {
    expect(render({ headline: "Done" }).querySelector(".tray")).toBeNull();
    expect(render({ headline: "Done", actions: text("Go") })).not.toBeNull();
    expect(document.querySelectorAll(".tray")).toHaveLength(1);
  });
});
