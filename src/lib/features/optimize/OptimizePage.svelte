<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { get } from "svelte/store";
  import { errorMessage, open, revealItemInDir } from "#lib/ipc/index.ts";
  import DropNote from "#lib/features/dashboard/DropNote.svelte";
  import FolderScan from "#lib/features/dashboard/FolderScan.svelte";
  import ActionPanel from "#lib/ui/ActionPanel.svelte";
  import Button from "#lib/ui/Button.svelte";
  import Card from "#lib/ui/Card.svelte";
  import Meter from "#lib/ui/Meter.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import ToolLayout from "#lib/ui/ToolLayout.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { activeTool, onOpen } from "#lib/shared/nav.ts";
  import { IMAGE_EXTENSIONS } from "#lib/shared/types.ts";
  import { formatBytes, formatCount, formatPercent, whyNotShown } from "#lib/shared/utils.ts";
  import * as compress from "./compress.ts";
  import * as convert from "./convert.ts";
  import type { Phase, PhotoFile, PhotoStore } from "./photoBatch.ts";
  import PhotoFiles from "./PhotoFiles.svelte";
  import PhotoSettings from "./PhotoSettings.svelte";
  import * as resize from "./resize.ts";
  import {
    compressRow,
    convertRow,
    fromTo,
    lastPart,
    pixels,
    resizeRow,
    type Row,
  } from "./rows.ts";
  import SizesCard from "./SizesCard.svelte";
  import TellCard from "./TellCard.svelte";

  const STORES = { compress, convert, resize };
  const store: PhotoStore = $derived(STORES[$activeTool]);
  const { files, phase, summary } = $derived(store);
  const { progress, cancelling, asked } = $derived(store.batch);
  const { estimate } = compress;
  const { targetFormat, selectedPlatforms, showHeicNotice, heicBannerDismissed } = convert;
  const { width, height, resizeMode, dimensionsValid, upscaleCount } = resize;

  const tools = $derived([
    { id: "compress", label: t("tools.toolCompress") },
    { id: "convert", label: t("tools.toolConvert") },
    { id: "resize", label: t("tools.toolResize") },
  ]);

  onMount(() => onOpen("optimize", ({ files }) => add(files, compress)));

  /** Photos that arrive over a finished list are another job. */
  function add(paths: string[], to: PhotoStore = store) {
    if (get(to.phase) === "done") to.clearFiles();
    to.addFiles(paths);
  }

  async function browse() {
    const selected = await open({
      multiple: true,
      filters: [{ name: t("dropZone.filePickerName"), extensions: [...IMAGE_EXTENSIONS] }],
    });
    if (selected) add(selected);
  }

  // revealItemInDir is granted by opener:default; openPath is not, and was silently denied.
  let revealError = $state("");
  $effect(() => {
    void [$phase, $activeTool];
    revealError = "";
  });
  async function showFiles() {
    const output = $files.find((f) => f.status === "done")?.outputPath;
    if (!output) return;
    revealError = "";
    try {
      await revealItemInDir(output);
    } catch (e) {
      revealError = whyNotShown(errorMessage(e), output);
    }
  }

  // --- What each photo and the list say.

  const row = $derived.by((): ((file: PhotoFile) => Row) => {
    if ($activeTool === "compress") return (f) => compressRow(f as compress.CompressFile);
    if ($activeTool === "convert")
      return (f) => convertRow(f as convert.ConvertFile, $targetFormat);
    return (f) => resizeRow(f as resize.ResizeFile, $width, $height, $resizeMode, $dimensionsValid);
  });

  /** One of the two sentences of a key, by the number of photos. */
  const many = (key: string, params: Record<string, string> = {}, count = $files.length) =>
    t(`${key}${count === 1 ? "One" : "Other"}`, { count: formatCount(count), ...params });

  const heading = $derived.by(() => {
    const { done, failed } = $summary;
    if ($phase === "working" || done + failed === 0 || ($phase === "done" && !failed))
      return many("common.photos");
    const total = $files.length;
    const made =
      done + failed === total
        ? many("tools.made", {}, done)
        : t("tools.madeOf", { done: formatCount(done), total: formatCount(total) });
    return failed ? t("tools.withFailed", { made, failed: formatCount(failed) }) : made;
  });

  /** The folder the photos come from, when it is one. */
  const source = $derived.by(() => {
    const parents = new Set($files.map((f) => f.path.replace(/[\\/][^\\/]*$/, "")));
    return parents.size === 1 ? (lastPart([...parents][0]) ?? "") : "";
  });
  const totalSize = $derived($files.reduce((acc, f) => acc + f.size, 0));
  const doneSizes = $derived.by(() => {
    const done = $files.filter((f) => f.status === "done");
    const from = done.reduce((acc, f) => acc + f.size, 0);
    const to = done.reduce((acc, f) => acc + (f.outputSize ?? f.size), 0);
    return { from, to };
  });
  const sizes = $derived({ from: formatBytes(doneSizes.from), to: formatBytes(doneSizes.to) });

  const sub = $derived.by(() => {
    const weight = totalSize > 0 ? t("common.totalSize", { size: formatBytes(totalSize) }) : "";
    if ($activeTool === "compress") return source || weight;
    if ($activeTool === "convert" && $phase === "done")
      return [source, $asked.stripGps && t("tools.withoutLocation")].filter(Boolean).join(". ");
    if ($activeTool === "convert") return [source, weight].filter(Boolean).join(", ");
    if ($phase === "done") return t("resize.sizes", sizes);
    if ($phase === "ready" && $dimensionsValid && $upscaleCount > 0)
      return many("resize.willEnlarge", {}, $upscaleCount);
    return source;
  });

  // --- What was asked for, once it runs and when it ends.

  const social = $derived("networks" in $asked);
  const settingsText = $derived(
    [
      $activeTool === "resize" &&
        t($asked.mode === "Exact" ? "resize.exactly" : "resize.inside", {
          size: pixels(Number($asked.width), Number($asked.height)),
        }),
      $asked.format !== "Png" &&
        t("tools.withQuality", { quality: t(`common.quality${$asked.qualityPreset}`) }),
      $asked.stripGps && t("tools.withoutLocation"),
      $phase === "working" &&
        ($asked.outputDir
          ? t("tools.savedIn", { folder: lastPart($asked.outputDir) ?? "" })
          : t("tools.savedBeside")),
    ]
      .filter(Boolean)
      .join(" "),
  );

  const where = $derived.by(() => {
    const folder = lastPart($asked.outputDir);
    // Each network writes its own copy.
    const several = Number($asked.networks) > 1;
    if (folder) return t(several ? "convert.copiesInFolder" : "tools.whereFolder", { folder });
    return t(several ? "convert.copiesBeside" : "tools.whereBeside");
  });

  // --- The green panel, by phase.

  interface Say {
    title: string;
    figure?: string;
    unit?: string;
    headline?: string;
    detail?: string;
    /** For the strip of squares: the part that counts, or `null` before there is one. */
    part?: number | null;
  }

  function estimated(): Say {
    const title = t("compress.estimateTitle");
    if ($estimate === undefined) return { title, detail: t("compress.testing") };
    if ($estimate === null) return { title: t("compress.title"), headline: t("compress.empty") };
    const { sampleRatio, totalOriginalBytes: total, filesMayIncrease, old } = $estimate;
    const pct = Math.round((sampleRatio - 1) * 100);
    const mayGrow = filesMayIncrease > 0 && many("compress.mayGrow", {}, filesMayIncrease);
    const figure = `${pct > 0 ? "+" : pct < 0 ? "−" : ""}${Math.abs(pct)}`;
    const grows = pct > 0 ? { title: t("compress.wouldGrow") } : { title };
    if (old) return { ...grows, figure, unit: "%", detail: t("compress.testing"), part: null };
    if (pct > 0) return { ...grows, figure, unit: "%", detail: mayGrow || undefined };
    const change = fromTo(formatBytes(total), formatBytes(Math.round(total * sampleRatio)));
    return {
      title,
      figure,
      unit: "%",
      detail: [change, mayGrow].filter(Boolean).join(". "),
      part: sampleRatio,
    };
  }

  function result(): Say {
    const title = t("tools.done");
    if ($activeTool === "resize")
      return { title, headline: many("resize.done", {}, $summary.done) };
    if ($activeTool === "convert")
      return {
        title,
        headline: social
          ? t("convert.copiesReady")
          : many("convert.done", { format: formatLabel($asked.format as string) }, $summary.done),
      };
    const { from, to } = doneSizes;
    if (to > from)
      return {
        title,
        headline: many("compress.grew", {}, $summary.done),
        detail: fromTo(sizes.from, sizes.to),
      };
    if (to === from)
      return {
        title,
        headline: many("compress.noGain", {}, $summary.done),
        detail: many("compress.noGainDetail", {}, $summary.done),
      };
    // Three digits are enough for the big figure, and leave room for its unit in German.
    const [figure, unit] = formatBytes(Number((from - to).toPrecision(3))).split(" ");
    return {
      title,
      figure,
      unit: t("compress.less", { unit }),
      detail: fromTo(sizes.from, sizes.to),
      part: to / from,
    };
  }

  const formatLabel = (format: string) => t(`common.format${format}`);

  const say = $derived.by((): Say => {
    const tool = $activeTool;
    if ($phase === "empty") return { title: t(`${tool}.title`), headline: t(`${tool}.empty`) };
    if ($phase === "done") return result();
    if ($phase === "working") {
      const { current, total } = $progress;
      return {
        title: t(`${tool}.working`),
        figure: formatCount(current),
        unit: t("tools.ofTotal", { total: formatCount(total) }),
        detail: t("tools.photosDone"),
        part: current > 0 ? current / total : null,
      };
    }
    if (tool === "compress") return estimated();
    const format = formatLabel($targetFormat);
    return { title: t(`${tool}.title`), headline: many(`${tool}.ready`, { format }) };
  });

  const notes: Record<Phase, string> = $derived({
    empty: t("tools.local"),
    ready: t("tools.originalsSafe"),
    working: $cancelling ? t("common.stopping") : t("tools.madeStays"),
    done: t("tools.originalsIntact"),
  });

  // Said by a region that is always on the page: progress by quarters, then how it ended.
  const quarter = $derived(Math.floor((4 * $progress.current) / ($progress.total || 1)));
  const announcement = $derived.by(() => {
    if ($phase === "working") {
      if ($cancelling) return notes.working;
      const title = t(`${$activeTool}.working`);
      return quarter > 0 ? `${title}: ${formatPercent(quarter * 25)}` : title;
    }
    if ($summary.done + $summary.failed === 0) return "";
    if ($phase !== "done") return heading;
    return untrack(() => {
      const { title, figure, unit, headline } = result();
      return `${title}. ${heading}. ${headline ?? `${figure} ${unit}`}`;
    });
  });

  // The estimate comes by itself, away from the focus: said when it starts and when it is ready.
  const estimateNews = $derived.by(() => {
    if ($phase !== "ready" || $activeTool !== "compress" || $estimate === null) return "";
    if ($estimate === undefined || $estimate.old) return t("compress.testing");
    const { title, figure, unit } = estimated();
    return `${title}: ${figure} ${unit}`;
  });

  // --- Sizes with a name.

  let networksOpen = $state($selectedPlatforms.length > 0);
  const networks = $derived([
    convert.PLATFORMS.map((p) => ({ ...p, label: t(`convert.${p.label}`) })),
  ]);
  const toggleNetwork = (id: string) =>
    selectedPlatforms.update((all) =>
      all.includes(id) ? all.filter((p) => p !== id) : [...all, id],
    );

  const preset = (id: string, w: number, h: number) => ({
    id,
    label: t(`resize.preset${id}`),
    width: w,
    height: h,
  });
  const presets = $derived([
    [preset("FullHd", 1920, 1080), preset("Hd", 1280, 720), preset("Thumbnail", 300, 300)],
    [
      preset("IgPost", 1080, 1350),
      preset("IgSquare", 1080, 1080),
      preset("Ig34", 1080, 1440),
      preset("IgStory", 1080, 1920),
      preset("Youtube", 1280, 720),
      preset("Twitter", 1200, 675),
      preset("Linkedin", 1200, 1200),
      preset("Tiktok", 1080, 1920),
    ],
  ]);
