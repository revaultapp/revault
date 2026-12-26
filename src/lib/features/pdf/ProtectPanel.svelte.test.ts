import { afterEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import ProtectPanel from "./ProtectPanel.svelte";
import { clearLock, lockPdf, setLockFile } from "./protect.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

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

const removeKind = (target: HTMLElement) =>
  target.querySelectorAll<HTMLButtonElement>("[role=radio]")[1];
const action = (target: HTMLElement) => target.querySelector<HTMLButtonElement>(".action-btn")!;

describe("ProtectPanel", () => {
  it("needs matching passwords and toggles their visibility", () => {
    const target = render();
    const password = target.querySelector<HTMLInputElement>("#pdf-password")!;
    const confirm = target.querySelector<HTMLInputElement>("#pdf-password-confirm")!;
    expect(password.labels?.[0]?.textContent).toContain("Password");
    expect(action(target).disabled).toBe(true);

    type(password, "s3cret");
    type(confirm, "s3cre");
    expect(confirm.getAttribute("aria-invalid")).toBe("true");
    expect(target.querySelector("[role=alert]")?.textContent).toBe("The passwords don’t match");
    expect(action(target).disabled).toBe(true);

    type(confirm, "s3cret");
    expect(action(target).disabled).toBe(false);

    const toggle = target.querySelector<HTMLButtonElement>("button[aria-pressed]")!;
    expect(password.type).toBe("password");
    toggle.click();
    flushSync();
    expect(password.type).toBe("text");
    expect(confirm.type).toBe("text");
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
  });

  it("shows a wrong password as an alert and keeps what was typed", async () => {
    mockInvoke.mockImplementation((command) =>
      command === "unlock_pdf"
        ? Promise.reject({ kind: "failed", message: "Wrong password" })
        : Promise.resolve([1200]),
    );
    const target = render();
    removeKind(target).click();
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
    const note = () => target.querySelector(".form .notice");

    type(password, "plain-ascii 123!");
    expect(note()).toBeNull();

    type(password, "contraseña");
    expect(note()?.textContent).toContain("Preview");
    expect(note()?.closest("[role=status]")).not.toBeNull();

    removeKind(target).click();
    flushSync();
    expect(note()).toBeNull();
  });

  it("forgets the password once the copy is written, and never stores it", async () => {
    mockInvoke.mockImplementation(async (command) =>
      command === "protect_pdf"
        ? { output_path: "/docs/contract_protected.pdf", output_size: 1200, page_count: 3 }
        : [1200],
    );
    const target = render();
    expect(target.textContent).toContain("It can’t be recovered");
    type(target.querySelector<HTMLInputElement>("#pdf-password")!, "s3cret-word");
    type(target.querySelector<HTMLInputElement>("#pdf-password-confirm")!, "s3cret-word");
    action(target).click();
    await vi.waitFor(() => expect(target.textContent).toContain("contract_protected.pdf"));

    expect(JSON.stringify({ ...localStorage })).not.toContain("s3cret-word");
    expect(document.documentElement.outerHTML).not.toContain("s3cret-word");
    [...target.querySelectorAll("button")]
      .find((b) => b.textContent?.trim() === "Another PDF")!
      .click();
    setLockFile("/docs/other.pdf");
    flushSync();
    expect(target.querySelector<HTMLInputElement>("#pdf-password")!.value).toBe("");
  });

  it("starts clean for a PDF that comes from outside, and keeps the last one's result off it", async () => {
    let finish!: (r: unknown) => void;
    mockInvoke.mockImplementation((command) =>
      command === "protect_pdf" ? new Promise((ok) => (finish = ok)) : Promise.resolve([1200]),
    );
    const target = render();
    const fields = () => [...target.querySelectorAll<HTMLInputElement>("input")];
    for (const f of fields()) type(f, "s3cret");
    action(target).click();
    flushSync();

    void setLockFile("/docs/other.pdf");
    flushSync();
    expect(fields().map((f) => f.value)).toEqual(["", ""]);
    finish({ output_path: "/docs/contract_protected.pdf", output_size: 9, page_count: 3 });
    await tick();
    await tick();
    flushSync();
    expect(target.textContent).toContain("other.pdf");
    expect(target.textContent).not.toContain("contract_protected.pdf");
    expect(target.textContent).toContain("Type a password");
  });

  it.each([
    ["the same PDF arrives again", ["/docs/contract.pdf"]],
    ["another one does, and then it", ["/docs/other.pdf", "/docs/contract.pdf"]],
  ])("does not write a second copy while the first is on its way: %s", async (_, arrive) => {
    let finish!: (r: unknown) => void;
    mockInvoke.mockImplementation((command) =>
      command === "protect_pdf" ? new Promise((ok) => (finish = ok)) : Promise.resolve([1200]),
    );
    const target = render();
    for (const f of target.querySelectorAll("input")) type(f, "s3cret");
    action(target).click();
    flushSync();
    for (const path of arrive) {
      void setLockFile(path);
      flushSync();
    }
    expect(action(target).disabled).toBe(true);
    expect(target.querySelector<HTMLElement>(".form")!.inert).toBe(true);
    await lockPdf("protect", "again", null);
    expect(mockInvoke.mock.calls.filter(([command]) => command === "protect_pdf")).toHaveLength(1);

    finish({ output_path: "/docs/contract_protected.pdf", output_size: 9, page_count: 3 });
    await vi.waitFor(() => expect(target.textContent).toContain("contract_protected.pdf"));
    clearLock();
    void setLockFile("/docs/contract.pdf");
    flushSync();
    const fields = [...target.querySelectorAll<HTMLInputElement>("input")];
    expect(fields.map((f) => f.value)).toEqual(["", ""]);
  });

  it("does not say that the original asks for a password: it may only forbid printing", () => {
    const target = render();
    removeKind(target).click();
    flushSync();
    expect(target.querySelector(".tray")?.textContent).toContain("The original is not touched.");
  });
});
