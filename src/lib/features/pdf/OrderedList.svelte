<script lang="ts">
  import { tick, type Snippet } from "svelte";
  import Button from "#lib/ui/Button.svelte";
  import FileList from "#lib/ui/FileList.svelte";
  import FileRow from "#lib/ui/FileRow.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import OutputFolderControl from "./OutputFolderControl.svelte";

  let {
    title,
    files,
    busy,
    thumbs = {},
    onadd,
    onclear,
    onmove,
    onremove,
    notice,
  }: {
    title: string;
    files: { path: string; name: string }[];
    busy: boolean;
    thumbs?: Record<string, string>;
    onadd: () => void;
    onclear: () => void;
    onmove: (path: string, direction: -1 | 1) => void;
    onremove: (path: string) => void;
    notice?: Snippet;
  } = $props();

  // The row moves in the page, which drops the focus: back to the button, or to the other one when
  // this one has nowhere to go.
  async function move(e: MouseEvent, path: string, direction: -1 | 1) {
    const button = e.currentTarget as HTMLButtonElement;
    const other = direction < 0 ? button.nextElementSibling : button.previousElementSibling;
    onmove(path, direction);
    await tick();
    (button.disabled ? (other as HTMLElement) : button).focus();
  }
</script>

<!-- Files that become one PDF, in this order. -->
<FileList {title} {notice}>
  {#snippet sub()}{t("pdf.orderHint")}{/snippet}
  {#snippet actions()}
    {#if !busy}
      <Button variant="quiet" onclick={onclear}>{t("pdf.clearAction")}</Button>
      <Button variant="ghost" onclick={onadd}>{t("pdf.addMoreAction")}</Button>
    {/if}
  {/snippet}

  {#each files as { path, name }, i (path)}
    <FileRow {name} thumbnail={thumbs[path]} actions={busy ? undefined : moves} />
    {#snippet moves()}
      <Button
        variant="quiet"
        class="move"
        disabled={i === 0}
        aria-label={t("pdf.moveUpAriaLabel", { name })}
        onclick={(e) => move(e, path, -1)}
      >
        {t("pdf.moveUp")}
      </Button>
      <Button
        variant="quiet"
        class="move"
        disabled={i === files.length - 1}
        aria-label={t("pdf.moveDownAriaLabel", { name })}
        onclick={(e) => move(e, path, 1)}
      >
        {t("pdf.moveDown")}
      </Button>
      <Button
        variant="quiet"
        aria-label={t("pdf.removeFileAriaLabel", { name })}
        onclick={() => onremove(path)}
      >
        {t("pdf.remove")}
      </Button>
    {/snippet}
  {/each}

  {#snippet footer()}<OutputFolderControl />{/snippet}
</FileList>

<style>
  /* The first cannot go up nor the last down; its place stays, so the others do not move. */
  :global(.move:disabled) {
    visibility: hidden;
  }
</style>
