<script lang="ts">
  import { savings } from "#lib/shared/savings.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import Size from "./Size.svelte";

  let before = $derived($savings.totalOriginalBytes);
  let after = $derived($savings.totalCompressedBytes);
  // The area is the figure, so the side goes with its root.
  let side = $derived(before > 0 ? Math.min(1, Math.sqrt(after / before)) : 1);
  // Too small to hold its words, or so big that it would cover the others: they go over the box.
  let inside = $derived(side >= 0.42 && side <= 0.6);
</script>

{#snippet words(label: string, bytes: number)}
  <p>{label} <b><Size {bytes} /></b></p>
{/snippet}

<h2>{t("home.turnTitle")}</h2>
{#if !inside}
  <div class="over">
    {@render words(t("home.before"), before)}
    {@render words(t("home.now"), after)}
  </div>
{/if}
<div class="box well" class:inside style="--side: {side * 100}%">
  {#if inside}{@render words(t("home.before"), before)}{/if}
  <div class="now">
    {#if inside}{@render words(t("home.now"), after)}{/if}
  </div>
  {#if inside}<p class="free" aria-hidden="true">{t("home.recovered")}</p>{/if}
</div>

<style>
  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  p {
    --unit-size: 0.68em;
    line-height: 1.25;
    white-space: nowrap;
  }

  b {
    display: block;
    font-size: var(--text-xl);
    font-weight: 650;
    letter-spacing: -0.03em;
  }

  .over {
    display: flex;
    gap: 24px;
    margin-top: 6px;
  }

  .box {
    position: relative;
    flex: 1;
    min-height: 0;
    margin-top: 10px;
    border-radius: 20px;
  }

  /* What is no longer there. */
  .box::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: repeating-linear-gradient(135deg, var(--hatch) 0 1.2px, transparent 1.2px 9px);
  }

  /* No lines behind the words. */
  .inside::before {
    --left: linear-gradient(90deg, transparent 84px, #000 151px);
    --corner: radial-gradient(190px 96px at right 56px bottom 21px, transparent 26%, #000);
    -webkit-mask: var(--left), var(--corner);
    -webkit-mask-composite: source-in;
    mask: var(--left), var(--corner);
    mask-composite: intersect;
  }

  .box p {
    position: absolute;
    top: 12px;
    left: 14px;
  }

  @container card (max-height: 165px) {
    .box p {
      top: 6px;
    }
  }

  .now {
    --unit: currentColor;
    position: absolute;
    bottom: 0;
    left: 0;
    width: var(--side);
    height: var(--side);
    border-radius: 20px;
    background: var(--gem-text);
    box-shadow: var(--gem-shadow);
    color: #fff;
  }

  .now p {
    top: auto;
    bottom: 9px;
  }

  .box .free {
    inset: auto 14px 9px auto;
    color: color-mix(in srgb, var(--accent-text) 70%, var(--text-primary));
    font-weight: 600;
  }
</style>
