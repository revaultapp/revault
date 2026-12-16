<script module lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";
  import type { VideoPreset } from "./video.ts";

  // Shared with VideoPage's accordion header so the labels have one source.
  export const presetOptions = (): { value: VideoPreset; label: string }[] => [
    { value: "Smallest", label: t("video.presetSmallest") },
    { value: "Balanced", label: t("video.presetBalanced") },
    { value: "HighQuality", label: t("video.presetHighQuality") },
  ];
</script>

<script lang="ts">
  import PrivacyModeControl from "./PrivacyModeControl.svelte";
  import { videoPreset } from "./video.ts";

  let presets = $derived(presetOptions());
</script>

<div class="control-group">
  <span class="label">{t("video.presetLabel")}</span>
  <div class="pills">
    {#each presets as p}
      <button
        class="pill"
        class:active={$videoPreset === p.value}
        aria-pressed={$videoPreset === p.value}
        onclick={() => videoPreset.set(p.value)}
      >
        {p.label}
      </button>
    {/each}
  </div>
</div>

<PrivacyModeControl />

<style>
  /* Reinforces ToolShell's global accent-bg active state, same treatment as
     CompressPage/ConvertPage/ResizePage's preset/format/quality pills. */
  .pill.active {
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }
</style>
