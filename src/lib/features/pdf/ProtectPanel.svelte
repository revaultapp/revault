<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import Field from "#lib/ui/Field.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import { activity } from "#lib/shared/activity.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { savings } from "#lib/shared/savings.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import FileCard from "./FileCard.svelte";
  import OutputFolderControl from "./OutputFolderControl.svelte";
  import PdfTool, { type Go } from "./PdfTool.svelte";
  import Tell from "./Tell.svelte";
  import { baseName, browse, newPdfFigures, whereIs } from "./modes.ts";
  import { resolvedOutputDir, revealPdfOutput } from "./pdf.ts";
  import {
    lockFile,
    isLockingShown,
    lockResult,
    lockError,
    setLockFile,
    clearLock,
    lockPdf,
    type LockKind,
  } from "./protect.ts";

  // Passwords stay in this component only: gone when it unmounts.
  let kind = $state<LockKind>("protect");
  let password = $state("");
  let confirm = $state("");
  let reveal = $state(false);

  let kinds = $derived([
    { value: "protect" as const, label: t("pdf.protectModeAdd"), hint: t("pdf.protectAddHint") },
    {
      value: "unlock" as const,
      label: t("pdf.protectModeRemove"),
      hint: t("pdf.protectRemoveHint"),
    },
  ]);

  // macOS Preview/PDFKit cannot open AES-256 files whose password is not ASCII
  // (pdfium and qpdf can), so warn before the user locks themselves out there.
  let nonAscii = $derived(kind === "protect" && /[^\x00-\x7F]/.test(password));
  let mismatch = $derived(kind === "protect" && confirm !== "" && confirm !== password);
  // Unlock may run with an empty password: restriction-only PDFs open without one.
  let canRun = $derived(kind === "unlock" || (password !== "" && password === confirm));
  let wrong = $derived($lockError === "Wrong password");

  function forget() {
    password = "";
    confirm = "";
    reveal = false;
  }

  // What was typed is for one PDF: another may come from outside, with this panel on screen.
  let path = $derived($lockFile?.path);
  $effect.pre(() => {
    void path;
    forget();
  });

  function take([path]: string[]) {
    if (path) void setLockFile(path);
  }

  async function start() {
    if (!(await lockPdf(kind, password, $resolvedOutputDir))) return;
    forget();
    activity.add({ type: "privacy", fileCount: 1, savedBytes: 0 });
    savings.incrementOps(1);
  }

  let go = $derived.by<Go | undefined>(() => {
    const result = $lockResult;
    const adding = (result?.kind ?? kind) === "protect";
    if (!$lockFile) return undefined;
    if (result)
      return {
        title: t("pdf.done"),
        headline: t(adding ? "pdf.protectDone" : "pdf.unlockDone"),
        note: t(adding ? "pdf.notKept" : "pdf.originalIntact"),
        stage: "done",
        again: { label: t("pdf.otherPdf"), onclick: clearLock },
        main: { label: t("pdf.show"), onclick: () => revealPdfOutput(result.outputPath) },
      };
    const headline = t(adding ? "pdf.protectLead" : "pdf.unlockLead");
    if ($isLockingShown)
      return {
        title: t("pdf.savingPdf"),
        headline,
        part: null,
        stage: "working",
        main: { label: t("pdf.moment"), disabled: true },
      };
    return {
      title: t("pdf.modeProtect"),
      headline,
      note: t(adding ? "pdf.protectKept" : "pdf.originalKept"),
      main: {
        label: t(adding ? "pdf.protectModeAdd" : "pdf.protectModeRemove"),
        onclick: start,
        disabled: !canRun,
      },
    };
  });
</script>

