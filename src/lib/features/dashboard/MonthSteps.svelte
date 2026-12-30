<script lang="ts">
  import { savedUpTo } from "#lib/shared/savings.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";

  const bytes = (n: number) => formatBytes(n, getLocale(), 1);
  const month = (date: Date, style: "short" | "long") =>
    new Intl.DateTimeFormat(getLocale(), { month: style }).format(date).replace(".", "");

  let top = $derived(Math.max(1, ...$savedUpTo.map((m) => m.upTo)));
  // Used for more than a year, the first columns are already tall: they start under the words.
  let low = $derived($savedUpTo.slice(0, 8).some((m) => m.upTo > top * 0.66));
</script>

<!-- Twelve months, each standing on the ones before it. The figure of a month rests until the
     pointer gets there; the description has them all. -->
<div
  class="steps"
  class:low
  role="img"
  aria-label={t("home.stepsAria", {
    total: bytes(top),
    list: $savedUpTo.map((m) => `${month(m.date, "long")} ${bytes(m.total)}`).join("; "),
  })}
>
  {#each $savedUpTo as m (m.key)}
    <div
      class="step"
      style="--base: {Math.max(0, m.upTo - m.total) / top}; --own: {Math.min(m.total, m.upTo) /
        top}"
    >
      <i class="trail"></i>
      {#if m.total > 0}
        <i class="brick"></i>
        <b>{bytes(m.total)}</b>
      {/if}
      <span>{month(m.date, "short")}</span>
    </div>
  {/each}
</div>

<style>
  .steps {
    position: absolute;
    inset: calc(var(--pt) + 110px) var(--px) calc(var(--pb) - 6px);
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    gap: 4px;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .low {
    top: calc(var(--pt) + min(20cqw, 24cqh) * 1.22 + 62px);
  }

  .step {
    --all: calc(100% - 30px);
    position: relative;
    text-align: center;
  }

  i {
    position: absolute;
    inset-inline: 0;
  }

  .trail {
    bottom: 30px;
    height: calc(var(--all) * (var(--base) + var(--own) / 2));
    background: linear-gradient(180deg, var(--trail), rgba(16, 216, 122, 0.02));
  }

  .brick {
    bottom: calc(30px + var(--all) * var(--base));
    height: calc(var(--all) * var(--own));
    min-height: 3px;
    border-radius: 7px;
    background: var(--brick);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.4),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.16);
  }

  .step:last-child .brick {
    background: linear-gradient(180deg, #34e296, #10d87a);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.7),
      0 6px 22px -4px rgba(16, 216, 122, 0.75);
  }

  span {
    position: absolute;
    inset: auto 0 0;
    line-height: 20px;
  }

  .step:last-child span {
    color: var(--text-primary);
    font-weight: 650;
  }

  b {
    position: absolute;
    right: 0;
    bottom: calc(34px + var(--all) * (var(--base) + var(--own)));
    z-index: 1;
    color: var(--text-primary);
    font-weight: 650;
    white-space: nowrap;
    opacity: 0;
    transition: opacity var(--duration-normal);
    pointer-events: none;
  }

  .step:hover b {
    opacity: 1;
  }

  /* "This month" says it, over the last column. */
  .step:last-child b {
    display: none;
  }
</style>
