<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { invoke } from "#lib/ipc/index.ts";
  import Button from "#lib/ui/Button.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import {
    type DuplicateFile,
    type DuplicateGroup,
    baseName,
    deletedPaths,
    isMovingToTrash,
    moveToTrash,
    scanMode,
    wastedBytes,
  } from "./dedupe.ts";
  import { formatBytes, formatCount } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let { groups }: { groups: DuplicateGroup[] } = $props();

  // Twice what the biggest tile shows, so a similar photo can be told from the one that stays.
  const THUMB_PX = 400;
  // Only the photos near the view, made a few at a time: a folder can hold thousands of groups.
  const thumbnails = new SvelteMap<string, string>();
  const wanted = new Set<string>();
  const waiting: string[] = [];
  let working = 0;

  function load(files: DuplicateFile[]) {
    for (const { path } of files) wanted.add(path);
    waiting.push(...files.map((f) => f.path));
    while (working < 4 && waiting.length > 0) void work();
  }

  function release(files: DuplicateFile[]) {
    for (const { path } of files) {
      wanted.delete(path);
      thumbnails.delete(path);
    }
  }

  async function work() {
    working++;
    while (waiting.length > 0) {
      const path = waiting.shift()!;
      // Scrolled past before its turn, or back to it with the photo already made.
      if (!wanted.has(path) || thumbnails.has(path)) continue;
      try {
        const url = await invoke<string>("generate_thumbnail", { path, size: THUMB_PX });
        if (wanted.has(path)) thumbnails.set(path, url);
      } catch {
        // The tile stays plain.
      }
    }
    working--;
  }

  const filesOf = new WeakMap<Element, DuplicateFile[]>();
  let nearby: IntersectionObserver | undefined;
  onDestroy(() => {
    nearby?.disconnect();
    wanted.clear();
  });

  const whenNear = (files: DuplicateFile[]) => (el: Element) => {
    if (typeof IntersectionObserver === "undefined") return load(files);
    nearby ??= new IntersectionObserver(
      (entries) => {
        for (const { isIntersecting, target } of entries) {
          const group = filesOf.get(target) ?? [];
          if (isIntersecting) load(group);
          else release(group);
        }
      },
      { root: el.parentElement, rootMargin: "300px 0px" },
    );
    filesOf.set(el, files);
    nearby.observe(el);
    return () => {
      nearby?.unobserve(el);
      release(files);
    };
  };

  // A near-duplicate is not a copy: in Similar mode moving one asks first, in its place.
  let asking = $state<string | null>(null);
  let opener: HTMLElement | undefined;

  // A move shifts the list, so the second press of a double click can land on another copy. Not
  // every webview may count it as a second one then, the button being another: time tells it too.
  let movedAt = -Infinity;

  function ask(path: string, e: MouseEvent) {
    // 0: the keyboard or a screen reader.
    if (e.detail > 1 || (e.detail === 1 && performance.now() - movedAt < 500)) return;
    opener = e.currentTarget as HTMLElement;
    if ($scanMode === "similar") asking = path;
    else void move(path);
  }

  function cancel() {
    asking = null;
    opener?.focus();
  }

  async function move(path: string) {
    const group = opener?.closest<HTMLElement>(".group");
    const list = group?.parentElement;
    asking = null;
    await moveToTrash([path]);
    movedAt = performance.now();
    await tick();
    // The button went with its photo. Not on to the next one: holding Enter would empty the group.
    if (document.activeElement === document.body) (group?.isConnected ? group : list)?.focus();
  }

  const folderOf = (path: string) => baseName(path.slice(0, -baseName(path).length));
</script>

