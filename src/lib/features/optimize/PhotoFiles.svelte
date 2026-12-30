<script lang="ts">
  import { onDestroy, untrack, type Snippet } from "svelte";
  import { browseOutputDir, getCurrentWebviewWindow, invoke } from "#lib/ipc/index.ts";
  import Button from "#lib/ui/Button.svelte";
  import DropZone from "#lib/ui/DropZone.svelte";
  import FileList from "#lib/ui/FileList.svelte";
  import FileRow from "#lib/ui/FileRow.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import { getLocale, t } from "#lib/shared/locale.svelte.ts";
  import { dropNews } from "#lib/shared/nav.ts";
  import { IMAGE_EXTENSIONS_RE, IMAGE_FORMATS } from "#lib/shared/types.ts";
  import { inPlainWords, runWithConcurrency } from "#lib/shared/utils.ts";
  import BeforeAfterSlider from "./BeforeAfterSlider.svelte";
  import { showHeicNotice } from "./convert.ts";
  import type { PhotoFile, PhotoStore } from "./photoBatch.ts";
  import { lastPart, type Row } from "./rows.ts";

  let {
    store,
    title,
    sub,
    row,
    notice: toolNotice,
    onadd,
    onbrowse,
  }: {
    store: PhotoStore;
    title: string;
    sub: string;
    row: (file: PhotoFile) => Row;
    /** What the tool has to say about these photos, over the rows. */
    notice?: Snippet;
    onadd: (paths: string[]) => void;
    onbrowse: () => void;
  } = $props();

  const { files, phase, outputDir, resolvedOutputDir } = $derived(store);
  const formats = $derived(
    new Intl.ListFormat(getLocale(), { type: "conjunction" }).format(IMAGE_FORMATS),
  );

  const folderName = $derived(lastPart($resolvedOutputDir) ?? t("tools.sameFolder"));

  let compared = $state<PhotoFile>();
  let dragging = $state(false);
  let rejected = $state(false);

  // DropZone takes the drops while the list is empty. A batch that runs takes none.
  $effect(() => {
    if ($phase !== "ready" && $phase !== "done") {
      dragging = rejected = false;
      return;
    }
    const unlisten = getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
      dragging = payload.type === "over";
      if (payload.type !== "drop") return;
      const photos = payload.paths.filter((path) => IMAGE_EXTENSIONS_RE.test(path));
      rejected = photos.length < payload.paths.length;
      if (photos.length > 0) onadd(photos);
    });
    // Unlisten via the promise so a listener registered after unmount is still removed.
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  // It was about the other tool's list.
  $effect(() => {
    void store;
    rejected = false;
  });

  // The button just pressed often goes away with its phase, its row or its notice: the heading takes the focus.
  let heading = $state<HTMLElement>();
  $effect(() => {
    void [$phase, $files.length, rejected, $showHeicNotice, $dropNews];
    if (document.activeElement === document.body) untrack(() => heading)?.focus();
  });

  let thumbnails = $state<Record<string, string>>({});
  // Not reactive: reading `thumbnails` in the effect would walk the whole list again for each result.
  const requested = new Set<string>();
  // A picture whose turn comes after its photo left the list, or the person the page, is not made.
  let listed = new Set<string>();
  onDestroy(() => (listed = new Set()));
  $effect(() => {
    listed = new Set($files.map((f) => f.path));
    const pending = [...listed].filter((path) => !requested.has(path));
    for (const path of pending) requested.add(path);
    if (pending.length === 0) return;
    // Shown in groups: each redraw visits every row, too slow once per photo with thousands.
    const ready = new Map<string, string>();
    const show = () => {
      for (const [path, thumbnail] of ready) thumbnails[path] = thumbnail;
      ready.clear();
    };
    const timer = setInterval(show, 100);
    // Bounded: a 500-file drop must not fire 500 decodes at once.
    runWithConcurrency(pending, async (path) => {
      if (!listed.has(path)) {
        requested.delete(path);
        return;
      }
      try {
        ready.set(path, await invoke<string>("generate_thumbnail", { path }));
      } catch {
        // The row keeps its plain tile.
      }
    }).then(() => {
      clearInterval(timer);
      show();
    });
  });

  async function chooseFolder() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }
</script>

