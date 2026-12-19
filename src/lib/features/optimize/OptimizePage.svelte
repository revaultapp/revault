<script lang="ts">
  import { Minimize2, Repeat, Maximize2 } from "@lucide/svelte";
  import { activeTool } from "#lib/shared/nav.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { useToolbar } from "#lib/shared/toolbar.svelte.ts";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import CompressPage from "./CompressPage.svelte";
  import ConvertPage from "./ConvertPage.svelte";
  import ResizePage from "./ResizePage.svelte";

  let tools = $derived([
    { id: "compress", label: t("tools.toolCompress"), icon: Minimize2 },
    { id: "convert", label: t("tools.toolConvert"), icon: Repeat },
    { id: "resize", label: t("tools.toolResize"), icon: Maximize2 },
  ]);

  // The tool switch lives in the toolbar, so the files and controls get the height.
  $effect(() => useToolbar(toolSwitch));
</script>

{#snippet toolSwitch()}
  <SegmentedControl
    segments={tools}
    bind:selected={$activeTool}
    label={t("tools.segmentedLabel")}
    hardware
  />
{/snippet}

{#if $activeTool === "compress"}
  <CompressPage />
{:else if $activeTool === "convert"}
  <ConvertPage />
{:else if $activeTool === "resize"}
  <ResizePage />
{/if}
