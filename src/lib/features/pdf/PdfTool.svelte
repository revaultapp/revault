<script module lang="ts">
  /** What the green panel says and does. */
  export interface Go {
    title: string;
    figure?: string;
    unit?: string;
    headline?: string;
    detail?: string;
    note?: string;
    /** Under the words, a strip: a share from 0 to 1, or null while there is no figure. */
    part?: number | null;
    /** The job is running, or has just ended: a screen reader hears it. */
    stage?: "working" | "done";
    main: { label: string; onclick?: () => void; disabled?: boolean };
    again?: { label: string; onclick: () => void };
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";
  import ActionPanel from "#lib/ui/ActionPanel.svelte";
  import Button from "#lib/ui/Button.svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import Meter from "#lib/ui/Meter.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import ToolLayout from "#lib/ui/ToolLayout.svelte";
  import { getCurrentWebviewWindow } from "#lib/ipc/index.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import {
    accepts,
    browse,
    goToMode,
    inWords,
    many,
    rejected,
    say,
    type PdfMode,
  } from "./modes.ts";
  import { revealError } from "./pdf.ts";

  let {
    mode,
    onfiles,
    go,
    error = null,
    facts = [],
    gate,
    settings,
    children,
  }: {
    mode: PdfMode;
    /** Files the job can take, dropped or chosen while it has none. */
    onfiles: (paths: string[]) => void;
    /** Nothing: the job has no file yet, and asks for one. */
    go?: Go;
    error?: string | null;
    /** What to know before choosing, in the empty screen. */
    facts?: [string, string][];
    /** What stands in for the whole job while it cannot run: a download with its own button. */
    gate?: Snippet;
    settings: Snippet;
    children: Snippet;
  } = $props();

  async function choose() {
    const paths = await browse(mode);
    if (paths.length > 0) onfiles(paths);
  }

  let shown = $derived<Go>(
    go ?? {
      title: say("mode", mode),
      headline: say("hint", mode),
      note: t("pdf.local"),
      main: { label: say("choose", mode), onclick: choose },
    },
  );
  let news = $derived(
    shown.stage === "working"
      ? shown.title
      : shown.stage === "done"
        ? [shown.title, shown.figure, shown.unit, shown.headline, shown.detail]
            .filter(Boolean)
            .join(" ")
        : "",
  );
  let failure = $derived($revealError ?? (error && inWords(error)));

  // DropZone takes the drops while the job has no file; a list goes on growing after that. A job on
  // one file keeps the one it has: another would throw away what was done to its pages.
  let growing = $derived(
    go !== undefined &&
      many.has(mode) &&
      (!go.stage || (mode === "optimize" && go.stage === "done")),
  );
  let dragging = $state(false);
  $effect(() => {
    if (!growing) return;
    const unlisten = getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
      dragging = payload.type === "over";
      if (payload.type !== "drop") return;
      const paths = payload.paths.filter((path) => accepts(mode).re.test(path));
      rejected.set(paths.length < payload.paths.length);
      if (paths.length > 0) onfiles(paths);
    });
    // Unlisten via the promise so a listener registered after unmount is still removed.
    return () => {
      unlisten.then((stop) => stop());
      dragging = false;
      rejected.set(false);
    };
  });

  // A button that is gone or stops working takes the focus with it: it goes back to the button,
  // or to the name of the job, so the keyboard does not start again from the top of the window.
  let heading: HTMLElement;
  let last: HTMLElement | null = null;
  $effect(() => {
    void [shown, $rejected];
    if (!last || document.activeElement !== document.body) return;
    if (last.isConnected && !last.matches(":disabled")) last.focus();
    else heading.focus();
  });
</script>

