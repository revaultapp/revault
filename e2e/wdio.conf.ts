// End-to-end suite: drives the real debug app (built by `pnpm e2e:build` with the
// `e2e` Cargo feature) through the WebDriver server embedded in it.
import path from "node:path";
import { browser } from "@wdio/globals";

// shortcut: macOS/Linux binary name only, add ".exe" when a Windows leg is added.
const binary = path.resolve(import.meta.dirname, "../src-tauri/target/debug/revault");

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: ["./specs/*.e2e.ts"],
  maxInstances: 1,
  capabilities: [{ browserName: "tauri" }],
  services: [["@wdio/tauri-service", { appBinaryPath: binary, driverProvider: "embedded" }]],
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 180_000 },
  reporters: ["spec"],
  logLevel: "warn",
  waitforTimeout: 20_000,
  // The service polls window states before each lookup through tauri-plugin-wdio,
  // which this app does not ship (5 s stall per command). An explicit switch to
  // the one window turns that polling off.
  before: async () => {
    await browser.switchToWindow(await browser.getWindowHandle());
    // WebKitGTK only: a script sent while freshApp's reload is still loading hangs
    // until the script timeout (30 s by default); waitUntil then simply retries.
    if (process.platform === "linux") await browser.setTimeout({ script: 3_000 });
  },
};
