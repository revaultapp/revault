<script lang="ts">
  import { getCurrentWebviewWindow, open } from "#lib/ipc/index.ts";
  import { onMount } from "svelte";
  import { Lock } from "@lucide/svelte";
  import VaultDial from "./VaultDial.svelte";
  import { fade } from "svelte/transition";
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
    onrejectedfiles,
  }: {
    onfiles: (paths: string[]) => void;
    acceptedExtensions?: RegExp;
    formatTags?: string[];
    filePickerName?: string;
    filePickerExtensions?: string[];
    dropTitle?: string;
    onrejectedfiles?: (paths: string[]) => void;
  } = $props();

  let isDragging = $state(false);
  // Pointer over or keyboard focus on the zone: the door wakes up, as for a drag.
  let isNear = $state(false);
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
          if (acceptedExtensions.test(path)) {
            paths.push(path);
          } else {
            rejected.push(path);
          }
        }
        if (rejected.length > 0) onrejectedfiles?.(rejected);
        if (paths.length > 0) {
          isInvalid = false;
          clearTimeout(invalidTimer);
          onfiles(paths);
          isDropped = true;
          clearTimeout(dropTimer);
          dropTimer = setTimeout(() => {
            isDropped = false;
          }, 600);
        } else {
          isDropped = false;
          clearTimeout(dropTimer);
          isInvalid = true;
          clearTimeout(invalidTimer);
          // Long enough to read; the shake itself is a one-shot 400ms animation.
          invalidTimer = setTimeout(() => {
            isInvalid = false;
          }, 3000);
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

<div
  class="empty"
  class:dragging={isDragging}
  class:dropped={isDropped}
  class:invalid={isInvalid}
  role="button"
  tabindex="0"
  onclick={browseFiles}
  onpointerenter={() => (isNear = true)}
  onpointerleave={() => (isNear = false)}
  onfocus={() => (isNear = true)}
  onblur={() => (isNear = false)}
  onkeydown={(e) => {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      browseFiles();
    }
  }}
>
  <div class="drop-zone">
    <div class="door"><VaultDial door active={isDragging || isNear} /></div>
    <p class="drop-title">{dropTitle}</p>
    <p class="drop-sub">{t("dropZone.dropSubtitle")}</p>
    <div class="format-tags">
      {#each formatTags as tag (tag)}
        <span class="tag">{tag}</span>
      {/each}
    </div>
    <p class="local-note"><Lock size={12} />{t("dropZone.localNote")}</p>
    <p class="invalid-msg" role="alert">
      {#if isInvalid}
        <span transition:fade={{ duration: 200 }}>{t("dropZone.formatNotSupported")}</span>
      {/if}
    </p>
  </div>
</div>

<style>
  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 100%;
    cursor: pointer;
  }

  /* The vault door in a machined panel: every tool's way in. */
  .drop-zone {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    /* Fixed footprint so every page's drop zone is identical regardless of
       how many format tags or title lines it carries — the box is sized by
       width + min-height, and the content is vertically centred inside it. */
    justify-content: center;
    gap: 12px;
    width: min(600px, 100%);
    min-height: 320px;
    padding: 36px 48px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
    color: var(--text-muted);
    transition:
      transform var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .door {
    width: 168px;
    margin-bottom: 8px;
  }

  .empty:hover .drop-zone,
  .empty:focus-visible .drop-zone {
    border-color: color-mix(in oklch, var(--accent) 60%, var(--border));
  }

  /* Magnetic drag-over */
  .empty.dragging .drop-zone {
    transform: scale(1.02);
    border-color: var(--accent);
    box-shadow:
      var(--shadow-xs),
      0 0 0 4px var(--accent-glow);
  }

  /* Drop confirm animation */
  .empty.dropped .drop-zone {
    animation: drop-confirm 600ms var(--ease-out) forwards;
  }

  @keyframes drop-confirm {
    0% {
      transform: scale(0.98);
    }
    30% {
      transform: scale(1.03);
    }
    60% {
      transform: scale(1.01);
    }
    100% {
      transform: scale(1);
    }
  }

  /* Ring expanding out of the panel on drop */
  .empty.dropped .drop-zone::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: var(--radius-lg);
    border: 2px solid var(--accent);
    animation: ring-expand 600ms var(--ease-out) forwards;
    pointer-events: none;
  }

  @keyframes ring-expand {
    0% {
      transform: scale(1);
      opacity: 0.8;
    }
    100% {
      transform: scale(1.06);
      opacity: 0;
    }
  }

  /* Shake on invalid */
  .empty.invalid .drop-zone {
    animation: shake 400ms var(--ease-out);
    border-color: var(--danger);
    box-shadow:
      var(--shadow-xs),
      0 0 0 4px var(--danger-bg);
  }

  @keyframes shake {
    0%,
    100% {
      transform: translateX(0);
    }
    20% {
      transform: translateX(-5px);
    }
    40% {
      transform: translateX(5px);
    }
    60% {
      transform: translateX(-3px);
    }
    80% {
      transform: translateX(3px);
    }
  }

  /* Invalid message */
  .invalid-msg {
    position: absolute;
    bottom: 16px;
    font-size: 13px;
    font-weight: 500;
    color: var(--danger-text);
  }

  .drop-title {
    font-size: 18px;
    font-weight: 800;
    letter-spacing: -0.02em;
    color: var(--text-primary);
    text-align: center;
  }

  .drop-sub {
    font-size: 13px;
    color: var(--text-secondary);
  }

  /* Accepted formats, stamped like a plate on the door. */
  .format-tags {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 4px 12px;
    margin-top: 4px;
  }

  .tag {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-muted);
  }

  /* Every drop zone says it: files are processed on this device, never uploaded. */
  .local-note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  /* Short windows: a smaller door so the panel fits under the tool's switches. */
  @media (max-height: 720px) {
    .drop-zone {
      padding: 24px 40px;
    }

    .door {
      width: 120px;
      margin-bottom: 4px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .empty.dropped .drop-zone,
    .empty.dropped .drop-zone::after,
    .empty.invalid .drop-zone {
      animation: none;
    }

    .drop-zone {
      transition: none;
    }
  }
</style>
