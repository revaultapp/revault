<script lang="ts">
  import { Eye, EyeOff } from "@lucide/svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Button from "#lib/ui/Button.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { savings } from "#lib/shared/savings.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfToolView from "./PdfToolView.svelte";
  import ResultCard from "./ResultCard.svelte";
  import {
    resolvedOutputDir,
    revealPdfOutput,
    PDF_SUPPORTED_EXTENSIONS,
    PDF_SUPPORTED_RE,
  } from "./pdf.ts";
  import {
    lockFile,
    isLocking,
    lockResult,
    lockError,
    setLockFile,
    clearLock,
    lockPdf,
    type LockKind,
  } from "./protect.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  // Passwords stay in this component only: gone when it unmounts.
  let kind = $state<LockKind>("protect");
  let password = $state("");
  let confirm = $state("");
  let reveal = $state(false);

  let kinds = $derived([
    { id: "protect", label: t("pdf.protectModeAdd") },
    { id: "unlock", label: t("pdf.protectModeRemove") },
  ] as const);

  // macOS Preview/PDFKit cannot open AES-256 files whose password is not ASCII
  // (pdfium and qpdf can), so warn before the user locks themselves out there.
  let nonAscii = $derived(kind === "protect" && /[^\x00-\x7F]/.test(password));
  let mismatch = $derived(kind === "protect" && confirm !== "" && confirm !== password);
  // Unlock may run with an empty password: restriction-only PDFs open without one.
  let canRun = $derived(kind === "unlock" || (password !== "" && password === confirm));
  // The commonest failure, localized here; other errors show as Rust words them.
  let error = $derived(
    $lockError === "Wrong password" ? t("pdf.protectWrongPassword") : $lockError,
  );

  function handleAdd(paths: string[]) {
    const valid = paths.filter((p) => PDF_SUPPORTED_RE.test(p));
    if (valid.length > 0) setLockFile(valid[0]);
  }

  async function run() {
    if (!canRun) return;
    await lockPdf(kind, password, $resolvedOutputDir);
    if ($lockResult) {
      password = "";
      confirm = "";
      activity.add({ type: "privacy", fileCount: 1, savedBytes: 0 });
      savings.incrementOps(1);
    }
  }
</script>

{#if !$lockFile}
  <div class="mode-empty">
    <DropZone
      onfiles={handleAdd}
      dropTitle={t("pdf.dropTitleProtect")}
      formatTags={["PDF"]}
      acceptedExtensions={PDF_SUPPORTED_RE}
      filePickerName={t("pdf.filePickerName")}
      filePickerExtensions={[...PDF_SUPPORTED_EXTENSIONS]}
    />
  </div>
{:else if $lockResult}
  <ResultCard
    title={$lockResult.outputPath.split(/[\\/]/).pop() ?? ""}
    meta="{formatBytes($lockResult.outputSize)} · {$lockResult.pageCount === 1
      ? t('pdf.pageCountOne', { count: $lockResult.pageCount })
      : t('pdf.pageCountOther', { count: $lockResult.pageCount })}"
    onreveal={() => revealPdfOutput($lockResult!.outputPath)}
    againLabel={t("pdf.protectAnotherAction")}
    onagain={clearLock}
  />
{:else}
  <PdfToolView
    title={$lockFile.name}
    sub={kind === "protect" ? t("pdf.protectHint") : t("pdf.unlockHint")}
    onclear={clearLock}
    {error}
  >
    {#snippet controls()}
      <div class="control-group">
        <span class="label">{t("pdf.modeLabel")}</span>
        <SegmentedControl
          segments={kinds}
          bind:selected={kind}
          label={t("pdf.protectModeAriaLabel")}
        />
      </div>

      <div class="control-group">
        <label class="label" for="pdf-password">{t("pdf.passwordLabel")}</label>
        <div class="password-row">
          <input
            id="pdf-password"
            class="password-input"
            type={reveal ? "text" : "password"}
            autocomplete={kind === "protect" ? "new-password" : "off"}
            spellcheck="false"
            aria-invalid={error ? "true" : undefined}
            aria-describedby={nonAscii ? "pdf-password-ascii" : undefined}
            bind:value={password}
          />
          <button
            type="button"
            class="reveal-btn"
            aria-label={reveal ? t("pdf.hidePassword") : t("pdf.showPassword")}
            aria-pressed={reveal}
            onclick={() => (reveal = !reveal)}
          >
            {#if reveal}<EyeOff size={14} />{:else}<Eye size={14} />{/if}
          </button>
        </div>
        {#if nonAscii}
          <span id="pdf-password-ascii" class="note">{t("pdf.protectNonAsciiNote")}</span>
        {/if}
      </div>

      {#if kind === "protect"}
        <div class="control-group">
          <label class="label" for="pdf-password-confirm">{t("pdf.confirmPasswordLabel")}</label>
          <input
            id="pdf-password-confirm"
            class="password-input"
            type={reveal ? "text" : "password"}
            autocomplete="new-password"
            spellcheck="false"
            aria-invalid={mismatch ? "true" : undefined}
            aria-describedby={mismatch ? "pdf-password-mismatch" : undefined}
            bind:value={confirm}
          />
        </div>
        {#if mismatch}
          <span id="pdf-password-mismatch" class="hint">{t("pdf.passwordMismatch")}</span>
        {/if}
      {/if}

      <OutputFolderControl />

      <Button class="action-btn" loading={$isLocking} disabled={!canRun} onclick={run}>
        {kind === "protect" ? t("pdf.protectAction") : t("pdf.unlockAction")}
      </Button>
    {/snippet}
  </PdfToolView>
{/if}

<style>
  .mode-empty {
    height: 100%;
  }

  .control-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .label {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .password-row {
    display: flex;
    gap: 4px;
  }

  .password-input {
    width: 180px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--bg-main);
    color: var(--text-primary);
    font-size: 13px;
  }

  .password-input[aria-invalid="true"] {
    border-color: var(--danger);
  }

  .reveal-btn {
    display: flex;
    align-items: center;
    padding: 0 8px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: none;
    color: var(--text-secondary);
    cursor: pointer;
  }

  .password-input:focus-visible,
  .reveal-btn:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 1px;
  }

  .note {
    max-width: 220px;
    font-size: 11px;
    color: var(--warning-text);
  }

  .hint {
    font-size: 11px;
    color: var(--danger);
    align-self: center;
  }
</style>
