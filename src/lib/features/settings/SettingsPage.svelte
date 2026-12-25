<script lang="ts">
  import { tick } from "svelte";
  import { theme } from "./theme.ts";
  import type { Theme } from "./theme.ts";
  import {
    defaultOutputDir,
    defaultImagePreset,
    defaultVideoPreset,
    defaultVideoPrivacy,
  } from "./settings.ts";
  import type { QualityPreset } from "#lib/features/optimize/compress.ts";
  import type { VideoPreset, PrivacyMode } from "#lib/features/video/video.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { browseOutputDir } from "#lib/ipc/index.ts";
  import { getLocale, setLocale, t } from "#lib/shared/locale.svelte.ts";
  import { updates } from "#lib/features/updates/updates.ts";
  import type { Locale } from "#lib/shared/i18n/index.ts";
  import ActionPanel from "#lib/ui/ActionPanel.svelte";
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import ToolLayout from "#lib/ui/ToolLayout.svelte";
  import ValueButton from "#lib/ui/ValueButton.svelte";

  const REMEMBER = "remember";
  const updateStatus = updates.status;
  const pendingUpdate = updates.pendingUpdate;
  const updateProgress = updates.progress;
  const updateErrorOperation = updates.errorOperation;

  let remember = $derived({
    value: REMEMBER,
    label: t("settings.defaultRememberLast"),
    hint: t("settings.defaultRememberLastHint"),
  });

  const qualities = (high: string, balanced: string, smallest: string) => [
    remember,
    { value: "HighQuality", label: high, hint: t("compress.qualityHigh") },
    { value: "Balanced", label: balanced, hint: t("compress.qualityBalanced") },
    { value: "Smallest", label: smallest, hint: t("compress.qualitySmallest") },
  ];

  // The names are the ones each tool shows.
  let defaults = $derived([
    {
      id: "image",
      label: t("settings.defaultImagePresetLabel"),
      options: qualities(
        t("common.qualityHighQuality"),
        t("common.qualityBalanced"),
        t("common.qualitySmallest"),
      ),
      value: $defaultImagePreset ?? REMEMBER,
      set: (v: string) => defaultImagePreset.set(v === REMEMBER ? null : (v as QualityPreset)),
    },
    {
      id: "video",
      label: t("settings.defaultVideoPresetLabel"),
      options: qualities(
        t("video.presetHighQuality"),
        t("video.presetBalanced"),
        t("video.presetSmallest"),
      ),
      value: $defaultVideoPreset ?? REMEMBER,
      set: (v: string) => defaultVideoPreset.set(v === REMEMBER ? null : (v as VideoPreset)),
    },
    {
      id: "privacy",
      label: t("settings.defaultVideoPrivacyLabel"),
      options: [
        remember,
        { value: "off", label: t("video.privacyOff"), hint: t("settings.privacyOffHint") },
        { value: "smart", label: t("video.privacySmart"), hint: t("settings.privacySmartHint") },
        {
          value: "gps_only",
          label: t("video.privacyGpsOnly"),
          hint: t("settings.privacyGpsOnlyHint"),
        },
        { value: "full", label: t("video.privacyFull"), hint: t("settings.privacyFullHint") },
      ],
      value: $defaultVideoPrivacy ?? REMEMBER,
      set: (v: string) => defaultVideoPrivacy.set(v === REMEMBER ? null : (v as PrivacyMode)),
    },
  ]);

  let languages: { value: Locale; label: string }[] = $derived([
    { value: "en", label: t("settings.languageEnglish") },
    { value: "es", label: t("settings.languageSpanish") },
    { value: "fr", label: t("settings.languageFrench") },
    { value: "de", label: t("settings.languageGerman") },
    { value: "pt", label: t("settings.languagePortuguese") },
  ]);

  // The controls say their own value; this says what changes away from the focus.
  let announcement = $state("");

  let folderControl: HTMLElement | undefined = $state();
  let folderHint = $derived(
    $defaultOutputDir
      ? t("settings.outputOtherHint", {
          // The root of a disk ("D:\") has no last part.
          folder: $defaultOutputDir.split(/[\\/]/).pop() || $defaultOutputDir,
        })
      : t("settings.outputSameHint"),
  );

  async function pickOutputDir() {
    const dir = await browseOutputDir();
    if (!dir) return;
    defaultOutputDir.set(dir);
    announcement = folderHint;
  }

  async function chooseWhere(id: string) {
    if (id === "same") {
      defaultOutputDir.set(null);
      announcement = folderHint;
    } else if (!$defaultOutputDir) {
      await pickOutputDir();
      // Without a folder the choice goes back, and the focus with it.
      await tick();
      folderControl?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    }
  }

  // The check at startup is silent: its result shows only to who asked for one.
  let askedForUpdate = $state(false);
  let updateButton: HTMLButtonElement | undefined = $state();

  async function checkForUpdates() {
    askedForUpdate = false;
    announcement = "";
    await updates.manualCheck();
    askedForUpdate = true;
    announcement = version.text;
  }

  // The button is off while it waits, and a browser may drop the focus then.
  async function runVersion() {
    await version.run?.();
    await tick();
    if (document.activeElement === document.body) updateButton?.focus();
  }

  /** What the foot of the green panel says, and its button. With no `run`, there is only to wait. */
  let version = $derived.by((): { text: string; label: string; run?: () => Promise<void> } => {
    const status = $updateStatus;
    const failed = status === "error" ? $updateErrorOperation : null;
    const next = { version: $pendingUpdate?.version ?? __APP_VERSION__ };
    const wait = t("settings.updateWait");
    const retry = t("updates.tryAgain");

    if (status === "checking") return { text: t("settings.updateChecking"), label: wait };
    if (status === "downloading") {
      const { downloaded, total } = $updateProgress;
      const text =
        total > 0
          ? t("settings.updateDownloadingProgress", {
              ...next,
              downloaded: formatBytes(downloaded),
              total: formatBytes(total),
            })
          : t("settings.updateDownloading", next);
      return { text, label: wait };
    }
    if (status === "installing") return { text: t("settings.updateInstalling", next), label: wait };
    if (status === "available") {
      return {
        text: t("settings.updateAvailable", next),
        label: t("updates.updateNow"),
        run: updates.download,
      };
    }
    if (status === "readyToRestart") {
      return {
        text: t("settings.updateReady", next),
        label: t("updates.restart"),
        run: updates.restart,
      };
    }
    if (failed === "download") {
      return {
        text: t("settings.updateDownloadFailed", next),
        label: retry,
        run: updates.download,
      };
    }
    if (failed === "install") {
      return { text: t("settings.updateInstallFailed", next), label: retry, run: updates.restart };
    }
    if (askedForUpdate && failed) {
      return { text: t("settings.updateCheckFailed"), label: retry, run: checkForUpdates };
    }
    return {
      text:
        askedForUpdate && status === "upToDate"
          ? t("settings.updateUpToDate")
          : t("settings.version", { version: __APP_VERSION__ }),
      label: t("settings.checkForUpdates"),
      run: checkForUpdates,
    };
  });
