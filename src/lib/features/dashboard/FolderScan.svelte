<script lang="ts">
  import { get } from "svelte/store";
  import { cloudFolders } from "#lib/ipc/index.ts";
  import Button from "#lib/ui/Button.svelte";
  import { skipNote } from "#lib/ui/CloudFolders.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import ValueButton from "#lib/ui/ValueButton.svelte";
  import { history } from "#lib/shared/history.ts";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";
  import { breakdown, storage } from "./storage.ts";

  const id = $props.id();

  // The last scan: the biggest types, the rest folded into "Other".
  let types = $derived.by(() => {
    const raw =
      $storage.scanState === "done"
        ? $breakdown.map((g) => ({ label: g.extension, bytes: g.totalSize }))
        : ($history.lastScan?.types ?? []).map(([ext, size]) => ({
            label: ext.toUpperCase(),
            bytes: size,
          }));
    const sorted = [...raw].sort((a, b) => b.bytes - a.bytes);
    const rest = sorted.slice(4).reduce((acc, s) => acc + s.bytes, 0);
    const shown = sorted.slice(0, 4);
    return rest > 0 ? [...shown, { label: t("home.scanOther"), bytes: rest }] : shown;
  });
  let total = $derived(types.reduce((acc, s) => acc + s.bytes, 0));
  let folder = $derived($storage.scanState === "done" && $storage.folderPath?.split(/[\\/]/).pop());
  let date = $derived(
    new Intl.DateTimeFormat(getLocale(), { day: "numeric", month: "short" }).format(
      new Date($history.lastScan?.ts ?? 0),
    ),
  );
  let left = $derived(
    $storage.scanState === "done" && $storage.scanResult
      ? skipNote($storage.scanResult.not_downloaded, $storage.scanResult.skipped_libraries)
      : "",
  );
  let announcement = $derived.by(() => {
    if ($storage.scanState === "scanning") return t("home.scanning");
    if ($storage.scanState !== "done" || !$storage.scanResult) return "";
    return total > 0
      ? t("home.scanComplete", { total: formatBytes($storage.scanResult.total_size) })
      : t("home.scanCompleteEmpty");
  });

  // Its button goes while it looks, so the focus waits on the heading, which stays.
  let heading = $state<HTMLElement>();
  let before = get(storage).scanState;
  $effect(() => {
    const now = $storage.scanState;
    if (now === "scanning" && before !== "scanning") heading?.focus();
    before = now;
  });

  // WebKit rings what a script focuses after a click, since a click does not focus a button there.
  let byMouse = $state(false);

  let title = $derived.by(() => {
    if ($storage.scanState === "scanning" || $storage.scanState === "error" || total === 0)
      return t("home.scanTitle");
    return folder ? t("home.scanMostIn", { folder }) : t("home.scanMost");
  });
  let line = $derived.by(() => {
    if ($storage.scanState === "error") return "";
    if ($storage.scanState === "scanning") return t("home.scanning");
    if (total > 0) return t("home.lastScan", { date, total: formatBytes(total) });
    return $storage.scanState === "done"
      ? `${t("home.scanCompleteEmpty")} ${left}`
      : t("home.scanDesc");
  });
  let action = $derived.by(() => {
    if (total > 0) return t("home.scanAgain");
    return t($storage.scanState === "done" ? "home.scanEmptyAgain" : "home.chooseFolder");
  });

  const percent = (bytes: number) => formatPercent(Math.round((bytes / total) * 100));
</script>

<svelte:window
  onpointerdowncapture={() => (byMouse = true)}
  onkeydowncapture={() => (byMouse = false)}
/>

<!-- With synced folders on this computer, it asks which; without them, straight to the picker. -->
{#snippet choose(label: string)}
  {#await cloudFolders() then folders}
    {#if folders.length > 0}
      <ValueButton
        label={t("home.scanTitle")}
        value={null}
        placeholder={label}
        options={[
          { value: "", label: t("home.onThisComputer") },
          ...folders.map((f) => ({ value: f.path, label: f.label })),
        ]}
        onchange={(path) => storage.scanFolder(path || undefined)}
      />
    {:else}
      <Button variant="ghost" onclick={() => storage.scanFolder()}>{label}</Button>
    {/if}
  {/await}
{/snippet}

<!-- No card of its own: Home has it in a hollow, and Optimize in a card. -->
<section class="scan" aria-labelledby={id}>
  <header class:visually-hidden={$storage.scanState === "error"}>
    <div>
      <h2 {id} class:by-mouse={byMouse} tabindex="-1" bind:this={heading}>{title}</h2>
      <p>{line}</p>
    </div>
    {#if $storage.scanState !== "scanning" && $storage.scanState !== "error"}
      {@render choose(action)}
    {/if}
  </header>
  {#if $storage.scanState === "error"}
    <Notice error>
      {t("home.scanFailed")}
      {t("home.scanFailedWhy")}
      {#snippet action()}
        {@render choose(t("home.tryAgain"))}
      {/snippet}
    </Notice>
  {:else if $storage.scanState !== "scanning" && total > 0}
    <!-- Focusable, so the keyboard gets to the percentages too. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <ul
      role="list"
      tabindex="0"
      aria-labelledby={id}
      style="grid-template-columns: {types
        .map((s) => `minmax(min-content, ${(s.bytes / total) * 100}fr)`)
        .join(' ')}"
    >
      {#each types as s (s.label)}
        <li><i></i>{s.label} <b>{percent(s.bytes)}</b></li>
      {/each}
    </ul>
    {#if left}<p>{left}</p>{/if}
  {/if}
  <p class="visually-hidden" role="status">{announcement}</p>
</section>

<style>
  .scan {
    container: scan / inline-size;
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .by-mouse {
    outline: none;
  }

  p {
    color: var(--text-muted);
    text-wrap: pretty;
  }

  ul {
    display: grid;
    gap: 6px;
    font-size: 14px;
    list-style: none;
  }

  li {
    min-width: 0;
    white-space: nowrap;
  }

  i {
    display: block;
    height: 40px;
    margin-bottom: 8px;
    border-radius: var(--radius-md);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  li:nth-child(1) i {
    background: var(--gem);
    box-shadow: var(--gem-shadow);
  }

  li:nth-child(2) i {
    background: linear-gradient(180deg, #4fa47f, #398863);
  }

  li:nth-child(3) i {
    background: linear-gradient(168deg, #3be79c, #10d07a);
  }

  b {
    color: var(--text-muted);
    font-weight: 600;
    transition: opacity var(--duration-normal);
  }

  @media (hover: hover) {
    ul:not(:hover, :focus-visible) b {
      opacity: 0;
    }
  }

  @container scan (max-width: 480px) {
    b {
      display: block;
    }
  }
</style>
