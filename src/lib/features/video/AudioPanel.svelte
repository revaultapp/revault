<script lang="ts">
  import { fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import PrivacyModeControl from "./PrivacyModeControl.svelte";
  import { audioSettings, type AudioBitrate, type AudioFormat } from "./video.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  const rm = $derived(prefersReducedMotion.current);

  let audioFormatSegments = $derived([
    { id: "auto", label: t("video.audioFormatAuto") },
    { id: "mp3", label: t("video.audioFormatMp3") },
  ] as const);

  const audioBitrateOptions = [128, 192, 320] as const;
</script>

<div class="control-group">
  <span class="label">{t("video.audioFormatLabel")}</span>
  <div class="pills">
    {#each audioFormatSegments as seg}
      <button
        class="pill"
        class:active={$audioSettings.format === seg.id}
        aria-pressed={$audioSettings.format === seg.id}
        onclick={() => audioSettings.update((s) => ({ ...s, format: seg.id as AudioFormat }))}
      >
        {seg.label}
      </button>
    {/each}
  </div>
  {#key $audioSettings.format}
    <p
      class="privacy-hint"
      in:fade={{ duration: rm ? 0 : 150, easing: cubicOut }}
      out:fade={{ duration: rm ? 0 : 100, easing: cubicOut }}
    >
      {$audioSettings.format === "auto"
        ? t("video.audioFormatAutoHint")
        : t("video.audioFormatMp3Hint")}
    </p>
  {/key}
</div>

<div class="control-group">
  <span class="label">{t("video.audioBitrateLabel")}</span>
  <div class="pills">
    {#each audioBitrateOptions as kbps}
      <button
        class="pill"
        class:active={$audioSettings.bitrateKbps === kbps}
        aria-pressed={$audioSettings.bitrateKbps === kbps}
        onclick={() =>
          audioSettings.update((s) => ({
            ...s,
            bitrateKbps: kbps as AudioBitrate,
          }))}
      >
        {kbps} kbps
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

  .privacy-hint {
    margin: 8px 0 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-muted);
  }
</style>
