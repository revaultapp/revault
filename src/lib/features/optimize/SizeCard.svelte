<script lang="ts">
  import Card from "#lib/ui/Card.svelte";
  import Field from "#lib/ui/Field.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import {
    height,
    isValidDimension,
    MAX_DIMENSION,
    resizeMode,
    width,
    type ResizeMode,
  } from "./resize.ts";

  const error = (n: number | null) =>
    isValidDimension(n) ? "" : t("resize.dimensionError", { max: MAX_DIMENSION });
  const field = { type: "number", min: 1, max: MAX_DIMENSION, step: 1, unit: "px" } as const;
</script>

<Card title={t("resize.sizeLabel")} grow>
  <div class="fields">
    <!-- aria-label: without it the unit joins the name. -->
    <Field
      label={t("resize.width")}
      aria-label={t("resize.width")}
      bind:value={$width}
      error={error($width)}
      {...field}
    />
    <Field
      label={t("resize.height")}
      aria-label={t("resize.height")}
      bind:value={$height}
      error={error($height)}
      {...field}
    />
  </div>
  <SegmentedControl
    label={t("resize.modeLabel")}
    segments={[
      { id: "Fit", label: t("resize.modeFit") },
      { id: "Exact", label: t("resize.modeExact") },
    ]}
    selected={$resizeMode}
    onselect={(id) => resizeMode.set(id as ResizeMode)}
  />
  <p>{t($resizeMode === "Fit" ? "resize.modeFitHint" : "resize.modeExactHint")}</p>
</Card>

<style>
  .fields {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  p {
    color: var(--text-muted);
    font-size: var(--text-xs);
    line-height: 1.35;
    text-wrap: pretty;
  }
</style>
