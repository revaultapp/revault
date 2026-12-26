<script lang="ts">
  import type { Snippet } from "svelte";
  import { getCurrentWebviewWindow, open } from "#lib/ipc/index.ts";
  import { onMount } from "svelte";
  import Button from "./Button.svelte";
  import Notice from "./Notice.svelte";
  import { IMAGE_EXTENSIONS, IMAGE_EXTENSIONS_RE } from "#lib/shared/types.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let {
    onfiles,
    acceptedExtensions = IMAGE_EXTENSIONS_RE,
    formatTags = [
      t("common.formatJpeg"),
      t("common.formatPng"),
      t("common.formatWebp"),
      t("common.formatHeic"),
      t("common.formatTiff"),
      t("common.formatBmp"),
      t("common.formatAvif"),
      t("common.formatJxl"),
    ],
    filePickerName = t("dropZone.filePickerName"),
    filePickerExtensions = [...IMAGE_EXTENSIONS] as string[],
    dropTitle = t("dropZone.dropTitle"),
    dropSub = t("dropZone.dropSubtitle"),
    chooseLabel = t("dropZone.choosePhotos"),
    onrejectedfiles,
    rejectedText = t("dropZone.formatNotSupported"),
    extra,
    button = true,
    facts,
  }: {
    onfiles: (paths: string[]) => void;
    acceptedExtensions?: RegExp;
    formatTags?: string[];
    filePickerName?: string;
    filePickerExtensions?: string[];
    dropTitle?: string;
    dropSub?: string;
    chooseLabel?: string;
    onrejectedfiles?: (paths: string[]) => void;
    /** What the notice says when nothing that was dropped is for this page. */
    rejectedText?: string;
    /** What the tool looks for, under the sentence (Privacy's where/what/when). */
    extra?: Snippet;
    /** Off when the green panel has the button that opens the picker. */
    button?: boolean;
    /** What to know first, as [name, sentence]; without it, the formats and the local note. */
    facts?: [string, string][];
  } = $props();

  let isDragging = $state(false);
  let isInvalid = $state(false);
  let invalidTimer: ReturnType<typeof setTimeout>;

  onMount(() => {
    const unlisten = getCurrentWebviewWindow().onDragDropEvent((event) => {
      if (event.payload.type === "over") {
        isDragging = true;
      } else if (event.payload.type === "drop") {
        isDragging = false;
        const paths: string[] = [];
        const rejected: string[] = [];
        for (const path of event.payload.paths) {
          acceptedExtensions.lastIndex = 0;
          (acceptedExtensions.test(path) ? paths : rejected).push(path);
        }
        if (rejected.length > 0) onrejectedfiles?.(rejected);
        if (paths.length > 0) {
          isInvalid = false;
          clearTimeout(invalidTimer);
          onfiles(paths);
        } else {
          isInvalid = true;
          clearTimeout(invalidTimer);
          invalidTimer = setTimeout(() => (isInvalid = false), 3000);
        }
      } else {
        isDragging = false;
      }
    });
    // Unlisten via the promise so a listener registered after unmount is still removed.
    return () => {
      unlisten.then((fn) => fn());
    };
  });

  async function browseFiles() {
    const selected = await open({
      multiple: true,
      filters: [{ name: filePickerName, extensions: filePickerExtensions }],
    });
    if (selected) onfiles(selected);
  }
</script>

<!-- The whole card takes a drop; the button is the keyboard and click path. -->
<div class="drop glass" class:dragging={isDragging}>
  <div class="slot well">
    <div>
      <h2 class="drop-title">{dropTitle}</h2>
      <p class="drop-sub">{dropSub}</p>
      {@render extra?.()}
      {#if button}
        <div class="pick"><Button size="lg" onclick={browseFiles}>{chooseLabel}</Button></div>
      {/if}
    </div>
    {#if isInvalid}<Notice error>{rejectedText}</Notice>{/if}
    {#if facts}
      <dl>
        {#each facts as [name, sentence] (name)}
          <div>
            <dt>{name}</dt>
            <dd>{sentence}</dd>
          </div>
        {/each}
      </dl>
    {:else}
      <div class="small">
        <p>{t("dropZone.formats", { list: formatTags.join(", ") })}</p>
        <p>{t("dropZone.localNote")}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .drop {
    flex: 1;
    width: 100%;
    height: 100%;
    min-height: 0;
    padding: 10px;
  }

  .slot {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 16px;
    height: 100%;
    padding: 18px 20px;
    overflow: hidden auto;
  }

  .dragging .slot {
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 3px var(--accent-text);
  }

  .drop-title {
    max-width: 7.6em;
    margin-bottom: 0.24em;
    font-size: clamp(36px, 4.8vw, 60px);
    font-weight: 650;
    line-height: 1.02;
    letter-spacing: -0.04em;
    /* It can be a folder's name. */
    overflow-wrap: anywhere;
    text-wrap: balance;
  }

  .drop-sub {
    font-size: 17px;
    text-wrap: pretty;
  }

  .pick {
    margin-top: 20px;
  }

  dl {
    display: grid;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    gap: 24px;
  }

  dt {
    font-weight: 600;
  }

  dd,
  .small {
    color: var(--text-muted);
    text-wrap: pretty;
  }

  @media (max-width: 1080px) {
    dl {
      grid-auto-flow: row;
      gap: 10px;
    }
  }
</style>