{#each groups as group (group.hash)}
  {@const files = group.files.filter((f) => !$deletedPaths.has(f.path))}
  {@const kept = baseName(files[0].path)}
  {@const similar = $scanMode === "similar"}
  {@const alike = t(similar ? "analyze.groupSimilar" : "analyze.groupExact", {
    count: formatCount(files.length),
  })}
  {@const extra = t("analyze.groupExtra", { size: formatBytes(wastedBytes(group, $deletedPaths)) })}
  <li class="group" class:similar tabindex="-1" {@attach whenNear(group.files)}>
    <p class="head">
      <b title={files[0].path}>{similar ? alike : kept}</b>
      <span class="rest">
        {#if !similar}<span class="alike">{alike},{" "}</span>{/if}{extra}
      </span>
    </p>
    <ul class="tiles">
      {#each files as file, i (file.path)}
        {@const name = baseName(file.path)}
        {@const folder = folderOf(file.path)}
        <li class="tile" class:asked={asking === file.path} title={file.path}>
          <div class="photo">
            {#if thumbnails.has(file.path)}
              <img src={thumbnails.get(file.path)} alt="" draggable="false" />
            {/if}
            {#if i === 0}
              <span class="keep">{t("analyze.keep")}</span>
            {:else}
              <Button
                variant="quiet"
                size="sm"
                class="trash"
                aria-label={t("analyze.trashOneLabel", { name, folder })}
                disabled={$isMovingToTrash}
                onclick={(e: MouseEvent) => ask(file.path, e)}
              >
                {t("analyze.trashOne")}
              </Button>
            {/if}
          </div>
          {#if similar}
            <span>{name}</span>
            <small>{folder}, {formatBytes(file.size)}</small>
          {:else}
            <span>{folder}</span>
            {#if name !== kept}<small>{name}</small>{/if}
          {/if}
        </li>
      {/each}
    </ul>
    {#if asking !== null && files.some((f) => f.path === asking)}
      {@const path = asking}
      <Notice>
        {t("analyze.similarFileConfirm", { name: baseName(path) })}
        {#snippet action()}
          <!-- The way out takes the focus: Enter held a moment too long moves nothing. -->
          <Button variant="ghost" onclick={cancel} {@attach (el: HTMLElement) => el.focus()}>
            {t("analyze.cancel")}
          </Button>
          <Button class="confirm-one" onclick={() => move(path)}>{t("analyze.confirmMove")}</Button>
        {/snippet}
      </Notice>
    {/if}
  </li>
{/each}

<style>
  /* Thousands of groups: the ones out of sight are not laid out or painted. */
  .group {
    padding: 12px 14px 14px;
    content-visibility: auto;
    contain-intrinsic-size: auto 160px;
  }

  .similar {
    contain-intrinsic-size: auto 220px;
  }

  .group + .group {
    border-top: 1px solid var(--border);
  }

  .group:focus-visible {
    outline-offset: -3px;
  }

  .head {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    margin-bottom: 9px;
    white-space: nowrap;
  }

  b {
    overflow: hidden;
    font-weight: 650;
    text-overflow: ellipsis;
  }

  .rest {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    list-style: none;
  }

  .similar .tiles {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .tile {
    min-width: 0;
    font-size: 14px;
    line-height: 1.35;
  }

  .tile > :is(span, small) {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }

  .photo {
    position: relative;
    height: 76px;
    margin-bottom: 8px;
    border-radius: var(--radius-md);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .similar .photo {
    height: 118px;
  }

  .asked .photo {
    outline: 2px solid var(--accent-text);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    object-fit: cover;
  }

  .keep,
  .photo :global(.trash) {
    position: absolute;
    bottom: 8px;
    left: 8px;
    max-width: calc(100% - 16px);
    border-radius: var(--radius-md);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .keep {
    padding: 2px 9px;
    background: var(--keep-bg);
    color: #fff;
  }

  .photo :global(.trash) {
    min-height: 28px;
    padding: 0 9px;
    background: var(--bg-solid);
    color: var(--accent-text);
  }

  /* With a pointer they rest until it gets there, or the keyboard does. A finger cannot hover. */
  @media (hover: hover) {
    .group:not(:hover, :focus-within) .rest,
    .tile:not(:hover, :focus-within) :global(.trash) {
      opacity: 0;
    }
  }

  .group > :global(.notice) {
    flex-wrap: wrap;
    margin-top: 12px;
  }

  .group > :global(.notice p) {
    flex-basis: 220px;
  }

  @media (max-width: 1080px) {
    /* The room is for the name. */
    .alike {
      display: none;
    }

    .tiles,
    .similar .tiles {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
