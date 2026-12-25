<script lang="ts">
  import { openUrl } from "#lib/ipc/index.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { isUpdateProcessing, updates } from "./updates.ts";
  import Button from "#lib/ui/Button.svelte";
  import { progressPercent, shouldShowUpdateDialog } from "./updatePresentation";

  const updateStatus = updates.status;
  const pendingUpdate = updates.pendingUpdate;
  const updateProgress = updates.progress;
  const updateErrorOperation = updates.errorOperation;
  const canShowDialog = updates.canShowDialog;

  let percent = $derived(progressPercent($updateProgress));
  let visible = $derived(
    shouldShowUpdateDialog(
      $updateStatus,
      $canShowDialog,
      $pendingUpdate !== null,
      $updateErrorOperation,
    ),
  );
  let isDownloadError = $derived($updateStatus === "error" && $updateErrorOperation === "download");
  let isInstallError = $derived($updateStatus === "error" && $updateErrorOperation === "install");
  let isRestartError = $derived(
    $updateStatus === "readyToRestart" && $updateErrorOperation === "restart",
  );

  let title = $derived.by(() => {
    if (isRestartError) return t("updates.restartErrorTitle");
    if (isInstallError) return t("updates.installErrorTitle");
    if ($updateStatus === "installing") return t("updates.installingTitle");
    if ($updateStatus === "readyToRestart") return t("updates.readyTitle");
    if (isDownloadError) return t("updates.errorTitle");
    return t("updates.availableTitle");
  });
  let isError = $derived(isRestartError || isInstallError || isDownloadError);
  // The store starts neither a retry nor a restart while a job runs.
  let blocked = $derived($isUpdateProcessing && (isError || $updateStatus === "readyToRestart"));
  // Announce state changes only, never byte-level download progress.
  let statusAnnouncement = $derived.by(() => {
    if (!visible || !$pendingUpdate || isError) return "";
    if ($updateStatus === "available")
      return t("updates.availableAnnouncement", { version: $pendingUpdate.version });
    if ($updateStatus === "downloading") return t("updates.downloading");
    return title;
  });

  function postpone() {
    updates.defer();
  }

  function openReleasePage() {
    void openUrl("https://github.com/revaultapp/revault/releases/latest");
  }

  function handleKeydown(event: KeyboardEvent) {
    // The Escape that closes a dialog or a sheet reaches the window too.
    if (document.querySelector('dialog[open], [aria-modal="true"]')) return;
    if (event.key === "Escape" && visible && $updateStatus === "available") postpone();
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="visually-hidden" role="status" aria-live="polite">{statusAnnouncement}</div>
<div class="visually-hidden" role="alert">{visible && isError ? title : ""}</div>

{#if visible && $pendingUpdate}
  <div
    class="update-dialog"
    role="dialog"
    aria-modal="false"
    aria-labelledby="update-dialog-title"
    aria-describedby="update-dialog-description"
  >
    <div class="dialog-copy">
      <h2 id="update-dialog-title">{title}</h2>
      <p id="update-dialog-description" class:error={isError && !blocked}>
        {#if blocked}
          {t("updates.busy")}
        {:else if isRestartError}
          {t("updates.restartErrorDescription")}
        {:else if isInstallError}
          {t("updates.installErrorDescription")}
        {:else if $updateStatus === "installing"}
          {t("updates.installingDescription", { version: $pendingUpdate.version })}
        {:else if $updateStatus === "readyToRestart"}
          {t("updates.readyDescription", { version: $pendingUpdate.version })}
        {:else if isDownloadError}
          {t("updates.errorDescription")}
        {:else}
          {t("updates.availableDescription", { version: $pendingUpdate.version })}
        {/if}
      </p>

      {#if $updateStatus === "available" && $pendingUpdate.notes}
        <p class="release-notes">{$pendingUpdate.notes}</p>
      {/if}

      {#if $updateStatus === "downloading"}
        <div class="progress-block">
          <div
            class="progress-track"
            class:progress-track--indeterminate={percent === null}
            role="progressbar"
            aria-label={t("updates.downloadProgressLabel")}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent ?? undefined}
          >
            <span class="progress-fill" style:--progress={percent ?? 0}></span>
          </div>
          <span class="progress-copy">
            {#if $updateProgress.total > 0}
              {t("updates.downloadProgress", {
                downloaded: formatBytes($updateProgress.downloaded),
                total: formatBytes($updateProgress.total),
              })}
            {:else}
              {t("updates.downloading")}
            {/if}
          </span>
        </div>
      {/if}
    </div>

    <div class="dialog-actions">
      {#if $updateStatus === "available"}
        <Button onclick={updates.download}>{t("updates.updateNow")}</Button>
        <Button variant="quiet" size="sm" onclick={postpone}>{t("updates.later")}</Button>
      {:else if isDownloadError || isInstallError}
        <Button disabled={blocked} onclick={isInstallError ? updates.restart : updates.download}>
          {t("updates.tryAgain")}
        </Button>
        <Button variant="quiet" size="sm" onclick={openReleasePage}>
          {t("updates.downloadManually")}
        </Button>
      {:else if $updateStatus === "readyToRestart"}
        <Button disabled={blocked} onclick={updates.restart}>
          {isRestartError ? t("updates.tryAgain") : t("updates.restart")}
        </Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* At the foot of its place in the menu; too tall for it, it scrolls from its title. */
  .update-dialog {
    margin: auto 0 6px;
    padding: 14px;
    border-radius: var(--radius-lg);
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    font-size: 14px;
    line-height: 1.35;
  }

  .dialog-copy h2 {
    margin-bottom: 4px;
    font-size: var(--text-base);
    font-weight: 600;
  }

  .dialog-copy p {
    text-wrap: pretty;
  }

  .release-notes {
    display: -webkit-box;
    overflow: hidden;
    margin-top: 4px;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .progress-track {
    height: 8px;
    margin: 10px 0 6px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--well);
    box-shadow: var(--well-shadow);
  }

  .progress-fill {
    display: block;
    width: calc(var(--progress) * 1%);
    height: 100%;
    border-radius: inherit;
    background: var(--gem);
  }

  .progress-track--indeterminate .progress-fill {
    width: 100%;
    animation: breathe 1.6s ease-in-out infinite alternate;
  }

  .progress-copy {
    font-variant-numeric: tabular-nums;
  }

  /* The menu is narrow: a long label takes two lines. */
  .dialog-actions {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
  }

  .dialog-actions:not(:empty) {
    margin-top: 12px;
  }

  /* In the smallest window the menu has 180 px for it. */
  @media (max-height: 700px) {
    .update-dialog {
      padding-block: 10px;
    }

    .release-notes {
      display: none;
    }

    /* A failure has two ways out, and both have to be in sight. Still read by a screen reader. */
    .error {
      position: absolute;
      clip-path: inset(50%);
    }

    .dialog-copy h2 {
      margin-bottom: 0;
    }

    .dialog-actions:not(:empty) {
      gap: 0;
      margin-top: 6px;
    }
  }
</style>
