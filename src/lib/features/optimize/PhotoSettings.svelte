<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";
  import Card from "#lib/ui/Card.svelte";
  import ChoiceGroup from "#lib/ui/ChoiceGroup.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import ValueButton from "#lib/ui/ValueButton.svelte";
  import { activeTool } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { format, qualityPreset, stripGps, type OutputFormat } from "./compress.ts";
  import { targetFormat } from "./convert.ts";
  import SizeCard from "./SizeCard.svelte";

  // ToolLayout's low window, where the settings scroll: the one that protects goes first there, in
  // the page itself and not with CSS, so the keyboard follows the same order.
  const low = new MediaQuery("(max-height: 787px), (max-width: 1080px)");

  const qualities = $derived([
    {
      value: "HighQuality" as const,
      label: t("common.qualityHighQuality"),
      hint: t("compress.qualityHigh"),
    },
    {
      value: "Balanced" as const,
      label: t("common.qualityBalanced"),
      hint: t("compress.qualityBalanced"),
    },
    {
      value: "Smallest" as const,
      label: t("common.qualitySmallest"),
      hint: t("compress.qualitySmallest"),
    },
  ]);
  const formats = $derived([
    { value: "Jpeg" as const, label: t("common.formatJpeg"), hint: t("convert.jpegHint") },
    { value: "Png" as const, label: t("common.formatPng"), hint: t("convert.pngHint") },
    { value: "Webp" as const, label: t("common.formatWebp"), hint: t("convert.webpHint") },
    { value: "Avif" as const, label: t("common.formatAvif"), hint: t("convert.avifHint") },
  ]);
  /** The value of "Automatic", since a list of options has no place for `null`. */
  const AUTO = "";
  const outputFormats = $derived<
    { value: OutputFormat | typeof AUTO; label: string; hint?: string }[]
  >([
    { value: AUTO, label: t("compress.formatAuto"), hint: t("compress.formatAutoHint") },
    ...formats.map(({ value, label }) => ({ value, label })),
  ]);
</script>

{#snippet place()}
  <Card title={t("tools.removeLocation")} hint={t("tools.removeLocationHint")} control={location} />
{/snippet}

{#snippet quality()}
  <ValueButton
    label={t("common.qualityLabel")}
    options={qualities}
    value={$qualityPreset}
    onchange={(v) => qualityPreset.set(v)}
  />
{/snippet}

{#snippet outputFormat()}
  <ValueButton
    label={t("common.formatLabel")}
    options={outputFormats}
    value={$format ?? AUTO}
    onchange={(v) => format.set(v || null)}
  />
{/snippet}

{#snippet location()}
  <ToggleSwitch bind:checked={$stripGps} label={t("tools.removeLocation")} />
{/snippet}

{#if low.current}{@render place()}{/if}
{#if $activeTool === "compress"}
  <Card grow>
    <ChoiceGroup
      label={t("common.qualityLabel")}
      options={qualities}
      value={$qualityPreset}
      onchange={(v) => qualityPreset.set(v)}
    />
  </Card>
  <Card
    title={t("common.formatLabel")}
    hint={$format === null
      ? t("compress.formatAutoHint")
      : $format === "Png"
        ? t("compress.pngLosslessHint")
        : undefined}
    control={outputFormat}
  />
{:else if $activeTool === "convert"}
  <Card grow>
    <ChoiceGroup
      label={t("common.formatLabel")}
      options={formats}
      value={$targetFormat}
      onchange={(v) => targetFormat.set(v)}
    />
  </Card>
{:else}
  <SizeCard />
{/if}
{#if $activeTool === "resize" || ($activeTool === "convert" && $targetFormat !== "Png")}
  <Card
    title={t("common.qualityLabel")}
    hint={t(`tools.quality${$qualityPreset}Short`)}
    control={quality}
  />
{/if}
{#if !low.current}{@render place()}{/if}
