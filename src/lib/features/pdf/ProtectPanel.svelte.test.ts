import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import ProtectPanel from "./ProtectPanel.svelte";
import { clearLock, setLockFile } from "./protect.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
// SegmentedControl measures itself; jsdom has no ResizeObserver.
vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

const mockInvoke = invoke as ReturnType<typeof vi.fn>;
const instances: ReturnType<typeof mount>[] = [];

afterEach(async () => {
  await Promise.all(instances.splice(0).map((instance) => unmount(instance)));
  document.body.replaceChildren();
  clearLock();
  mockInvoke.mockReset();
});

function render() {
  setLockFile("/docs/contract.pdf");
  const target = document.createElement("div");
  document.body.append(target);
  instances.push(mount(ProtectPanel, { target }));
  flushSync();
  return target;
}

function type(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

const action = (target: HTMLElement) => target.querySelector<HTMLButtonElement>(".action-btn")!;

describe("ProtectPanel", () => {
  it("needs matching passwords and toggles their visibility", () => {
    const target = render();
    const password = target.querySelector<HTMLInputElement>("#pdf-password")!;
    const confirm = target.querySelector<HTMLInputElement>("#pdf-password-confirm")!;
    expect(target.querySelector("label[for=pdf-password]")).not.toBeNull();
    expect(action(target).disabled).toBe(true);

    type(password, "s3cret");
    type(confirm, "s3cre");
    expect(confirm.getAttribute("aria-invalid")).toBe("true");
    expect(target.querySelector("#pdf-password-mismatch")).not.toBeNull();
    expect(action(target).disabled).toBe(true);

    type(confirm, "s3cret");
    expect(action(target).disabled).toBe(false);

    const toggle = target.querySelector<HTMLButtonElement>(".reveal-btn")!;
    expect(password.type).toBe("password");
    toggle.click();
    flushSync();
    expect(password.type).toBe("text");
    expect(confirm.type).toBe("text");
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
  });

  it("shows a wrong password as an alert and keeps what was typed", async () => {
    mockInvoke.mockRejectedValueOnce({ kind: "failed", message: "Wrong password" });
    const target = render();
    const unlock = [...target.querySelectorAll("button")].find((b) =>
      b.textContent?.includes("Remove password"),
    )!;
    unlock.click();
    flushSync();
    const password = target.querySelector<HTMLInputElement>("#pdf-password")!;
    type(password, "nope");

    action(target).click();
    await vi.waitFor(() => expect(target.querySelector("[role=alert]")).not.toBeNull());
    await tick();

    expect(mockInvoke).toHaveBeenCalledWith("unlock_pdf", expect.anything());
    expect(target.querySelector("[role=alert]")?.textContent).toContain("Wrong password");
    expect(password.value).toBe("nope");
  });

  it("warns that Apple Preview may not open a non-ASCII password, only when adding one", () => {
    const target = render();
    const password = target.querySelector<HTMLInputElement>("#pdf-password")!;
    const note = () => target.querySelector("#pdf-password-ascii");

    type(password, "plain-ascii 123!");
    expect(note()).toBeNull();
    expect(password.hasAttribute("aria-describedby")).toBe(false);

    type(password, "contraseña");
    expect(note()?.textContent).toContain("Apple Preview");
    expect(password.getAttribute("aria-describedby")).toBe("pdf-password-ascii");

    [...target.querySelectorAll("button")]
      .find((b) => b.textContent?.includes("Remove password"))!
      .click();
    flushSync();
    expect(note()).toBeNull();
  });
});