</script>

<p class="visually-hidden" role="status">{announcement}</p>
<p class="visually-hidden" role="status">{estimateNews}</p>

{#snippet notice()}
  {#if $activeTool === "compress"}
    <DropNote />
  {:else if $activeTool === "convert" && $phase === "ready" && $showHeicNotice}
    <Notice>
      {t("convert.heicNotice")}
      {#snippet action()}
        <Button variant="ghost" onclick={() => heicBannerDismissed.set(true)}>
          {t("tools.gotIt")}
        </Button>
      {/snippet}
    </Notice>
  {/if}
{/snippet}

{#snippet networksControl()}
  {#if networksOpen && $selectedPlatforms.length > 0}
    <!-- Ghost: the panel's Convert stays the one primary action. -->
    <Button variant="ghost" class="social-export-btn" onclick={convert.startSocialExport}>
      {many("convert.exportToPlatforms", {}, $selectedPlatforms.length)}
    </Button>
  {/if}
  <Button
    variant={networksOpen ? "quiet" : "ghost"}
    aria-expanded={networksOpen}
    onclick={() => (networksOpen = !networksOpen)}
  >
    {t(networksOpen ? "convert.hideNetworks" : "convert.chooseNetworks")}
  </Button>
{/snippet}

<ToolLayout>
  {#snippet selector()}
    <SegmentedControl
      tools
      segments={tools}
      bind:selected={$activeTool}
      label={t("tools.segmentedLabel")}
    />
  {/snippet}

  <PhotoFiles
    {store}
    title={heading}
    {sub}
    {row}
    {notice}
    onadd={(paths) => add(paths)}
    onbrowse={browse}
  />
  {#if $phase === "empty" && $activeTool === "compress"}
    <Card><FolderScan /></Card>
  {:else if $phase === "ready" && $activeTool === "convert"}
    <SizesCard
      title={t("convert.socialLabel")}
      hint={t("convert.socialHint")}
      control={networksControl}
      sizes={networksOpen ? networks : []}
      chosen={({ id }) => $selectedPlatforms.includes(id)}
      onchoose={({ id }) => toggleNetwork(id)}
    />
  {:else if $phase === "ready" && $activeTool === "resize"}
    <SizesCard
      title={t("resize.presetsLabel")}
      sizes={presets}
      chosen={(p) => $width === p.width && $height === p.height}
      onchoose={(p) => {
        width.set(p.width);
        height.set(p.height);
      }}
    />
  {/if}

  {#snippet settings()}
    {#if $phase === "empty" || $phase === "ready"}
      <PhotoSettings />
    {:else}
      {#if $phase === "done"}
        <TellCard
          title={many("tools.where", {}, $summary.done)}
          text={where}
          path={lastPart($files.find((f) => f.outputPath)?.outputPath)}
        />
      {/if}
      {#if $phase === "done" && $activeTool === "convert" && !social}
        <TellCard title={t("convert.sizesTitle")} text={t("convert.sizes", sizes)} />
      {:else if $phase === "working" || $activeTool === "resize"}
        <TellCard title={t("tools.withSettings")} text={settingsText} />
      {/if}
      {#if $phase === "done" && $activeTool === "compress" && $asked.stripGps}
        <TellCard
          title={t("tools.locationGone")}
          text={many("tools.locationGoneText", {}, $summary.done)}
        />
      {/if}
    {/if}
  {/snippet}

  {#snippet panel()}
    {@const { title, figure, unit, headline, detail, part } = say}
    <ActionPanel {title} {figure} {unit} {headline} {detail} note={notes[$phase]}>
      {#if part !== undefined}<Meter value={part} />{/if}
      {#if revealError}<Notice error>{revealError}</Notice>{/if}
      {#snippet actions()}
        {#if $phase === "empty"}
          <Button class="pick-btn" onclick={browse}>{t("dropZone.choosePhotos")}</Button>
        {:else if $phase === "ready"}
          {#if $summary.done > 0}
            <Button variant="ghost" onclick={showFiles}>{t("common.showFiles")}</Button>
          {/if}
          <Button
            class="action-btn"
            disabled={$activeTool === "resize" && !$dimensionsValid}
            onclick={store.start}
          >
            {many(`${$activeTool}.action`)}
          </Button>
        {:else if $phase === "working"}
          <Button class="cancel-btn" onclick={store.batch.cancel}>{t("common.cancel")}</Button>
        {:else}
          <Button variant="ghost" onclick={store.clearFiles}>{t("tools.otherPhotos")}</Button>
          <Button onclick={showFiles}>{t("common.showFiles")}</Button>
        {/if}
      {/snippet}
    </ActionPanel>
  {/snippet}
</ToolLayout>
