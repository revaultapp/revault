<script module lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";
  import type { PrivacyMode } from "./video.ts";

  // Shared with VideoPage's accordion header so the labels have one source.
  export const privacyOptions = () =>
    [
      { id: "off" satisfies PrivacyMode, label: t("video.privacyOff") },
      { id: "smart" satisfies PrivacyMode, label: t("video.privacySmart") },
      { id: "gps_only" satisfies PrivacyMode, label: t("video.privacyGpsOnly") },
      { id: "full" satisfies PrivacyMode, label: t("video.privacyFull") },
    ] as const;
</script>

<script lang="ts">
  import { fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { ShieldCheck } from "@lucide/svelte";
  import SegmentedControl from "#lib/ui/SegmentedControl.svelte";
  import { videoPrivacyMode } from "./video.ts";

  const rm = $derived(prefersReducedMotion.current);

  let privacySegments = $derived(privacyOptions());

  let privacyTooltips = $derived<Record<PrivacyMode, string>>({
    off: t("video.privacyTooltipOff"),
    smart: t("video.privacyTooltipSmart"),
    gps_only: t("video.privacyTooltipGpsOnly"),
    full: t("video.privacyTooltipFull"),
  });
</script>

<div class="control-group privacy-group">
  <div class="privacy-control-row">
    <div class="privacy-icon-label">
      <div class="privacy-icon" class:on={$videoPrivacyMode !== "off"} aria-hidden="true">
        <ShieldCheck size={16} />
      </div>
      <span class="label">{t("video.privacyLabel")}</span>
    </div>
    <SegmentedControl
      segments={privacySegments}
      bind:selected={$videoPrivacyMode}
      label={t("video.privacyModeAriaLabel")}
    />
  </div>
  {#key $videoPrivacyMode}
    <p
      class="privacy-hint"
      in:fade={{ duration: rm ? 0 : 150, easing: cubicOut }}
      out:fade={{ duration: rm ? 0 : 100, easing: cubicOut }}
    >
      {privacyTooltips[$videoPrivacyMode]}
    </p>
  {/key}
</div>

<style>
  .privacy-group {
    flex: 1 1 auto;
  }

  .privacy-control-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }

  /* Basis 0: the control drops below its label only when its longest option does not fit beside it. */
  .privacy-control-row > :global(.segmented-control) {
    flex: 1 1 0;
  }

  .privacy-hint {
    margin: 8px 0 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-muted);
  }

  .privacy-icon-label {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .privacy-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    background: var(--navy-bg);
    color: var(--text-muted);
    transition:
      background 0.2s ease,
      color 0.2s ease;
    flex-shrink: 0;
  }

  .privacy-icon.on {
    background: var(--accent-subtle);
    color: var(--accent);
  }

  @media (prefers-reduced-motion: reduce) {
    .privacy-icon {
      transition: none;
    }
  }
</style>