</script>

<ToolLayout>
  <section class="glass starts">
    <h2>{t("settings.defaultsTitle")}</h2>
    <p>{t("settings.defaultsHint")}</p>
    <!-- The role is for WebKit, which forgets that a list with no markers is one. -->
    <ul class="well" role="list">
      {#each defaults as { id, label, options, value, set } (id)}
        <li>
          <div>
            <h3>{label}</h3>
            <p>{options.find((o) => o.value === value)?.hint}</p>
          </div>
          <ValueButton {label} {options} {value} onchange={set} />
        </li>
      {/each}
    </ul>
  </section>

  <section class="glass where">
    <header>
      <div>
        <h2>{t("settings.outputTitle")}</h2>
        <p>{folderHint}</p>
      </div>
      {#if $defaultOutputDir}
        <Button variant="ghost" onclick={pickOutputDir}>{t("settings.outputChange")}</Button>
      {/if}
    </header>
    <div class="folder" bind:this={folderControl}>
      <!-- Bound to the store: a folder dialog closed without a folder leaves the choice as it was. -->
      <SegmentedControl
        segments={[
          { id: "same", label: t("settings.outputSame") },
          { id: "other", label: t("settings.outputOther") },
        ]}
        bind:selected={() => ($defaultOutputDir ? "other" : "same"), chooseWhere}
        label={t("settings.outputTitle")}
      />
    </div>
  </section>

  {#snippet settings()}
    <Card title={t("settings.themeLabel")}>
      <div class="to-edge sides">
        <SegmentedControl
          segments={[
            { id: "light", label: t("settings.themeLight") },
            { id: "dark", label: t("settings.themeDark") },
            { id: "system", label: t("settings.themeSystem") },
          ]}
          selected={$theme}
          onselect={(id) => theme.set(id as Theme)}
          label={t("settings.themeLabel")}
        />
      </div>
    </Card>
    <Card grow>
      <div class="to-edge">
        <ChoiceGroup
          label={t("settings.language")}
          options={languages}
          value={getLocale()}
          onchange={setLocale}
        />
      </div>
    </Card>
  {/snippet}

  {#snippet panel()}
    <ActionPanel
      title={t("settings.privacyTitle")}
      headline={t("settings.privacyHeadline")}
      detail={t("settings.privacyDetail")}
      note={version.text}
    >
      {#snippet actions()}
        <Button bind:el={updateButton} disabled={!version.run} onclick={runVersion}>
          {version.label}
        </Button>
      {/snippet}
    </ActionPanel>
  {/snippet}
</ToolLayout>

<div class="visually-hidden" role="status">{announcement}</div>

<style>
  .starts {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
    padding: 22px 10px 10px;
  }

  .starts > :is(h2, p) {
    padding: 0 14px;
  }

  .starts h2 {
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.03em;
  }

  p {
    color: var(--text-muted);
    text-wrap: pretty;
  }

  ul {
    display: flex;
    flex: 1;
    flex-direction: column;
    margin-top: 16px;
    padding: 0 14px;
    list-style: none;
  }

  li {
    display: flex;
    flex: 1 0 auto;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 72px;
    padding: 8px 0;
  }

  li + li {
    border-top: 1px solid var(--border);
  }

  h3 {
    font-size: var(--text-xl);
    font-weight: 650;
    line-height: 1.25;
    letter-spacing: -0.02em;
  }

  .where {
    flex: none;
    padding: 22px 24px 24px;
  }

  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }

  header p {
    overflow-wrap: anywhere;
  }

  .where h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  .folder {
    width: min(340px, 100%);
    margin: 12px 0 0 -14px;
  }

  /* 10 px from the card's edge, as every well. */
  .to-edge {
    display: flex;
    flex: 1;
    flex-direction: column;
    margin-bottom: -14px;
  }

  .sides {
    margin-inline: -14px;
  }

  @media (max-width: 1080px) {
    header {
      flex-wrap: wrap;
    }
  }
</style>
