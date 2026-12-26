<script lang="ts">
  import { activeTool } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { useToolbar } from "#lib/shared/toolbar.svelte.ts";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import CompressPage from "./CompressPage.svelte";
  import ConvertPage from "./ConvertPage.svelte";
  import ResizePage from "./ResizePage.svelte";

  let tools = $derived([
    { id: "compress", label: t("tools.toolCompress") },
    { id: "convert", label: t("tools.toolConvert") },
    { id: "resize", label: t("tools.toolResize") },
  ]);

  // The tool switch lives in the toolbar, so the files and controls get the height.
  $effect(() => useToolbar(toolSwitch));
</script>

{#snippet toolSwitch()}
  <SegmentedControl
    segments={tools}
    bind:selected={$activeTool}
    label={t("tools.segmentedLabel")}
  />
{/snippet}

{#if $activeTool === "compress"}
  <CompressPage />
{:else if $activeTool === "convert"}
  <ConvertPage />
{:else if $activeTool === "resize"}
  <ResizePage />
{/if}
