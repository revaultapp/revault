<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import { history, type Job } from "#lib/shared/history.ts";
  import { formatCount, formatPercent } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  const NOUNS = { img: "photos", vid: "videos", pdf: "pdfs" };

  /** The folder the files came from; from several, how many they were. */
  const name = (job: Job) =>
    job.folder ??
    `${formatCount(job.files)} ${t(`home.${NOUNS[job.kind]}${job.files === 1 ? "One" : "Other"}`)}`;

  function change(job: Job): string {
    const points = job.original > 0 ? Math.round((job.saved / job.original) * 100) : 0;
    return `${points > 0 ? "−" : points < 0 ? "+" : ""}${formatPercent(Math.abs(points))}`;
  }

  let cleared = $state(false);

  function clear() {
    // The button goes with the list, so the focus waits on the menu's own entry for this page.
    document.querySelector<HTMLElement>('nav [aria-current="page"]')?.focus();
    history.clearJobs();
    cleared = true;
  }
</script>

<!-- In the menu, only on Home. The percentages rest until the pointer or the keyboard gets there;
     the news of a version takes this place. -->
<p class="visually-hidden" role="status">
  {cleared && $history.jobs.length === 0 ? t("home.latestCleared") : ""}
</p>
{#if $history.jobs.length > 0}
  <section aria-labelledby="latest-title">
    <header>
      <h2 id="latest-title">{t("home.latest")}</h2>
      <Button variant="quiet" size="sm" aria-describedby="latest-title" onclick={clear}>
        {t("home.latestClear")}
      </Button>
    </header>
    <!-- Focusable, so the keyboard gets to the percentages too. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <ul role="list" tabindex="0" aria-labelledby="latest-title">
      {#each $history.jobs as job}
        <li><span title={name(job)}>{name(job)}</span> <small>{change(job)}</small></li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  /* As tall as the bottom row of cards beside it, so the titles meet. */
  section {
    flex-shrink: 0;
    min-height: max(118px, (100vh - 80px) * 220 / 740 - 56px);
    margin-top: auto;
    padding-top: 22px;
  }

  :global(:has(> .update-dialog)) > section {
    display: none;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    padding: 0 2px 6px 14px;
  }

  /* Taller than the title, without moving it or the list. */
  header > :global(button) {
    margin-block: -8px;
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  ul {
    border-radius: var(--radius-sm);
    list-style: none;
  }

  ul:focus-visible {
    outline-offset: -3px;
  }

  li {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    padding: 0 14px;
    color: var(--text-secondary);
    font-size: 14px;
    line-height: clamp(26px, 3.3vh, 42px);
  }

  span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    transition: opacity var(--duration-normal);
  }

  @media (hover: hover) {
    ul:not(:focus-visible) li:not(:hover) small {
      opacity: 0;
    }
  }

  @media (max-height: 786px) {
    li:nth-child(4) {
      display: none;
    }
  }

  @media (max-height: 684px) {
    li:nth-child(3) {
      display: none;
    }
  }
</style>
