<script lang="ts">
  import { InkPad, type Point } from "./sign.svelte.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  interface Props {
    /** Called after each stroke with the trimmed ink as a PNG data URL, or null when cleared. */
    onchange: (sig: { url: string; aspect: number } | null) => void;
  }
  let { onchange }: Props = $props();

  const pad = new InkPad();
  let canvas: HTMLCanvasElement;

  function ctx() {
    return canvas.getContext("2d");
  }

  // Backing store at device resolution so strokes stay crisp on HiDPI screens.
  $effect(() => {
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(canvas.clientWidth * dpr);
    canvas.height = Math.round(canvas.clientHeight * dpr);
  });

  function point(e: PointerEvent): Point {
    const r = canvas.getBoundingClientRect();
    return {
      x: ((e.clientX - r.left) * canvas.width) / r.width,
      y: ((e.clientY - r.top) * canvas.height) / r.height,
    };
  }

  function draw([a, b]: [Point, Point]) {
    const c = ctx();
    if (!c) return;
    // Document ink, not UI chrome: stays dark in both themes, like pen on paper.
    c.strokeStyle = "#14213d";
    c.lineWidth = 2.5 * (window.devicePixelRatio || 1);
    c.lineCap = "round";
    c.lineJoin = "round";
    c.beginPath();
    c.moveTo(a.x, a.y);
    c.lineTo(b.x, b.y);
    c.stroke();
  }

  function onpointerdown(e: PointerEvent) {
    canvas.setPointerCapture(e.pointerId);
    draw(pad.down(point(e)));
  }

  function onpointermove(e: PointerEvent) {
    const segment = pad.move(point(e));
    if (segment) draw(segment);
  }

  function onpointerup() {
    pad.up();
    const box = pad.bounds(8, canvas.width, canvas.height);
    if (!box || box.w < 1 || box.h < 1) return;
    const out = document.createElement("canvas");
    out.width = box.w;
    out.height = box.h;
    out.getContext("2d")?.drawImage(canvas, box.x, box.y, box.w, box.h, 0, 0, box.w, box.h);
    onchange({ url: out.toDataURL("image/png"), aspect: box.h / box.w });
  }

  function clear() {
    pad.clear();
    ctx()?.clearRect(0, 0, canvas.width, canvas.height);
    onchange(null);
  }
</script>

<div class="pad">
  <canvas
    bind:this={canvas}
    aria-label={t("pdf.signPadLabel")}
    {onpointerdown}
    {onpointermove}
    {onpointerup}
    onpointercancel={onpointerup}
  ></canvas>
  <div class="pad-footer">
    <span class="hint">{t("pdf.signPadHint")}</span>
    <button type="button" class="btn-ghost" disabled={pad.empty} onclick={clear}>
      {t("pdf.signClear")}
    </button>
  </div>
</div>

<style>
  .pad {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  canvas {
    width: 100%;
    height: 140px;
    background: #fff;
    border: 1px dashed var(--border);
    border-radius: var(--radius-sm);
    cursor: crosshair;
    touch-action: none;
  }

  .pad-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .hint {
    font-size: 11px;
    color: var(--text-muted);
  }

  .btn-ghost {
    padding: 4px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
  }

  .btn-ghost:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
