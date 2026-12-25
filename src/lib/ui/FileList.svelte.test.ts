import { afterEach, describe, expect, it, vi } from "vitest";
import { createRawSnippet, flushSync, mount, unmount } from "svelte";

import FileList from "./FileList.svelte";
import FileRow from "./FileRow.svelte";
import Notice from "./Notice.svelte";

let instance: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (instance) await unmount(instance);
  document.body.replaceChildren();
});

const html = (inner: string) => createRawSnippet(() => ({ render: () => `<span>${inner}</span>` }));

describe("FileList", () => {
  it("is a named region whose list the keyboard can reach and scroll", () => {
    instance = mount(FileList, {
      target: document.body,
      props: {
        title: "86 photos",
        children: createRawSnippet(() => ({ render: () => "<li>a</li>" })),
      },
    });
    flushSync();
    const list = document.querySelector("ul")!;
    // Without a role WebKit forgets that a list with no markers is one.
    expect(list.getAttribute("role")).toBe("list");
    expect(list.tabIndex).toBe(0);
    for (const el of [list, document.querySelector("section")!])
      expect(document.getElementById(el.getAttribute("aria-labelledby")!)?.textContent).toBe(
        "86 photos",
      );
  });
});

it("FileList: one press goes past every row, to what follows them", () => {
  instance = mount(FileList, {
    target: document.body,
    props: {
      title: "500 photos",
      children: createRawSnippet(() => ({ render: () => "<li><button>Remove</button></li>" })),
      footer: createRawSnippet(() => ({ render: () => "<button>Same folder</button>" })),
    },
  });
  flushSync();
  const skip = document.querySelector<HTMLAnchorElement>("a.skip-link")!;
  const list = document.querySelector("ul")!;
  const after = (a: Node, b: Node) =>
    (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
  expect(after(skip, list)).toBe(true);
  skip.click();
  expect(after(list, document.activeElement!)).toBe(true);
  expect(after(document.activeElement!, document.querySelector("footer button")!)).toBe(true);
});

describe("FileRow", () => {
  it("keeps its actions in the page while they rest, so the keyboard gets to them", () => {
    instance = mount(FileRow, {
      target: document.body,
      props: {
        name: "a.jpg",
        actions: createRawSnippet(() => ({ render: () => "<button>Remove</button>" })),
      },
    });
    flushSync();
    const button = document.querySelector<HTMLButtonElement>(".actions button")!;
    button.focus();
    expect(document.activeElement).toBe(button);
    expect(button.closest("[hidden], [inert], [aria-hidden=true]")).toBeNull();
  });

  it("is only a button in a list where one file is picked", () => {
    const onpress = vi.fn();
    const props = $state({
      name: "a.jpg",
      failed: true,
      detail: html("Damaged"),
      pressed: true,
      onpress,
    });
    instance = mount(FileRow, { target: document.body, props });
    flushSync();
    const row = document.querySelector("button")!;
    expect(row.getAttribute("aria-pressed")).toBe("true");
    expect(row.textContent).toContain("Damaged");
    row.click();
    expect(onpress).toHaveBeenCalledOnce();
    Object.assign(props, { onpress: undefined });
    flushSync();
    expect(document.querySelector("button")).toBeNull();
  });
});

it("Notice: only an error is announced", () => {
  const props = $state({ error: false, children: html("There are HEIC photos") });
  instance = mount(Notice, { target: document.body, props });
  flushSync();
  expect(document.querySelector("[role=alert]")).toBeNull();
  props.error = true;
  flushSync();
  expect(document.querySelector("[role=alert]")?.textContent).toContain("HEIC");
});
