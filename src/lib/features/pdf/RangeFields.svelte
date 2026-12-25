<script module lang="ts">
  /** `end` is null until the person writes it or the PDF says how many pages it has. */
  export interface PageRange {
    start: number | null;
    end: number | null;
  }

  /** The two pages if the job can run with them. `count` is 0 while nobody knows how many there are. */
  export function readRange({ start, end }: PageRange, count: number): [number, number] | null {
    if (start === null || end === null) return null;
    if (!Number.isInteger(start) || !Number.isInteger(end)) return null;
    return start >= 1 && end >= start && (count === 0 || end <= count) ? [start, end] : null;
  }
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import Field from "#lib/ui/Field.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";

  let { range = $bindable(), count }: { range: PageRange; count: number } = $props();

  // The whole PDF to begin with. Only when the count arrives, not while someone rewrites it.
  $effect(() => {
    if (count > 0) untrack(() => (range.end ??= count));
  });

  const outside = (n: number | null) =>
    count > 0 && n !== null && (n < 1 || n > count) ? t("pdf.pageLimitError", { count }) : "";
  let backwards = $derived(
    range.start !== null && range.end !== null && range.end < range.start
      ? t("pdf.endPageError")
      : "",
  );
</script>

<div class="fields">
  <Field
    label={t("pdf.fromPageLabel")}
    type="number"
    min="1"
    step="1"
    bind:value={range.start}
    error={outside(range.start)}
  />
  <Field
    label={t("pdf.toPageLabel")}
    type="number"
    min="1"
    step="1"
    bind:value={range.end}
    error={outside(range.end) || backwards}
  />
</div>

<style>
  .fields {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
</style>
