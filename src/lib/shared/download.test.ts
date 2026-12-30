import { expect, it, vi } from "vitest";
import { get } from "svelte/store";
import { invoke } from "@tauri-apps/api/core";
import { onDemandDownload } from "./download.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

it("goes on showing a download to who leaves the page and comes back", async () => {
  let arrived = () => {};
  vi.mocked(invoke).mockImplementation(((command: string) =>
    command === "get"
      ? new Promise<void>((resolve) => (arrived = resolve))
      : Promise.resolve(false)) as never);
  const tool = onDemandDownload("has", "get", "progress");
  await tool.check(); // the page opens
  const download = tool.download();
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("get"));

  await tool.check(); // the page opens again
  expect(get(tool.status)).toBe("downloading");

  arrived();
  await download;
  expect(get(tool.status)).toBe("ready");
});
