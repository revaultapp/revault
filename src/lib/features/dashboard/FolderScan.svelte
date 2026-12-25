<script lang="ts">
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

  const percent = (bytes: number) => formatPercent(Math.round((bytes / total) * 100));
</script>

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
  {#if $storage.scanState === "error"}
    <h2 {id} class="visually-hidden">{t("home.scanTitle")}</h2>
    <Notice error>
      {t("home.scanFailed")}
      {t("home.scanFailedWhy")}
      {#snippet action()}
        {@render choose(t("home.tryAgain"))}
      {/snippet}
    </Notice>
  {:else if $storage.scanState !== "scanning" && total > 0}
    <header>
      <div>
        <h2 {id}>{folder ? t("home.scanMostIn", { folder }) : t("home.scanMost")}</h2>
        <p>{t("home.lastScan", { date })}</p>
      </div>
      {@render choose(t("home.scanAgain"))}
    </header>
    <ul
      role="img"
      aria-label={t("home.scanAria", {
        total: formatBytes(total),
        list: types.map((s) => `${s.label} ${percent(s.bytes)}`).join(", "),
      })}
      style="grid-template-columns: {types
        .map((s) => `minmax(66px, ${(s.bytes / total) * 100}fr)`)
        .join(' ')}"
    >
      {#each types as s (s.label)}
        <li><i></i>{s.label} <b>{percent(s.bytes)}</b></li>
      {/each}
    </ul>
    {#if left}<p>{left}</p>{/if}
  {:else}
    <header>
      <div>
        <h2 {id}>{t("home.scanTitle")}</h2>
        <p>
          {#if $storage.scanState === "scanning"}{t("home.scanning")}
          {:else if $storage.scanState === "done"}{t("home.scanCompleteEmpty")} {left}
          {:else}{t("home.scanDesc")}{/if}
        </p>
      </div>
      {#if $storage.scanState !== "scanning"}
        {@render choose(
          t($storage.scanState === "done" ? "home.scanEmptyAgain" : "home.chooseFolder"),
        )}
      {/if}
    </header>
  {/if}
  <p class="visually-hidden" role="status">{announcement}</p>
</section>

<style>
  .scan {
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
    ul:not(:hover) b {
      opacity: 0;
    }
  }
</style>