<PdfTool mode="protect" onfiles={take} {go} error={wrong ? null : $lockError}>
  {#if $lockFile && $lockResult}
    <section class="glass big">
      <div class="well">
        <h2>{t($lockResult.kind === "protect" ? "pdf.lockedTitle" : "pdf.unlockedTitle")}</h2>
        <p>{t($lockResult.kind === "protect" ? "pdf.lockedText" : "pdf.unlockedText")}</p>
      </div>
    </section>
    {#if $lockResult.kind === "protect"}<Card
        title={t("pdf.tryTitle")}
        hint={t("pdf.tryText")}
      />{/if}
  {:else if $lockFile}
    <FileCard
      title={$lockFile.name}
      sub={$lockFile.size === undefined ? undefined : formatBytes($lockFile.size)}
    >
      {#snippet actions()}
        {#if !$isLockingShown}
          <Button variant="ghost" onclick={async () => take(await browse("protect"))}>
            {t("pdf.chooseOther")}
          </Button>
        {/if}
      {/snippet}
      <div class="well form" inert={$isLockingShown}>
        <h3>{t(kind === "protect" ? "pdf.typeNewPassword" : "pdf.typeOldPassword")}</h3>
        <div class="field">
          <Field
            label={t("pdf.passwordLabel")}
            id="pdf-password"
            type={reveal ? "text" : "password"}
            autocomplete={kind === "protect" ? "new-password" : "off"}
            autocapitalize="off"
            spellcheck="false"
            error={wrong ? t("pdf.protectWrongPassword") : ""}
            bind:value={password}
          />
        </div>
        {#if kind === "protect"}
          <div class="field">
            <Field
              label={t("pdf.confirmPasswordLabel")}
              id="pdf-password-confirm"
              type={reveal ? "text" : "password"}
              autocomplete="new-password"
              autocapitalize="off"
              spellcheck="false"
              error={mismatch ? t("pdf.passwordMismatch") : ""}
              bind:value={confirm}
            />
          </div>
        {/if}
        <Button variant="ghost" aria-pressed={reveal} onclick={() => (reveal = !reveal)}>
          {t(reveal ? "pdf.hidePassword" : "pdf.showPassword")}
        </Button>
        <!-- Already in the page, so a screen reader hears it when it comes up. -->
        <div role="status">
          {#if nonAscii}<Notice>{t("pdf.protectNonAsciiNote")}</Notice>{/if}
        </div>
        {#if kind === "unlock"}<p class="hint">{t("pdf.restrictHint")}</p>{/if}
      </div>
      {#snippet footer()}<OutputFolderControl />{/snippet}
    </FileCard>
  {/if}

  {#snippet settings()}
    {#if $lockFile && $lockResult}
      {@const { figure, detail } = newPdfFigures($lockResult)}
      <Tell
        title={t("pdf.whereOne")}
        text="{whereIs($lockResult.outputPath, $lockFile.path)} {figure} {detail}."
        path={baseName($lockResult.outputPath)}
      />
      {#if $lockResult.kind === "protect"}
        <Tell title={t("pdf.stillOpenTitle")} text={t("pdf.stillOpenText")} />
      {/if}
    {:else}
      <Card grow>
        <ChoiceGroup
          label={t("pdf.whatToDo")}
          options={kinds}
          value={kind}
          onchange={(k) => {
            kind = k;
            lockError.set(null);
          }}
        />
      </Card>
      <Card
        title={t(kind === "protect" ? "pdf.noRecoverTitle" : "pdf.needTitle")}
        hint={t(kind === "protect" ? "pdf.noRecoverText" : "pdf.needText")}
      />
    {/if}
  {/snippet}
</PdfTool>

<style>
  .form {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    min-height: 0;
    padding: 26px 28px;
    overflow: hidden auto;
  }

  h3 {
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.03em;
  }

  .field {
    width: min(380px, 100%);
  }

  .hint {
    max-width: 26em;
    margin-top: auto;
    color: var(--text-muted);
    text-wrap: pretty;
  }

  .big {
    display: flex;
    flex: 1;
    min-height: 220px;
    padding: 10px;
  }

  .big div {
    flex: 1;
    padding: 18px 20px;
  }

  .big h2 {
    max-width: 7.6em;
    margin-bottom: 0.24em;
    font-size: clamp(36px, 4.8vw, 60px);
    font-weight: 650;
    line-height: 1.02;
    letter-spacing: -0.04em;
    text-wrap: balance;
  }

  .big p {
    font-size: 17px;
    text-wrap: pretty;
  }
</style>
