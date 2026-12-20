// End-to-end suite: drives the real debug app (built by `pnpm e2e:build` with the
// `e2e` Cargo feature) through the WebDriver server embedded in it.
import path from "node:path";
import { browser } from "@wdio/globals";

const binary = path.resolve(
  import.meta.dirname,
  `../src-tauri/target/debug/revault${process.platform === "win32" ? ".exe" : ""}`,
);

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: ["./specs/*.e2e.ts"],
  maxInstances: 1,
  capabilities: [{ browserName: "tauri" }],
  // REVAULT_E2E_LOG_DIR (the corpus CI job) keeps the app's stderr there, to read a failure by.
  outputDir: process.env.REVAULT_E2E_LOG_DIR,
  services: [
    [
      "@wdio/tauri-service",
      {
        appBinaryPath: binary,
        driverProvider: "embedded",
        captureBackendLogs: !!process.env.REVAULT_E2E_LOG_DIR,
      },
    ],
  ],
  framework: "mocha",
  // The customer corpus (REVAULT_TEST_MEDIA) runs batches for minutes in this debug build.
  mochaOpts: { ui: "bdd", timeout: process.env.REVAULT_TEST_MEDIA ? 1_800_000 : 180_000 },
  reporters: ["spec"],
  logLevel: "warn",
  waitforTimeout: 20_000,
  // The service polls window states before each lookup through tauri-plugin-wdio,
  // which this app does not ship (5 s stall per command). An explicit switch to
  // the one window turns that polling off.
  before: async () => {
    await browser.switchToWindow(await browser.getWindowHandle());
  },
};
