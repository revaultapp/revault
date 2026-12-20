import { $, expect } from "@wdio/globals";
import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import path from "node:path";
import { APP_BINARY, FIXTURES, copyInto, freshApp, workDir } from "../helpers.ts";

/**
 * A right-click verb as the file manager runs it: a second `revault --action …`
 * process, which hands its arguments and working folder to the running app and exits.
 */
function rightClick(action: string, cwd: string, ...paths: string[]) {
  const r = spawnSync(APP_BINARY, ["--action", action, ...paths], { cwd, timeout: 30_000 });
  expect(r.status).toBe(0);
}

describe("open with (right-click)", () => {
  before(freshApp);

  it("queues the files on Optimize and runs nothing until asked", async () => {
    const dir = workDir();
    const jpg = copyInto(dir, path.join(FIXTURES, "photo_gps_iptc.jpg"));
    copyInto(dir, path.join(FIXTURES, "portrait_orientation6.png"));
    const before = readdirSync(dir);

    // Windows starts one process per selected file; both land in one list.
    // The second passes a relative path, resolved against its own folder.
    rightClick("optimize", dir, jpg);
    rightClick("optimize", dir, "portrait_orientation6.png");

    await expect($("aside").$("button*=Optimize")).toHaveAttribute("aria-current", "page");
    // CSS, not `aria/`: WebdriverIO reads a selector ending in .jpg/.png as an image file.
    await $('[aria-label="Remove photo_gps_iptc.jpg from the list"]').waitForExist();
    await $('[aria-label="Remove portrait_orientation6.png from the list"]').waitForExist();
    // Queued, not processed: nothing was written next to the inputs.
    expect(readdirSync(dir)).toEqual(before);
  });
});
