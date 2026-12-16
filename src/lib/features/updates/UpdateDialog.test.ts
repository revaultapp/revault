import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";

const source = readFileSync("src/lib/features/updates/UpdateDialog.svelte", "utf8");
const settingsSource = readFileSync("src/lib/features/settings/SettingsPage.svelte", "utf8");

describe("UpdateDialog accessibility contract", () => {
  it("is a labelled non-modal dialog with live progress", () => {
    expect(source).toMatch(/role="dialog"/);
    expect(source).toMatch(/aria-modal="false"/);
    expect(source).toMatch(/aria-labelledby=/);
    expect(source).toMatch(/role="progressbar"/);
    expect(source).toMatch(/aria-live="polite"/);
    expect(source).toMatch(/role="status"/);
  });

  it("announces state changes and errors, not every downloaded byte", () => {
    expect(source).toMatch(/role="alert"/);
    expect(source).not.toMatch(/class="dialog-copy"[^>]*aria-live/);
    expect(settingsSource).not.toMatch(/class="version-copy"[^>]*aria-live/);
  });

  it("only handles Escape while the dialog is visible", () => {
    expect(source).toMatch(/event\.key === "Escape" && visible &&/);
  });

  it("exposes update, later, retry, and restart actions", () => {
    expect(source).toContain("updates.download");
    expect(source).toContain("updates.defer");
    expect(source).toContain("updates.restart");
    expect(source).toContain('t("updates.tryAgain")');
  });

  it("offers the trusted release page when installation fails", () => {
    expect(source).toContain("openUrl");
    expect(source).toContain("https://github.com/revaultapp/revault/releases/latest");
    expect(source).toContain('t("updates.downloadManually")');
    expect(source).toContain("isInstallError");
    expect(source).toContain('t("updates.installErrorTitle")');
  });

  it("keeps compact download progress visible in Settings", () => {
    expect(settingsSource).toContain("updates.progress");
    expect(settingsSource).toContain('t("settings.updateDownloadingProgress"');
  });
});