{#snippet panel()}
  <ActionPanel
    title={shown.title}
    figure={shown.figure}
    unit={shown.unit}
    headline={shown.headline}
    detail={shown.detail}
    note={shown.note}
  >
    {#if shown.part !== undefined}<Meter value={shown.part} />{/if}
    {#snippet actions()}
      {#if shown.again}
        {@const { label, onclick } = shown.again}
        <Button
          variant="ghost"
          onclick={() => {
            revealError.set(null);
            onclick();
          }}
        >
          {label}
        </Button>
      {/if}
      <Button
        class="action-btn"
        disabled={shown.main.disabled}
        onclick={() => shown.main.onclick?.()}
      >
        {shown.main.label}
      </Button>
    {/snippet}
  </ActionPanel>
{/snippet}

<div
  class="tool"
  class:dragging
  class:ordered={mode === "merge" || mode === "imagesToPdf"}
  class:sheets={mode !== "imagesToPdf" && mode !== "pdfToImages"}
  role="presentation"
  onfocusin={(e) => (last = e.target as HTMLElement)}
  onpointerdown={() => (last = null)}
>
  <ToolLayout {settings} panel={gate ? undefined : panel}>
    {#snippet selector()}
      <nav class="glass crumb" aria-label={t("pdf.youAreIn")}>
        <Button variant="ghost" onclick={() => goToMode(null, mode)}>{t("pdf.back")}</Button>
        <h2 id="pdf-mode" tabindex="-1" bind:this={heading}>{say("mode", mode)}</h2>
      </nav>
    {/snippet}

    {#if failure}<Notice error>{failure}</Notice>{/if}
    {#if $rejected}
      <Notice error>
        {t("dropZone.formatNotSupported")}
        {#snippet action()}
          <Button variant="ghost" onclick={() => rejected.set(false)}>{t("tools.gotIt")}</Button>
        {/snippet}
      </Notice>
    {/if}
    {#if gate}
      {@render gate()}
    {:else if go}
      {@render children()}
    {:else}
      <DropZone
        {onfiles}
        onrejectedfiles={() => rejected.set(growing)}
        dropTitle={say("drop", mode)}
        dropSub={t(many.has(mode) ? "pdf.dropMany" : "pdf.originalKept")}
        acceptedExtensions={accepts(mode).re}
        button={false}
        {facts}
      />
    {/if}
  </ToolLayout>
  <p class="visually-hidden" role="status">{news}</p>
</div>

<style>
  /* Paper: sheets, tiles and where one signs. At night it is still paper, without the glare. */
  .tool {
    --paper: linear-gradient(160deg, #fff, #eef4f1);
    height: 100%;
  }

  :global([data-theme="dark"]) .tool {
    --paper: linear-gradient(160deg, #c3cec8, #aab8b1);
  }

  .crumb {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 16px;
    padding: 14px 24px 14px 14px;
  }

  h2 {
    /* It takes the focus on the way in, to be read; there is nothing to press. */
    outline: none;
    font-size: var(--text-lg);
    font-weight: 650;
  }

  /* The rows of a list of PDFs carry a sheet, not a photo. */
  .sheets :global(.file-thumb) {
    width: 29px;
    height: 41px;
    border-radius: 4px;
    background: var(--paper);
    box-shadow:
      0 0 0 0.5px rgba(11, 21, 18, 0.24),
      0 6px 12px -8px rgba(11, 21, 18, 0.4);
  }

  .dragging :global(.file-list) {
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 3px var(--accent-text);
  }

  /* Where the order counts, each row carries its number. */
  .ordered :global(.file-list) {
    counter-reset: row;
  }

  .ordered :global(.file-row) {
    padding-left: 4px;
    counter-increment: row;
  }

  /* Three buttons take most of a narrow row: closer together, and the tile stays under none. */
  .ordered :global(.who) {
    overflow: hidden;
  }

  .ordered :global(.file-row .actions) {
    gap: 0;
  }

  .ordered :global(.file-row .actions button) {
    padding-inline: 6px;
    outline-offset: 0;
  }

  /* The first cannot go up nor the last down; the place stays, so the others do not move. */
  .ordered :global(.file-row .actions button:disabled) {
    visibility: hidden;
  }

  .ordered :global(.who)::before {
    content: counter(row);
    flex-shrink: 0;
    width: 26px;
    color: var(--text-primary);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
</style>
