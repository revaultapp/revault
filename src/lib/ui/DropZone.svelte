<script lang="ts">
  import type { Snippet } from "svelte";
  import { getCurrentWebviewWindow, open } from "#lib/ipc/index.ts";
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { prefersReducedMotion } from "svelte/motion";
  import Art from "./Art.svelte";
  import Button from "./Button.svelte";
  import Seal from "./Seal.svelte";
  import { IMAGE_EXTENSIONS, IMAGE_EXTENSIONS_RE } from "#lib/shared/types.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let {
    onfiles,
    kind = "",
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
    extra,
  }: {
    onfiles: (paths: string[]) => void;
    /** The illustration's scene (Art kinds: compress, convert, resize, privacy, ...). */
    kind?: string;
    acceptedExtensions?: RegExp;
    formatTags?: string[];
    filePickerName?: string;
    filePickerExtensions?: string[];
    dropTitle?: string;
    dropSub?: string;
    chooseLabel?: string;
    onrejectedfiles?: (paths: string[]) => void;
    /** What the tool looks for, under the sentence (Privacy's where/what/when). */
    extra?: Snippet;
  } = $props();

  let isDragging = $state(false);
  let isDropped = $state(false);
  let isInvalid = $state(false);
  let dropTimer: ReturnType<typeof setTimeout>;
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
          isDropped = true;
          clearTimeout(dropTimer);
          dropTimer = setTimeout(() => (isDropped = false), 600);
        } else {
          isDropped = false;
          clearTimeout(dropTimer);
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
<div class="drop" class:dragging={isDragging} class:dropped={isDropped} class:invalid={isInvalid}>
  <div class="drop-art"><Art {kind} /></div>
  <h2 class="drop-title">{dropTitle}</h2>
  <p class="drop-sub">{dropSub}</p>
  {#if extra}{@render extra()}{/if}
  <div class="pick">
    <Button size="lg" class="drop-pick" onclick={browseFiles}>{chooseLabel}</Button>
  </div>
  <p class="formats">{t("dropZone.formats", { list: formatTags.join(", ") })}</p>
  <p class="local"><Seal size={14} />{t("dropZone.localNote")}</p>
  <p class="invalid-msg" role="alert">
    {#if isInvalid}
      <span transition:fade={{ duration: prefersReducedMotion.current ? 0 : 200 }}>
        {t("dropZone.formatNotSupported")}
      </span>
    {/if}
  </p>
</div>

<style>
  .drop {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: min(640px, 100%);
    min-height: 100%;
    margin: 0 auto;
    padding: 32px 40px 40px;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--glass-shadow);
    backdrop-filter: var(--glass-blur);
    text-align: center;
    transition:
      transform var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out);
  }

  .drop.dragging {
    border-color: var(--accent);
    box-shadow:
      var(--glass-shadow),
      0 0 0 4px var(--accent-subtle);
    transform: scale(1.01);
  }

  .drop.invalid {
    border-color: var(--danger);
  }

  .drop-art {
    width: 240px;
    height: 160px;
    margin-bottom: 8px;
  }

  .drop-title {
    max-width: 480px;
    color: var(--text-primary);
    font-size: 24px;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }

  .drop-sub {
    max-width: 500px;
    color: var(--text-secondary);
    font-size: 15px;
    text-wrap: pretty;
  }

  .pick {
    margin-top: 12px;
  }

  .formats {
    margin-top: 4px;
    color: var(--text-muted);
    font-size: 12px;
  }

  .local {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 500;
  }

  .invalid-msg {
    position: absolute;
    bottom: 12px;
    color: var(--danger-text);
    font-size: 13px;
    font-weight: 600;
  }

  @media (max-height: 700px) {
    .drop {
      padding: 20px 32px 28px;
    }

    .drop-art {
      width: 180px;
      height: 120px;
      margin-bottom: 0;
    }

    .drop-title {
      font-size: 20px;
    }
  }
</style>
