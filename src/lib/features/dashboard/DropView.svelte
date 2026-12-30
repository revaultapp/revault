<script lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";
  import { formatCount } from "#lib/shared/utils.ts";
  import { unopenedText } from "./DropNote.svelte";
  import type { sortFiles } from "./drop.ts";

  let { files }: { files: ReturnType<typeof sortFiles> } = $props();

  let kinds = $derived(
    [
      { id: "photos", files: files.photos, page: t("sidebar.navOptimize") },
      { id: "videos", files: files.videos, page: t("sidebar.navVideo") },
      { id: "pdfs", files: files.pdfs, page: t("sidebar.navPdf") },
    ].filter((k) => k.files.length > 0),
  );
</script>

<!-- Files over the window, still in the hand: where each one will go. -->
<section class="glass over" aria-labelledby="over-title">
  <div class="well">
    <h2 id="over-title">{t("home.overTitle")}</h2>
    <ul>
      {#each kinds as { id, files, page } (id)}
        <li class={id}>
          <p>{formatCount(files.length)}</p>
          <p class="noun">{t(`home.${id}${files.length === 1 ? "One" : "Other"}`)}</p>
          <b>{t("home.toPage", { page })}</b>
        </li>
      {/each}
    </ul>
    <div>
      <p>{t("home.nothingStarts")}</p>
      {#if files.unopened.length > 0}
        <p class="mute">
          {unopenedText(files.unopened)}
          {#if files.unopened.length === 1}{t("home.staysPut")}{/if}
        </p>
      {/if}
    </div>
  </div>
</section>

<style>
  .over {
    flex: 1;
    min-height: 0;
    padding: 10px;
  }

  .well {
    display: flex;
    flex-direction: column;
    gap: 24px;
    height: 100%;
    padding: 26px 28px;
    overflow: hidden auto;
  }

  h2 {
    max-width: 9.4em;
    margin: -0.04em 0 0 -0.03em;
    font-size: clamp(36px, 5.2vw, 64px);
    font-weight: 650;
    line-height: 1.02;
    letter-spacing: -0.042em;
    text-wrap: balance;
  }

  ul {
    display: grid;
    flex: 1;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    gap: 16px;
    min-height: 180px;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    padding: 22px 24px;
    border-radius: 24px;
    font-size: clamp(40px, 5.2vw, 64px);
    font-weight: 650;
    line-height: 1;
    letter-spacing: -0.035em;
    font-variant-numeric: tabular-nums;
  }

  .photos {
    background: var(--gem-text);
    box-shadow: var(--gem-shadow);
    color: #fff;
  }

  .videos {
    background: var(--pane);
    box-shadow: var(--pane-shadow);
  }

  .pdfs {
    background: var(--neon-large);
    box-shadow: var(--neon-shadow);
    color: #052b1a;
  }

  .noun {
    margin-top: 4px;
    font-size: 28px;
    line-height: 1.2;
    letter-spacing: -0.02em;
  }

  b {
    margin-top: auto;
    font-size: var(--text-xl);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.02em;
  }

  .mute {
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
</style>
