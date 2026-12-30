<script lang="ts">
  import { convertFileSrc } from "#lib/ipc/index.ts";
  import Button from "#lib/ui/Button.svelte";
  import Dialog from "#lib/ui/Dialog.svelte";
  import { formatBytes, formatPercent } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  let {
    name,
    beforePath,
    afterPath,
    beforeSize,
    afterSize,
    onclose,
  }: {
    name: string;
    beforePath: string;
    afterPath: string;
    beforeSize: number;
    afterSize: number;
    onclose: () => void;
  } = $props();

  let position = $state(50);
  let dragging = $state(false);
  let container: HTMLDivElement | undefined = $state();

  function updatePosition(clientX: number) {
    if (!container) return;
    const rect = container.getBoundingClientRect();
    position = Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100));
  }

  function onpointerdown(e: PointerEvent) {
    dragging = true;
    container?.setPointerCapture(e.pointerId);
    updatePosition(e.clientX);
  }

  function onpointermove(e: PointerEvent) {
    if (dragging) updatePosition(e.clientX);
  }

  function onpointerup() {
    dragging = false;
  }

  function onkeydown(e: KeyboardEvent) {
    const step = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5 }[e.key];
    if (!step) return;
    e.preventDefault();
    position = Math.max(0, Math.min(100, position + step));
  }

  let saved = $derived(beforeSize > 0 ? Math.round((1 - afterSize / beforeSize) * 100) : 0);
  let verdict = $derived(
    saved === 0
      ? t("beforeAfterSlider.same")
      : t(saved > 0 ? "beforeAfterSlider.smaller" : "beforeAfterSlider.larger", {
          pct: formatPercent(Math.abs(saved)),
        }),
  );
</script>

<Dialog title={name} {onclose} wide>
  <div
    class="compare"
    bind:this={container}
    role="slider"
    tabindex="0"
    aria-valuenow={Math.round(position)}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-label={t("beforeAfterSlider.sliderAriaLabel")}
    style="--at: {position}%"
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
    {onkeydown}
  >
    <!-- Each one cut to its own side: under a see-through photo the other one would show. -->
    <img
      src={convertFileSrc(beforePath)}
      alt={t("beforeAfterSlider.before")}
      draggable="false"
      style="clip-path: inset(0 {100 - position}% 0 0)"
    />
    <img
      src={convertFileSrc(afterPath)}
      alt={t("beforeAfterSlider.after")}
      draggable="false"
      style="clip-path: inset(0 0 0 {position}%)"
    />
    <span class="line"></span>
    <span class="label left">{t("beforeAfterSlider.before")}, {formatBytes(beforeSize)}</span>
    <span class="label right">{t("beforeAfterSlider.after")}, {formatBytes(afterSize)}</span>
  </div>
  {#snippet actions()}
    <p>{verdict} {t("beforeAfterSlider.hint")}</p>
    <Button onclick={onclose}>{t("beforeAfterSlider.close")}</Button>
  {/snippet}
</Dialog>

<style>
  .compare {
    position: relative;
    height: min(480px, 60vh);
    margin-top: 16px;
    border-radius: 20px;
    background: var(--surface-2);
    overflow: hidden;
    cursor: ew-resize;
    touch-action: none;
  }

  .compare:focus-visible {
    outline-offset: 2px;
  }

  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
  }

  /* White with a dark edge, to be seen on any photo. */
  .line {
    position: absolute;
    top: 0;
    bottom: 0;
    left: var(--at);
    width: 2px;
    margin-left: -1px;
    background: #fff;
    box-shadow: 0 0 0 0.5px rgba(0, 0, 0, 0.4);
  }

  .line::before {
    content: "";
    position: absolute;
    top: calc(50% - 28px);
    left: -5px;
    width: 12px;
    height: 56px;
    border-radius: 6px;
    background: #fff;
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.5);
  }

  .label {
    position: absolute;
    top: 14px;
    padding: 5px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-solid);
    color: var(--text-primary);
    font-weight: 600;
    pointer-events: none;
  }

  .left {
    left: 14px;
  }

  .right {
    right: 14px;
  }

  p {
    flex: 1;
    align-self: center;
    min-width: 200px;
  }
</style>