{#if $phase === "empty"}
  <div class="photo-files">
    <DropZone
      onfiles={onadd}
      onrejectedfiles={() => (rejected = $files.length > 0)}
      dropTitle={t("tools.dropTitle")}
      dropSub={t("tools.dropSub")}
      button={false}
      facts={[
        [t("tools.formatsTitle"), formats],
        [t("tools.untouchedTitle"), t("tools.untouched")],
      ]}
    />
  </div>
{:else}
  <div class="photo-files" class:dragging>
    <FileList
      {title}
      heading={(el) => {
        heading = el;
      }}
      sub={sub ? subtitle : undefined}
      {notice}
      actions={$phase === "ready" ? listActions : $phase === "done" ? doneActions : undefined}
      footer={$phase === "ready" ? folder : undefined}
    >
      {#each $files as file (file.path)}
        {@const failed = file.status === "error"}
        {@const words = failed
          ? { detail: t("tools.failed", { reason: inPlainWords(file.error ?? "") }) }
          : row(file)}
        {@const end = file.status === "cancelled" ? t("common.cancelled") : words.end}
        {#snippet detail()}{words.detail}{/snippet}
        {#snippet atEnd()}{end}{/snippet}
        {#snippet actions()}
          {#if words.rest}<span><span class="from">{words.from}</span>{words.rest}</span>{/if}
          {#if words.compare}
            <Button
              variant="quiet"
              size="sm"
              class="compare-btn"
              aria-label={t("tools.compareFile", { name: file.name })}
              onclick={() => (compared = file)}
            >
              {t("tools.compare")}
            </Button>
          {:else if file.status !== "done"}
            <Button
              variant="quiet"
              size="sm"
              aria-label={t("common.removeFileAriaLabel", { name: file.name })}
              onclick={() => store.removeFile(file.path)}
            >
              {t("tools.remove")}
            </Button>
          {/if}
        {/snippet}
        <FileRow
          name={file.name}
          thumbnail={thumbnails[file.path]}
          {failed}
          detail={words.detail ? detail : undefined}
          actions={$phase === "working" ? undefined : actions}
          children={end ? atEnd : undefined}
        />
      {/each}
    </FileList>
  </div>
{/if}

{#snippet subtitle()}{sub}{/snippet}

{#snippet notice()}
  {#if rejected}
    <Notice error>
      {t("tools.notSupported", { list: formats })}
      {#snippet action()}
        <Button variant="ghost" onclick={() => (rejected = false)}>{t("tools.gotIt")}</Button>
      {/snippet}
    </Notice>
  {/if}
  {@render toolNotice?.()}
{/snippet}

{#snippet listActions()}
  <Button variant="quiet" onclick={store.clearFiles}>{t("toolShell.clear")}</Button>
  <Button variant="ghost" onclick={onbrowse}>{t("toolShell.addMore")}</Button>
{/snippet}

{#snippet doneActions()}
  <Button variant="quiet" onclick={store.again}>{t("tools.again")}</Button>
{/snippet}

{#snippet folder()}
  <span>{t("common.outputLabel")}</span>
  <Button
    variant="ghost"
    aria-label="{t('common.outputLabel')}: {folderName}"
    title={$resolvedOutputDir}
    onclick={chooseFolder}
  >
    <span class="folder">{folderName}</span>
  </Button>
{/snippet}

{#if compared?.outputPath}
  <BeforeAfterSlider
    name={compared.name}
    beforePath={compared.path}
    afterPath={compared.outputPath}
    beforeSize={compared.size}
    afterSize={compared.outputSize ?? 0}
    onclose={() => (compared = undefined)}
  />
{/if}

<style>
  .photo-files {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .dragging :global(.file-list) {
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 3px var(--accent-text);
  }

  .folder {
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* In a low window the column scrolls: the rows keep some room over the card under them. */
  @media (max-width: 1080px), (max-height: 787px) {
    .photo-files {
      min-height: 320px;
    }

    .photo-files:has(+ :global(.sizes-card)) {
      min-height: 440px;
    }
  }

  /* Only a zoomed page: one column, as ToolLayout does with a list of its own. */
  @media (max-width: 800px) {
    .photo-files {
      flex: none;
      height: 340px;
    }
  }
</style>
