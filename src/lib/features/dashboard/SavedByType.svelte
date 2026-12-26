<script lang="ts">
  import { savedUpTo, savings } from "#lib/shared/savings.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import Size from "./Size.svelte";

  const sum = (kind: "img" | "vid" | "pdf") => $savedUpTo.reduce((acc, m) => acc + m[kind], 0);
  let kinds = $derived(
    [
      { label: t("home.kindPhotos"), bytes: sum("img") },
      { label: t("home.kindVideos"), bytes: sum("vid") },
      { label: t("sidebar.navPdf"), bytes: sum("pdf") },
    ]
      .filter((k) => k.bytes > 0)
      .sort((a, b) => b.bytes - a.bytes),
  );
  // The area is the figure, so the side goes with its root.
  let sides = $derived(kinds.map((k) => Math.sqrt(k.bytes / kinds[0].bytes)));
  // The second one holds its words when it is nearly as big as the first.
  let pair = $derived(sides[1] >= 0.62);
  let older = $derived(
    kinds.reduce((acc, k) => acc + k.bytes, 0) < $savings.totalSavedBytes * 0.99,
  );
</script>

<h2>
  {t("home.typesTitle")}
  <!-- The app keeps the type of each saving for a year. -->
  {#if older}<span>{t("home.lastYear")}</span>{/if}
</h2>
{#if kinds.length === 0}
  <p><Size bytes={0} /></p>
{:else}
  <ul
    role="list"
    class:pair
    class:alone={kinds.length === 1}
    style="--second: {sides[1] ?? 0}; --third: {sides[2] ?? 0}"
  >
    {#each kinds as kind, i (kind.label)}
      <li class:inside={i === 0 || (i === 1 && pair)} style="--side: {sides[i]}">
        <i></i>
        <span class="words">{kind.label} <b><Size bytes={kind.bytes} /></b></span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  h2 span {
    display: block;
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }

  p {
    margin-top: 8px;
    font-size: var(--text-h1);
    font-weight: 650;
    letter-spacing: -0.03em;
  }

  /* `--w` and `--h`: the biggest tile. The others keep its proportions, at their own scale. */
  ul {
    container: kinds / size;
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-content: flex-end;
    align-items: flex-end;
    min-height: 0;
    margin-top: 10px;
    list-style: none;
  }

  li {
    /* Under it, the small ones have two lines of words, 40 px. */
    --h: min((100cqh - 20px) / (1 + var(--second)), 100cqh - 60px, 60cqw / 1.65);
    --w: min(var(--h) * 1.65, (100cqw - 170px) / max(var(--second) + var(--third), 0.01));
    display: flex;
    align-items: center;
    gap: 11px;
    margin: 20px 14px 0 0;
  }

  /* A tiny third one still has its line of words, 25 px. */
  .pair:has(> :nth-child(3)) {
    --under: 45px;
  }

  .pair li {
    --h: min((100cqh - 20px) / (1 + var(--third)), 100cqh - var(--under, 20px), 100cqw / 2.05);
    --w: calc((100cqw + var(--h) * 0.18) / (1 + var(--second)));
  }

  .alone li {
    --h: 100cqh;
    --w: 100cqw;
  }

  i {
    flex-shrink: 0;
    width: calc(var(--w) * var(--side));
    min-width: 6px;
    height: calc(var(--h) * var(--side));
    min-height: 6px;
    border-radius: min(20px, var(--h) * var(--side) * 0.155);
    background: var(--neon);
    box-shadow: var(--neon-shadow);
  }

  li:nth-child(1) i {
    background: var(--gem-text);
    box-shadow: var(--gem-shadow);
  }

  li:nth-child(2) i {
    background: var(--pane);
    box-shadow: var(--pane-shadow);
  }

  .inside {
    position: relative;
    margin: 0;
  }

  li:first-child {
    flex-basis: 100%;
  }

  .pair li:first-child {
    flex-basis: auto;
  }

  .pair li:nth-child(2) {
    margin-left: calc(var(--h) * -0.18);
  }

  .words {
    --unit-size: 0.68em;
    line-height: 1.25;
    white-space: nowrap;
  }

  b {
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.02em;
  }

  .inside .words {
    position: absolute;
    bottom: 11px;
    left: 14px;
  }

  .inside b,
  ul:not(.pair) b {
    display: block;
  }

  .inside:first-child .words {
    --unit: currentColor;
    color: #fff;
  }

  .pair li:nth-child(2) .words {
    left: calc(var(--h) * 0.18 + 12px);
  }

  /* A low card: two lines would come out of the top of a tile, so its words go on one. */
  @container kinds (max-height: 130px) {
    .inside .words {
      bottom: 6px;
      font-size: var(--text-xs);
    }

    .inside .words b {
      display: inline;
      font-size: var(--text-base);
    }

    .pair li:nth-child(2) .words {
      left: calc(var(--h) * 0.18 + 6px);
    }
  }
</style>
