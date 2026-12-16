<script lang="ts">
  import { CircleCheck } from "@lucide/svelte";
  import PrivacyModeControl from "./PrivacyModeControl.svelte";
  import { trimSettings } from "./video.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let trimClipLength = $derived(Math.max(0, $trimSettings.endSec - $trimSettings.startSec));
  let trimValid = $derived($trimSettings.endSec >= $trimSettings.startSec + 0.1);
</script>

<div class="control-group gif-range-group">
  <span class="label">
    {t("video.clipRangeLabel")}
    <span class="lossless-badge">
      <CircleCheck size={11} />{t("video.losslessBadge")}
    </span>
  </span>
  <div class="range-inputs">
    <input
      type="number"
      class="num-input"
      min="0"
      step="0.5"
      aria-label={t("video.startSecondAriaLabel")}
      value={$trimSettings.startSec}
      oninput={(e) =>
        trimSettings.update((s) => ({
          ...s,
          startSec: Math.max(0, parseFloat((e.target as HTMLInputElement).value) || 0),
        }))}
    />
    <span class="range-sep">–</span>
    <input
      type="number"
      class="num-input"
      min="0"
      step="0.5"
      aria-label={t("video.endSecondAriaLabel")}
      value={$trimSettings.endSec}
      oninput={(e) =>
        trimSettings.update((s) => ({
          ...s,
          endSec: Math.max(0, parseFloat((e.target as HTMLInputElement).value) || 0),
        }))}
    />
  </div>
  <p class="trim-length-hint" class:invalid={!trimValid}>
    {trimValid
      ? t("video.clipLengthHint", { length: trimClipLength.toFixed(1) })
      : t("video.endAfterStartError")}
  </p>
</div>

<PrivacyModeControl />

<style>
  .num-input {
    width: 72px;
    padding: 6px 10px;
    background: var(--navy-bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .gif-range-group .range-inputs {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .range-sep {
    color: var(--text-muted);
    font-size: 13px;
  }

  .lossless-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-secondary);
    background: color-mix(in oklch, var(--accent) 14%, transparent);
    border: 1px solid color-mix(in oklch, var(--accent) 32%, transparent);
    vertical-align: middle;
  }

  .lossless-badge :global(svg) {
    /* --accent-text, not --accent: the raw green is 1.71:1 against this
       badge's tinted light-mode background (WCAG 1.4.11 needs 3:1). */
    color: var(--accent-text);
    flex-shrink: 0;
  }

  .trim-length-hint {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .trim-length-hint.invalid {
    color: var(--danger);
  }
</style>
